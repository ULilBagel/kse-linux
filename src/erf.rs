//! Edit only selected ERF resources. Preserve the key table, gaps, localized
//! descriptions, and unknown resources, even when payloads are out of order.
use crate::gff::{name, short, slice, word};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;

pub struct Entry {
    pub name: String,
    pub kind: usize,
    pos: usize,
    size: usize,
    row: usize,
}
pub struct Archive<'a> {
    data: &'a [u8],
    pub entries: Vec<Entry>,
}
impl<'a> Archive<'a> {
    pub fn read(data: &'a [u8]) -> Result<Self> {
        let width = match slice(data, 4, 4)? {
            b"V1.0" => 16,
            b"V1.1" => 32,
            _ => bail!("Expected ERF V1.0 or V1.1"),
        };
        let n = word(data, 16)?;
        let keys = word(data, 24)?;
        let rows = word(data, 28)?;
        ensure!(
            n < 200_000 && keys >= 160 && rows >= keys + n * (width + 8),
            "Invalid archive tables"
        );
        slice(data, rows, 8 * n)?;
        // Some tools leave every key ID at zero and rely on table order.
        let implicit_ids =
            (0..n).all(|i| word(data, keys + i * (width + 8) + width).ok() == Some(0));
        let mut used = vec![false; n];
        let mut entries = Vec::new();
        for i in 0..n {
            let k = keys + i * (width + 8);
            let id = if implicit_ids {
                i
            } else {
                word(data, k + width)?
            };
            ensure!(id < n && !used[id], "Invalid or repeated resource index");
            used[id] = true;
            let row = rows + 8 * id;
            let pos = word(data, row)?;
            let size = word(data, row + 4)?;
            slice(data, pos, size)?;
            ensure!(size == 0 || pos >= rows + n * 8, "Resource overlaps table");
            entries.push(Entry {
                name: name(slice(data, k, width)?).to_ascii_lowercase(),
                kind: short(data, k + width + 4)?,
                pos,
                size,
                row,
            })
        }
        Ok(Self { data, entries })
    }
    pub fn find(&self, key: &str, kind: usize) -> Result<usize> {
        self.entries
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(key) && e.kind == kind)
            .with_context(|| format!("Missing archive entry {key}"))
    }
    pub fn get(&self, i: usize) -> &'a [u8] {
        let e = &self.entries[i];
        &self.data[e.pos..e.pos + e.size]
    }
    pub fn replace(&self, updates: BTreeMap<usize, Vec<u8>>) -> Result<Vec<u8>> {
        let mut order: Vec<_> = self.entries.iter().enumerate().collect();
        order.sort_by_key(|(_, e)| e.pos);
        let mut out = Vec::with_capacity(self.data.len());
        let mut prev = 0;
        for (i, e) in order {
            if e.size == 0 && !updates.contains_key(&i) {
                continue;
            }
            ensure!(
                e.pos >= prev && e.pos >= e.row + 8,
                "Overlapping archive resources"
            );
            out.extend(&self.data[prev..e.pos]);
            let start = u32::try_from(out.len())?;
            let bytes = updates
                .get(&i)
                .map(Vec::as_slice)
                .unwrap_or_else(|| self.get(i));
            out[e.row..e.row + 4].copy_from_slice(&start.to_le_bytes());
            out[e.row + 4..e.row + 8].copy_from_slice(&u32::try_from(bytes.len())?.to_le_bytes());
            out.extend(bytes);
            prev = e.pos + e.size
        }
        ensure!(
            updates.keys().all(|i| *i < self.entries.len()),
            "Missing replacement target"
        );
        out.extend(&self.data[prev..]);
        let check = Archive::read(&out)?;
        for i in 0..self.entries.len() {
            let expected = updates
                .get(&i)
                .map(Vec::as_slice)
                .unwrap_or_else(|| self.get(i));
            ensure!(
                check.get(i) == expected,
                "Repacked resource failed validation"
            );
        }
        Ok(out)
    }
}
