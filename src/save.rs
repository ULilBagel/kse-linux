use crate::{
    erf::Archive,
    gff::{Gff, Node},
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::{Builder, NamedTempFile};

pub const INFO: &str = "savenfo.res";
const PARTY: &str = "partytable.res";
const GLOBALS: &str = "globalvars.res";
const SAV: &str = "savegame.sav";
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Part {
    Info,
    Party,
    Globals,
    Player,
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
        Player => archive.find(module, 2057),
        Inventory => archive.find("inventory", 0),
        Pc => archive.find("pc", 2027),
        Npc(i) => archive.find(&format!("availnpc{i}"), 2027),
        _ => bail!("Not an archive resource"),
    }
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
                file.symlink_metadata()?.is_file() && file.metadata()?.len() < 512 << 20,
                "Invalid or oversized {key}"
            );
            let bytes = fs::read(&file)?;
            if let Some(id) = id {
                docs.insert(
                    id,
                    Gff::read(&bytes).with_context(|| format!("Reading {key}"))?,
                );
            }
            files.insert(key, (file, bytes));
        }
        if let Some((_, data)) = files.get(SAV) {
            let archive = Archive::read(data).context("Reading savegame.sav")?;
            let module = docs[&Info].root.text("LASTMODULE");
            let player = (|| -> Result<Gff> {
                let nested = Archive::read(archive.get(target(&archive, Player, &module)?))?;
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
            warnings,
        })
    }
    pub fn dirty(&self) -> bool {
        self.docs != self.original
    }
    pub fn tsl(&self) -> bool {
        root(&self.docs, Party)
            .is_some_and(|p| p.get("PT_INFLUENCE").is_some() || p.get("PT_ITEM_COMPONEN").is_some())
    }
    fn outputs(&self) -> Result<BTreeMap<&'static str, Vec<u8>>> {
        let mut outputs = BTreeMap::new();
        let mut updates = BTreeMap::new();
        let module = self.original[&Info].root.text("LASTMODULE");
        let archive = self
            .files
            .get(SAV)
            .map(|(_, b)| Archive::read(b))
            .transpose()?;
        for (&part, g) in &self.docs {
            if self.original.get(&part) == Some(g) {
                continue;
            }
            let mut data = g.write()?;
            match part {
                Info => {
                    outputs.insert(INFO, data);
                }
                Party => {
                    outputs.insert(PARTY, data);
                }
                Globals => {
                    outputs.insert(GLOBALS, data);
                }
                _ => {
                    let a = archive.as_ref().context("Missing archive")?;
                    let idx = target(a, part, &module)?;
                    if part == Player {
                        let nested = Archive::read(a.get(idx))?;
                        data = nested
                            .replace(BTreeMap::from([(nested.find("module", 2014)?, data)]))?;
                    }
                    updates.insert(idx, data);
                }
            }
        }
        if !updates.is_empty() {
            outputs.insert(SAV, archive.context("Missing archive")?.replace(updates)?);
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
            visit(&p, 2, &mut out);
            game = true;
        }
    }
    if !game {
        visit(base, 2, &mut out)
    }
    out.sort();
    out
}
