//! Optional installed game resources. A slot works without a game install.
use crate::{
    gff::{decode, name, short, slice, word, Gff, Node, Value},
    save::child,
};
use anyhow::{ensure, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
};

const TABLES: &[&str] = &[
    "baseitems",
    "feat",
    "spells",
    "classes",
    "appearance",
    "portraits",
    "soundset",
    "skills",
    "gender",
];
#[derive(Default)]
pub struct Catalog {
    pub names: BTreeMap<String, BTreeMap<String, String>>,
    pub casters: BTreeSet<String>,
    items: BTreeMap<String, Source>,
    slots: BTreeMap<String, u32>,
    tlk: Vec<u8>,
}
enum Source {
    Loose(PathBuf),
    Bif(PathBuf, usize),
}
impl Source {
    fn read(&self) -> Result<Vec<u8>> {
        match self {
            Self::Loose(path) => {
                ensure!(path.metadata()?.len() < 32 << 20, "Oversized resource");
                Ok(fs::read(path)?)
            }
            Self::Bif(path, i) => {
                let f = fs::File::open(path)?;
                let mut header = [0; 20];
                f.read_exact_at(&mut header, 0)?;
                ensure!(
                    &header[..4] == b"BIFF" && *i < word(&header, 8)?,
                    "Invalid BIF entry"
                );
                let mut entry = [0; 16];
                f.read_exact_at(&mut entry, (word(&header, 16)? + i * 16) as u64)?;
                let n = word(&entry, 8)?;
                ensure!(n < 32 << 20, "Oversized BIF resource");
                let mut data = vec![0; n];
                f.read_exact_at(&mut data, word(&entry, 4)? as u64)?;
                Ok(data)
            }
        }
    }
}
fn index(dir: &Path, data: &[u8]) -> Result<BTreeMap<String, Source>> {
    ensure!(slice(data, 0, 4)? == b"KEY ", "Invalid chitin.key");
    let mut paths = Vec::new();
    let mut out = BTreeMap::new();
    for i in 0..word(data, 8)? {
        let row = word(data, 16)? + 12 * i;
        let path = name(slice(data, word(data, row + 4)?, short(data, row + 8)?)?);
        let file =
            path.split(['\\', '/'])
                .filter(|s| !s.is_empty())
                .try_fold(dir.to_owned(), |p, s| {
                    if s == ".." || s == "." {
                        None
                    } else {
                        child(&p, s)
                    }
                });
        paths.push(file);
    }
    for i in 0..word(data, 12)? {
        let row = word(data, 20)? + 22 * i;
        let ext = match short(data, row + 16)? {
            2017 => "2da",
            2025 => "uti",
            2056 => "jrl",
            _ => continue,
        };
        let id = word(data, row + 18)?;
        if let Some(Some(path)) = paths.get(id >> 20) {
            let key = name(slice(data, row, 16)?).to_ascii_lowercase();
            out.insert(
                format!("{key}.{ext}"),
                Source::Bif(path.clone(), id & 0xfffff),
            );
        }
    }
    Ok(out)
}
fn until<'a>(b: &'a [u8], p: &mut usize, end: u8) -> Result<&'a [u8]> {
    let rest = b.get(*p..).context("Invalid 2DA offset")?;
    let len = rest
        .iter()
        .position(|&v| v == end)
        .context("Unterminated 2DA string")?;
    *p += len + 1;
    Ok(&rest[..len])
}
type Row = BTreeMap<String, String>;
fn table(data: &[u8]) -> Result<Vec<(String, Row)>> {
    if data.starts_with(b"2DA V2.0") {
        let s = decode(data);
        let mut lines = s
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with("DEFAULT:"));
        let cols = lines.next().context("Missing columns")?.to_lowercase();
        return Ok(lines
            .filter_map(|l| {
                let mut fields = l.split_whitespace();
                let key = fields.next()?.to_string();
                Some((
                    key,
                    cols.split_whitespace()
                        .map(str::to_owned)
                        .zip(fields.map(str::to_owned))
                        .collect(),
                ))
            })
            .collect());
    }
    ensure!(data.starts_with(b"2DA V2.b"), "Unknown 2DA format");
    let mut p = 9;
    let header = decode(until(data, &mut p, 0)?).to_lowercase();
    let cols: Vec<_> = header.split_whitespace().collect();
    let n = word(data, p)?;
    p += 4;
    ensure!(
        n < 100_000 && cols.len() < 512 && n * cols.len() < 2_000_000,
        "Oversized 2DA"
    );
    let mut rows = vec![];
    for _ in 0..n {
        rows.push((decode(until(data, &mut p, 9)?), Row::new()))
    }
    let base = p + 2 * n * cols.len() + 2;
    for (_, row) in &mut rows {
        for col in &cols {
            let mut pos = base + short(data, p)?;
            p += 2;
            let v = until(data, &mut pos, 0)?;
            if !v.is_empty() && v != b"****" {
                row.insert(col.to_string(), decode(v));
            }
        }
    }
    Ok(rows)
}
impl Catalog {
    pub fn load(dir: &Path) -> Result<Self> {
        let mut c = Self::default();
        let mut resources = if let Some(key) = child(dir, "chitin.key") {
            index(dir, &fs::read(key)?)?
        } else {
            BTreeMap::new()
        };
        if let Some(tlk) = child(dir, "dialog.tlk") {
            c.tlk = fs::read(tlk)?;
        }
        for folder in [Some(dir.to_owned()), child(dir, "override")]
            .into_iter()
            .flatten()
        {
            for e in fs::read_dir(folder)?.flatten() {
                let key = e.file_name().to_string_lossy().to_ascii_lowercase();
                if key.ends_with(".uti") || key.ends_with(".2da") || key == "global.jrl" {
                    resources.insert(key, Source::Loose(e.path()));
                }
            }
        }
        let mut masks = BTreeMap::new();
        for &t in TABLES {
            let Some(src) = resources.get(&format!("{t}.2da")) else {
                continue;
            };
            let Ok(rows) = src.read().and_then(|b| table(&b)) else {
                continue;
            };
            for (id, row) in rows {
                if t == "baseitems" {
                    if let Some(mask) = row.get("equipableslots") {
                        let value = mask
                            .strip_prefix("0x")
                            .and_then(|s| u32::from_str_radix(s, 16).ok())
                            .or_else(|| mask.parse().ok())
                            .unwrap_or(0);
                        masks.insert(id, value);
                    }
                    continue;
                }
                if t == "classes" && row.get("spellgaintable").is_some_and(|v| v != "****") {
                    c.casters.insert(id.clone());
                }
                let text = row
                    .get("name")
                    .and_then(|s| c.lookup(s.parse().ok()?))
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        ["label", "baseresref", "constant", "race"]
                            .iter()
                            .find_map(|k| row.get(*k).cloned())
                    });
                if let Some(s) = text {
                    c.names.entry(t.into()).or_default().insert(id, s);
                }
            }
        }
        if let Some(j) = resources
            .get("global.jrl")
            .and_then(|s| s.read().ok())
            .and_then(|b| Gff::read(&b).ok())
        {
            for q in j.root.list("Categories") {
                let key = q.text("Tag").to_lowercase();
                let title = c.localized(q, "Name");
                for entry in q.list("EntryList") {
                    let text = c.localized(entry, "Text").replace(['\r', '\n'], " ");
                    c.names
                        .entry(format!("quest/{key}"))
                        .or_default()
                        .insert(entry.text("ID"), text);
                }
                c.names
                    .entry("quests".into())
                    .or_default()
                    .insert(key, title);
            }
        }
        for (key, src) in resources {
            if let Some(tag) = key.strip_suffix(".uti") {
                let Ok(template) = src.read().and_then(|b| Gff::read(&b)) else {
                    continue;
                };
                let name = c.localized(&template.root, "LocalizedName");
                if let Some(&mask) = masks.get(&template.root.text("BaseItem")) {
                    c.slots.insert(tag.into(), mask);
                }
                c.names
                    .entry("items".into())
                    .or_default()
                    .insert(tag.into(), name);
                c.items.insert(tag.into(), src);
            }
        }
        ensure!(
            !c.names.is_empty() || !c.tlk.is_empty(),
            "No game data found. Choose the folder containing chitin.key or Override."
        );
        Ok(c)
    }
    fn lookup(&self, id: usize) -> Option<String> {
        if id >= word(&self.tlk, 12).ok()? {
            return None;
        }
        let pos = 20 + id * 40 + 28;
        let start = word(&self.tlk, 16).ok()? + word(&self.tlk, pos).ok()?;
        Some(decode(
            slice(&self.tlk, start, word(&self.tlk, pos + 4).ok()?).ok()?,
        ))
    }
    pub fn localized(&self, node: &Node, key: &str) -> String {
        if let Some(Value::Raw(12, b)) = node.get(key) {
            if let Ok(id) = word(b, 4) {
                if let Some(v) = self.lookup(id) {
                    return v;
                }
            }
        }
        node.text(key)
    }
    pub fn label(&self, table: &str, id: &str) -> String {
        self.names
            .get(table)
            .and_then(|m| m.get(id))
            .cloned()
            .unwrap_or_default()
    }
    pub fn fits(&self, tag: &str, slot: u32) -> bool {
        let slot = match slot {
            262144 => 16,
            524288 => 32,
            _ => slot,
        };
        self.slots
            .get(&tag.to_ascii_lowercase())
            .is_none_or(|mask| slot & mask != 0)
    }
    pub fn item(&self, tag: &str, tsl: bool) -> Result<Node> {
        let src = self
            .items
            .get(&tag.to_lowercase())
            .context("Unknown item. Load the game folder first.")?;
        let mut n = Gff::read(&src.read()?)?.root;
        ensure!(
            n.get("BaseItem").is_some() && n.get("StackSize").is_some() && n.get("Tag").is_some(),
            "Incomplete item template"
        );
        n.id = 0;
        n.fields.retain(|(k, _)| {
            [
                "BaseItem",
                "Tag",
                "Description",
                "DescIdentified",
                "LocalizedName",
                "StackSize",
                "Stolen",
                "UpgradeLevel",
                "ModelVariation",
                "BodyVariation",
                "TextureVar",
                "Charges",
                "Cost",
                "AddCost",
                "Plot",
                "PropertiesList",
            ]
            .contains(&k.as_str())
        });
        for k in ["Identified", "Dropable", "Pickpocketable", "NewItem"] {
            n.set(k, Value::number(0, 1))
        }
        for k in ["NonEquippable", "DELETING"] {
            n.set(k, Value::number(0, 0))
        }
        n.set("Upgrades", Value::number(4, 0));
        n.set(
            "MaxCharges",
            Value::number(0, n.text("Charges").parse().unwrap_or(0)),
        );
        if n.get("ModelVariation").is_none() {
            n.set("ModelVariation", Value::number(0, 1))
        }
        if tsl {
            if n.get("UpgradeLevel").is_none() {
                n.set("UpgradeLevel", Value::number(0, 0))
            }
            for i in 0..6 {
                n.set(&format!("UpgradeSlot{i}"), Value::number(5, -1))
            }
        }
        for k in [
            "XPosition",
            "YPosition",
            "ZPosition",
            "XOrientation",
            "YOrientation",
            "ZOrientation",
        ] {
            n.set(k, Value::number(8, 0))
        }
        n.edit("StackSize", "1")?;
        Ok(n)
    }
}
