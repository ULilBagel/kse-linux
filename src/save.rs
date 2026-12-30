use crate::{
    erf::Archive,
    gff::{Gff, Node},
    tga,
};
use anyhow::{bail, ensure, Context, Result};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::{Builder, NamedTempFile};

pub const INFO: &str = "savenfo.res";
const PARTY: &str = "partytable.res";
const GLOBALS: &str = "globalvars.res";
const SAV: &str = "savegame.sav";
const SCREEN: &str = "screen.tga";
pub const ASPYR_MAGIC: &[u8] = b"_ASPRCOMP_";
const MAX_SIZE: u64 = 512 << 20;

pub fn is_compressed(data: &[u8]) -> bool {
    data.starts_with(ASPYR_MAGIC)
}

pub fn decompress(data: &[u8]) -> Result<Cow<'_, [u8]>> {
    let Some(rest) = data.strip_prefix(ASPYR_MAGIC) else {
        return Ok(Cow::Borrowed(data));
    };
    let mut out = Vec::new();
    let mut decoder = ZlibDecoder::new(rest).take(MAX_SIZE + 1);
    decoder
        .read_to_end(&mut out)
        .context("Decompressing Aspyr zlib stream")?;
    ensure!((out.len() as u64) <= MAX_SIZE, "Decompressed save file exceeds limit");
    Ok(Cow::Owned(out))
}

pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(ASPYR_MAGIC.len() + data.len() / 2);
    out.extend_from_slice(ASPYR_MAGIC);
    let mut encoder = ZlibEncoder::new(out, Compression::default());
    encoder
        .write_all(data)
        .context("Compressing Aspyr zlib stream")?;
    encoder.finish().context("Finalizing Aspyr zlib stream")
}

pub fn screenshot(slot: &Path) -> Option<tga::Image> {
    let file = child(slot, SCREEN)?;
    let meta = file.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > (32 << 20) {
        return None;
    }
    let bytes = fs::read(file).ok()?;
    tga::decode(&bytes).ok()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Part {
    Info,
    Party,
    Globals,
    Player,
    Area,
    Inventory,
    Npc(usize),
    Pc,
}
use Part::*;
pub type Docs = BTreeMap<Part, Gff>;
pub struct Save {
    pub path: PathBuf,
    files: BTreeMap<&'static str, (PathBuf, Vec<u8>)>,
    original: Docs,
    pub docs: Docs,
    original_compressed: bool,
    pub compressed: bool,
    pub warnings: Vec<String>,
}
pub fn child(dir: &Path, file: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().eq_ignore_ascii_case(file))
        .map(|e| e.path())
}
pub fn root(docs: &Docs, id: Part) -> Option<&Node> {
    let n = &docs.get(&id)?.root;
    if id == Player {
        n.list("Mod_PlayerList").first()
    } else {
        Some(n)
    }
}
pub fn root_mut(docs: &mut Docs, id: Part) -> Result<&mut Node> {
    let n = &mut docs.get_mut(&id).context("Save section unavailable")?.root;
    if id == Player {
        n.list_mut("Mod_PlayerList")?
            .first_mut()
            .context("Missing player")
    } else {
        Ok(n)
    }
}
fn target(archive: &Archive, part: Part, module: &str) -> Result<usize> {
    match part {
        Player | Area => archive.find(module, 2057),
        Inventory => archive.find("inventory", 0),
        Pc => archive.find("pc", 2027),
        Npc(i) => archive.find(&format!("availnpc{i}"), 2027),
        _ => bail!("Not an archive resource"),
    }
}
fn find_git(nested: &Archive, module: &str) -> Option<usize> {
    nested
        .find(module, 2023)
        .or_else(|_| nested.find("module", 2023))
        .ok()
        .or_else(|| nested.entries.iter().position(|e| e.kind == 2023))
}
fn has_signature(path: &Path) -> Result<bool> {
    Ok(fs::read_dir(path)?.flatten().any(|e| {
        e.path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sig"))
    }))
}
impl Save {
    pub fn open(path: &Path) -> Result<Self> {
        let path = path.canonicalize()?;
        ensure!(
            !has_signature(&path)?,
            "Signed console saves are unsupported"
        );
        let mut files = BTreeMap::new();
        let mut docs = Docs::new();
        let mut warnings = vec![];
        let mut compressed = false;
        for (key, id) in [
            (INFO, Some(Info)),
            (PARTY, Some(Party)),
            (GLOBALS, Some(Globals)),
            (SAV, None),
        ] {
            let Some(file) = child(&path, key) else {
                ensure!(key != INFO, "Choose a save slot containing SAVENFO.res");
                warnings.push(format!("{key} is missing"));
                continue;
            };
            ensure!(
                file.symlink_metadata()?.is_file() && file.metadata()?.len() < MAX_SIZE,
                "Invalid or oversized {key}"
            );
            let bytes = fs::read(&file)?;
            if is_compressed(&bytes) {
                compressed = true;
            }
            if let Some(id) = id {
                let raw = decompress(&bytes).with_context(|| format!("Decompressing {key}"))?;
                docs.insert(
                    id,
                    Gff::read(&raw).with_context(|| format!("Reading {key}"))?,
                );
            }
            files.insert(key, (file, bytes));
        }
        if let Some((_, data)) = files.get(SAV) {
            let raw_sav = decompress(data).context("Decompressing savegame.sav")?;
            let archive = Archive::read(&raw_sav).context("Reading savegame.sav")?;
            let module = docs[&Info].root.text("LASTMODULE");
            match target(&archive, Player, &module)
                .and_then(|idx| Archive::read(archive.get(idx)))
            {
                Ok(nested) => {
                    let player = (|| -> Result<Gff> {
                        let gff = Gff::read(nested.get(nested.find("module", 2014)?))?;
                        ensure!(
                            !gff.root.list("Mod_PlayerList").is_empty(),
                            "Empty player list"
                        );
                        Ok(gff)
                    })();
                    match player {
                        Ok(g) => {
                            docs.insert(Player, g);
                        }
                        Err(e) => warnings.push(format!("Player unavailable · {e}")),
                    }
                    if let Some(git_idx) = find_git(&nested, &module) {
                        match Gff::read(nested.get(git_idx)) {
                            Ok(g) => {
                                docs.insert(Area, g);
                            }
                            Err(e) => warnings.push(format!("Area unavailable · {e}")),
                        }
                    }
                }
                Err(e) => warnings.push(format!("Player unavailable · {e}")),
            }
            for (i, e) in archive.entries.iter().enumerate() {
                let id = match (e.kind, e.name.as_str()) {
                    (0, "inventory") => Inventory,
                    (2027, "pc") => Pc,
                    (2027, s) => {
                        if let Some(num) = s.strip_prefix("availnpc").and_then(|s| s.parse().ok()) {
                            Npc(num)
                        } else {
                            continue;
                        }
                    }
                    _ => continue,
                };
                match Gff::read(archive.get(i)) {
                    Ok(g) => {
                        ensure!(
                            docs.insert(id, g).is_none(),
                            "Duplicate resource {}",
                            e.name
                        );
                    }
                    Err(err) => warnings.push(format!("{} unavailable · {err}", e.name)),
                }
            }
        }
        Ok(Self {
            path,
            files,
            original: docs.clone(),
            docs,
            original_compressed: compressed,
            compressed,
            warnings,
        })
    }
    pub fn dirty(&self) -> bool {
        self.docs != self.original || self.compressed != self.original_compressed
    }
    pub fn tsl(&self) -> bool {
        root(&self.docs, Party)
            .is_some_and(|p| p.get("PT_INFLUENCE").is_some() || p.get("PT_ITEM_COMPONEN").is_some())
    }
    fn outputs(&self) -> Result<BTreeMap<&'static str, Vec<u8>>> {
        let mut raw_outputs = BTreeMap::new();
        let mut updates = BTreeMap::new();
        let mut nested_updates = BTreeMap::new();
        let module = self.original[&Info].root.text("LASTMODULE");
        let raw_sav = self
            .files
            .get(SAV)
            .map(|(_, b)| decompress(b).map(Cow::into_owned))
            .transpose()?;
        let archive = raw_sav.as_deref().map(Archive::read).transpose()?;
        for (&part, g) in &self.docs {
            if self.original.get(&part) == Some(g) {
                continue;
            }
            let data = g.write()?;
            match part {
                Info => {
                    raw_outputs.insert(INFO, data);
                }
                Party => {
                    raw_outputs.insert(PARTY, data);
                }
                Globals => {
                    raw_outputs.insert(GLOBALS, data);
                }
                Player | Area => {
                    let a = archive.as_ref().context("Missing archive")?;
                    let mod_idx = target(a, part, &module)?;
                    let nested = Archive::read(a.get(mod_idx))?;
                    let sub_idx = if part == Player {
                        nested.find("module", 2014)?
                    } else {
                        find_git(&nested, &module).context("Missing area .git resource")?
                    };
                    nested_updates.insert(sub_idx, data);
                }
                _ => {
                    let a = archive.as_ref().context("Missing archive")?;
                    let idx = target(a, part, &module)?;
                    updates.insert(idx, data);
                }
            }
        }
        if !nested_updates.is_empty() {
            let a = archive.as_ref().context("Missing archive")?;
            let mod_idx = target(a, Player, &module)?;
            let nested = Archive::read(a.get(mod_idx))?;
            updates.insert(mod_idx, nested.replace(nested_updates)?);
        }
        if !updates.is_empty() {
            raw_outputs.insert(SAV, archive.context("Missing archive")?.replace(updates)?);
        }
        if self.compressed != self.original_compressed {
            for (&key, (_, old_bytes)) in &self.files {
                if !raw_outputs.contains_key(key) {
                    raw_outputs.insert(key, decompress(old_bytes)?.into_owned());
                }
            }
        }
        let mut outputs = BTreeMap::new();
        for (key, raw) in raw_outputs {
            let final_bytes = if self.compressed {
                compress(&raw)?
            } else {
                raw
            };
            outputs.insert(key, final_bytes);
        }
        Ok(outputs)
    }
    fn unchanged(&self) -> Result<()> {
        ensure!(!has_signature(&self.path)?, "Signed saves are unsupported");
        for (path, old) in self.files.values() {
            ensure!(
                path.symlink_metadata()?.is_file() && fs::read(path)? == *old,
                "{} changed on disk. Reload the save before editing it again.",
                path.display()
            );
        }
        Ok(())
    }
    pub fn commit(&mut self, backup_root: &Path) -> Result<PathBuf> {
        ensure!(self.dirty(), "No pending changes");
        self.unchanged()?;
        let outputs = self.outputs()?;
        fs::create_dir_all(backup_root)?;
        let slug: String = self
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(32)
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
            .collect();
        let backup = Builder::new()
            .prefix(&format!("slot-{slug}-"))
            .tempdir_in(backup_root)?;
        let mut staged = vec![];
        for (&key, (path, bytes)) in &self.files {
            let copy = backup
                .path()
                .join(path.file_name().context("Missing filename")?);
            let mut f = fs::File::create(copy)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            if let Some(data) = outputs.get(key) {
                let file = stage(path, data)?;
                ensure!(fs::read(file.path())? == *data, "Failed verifying write");
                staged.push((key, file));
            }
        }
        self.unchanged()?;
        let backup = backup.keep();
        let mut replaced = vec![];
        for (key, file) in staged {
            let path = &self.files[key].0;
            if let Err(error) = file.persist(path) {
                let mut failures = vec![];
                for old in replaced {
                    let (p, bytes) = &self.files[old];
                    if stage(p, bytes).and_then(|f| Ok(f.persist(p)?)).is_err() {
                        failures.push(p.display().to_string())
                    }
                }
                bail!(
                    "Write failed ({error}). Backup at {}. Rollback failures: {failures:?}",
                    backup.display()
                )
            }
            replaced.push(key);
        }
        for (key, data) in outputs {
            self.files.get_mut(key).unwrap().1 = data;
        }
        self.original = self.docs.clone();
        self.original_compressed = self.compressed;
        Ok(backup)
    }
}
fn stage(path: &Path, data: &[u8]) -> Result<NamedTempFile> {
    let mut f = NamedTempFile::new_in(path.parent().context("Missing parent")?)?;
    f.write_all(data)?;
    f.as_file()
        .set_permissions(path.metadata()?.permissions())?;
    f.as_file().sync_all()?;
    Ok(f)
}

/// Scan only the selected folder, conventional save paths and cloud account folders.
pub fn discover(base: &Path) -> Vec<PathBuf> {
    fn visit(p: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if child(p, INFO).is_some() {
            out.push(p.to_owned());
            return;
        }
        if depth == 0 {
            return;
        }
        if let Ok(items) = fs::read_dir(p) {
            for e in items
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            {
                visit(&e.path(), depth - 1, out)
            }
        }
    }
    let mut out = vec![];
    if child(base, INFO).is_some() {
        return vec![base.to_owned()];
    }
    let mut game = false;
    for folder in ["saves", "cloudsaves"] {
        if let Some(p) = child(base, folder) {
            visit(&p, 4, &mut out);
            game = true;
        }
    }
    if !game {
        visit(base, 4, &mut out)
    }
    out.sort();
    out
}

/// Extract library root paths from a Steam `libraryfolders.vdf` file.
pub fn steam_libraries(vdf: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    for line in vdf.lines() {
        let mut parts = line.split('"');
        let _before = parts.next();
        let Some(key) = parts.next() else { continue };
        let _mid = parts.next();
        let Some(val) = parts.next() else { continue };
        if key.eq_ignore_ascii_case("path") && !val.is_empty() {
            out.push(PathBuf::from(val.replace("\\\\", "\\")));
        }
    }
    out
}
