//! BioWare GFF V3.2. Keep scalars as little-endian bytes so unused padding,
//! floating point values and localized strings survive unrelated edits.
use anyhow::{bail, ensure, Context, Result};
use encoding_rs::WINDOWS_1252;
use std::collections::HashMap;

pub fn slice(b: &[u8], at: usize, n: usize) -> Result<&[u8]> {
    b.get(at..at.checked_add(n).context("Size overflow")?)
        .context("Truncated resource")
}
pub fn word(b: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(slice(b, at, 4)?.try_into()?) as usize)
}
pub fn short(b: &[u8], at: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(slice(b, at, 2)?.try_into()?) as usize)
}
pub fn name(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|v| *v == 0).next().unwrap_or_default()).into_owned()
}
pub fn decode(b: &[u8]) -> String {
    let bytes = b.split(|v| *v == 0).next().unwrap_or_default();
    WINDOWS_1252
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}
fn put(b: &mut Vec<u8>, n: usize) {
    b.extend((n as u32).to_le_bytes())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Raw(u32, Vec<u8>),
    Struct(Node),
    List(Vec<Node>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: u32,
    pub fields: Vec<(String, Value)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Gff {
    pub header: [u8; 8],
    pub root: Node,
}

impl Node {
    pub fn new(id: u32) -> Self {
        Self { id, fields: vec![] }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.fields
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|p| &p.1)
    }
    pub fn get_mut(&mut self, key: &str) -> Result<&mut Value> {
        self.fields
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|p| &mut p.1)
            .with_context(|| format!("Missing {key}"))
    }
    pub fn set(&mut self, key: &str, v: Value) {
        if let Ok(old) = self.get_mut(key) {
            *old = v
        } else {
            self.fields.push((key.into(), v))
        }
    }
    pub fn text(&self, key: &str) -> String {
        self.get(key).and_then(Value::text).unwrap_or_default()
    }
    pub fn list(&self, key: &str) -> &[Node] {
        if let Some(Value::List(l)) = self.get(key) {
            l
        } else {
            &[]
        }
    }
    pub fn list_mut(&mut self, key: &str) -> Result<&mut Vec<Node>> {
        if let Value::List(l) = self.get_mut(key)? {
            Ok(l)
        } else {
            bail!("{key} is not a list")
        }
    }
    pub fn edit(&mut self, key: &str, s: &str) -> Result<()> {
        self.get_mut(key)?
            .edit(s)
            .with_context(|| format!("Invalid {key}"))
    }
}

impl Value {
    pub fn number(kind: u32, n: i32) -> Self {
        Self::Raw(kind, n.to_le_bytes().to_vec())
    }
    #[cfg(test)]
    pub fn float(v: f32) -> Self {
        Self::Raw(8, v.to_le_bytes().to_vec())
    }
    pub fn string(s: &str) -> Result<Self> {
        let mut v = Self::Raw(10, vec![0; 4]);
        v.edit(s)?;
        Ok(v)
    }
    pub fn text(&self) -> Option<String> {
        let Self::Raw(t, b) = self else { return None };
        let n = word(b, 0).unwrap_or_default() as u32;
        Some(match t {
            0 => (n as u8).to_string(),
            1 => (n as i8).to_string(),
            2 => (n as u16).to_string(),
            3 => (n as i16).to_string(),
            4 => n.to_string(),
            5 => (n as i32).to_string(),
            8 => f32::from_le_bytes(b.get(..4)?.try_into().ok()?).to_string(),
            10 => decode(b.get(4..)?),
            11 => decode(b.get(1..)?),
            12 => {
                if word(b, 8).ok()? == 0 {
                    String::new()
                } else {
                    decode(slice(b, 20, word(b, 16).ok()?).ok()?)
                }
            }
            _ => return None,
        })
    }
    pub fn edit(&mut self, s: &str) -> Result<()> {
        let Self::Raw(t, b) = self else {
            bail!("Expected scalar")
        };
        let s = s.trim();
        ensure!(!s.contains('\0'), "Unexpected null character");
        let bytes = match t {
            0 => vec![s.parse::<u8>()?],
            1 => vec![s.parse::<i8>()? as u8],
            2 => s.parse::<u16>()?.to_le_bytes().to_vec(),
            3 => s.parse::<i16>()?.to_le_bytes().to_vec(),
            4 => s.parse::<u32>()?.to_le_bytes().to_vec(),
            5 => s.parse::<i32>()?.to_le_bytes().to_vec(),
            8 => {
                let v = s.parse::<f32>()?;
                ensure!(v.is_finite(), "Enter a finite number");
                v.to_le_bytes().to_vec()
            }
            10..=12 => {
                let (data, _, bad) = WINDOWS_1252.encode(s);
                ensure!(
                    !bad && data.len() <= 4096,
                    "Enter up to 4096 Windows-1252 characters"
                );
                let mut out = vec![];
                match t {
                    10 => put(&mut out, data.len()),
                    11 => {
                        ensure!(data.len() <= 16, "Resource name exceeds 16 bytes");
                        out.push(data.len() as u8)
                    }
                    _ => {
                        let count = word(b, 8)?;
                        let lang = if count > 0 { word(b, 12)? } else { 0 };
                        let tail = if count > 0 {
                            b.get(20 + word(b, 16)?..)
                                .context("Invalid localized string")?
                        } else {
                            &[]
                        };
                        put(&mut out, 16 + data.len() + tail.len());
                        put(&mut out, u32::MAX as usize);
                        put(&mut out, count.max(1));
                        put(&mut out, lang);
                        put(&mut out, data.len());
                        out.extend(&*data);
                        out.extend(tail);
                        *b = out;
                        return Ok(());
                    }
                }
                out.extend(&*data);
                *b = out;
                return Ok(());
            }
            _ => bail!("Unsupported edit type {t}"),
        };
        b[..bytes.len()].copy_from_slice(&bytes);
        Ok(())
    }
}
struct Reader<'a> {
    structs: &'a [u8],
    fields: &'a [u8],
    labels: &'a [u8],
    data: &'a [u8],
    indices: &'a [u8],
    lists: &'a [u8],
    budget: usize,
}
impl Reader<'_> {
    fn spend(&mut self, cost: usize) -> Result<()> {
        self.budget = self
            .budget
            .checked_sub(cost)
            .context("Excessive GFF nesting or data")?;
        Ok(())
    }
    fn node(&mut self, i: usize, depth: usize) -> Result<Node> {
        ensure!(depth < 64, "Cyclic or deeply nested GFF");
        self.spend(64)?;
        let row = slice(self.structs, 12 * i, 12)?;
        let mut node = Node::new(word(row, 0)? as u32);
        let start = word(row, 4)?;
        let count = word(row, 8)?;
        self.spend(count * 64)?;
        for j in 0..count {
            let idx = if count == 1 {
                start
            } else {
                word(self.indices, start + j * 4)?
            };
            let f = slice(self.fields, 12 * idx, 12)?;
            let key = name(slice(self.labels, word(f, 4)? * 16, 16)?);
            let kind = word(f, 0)?;
            let off = word(f, 8)?;
            let val = match kind {
                14 => Value::Struct(self.node(off, depth + 1)?),
                15 => {
                    let n = word(self.lists, off)?;
                    let entries = slice(self.lists, off + 4, n * 4)?;
                    let mut l = vec![];
                    for k in 0..n {
                        l.push(self.node(word(entries, k * 4)?, depth + 1)?);
                    }
                    Value::List(l)
                }
                0..=5 | 8 => Value::Raw(kind as u32, f[8..].to_vec()),
                _ => {
                    let len = match kind {
                        6 | 7 | 9 => 8,
                        10 | 12 | 13 => 4 + word(self.data, off)?,
                        11 => 1 + usize::from(*self.data.get(off).context("Invalid ResRef")?),
                        16 => 16,
                        17 => 12,
                        _ => bail!("Unsupported GFF type {kind}"),
                    };
                    self.spend(len)?;
                    let v = slice(self.data, off, len)?;
                    if kind == 12 {
                        let mut pos = 12;
                        for _ in 0..word(v, 8)? {
                            pos += 8 + word(v, pos + 4)?;
                            ensure!(pos <= v.len(), "Invalid localized string")
                        }
                    }
                    Value::Raw(kind as u32, v.to_vec())
                }
            };
            node.fields.push((key, val))
        }
        Ok(node)
    }
}
#[derive(Default)]
struct Writer {
    sections: [Vec<u8>; 6],
    labels: HashMap<String, usize>,
}
impl Writer {
    fn node(&mut self, n: &Node) -> Result<usize> {
        let index = self.sections[0].len() / 12;
        put(&mut self.sections[0], n.id as usize);
        let count = n.fields.len();
        let first = match count {
            0 => u32::MAX as usize,
            1 => self.sections[1].len() / 12,
            _ => self.sections[4].len(),
        };
        put(&mut self.sections[0], first);
        put(&mut self.sections[0], count);
        let start = self.sections[1].len();
        self.sections[1].resize(start + 12 * count, 0);
        for j in 0..count {
            if count > 1 {
                put(&mut self.sections[4], start / 12 + j)
            }
        }
        for (j, (label, v)) in n.fields.iter().enumerate() {
            ensure!(
                label.is_ascii() && label.len() <= 16,
                "Invalid field label {label}"
            );
            let id = *self.labels.entry(label.clone()).or_insert_with(|| {
                let mut padded = [0; 16];
                padded[..label.len()].copy_from_slice(label.as_bytes());
                let id = self.sections[2].len() / 16;
                self.sections[2].extend(padded);
                id
            });
            let (kind, value) = match v {
                Value::Raw(ty, b) if *ty <= 5 || *ty == 8 => (*ty, word(b, 0)?),
                Value::Raw(ty, b) => {
                    let offset = self.sections[3].len();
                    self.sections[3].extend(b);
                    (*ty, offset)
                }
                Value::Struct(child) => (14, self.node(child)?),
                Value::List(children) => {
                    let mut entries = Vec::new();
                    put(&mut entries, children.len());
                    for child in children {
                        put(&mut entries, self.node(child)?)
                    }
                    let off = self.sections[5].len();
                    self.sections[5].extend(entries);
                    (15, off)
                }
            };
            let at = start + j * 12;
            for (i, x) in [kind, id as u32, value as u32].into_iter().enumerate() {
                self.sections[1][at + 4 * i..at + 4 * i + 4].copy_from_slice(&x.to_le_bytes())
            }
        }
        Ok(index)
    }
}
impl Gff {
    pub fn read(b: &[u8]) -> Result<Self> {
        ensure!(slice(b, 4, 4)? == b"V3.2", "Expected GFF V3.2");
        let sec =
            |i: usize, size: usize| slice(b, word(b, 8 + i * 8)?, word(b, 12 + i * 8)? * size);
        let mut r = Reader {
            structs: sec(0, 12)?,
            fields: sec(1, 12)?,
            labels: sec(2, 16)?,
            data: sec(3, 1)?,
            indices: sec(4, 1)?,
            lists: sec(5, 1)?,
            budget: 128 << 20,
        };
        Ok(Self {
            header: b[..8].try_into()?,
            root: r.node(0, 0)?,
        })
    }
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut w = Writer::default();
        w.node(&self.root)?;
        let mut out = self.header.to_vec();
        let mut pos = 56;
        for (section, size) in w.sections.iter().zip([12, 12, 16, 1, 1, 1]) {
            put(&mut out, pos);
            put(&mut out, section.len() / size);
            pos += section.len();
        }
        for section in w.sections {
            out.extend(section)
        }
        ensure!(Self::read(&out)? == *self, "GFF verification failed");
        Ok(out)
    }
}
