//! AppImage-only, in-place updates from this project's published GitHub releases.
use anyhow::{bail, ensure, Context, Result};
use gtk::glib::{Checksum, ChecksumType};
use rustix::fs::{flock, FlockOperation};
use semver::Version;
use serde_json::Value;
use std::{
    env,
    fs::{self, File, Metadata, Permissions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

const API: &str = "https://api.github.com/repos/ULilBagel/kse-linux/releases/latest";
const DOWNLOAD: &str = "https://github.com/ULilBagel/kse-linux/releases/download";
const IMAGE: &str = "KSE-Linux-x86_64.AppImage";
const UPDATE_INFO: &str = include_str!("../packaging/update-info");
const MAX_SIZE: u64 = 128 * 1024 * 1024;

struct Release {
    version: Version,
    url: String,
    size: u64,
    sha256: String,
}

fn select(json: &Value, current: &Version) -> Result<Option<Release>> {
    ensure!(
        json["draft"] == false && json["prerelease"] == false,
        "Expected a stable release"
    );
    let tag = json["tag_name"].as_str().context("Missing release tag")?;
    let version = Version::parse(tag.strip_prefix('v').context("Expected a v-prefixed tag")?)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || version.cmp_precedence(current).is_le()
    {
        return Ok(None);
    }
    let asset = json["assets"]
        .as_array()
        .context("Missing release assets")?
        .iter()
        .find(|a| a["name"] == IMAGE && a["state"] == "uploaded")
        .context("The release has no completed x86-64 AppImage")?;
    let url = format!("{DOWNLOAD}/{tag}/{IMAGE}");
    ensure!(
        asset["browser_download_url"] == url,
        "Unexpected AppImage URL"
    );
    let size = asset["size"].as_u64().context("Missing download size")?;
    ensure!((1..=MAX_SIZE).contains(&size), "Unexpected download size");
    let hash = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .context("GitHub supplied no SHA-256 digest")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid SHA-256 digest"
    );
    Ok(Some(Release {
        version,
        url,
        size,
        sha256: hash.to_ascii_lowercase(),
    }))
}

fn client(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .user_agent(concat!("kse-linux/", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

fn latest() -> Result<Option<Release>> {
    let data = client(15)
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()?;
    select(
        &serde_json::from_slice(&data)?,
        &Version::parse(env!("CARGO_PKG_VERSION"))?,
    )
}

// Avoid updating a source build or an unrelated child process that inherited APPIMAGE.
pub fn running_image() -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("APPDIR")?);
    let image = PathBuf::from(env::var_os("APPIMAGE")?);
    let exe = env::current_exe().ok()?;
    (image.is_absolute()
        && dir
            .join("usr/bin/kse-linux-experimental")
            .canonicalize()
            .ok()?
            == exe)
        .then_some(image)
}

fn is_editor(data: &[u8]) -> bool {
    let marker = UPDATE_INFO.trim().as_bytes();
    data.starts_with(b"\x7fELF\x02\x01\x01\x00AI\x02")
        && data[..data.len().min(4 * 1024 * 1024)]
            .windows(marker.len())
            .any(|s| s == marker)
}

fn validate_path(path: &Path) -> Result<Metadata> {
    let m = path.symlink_metadata()?;
    ensure!(
        m.is_file()
            && m.uid() == rustix::process::geteuid().as_raw()
            && m.mode() & 0o6000 == 0
            && m.len() <= MAX_SIZE,
        "Only a regular, user-owned AppImage can be updated"
    );
    Ok(m)
}

fn same_file(path: &Path, original: &Metadata) -> Result<()> {
    let now = validate_path(path)?;
    ensure!(
        (
            now.dev(),
            now.ino(),
            now.len(),
            now.ctime(),
            now.ctime_nsec()
        ) == (
            original.dev(),
            original.ino(),
            original.len(),
            original.ctime(),
            original.ctime_nsec()
        ),
        "The AppImage changed during the update"
    );
    Ok(())
}

fn stage(parent: &Path, bytes: &[u8], mode: u32) -> Result<NamedTempFile> {
    let mut f = NamedTempFile::new_in(parent)?;
    f.write_all(bytes)?;
    f.as_file()
        .set_permissions(Permissions::from_mode(mode & 0o755))?;
    f.as_file().sync_all()?;
    Ok(f)
}

fn install(path: &Path, original: &Metadata, release: &Release, bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() as u64 == release.size && is_editor(bytes),
        "Incomplete or unrecognized AppImage"
    );
    let mut checksum = Checksum::new(ChecksumType::Sha256).context("SHA-256 unavailable")?;
    checksum.update(bytes);
    ensure!(
        checksum.string().as_deref() == Some(&release.sha256),
        "AppImage checksum mismatch"
    );
    let parent = path.parent().context("No installation directory")?;
    let mut backup_name = path.as_os_str().to_owned();
    backup_name.push(".previous");
    let backup = PathBuf::from(backup_name);
    same_file(path, original)?;
    if backup.try_exists()? {
        validate_path(&backup)?;
        ensure!(
            is_editor(&fs::read(&backup)?),
            "An unrelated .previous file already exists"
        );
    }
    let old = fs::read(path)?;
    ensure!(is_editor(&old), "Unexpected installation target");
    // Another session may already have installed these bytes before this check.
    if old == bytes {
        return Ok(());
    }
    let staged = stage(parent, bytes, original.mode())?;
    let previous = stage(parent, &old, original.mode())?;
    same_file(path, original)?;
    previous.persist(&backup)?;
    same_file(path, original)?;
    staged.persist(path)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

pub enum Status {
    Current,
    Available(Version),
    Installed(Version),
}
impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Current => write!(
                f,
                "No newer stable release than v{}.",
                env!("CARGO_PKG_VERSION")
            ),
            Self::Available(version) => write!(f, "Update available: v{version}"),
            Self::Installed(version) => {
                write!(f, "Installed v{version}. Reopen the editor to use it.")
            }
        }
    }
}

pub fn run(apply: bool) -> Result<Status> {
    let target = if apply {
        let path = running_image().context("Run --update from the AppImage")?;
        let metadata = validate_path(&path)?;
        let file = File::open(&path)?;
        flock(&file, FlockOperation::NonBlockingLockExclusive)
            .context("Another update may be running")?;
        same_file(&path, &metadata)?;
        Some((path, metadata, file))
    } else {
        None
    };
    let Some(release) = latest()? else {
        return Ok(Status::Current);
    };
    let Some((path, metadata, _lock)) = target else {
        return Ok(Status::Available(release.version));
    };
    let mut response = client(180).get(&release.url).call()?;
    if response.status().as_u16() != 200 {
        bail!("Incomplete download response")
    }
    let mut data = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(release.size + 1)
        .read_to_end(&mut data)?;
    install(&path, &metadata, &release, &data).context("Could not replace the AppImage")?;
    Ok(Status::Installed(release.version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::symlink;

    fn image(version: u8) -> Vec<u8> {
        let mut data = b"\x7fELF\x02\x01\x01\x00AI\x02".to_vec();
        data.extend(UPDATE_INFO.as_bytes());
        data.push(version);
        data
    }
    fn metadata(bytes: &[u8]) -> Value {
        let mut sum = Checksum::new(ChecksumType::Sha256).unwrap();
        sum.update(bytes);
        json!({"draft":false,"prerelease":false,"tag_name":"v0.10.0","assets":[
            {"name": IMAGE,"state":"uploaded","size":bytes.len(),"digest":format!("sha256:{}",sum.string().unwrap()),
            "browser_download_url":format!("{DOWNLOAD}/v0.10.0/{IMAGE}")}
        ]})
    }
    fn release() -> Release {
        select(&metadata(&image(2)), &Version::new(0, 2, 0))
            .unwrap()
            .unwrap()
    }
    #[test]
    fn only_newer_stable_versions() {
        let mut json = metadata(&image(2));
        assert!(select(&json, &Version::new(0, 9, 0)).unwrap().is_some());
        for v in [Version::new(0, 10, 0), Version::new(1, 0, 0)] {
            assert!(select(&json, &v).unwrap().is_none());
        }
        for key in ["draft", "prerelease"] {
            json[key] = json!(true);
            assert!(select(&json, &Version::new(0, 2, 0)).is_err());
            json[key] = json!(false);
        }
        json["tag_name"] = json!("v0.11.0-rc.1");
        assert!(select(&json, &Version::new(0, 2, 0)).unwrap().is_none());
    }
    #[test]
    fn reject_invalid_release_assets() {
        for (field, val) in [
            ("digest", json!(null)),
            ("size", json!(MAX_SIZE + 1)),
            ("state", json!("new")),
            ("name", json!("other.AppImage")),
            ("browser_download_url", json!("https://example.com/file")),
        ] {
            let mut json = metadata(&image(2));
            json["assets"][0][field] = val;
            assert!(select(&json, &Version::new(0, 1, 0)).is_err());
        }
    }
    #[test]
    fn update_and_preserve_rollback() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Renamed editor.AppImage");
        let backup = dir.path().join("Renamed editor.AppImage.previous");
        fs::write(&path, image(1))?;
        fs::set_permissions(&path, Permissions::from_mode(0o755))?;
        for _ in 0..2 {
            install(&path, &validate_path(&path)?, &release(), &image(2))?;
            assert_eq!(fs::read(&path)?, image(2));
            assert_eq!(fs::read(&backup)?, image(1));
            assert_eq!(validate_path(&path)?.mode() & 0o777, 0o755);
        }
        Ok(())
    }
    #[test]
    fn bad_download_conflict_and_symlink_leave_files_alone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(IMAGE);
        let backup = dir.path().join(format!("{IMAGE}.previous"));
        fs::write(&path, image(1))?;
        let original = validate_path(&path)?;
        for data in [image(3), vec![], b"broken".to_vec()] {
            assert!(install(&path, &original, &release(), &data).is_err());
            assert_eq!(fs::read(&path)?, image(1));
            assert!(!backup.exists());
        }
        symlink(&path, &backup)?;
        assert!(validate_path(&backup).is_err());
        assert!(install(&path, &original, &release(), &image(2)).is_err());
        fs::remove_file(&backup)?;
        fs::write(&path, b"external change")?;
        assert!(install(&path, &original, &release(), &image(2)).is_err());
        assert_eq!(fs::read(&path)?, b"external change");
        assert!(!backup.exists());
        Ok(())
    }
}
