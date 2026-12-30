//! Experimental support for kjk-engine saves (`save.kjkv` + `meta.json`).
//! Uses kjk's own `edit`, `saves`, and `sim` crates so schema versions and
//! BLAKE3 integrity hashes always match kjk's rules.
use crate::{catalog::Catalog, save::modified_save_name};
use anyhow::{anyhow, ensure, Context, Result};
use kjk_edit::{Character, Editor, Who};
use kjk_saves::Meta;
use kjk_sim::{
    combat::sheet::{Feats, Powers},
    inventory::{Catalog as KjkCatalog, PARTY},
    Save as SimSave,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const WORLD: &str = "save.kjkv";
pub const META: &str = "meta.json";
pub const SHOT: &str = "screen.png";

pub fn is_kjk_slot(dir: &Path) -> bool {
    dir.join(WORLD).is_file() && dir.join(META).is_file()
}

pub fn default_saves_dir() -> Option<PathBuf> {
    kjk_saves::folder(|k| std::env::var(k).ok())
}

pub fn discover(base: &Path) -> Vec<PathBuf> {
    fn visit(p: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if is_kjk_slot(p) {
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
                let name = e.file_name();
                if name.to_string_lossy().starts_with('.') {
                    continue;
                }
                visit(&e.path(), depth - 1, out);
            }
        }
    }
    let mut out = vec![];
    visit(base, 3, &mut out);
    out.sort();
    out
}

pub fn slot_name(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join(META)).ok()?;
    let meta: Meta = serde_json::from_str(&text).ok()?;
    let base = if meta.name.trim().is_empty() {
        dir.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        meta.name
    };
    Some(format!("{base}  [kjk]"))
}

pub fn screenshot_path(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(SHOT);
    let m = p.symlink_metadata().ok()?;
    (m.is_file() && m.len() <= 32 << 20).then_some(p)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KjkTab {
    Profile,
    Skills,
    Training,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KjkPage {
    Overview,
    Journal,
    Bag,
    Variables,
    Character(usize, KjkTab),
}

#[derive(Clone, Debug)]
pub enum KjkField {
    SaveName,
    Credits,
    PartyXp,
    Components,
    Chemicals,
    Quest(String),
    ItemStack(u32),
    GlobalBool(String),
    GlobalNum(String),
    GlobalStr(String),
    Hp(usize),
    Fp(usize),
    Alignment(usize),
    Xp(usize),
    Ability(usize, usize),
    Skill(usize, usize),
}

#[derive(Clone, Debug)]
pub enum KjkAction {
    RemoveItem(u32),
    AddQuest,
    AddFeat(usize),
    RemoveFeat(usize, u16),
    AddPower(usize),
    RemovePower(usize, u16),
}

pub struct KjkRow {
    pub title: String,
    pub detail: String,
    pub field: Option<KjkField>,
    pub toggle: bool,
    pub action: Option<KjkAction>,
}

impl KjkRow {
    fn new(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            field: None,
            toggle: false,
            action: None,
        }
    }
    fn edit(mut self, f: KjkField) -> Self {
        self.field = Some(f);
        self
    }
    fn toggle(mut self) -> Self {
        self.toggle = true;
        self
    }
    fn action(mut self, a: KjkAction) -> Self {
        self.action = Some(a);
        self
    }
}

pub struct KjkSave {
    pub path: PathBuf,
    pub meta: Meta,
    original_meta_name: String,
    pub save: SimSave,
    original_encoded: Vec<u8>,
}

impl KjkSave {
    pub fn open(dir: &Path) -> Result<Self> {
        let dir = dir.canonicalize()?;
        let parent = dir.parent().context("kjk save has no parent folder")?;
        let id = dir
            .file_name()
            .and_then(|s| s.to_str())
            .context("Invalid kjk save folder name")?;
        let opened = kjk_edit::open(parent, id).map_err(|e| anyhow!("{e}"))?;
        let original_encoded = opened.save.encode();
        let original_meta_name = opened.meta.name.clone();
        Ok(Self {
            path: dir,
            meta: opened.meta,
            original_meta_name,
            save: opened.save,
            original_encoded,
        })
    }

    pub fn tsl(&self) -> bool {
        self.meta.game.as_deref() == Some("tsl")
    }

    pub fn dirty(&self) -> bool {
        self.meta.name != self.original_meta_name || self.save.encode() != self.original_encoded
    }

    pub fn characters(&self) -> Vec<Character> {
        kjk_edit::characters(&self.save, None)
    }

    pub fn char_name(&self, idx: usize) -> String {
        let chars = self.characters();
        let Some(ch) = chars.get(idx) else {
            return format!("Character {idx}");
        };
        if let Some(p) = &ch.persona {
            if !p.name.trim().is_empty() {
                return p.name.clone();
            }
        }
        if !ch.template.is_empty() {
            return ch.template.clone();
        }
        match ch.who {
            Who::Player(seat) => {
                if let Some(c) = &self.meta.character {
                    if !c.name.trim().is_empty() {
                        return c.name.clone();
                    }
                }
                format!("Player (seat {})", seat.0 + 1)
            }
            Who::Companion { npc, .. } => format!("Companion {npc}"),
            Who::Away { npc } => format!("Companion {npc} (away)"),
        }
    }

    pub fn page_title(&self, page: KjkPage) -> String {
        match page {
            KjkPage::Overview => "Overview (kjk)".into(),
            KjkPage::Journal => "Quests".into(),
            KjkPage::Bag => "Inventory".into(),
            KjkPage::Variables => "Global variables".into(),
            KjkPage::Character(i, _) => self.char_name(i),
        }
    }

    pub fn rows(&self, page: KjkPage, cat: &Catalog) -> Vec<KjkRow> {
        let mut rows = vec![];
        match page {
            KjkPage::Overview => {
                rows.push(KjkRow::new("Save name", "").edit(KjkField::SaveName));
                rows.push(KjkRow::new("Credits", "").edit(KjkField::Credits));
                rows.push(KjkRow::new("Party experience", "").edit(KjkField::PartyXp));
                rows.push(KjkRow::new("Components", "").edit(KjkField::Components));
                rows.push(KjkRow::new("Chemicals", "").edit(KjkField::Chemicals));
            }
            KjkPage::Journal => {
                for (tag, _) in &self.save.script.journal {
                    let detail = format!("State   {}", cat.label("quests", tag));
                    rows.push(KjkRow::new(tag, detail).edit(KjkField::Quest(tag.clone())));
                }
            }
            KjkPage::Bag => {
                let mut items: Vec<_> = self.save.script.items.held_by(PARTY).collect();
                items.sort_by_key(|(id, _)| *id);
                for (id, item) in items {
                    let label = cat.label("items", &item.template);
                    let title = if label.is_empty() {
                        item.template.clone()
                    } else {
                        label
                    };
                    rows.push(
                        KjkRow::new(title, format!("Quantity   {}", item.template))
                            .edit(KjkField::ItemStack(id))
                            .action(KjkAction::RemoveItem(id)),
                    );
                }
            }
            KjkPage::Variables => {
                for name in self.save.script.booleans.keys() {
                    rows.push(
                        KjkRow::new(name, "Boolean")
                            .edit(KjkField::GlobalBool(name.clone()))
                            .toggle(),
                    );
                }
                for name in self.save.script.numbers.keys() {
                    rows.push(
                        KjkRow::new(name, "Number").edit(KjkField::GlobalNum(name.clone())),
                    );
                }
                for name in self.save.script.strings.keys() {
                    rows.push(
                        KjkRow::new(name, "String").edit(KjkField::GlobalStr(name.clone())),
                    );
                }
            }
            KjkPage::Character(ci, tab) => {
                let chars = self.characters();
                let Some(ch) = chars.get(ci) else {
                    return rows;
                };
                match tab {
                    KjkTab::Profile => {
                        rows.push(
                            KjkRow::new("Hit points", format!("Max {}", ch.sheet.max_hp))
                                .edit(KjkField::Hp(ci)),
                        );
                        rows.push(
                            KjkRow::new("Force points", format!("Max {}", ch.sheet.max_fp))
                                .edit(KjkField::Fp(ci)),
                        );
                        rows.push(
                            KjkRow::new("Alignment · dark 0 to light 100", "")
                                .edit(KjkField::Alignment(ci)),
                        );
                        rows.push(KjkRow::new("Experience", "").edit(KjkField::Xp(ci)));
                    }
                    KjkTab::Skills => {
                        for (ai, label) in [
                            "Strength",
                            "Dexterity",
                            "Constitution",
                            "Intelligence",
                            "Wisdom",
                            "Charisma",
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            rows.push(KjkRow::new(label, "").edit(KjkField::Ability(ci, ai)));
                        }
                        let skills = [
                            "Computer use",
                            "Demolitions",
                            "Stealth",
                            "Awareness",
                            "Persuade",
                            "Repair",
                            "Security",
                            "Treat injury",
                        ];
                        for (si, fallback) in skills.into_iter().enumerate() {
                            let mut title = cat.label("skills", &si.to_string());
                            if title.is_empty() {
                                title = fallback.to_string();
                            }
                            rows.push(KjkRow::new(title, "Rank").edit(KjkField::Skill(ci, si)));
                        }
                    }
                    KjkTab::Training => {
                        rows.push(
                            KjkRow::new("Feats", "Add or remove known feats")
                                .action(KjkAction::AddFeat(ci)),
                        );
                        for row in 0..Feats::ROWS {
                            if ch.sheet.feats.has(row) {
                                let name = cat.label("feat", &row.to_string());
                                let title = if name.is_empty() {
                                    format!("Feat #{row}")
                                } else {
                                    name
                                };
                                rows.push(
                                    KjkRow::new(title, format!("Feat ID {row}"))
                                        .action(KjkAction::RemoveFeat(ci, row)),
                                );
                            }
                        }
                        rows.push(
                            KjkRow::new("Force powers", "Add or remove known powers")
                                .action(KjkAction::AddPower(ci)),
                        );
                        for row in 0..Powers::ROWS {
                            if ch.sheet.powers.has(row) {
                                let name = cat.label("spells", &row.to_string());
                                let title = if name.is_empty() {
                                    format!("Power #{row}")
                                } else {
                                    name
                                };
                                rows.push(
                                    KjkRow::new(title, format!("Power ID {row}"))
                                        .action(KjkAction::RemovePower(ci, row)),
                                );
                            }
                        }
                    }
                }
            }
        }
        rows
    }

    pub fn read_field(&self, field: &KjkField) -> Option<String> {
        match field {
            KjkField::SaveName => Some(self.meta.name.clone()),
            KjkField::Credits => Some(self.save.script.gold.to_string()),
            KjkField::PartyXp => Some(self.save.script.xp(PARTY).to_string()),
            KjkField::Components => Some(self.save.script.components.to_string()),
            KjkField::Chemicals => Some(self.save.script.chemicals.to_string()),
            KjkField::Quest(tag) => self
                .save
                .script
                .journal
                .iter()
                .find(|(t, _)| t == tag)
                .map(|(_, v)| v.to_string()),
            KjkField::ItemStack(id) => self
                .save
                .script
                .items
                .get(id)
                .map(|it| it.stack.to_string()),
            KjkField::GlobalBool(name) => self
                .save
                .script
                .booleans
                .get(name)
                .map(|&v| u8::from(v).to_string()),
            KjkField::GlobalNum(name) => {
                self.save.script.numbers.get(name).map(ToString::to_string)
            }
            KjkField::GlobalStr(name) => self.save.script.strings.get(name).cloned(),
            KjkField::Hp(ci) => self.characters().get(*ci).map(|c| (c.hp / 100).to_string()),
            KjkField::Fp(ci) => self.characters().get(*ci).map(|c| (c.fp / 100).to_string()),
            KjkField::Alignment(ci) => self
                .characters()
                .get(*ci)
                .map(|c| c.sheet.good_evil.to_string()),
            KjkField::Xp(ci) => {
                let chars = self.characters();
                let ch = chars.get(*ci)?;
                let holder = kjk_edit::holder_of(&self.save, &ch.who)?;
                Some(self.save.script.xp(holder).to_string())
            }
            KjkField::Ability(ci, ai) => self
                .characters()
                .get(*ci)?
                .sheet
                .abilities
                .get(*ai)
                .map(ToString::to_string),
            KjkField::Skill(ci, si) => self
                .characters()
                .get(*ci)?
                .sheet
                .skills
                .get(*si)
                .map(ToString::to_string),
        }
    }

    fn who(&self, ci: usize) -> Result<Who> {
        self.characters()
            .get(ci)
            .map(|c| c.who)
            .context("Character no longer present")
    }

    pub fn write_field(&mut self, field: &KjkField, s: &str) -> Result<()> {
        let s = s.trim();
        let catalog = KjkCatalog::new([]);
        match field {
            KjkField::SaveName => {
                ensure!(!s.is_empty(), "Save name cannot be empty");
                self.meta.name = s.to_string();
            }
            KjkField::Credits => {
                let v = s.parse::<i32>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_credits(v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::PartyXp => {
                let v = s.parse::<i32>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_party_xp(v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::Components => {
                let v = s.parse::<i32>()?;
                ensure!(v >= 0, "Components cannot be negative");
                self.save.script.components = v;
            }
            KjkField::Chemicals => {
                let v = s.parse::<i32>()?;
                ensure!(v >= 0, "Chemicals cannot be negative");
                self.save.script.chemicals = v;
            }
            KjkField::Quest(tag) => {
                let v = s.parse::<i32>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_quest(tag, v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::ItemStack(id) => {
                let v = s.parse::<u16>()?;
                ensure!(v > 0, "Quantity must be positive");
                Editor::new(&mut self.save, &catalog)
                    .set_stack(*id, v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::GlobalBool(name) => {
                let v = s.parse::<u8>()?;
                ensure!(v <= 1, "Use 0 or 1");
                Editor::new(&mut self.save, &catalog)
                    .set_boolean(name, v == 1)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::GlobalNum(name) => {
                let v = s.parse::<i32>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_number(name, v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::GlobalStr(name) => {
                Editor::new(&mut self.save, &catalog)
                    .set_string(name, s)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::Hp(ci) => {
                let who = self.who(*ci)?;
                let v = s.parse::<i32>()?;
                ensure!(v >= 1, "Hit points must be at least 1");
                Editor::new(&mut self.save, &catalog)
                    .set_hp(&who, v.saturating_mul(100))
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::Fp(ci) => {
                let who = self.who(*ci)?;
                let v = s.parse::<i32>()?;
                ensure!(v >= 0, "Force points cannot be negative");
                Editor::new(&mut self.save, &catalog)
                    .set_fp(&who, v.saturating_mul(100))
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::Alignment(ci) => {
                let who = self.who(*ci)?;
                let v = s.parse::<u8>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_alignment(&who, v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::Xp(ci) => {
                let who = self.who(*ci)?;
                let v = s.parse::<i32>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_xp(&who, v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::Ability(ci, ai) => {
                let who = self.who(*ci)?;
                let v = s.parse::<u8>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_ability(&who, *ai, v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
            KjkField::Skill(ci, si) => {
                let who = self.who(*ci)?;
                let v = s.parse::<u8>()?;
                Editor::new(&mut self.save, &catalog)
                    .set_skill(&who, *si, v)
                    .map_err(|e| anyhow!("{e}"))?;
            }
        }
        Ok(())
    }

    pub fn remove_item(&mut self, id: u32) -> Result<()> {
        let catalog = KjkCatalog::new([]);
        Editor::new(&mut self.save, &catalog)
            .remove_item(id)
            .map_err(|e| anyhow!("{e}"))
    }

    pub fn add_quest(&mut self, tag: &str) -> Result<()> {
        let catalog = KjkCatalog::new([]);
        Editor::new(&mut self.save, &catalog)
            .set_quest(tag.trim(), 10)
            .map_err(|e| anyhow!("{e}"))
    }

    pub fn grant_feat(&mut self, ci: usize, id: &str) -> Result<()> {
        let who = self.who(ci)?;
        let feat = id.trim().parse::<u16>()?;
        let catalog = KjkCatalog::new([]);
        Editor::new(&mut self.save, &catalog)
            .grant_feat(&who, feat)
            .map_err(|e| anyhow!("{e}"))
    }

    pub fn remove_feat(&mut self, ci: usize, feat: u16) -> Result<()> {
        let who = self.who(ci)?;
        let catalog = KjkCatalog::new([]);
        Editor::new(&mut self.save, &catalog)
            .remove_feat(&who, feat)
            .map_err(|e| anyhow!("{e}"))
    }

    pub fn grant_power(&mut self, ci: usize, id: &str) -> Result<()> {
        let who = self.who(ci)?;
        let row = id.trim().parse::<u16>()?;
        let catalog = KjkCatalog::new([]);
        Editor::new(&mut self.save, &catalog)
            .grant_power(&who, row)
            .map_err(|e| anyhow!("{e}"))
    }

    pub fn remove_power(&mut self, ci: usize, row: u16) -> Result<()> {
        let who = self.who(ci)?;
        let catalog = KjkCatalog::new([]);
        Editor::new(&mut self.save, &catalog)
            .remove_power(&who, row)
            .map_err(|e| anyhow!("{e}"))
    }

    /// Write modified kjk save into a new numbered slot (leaving the original untouched).
    pub fn commit_copy(&mut self) -> Result<PathBuf> {
        ensure!(self.dirty(), "No pending changes");
        let parent = self
            .path
            .parent()
            .context("kjk save has no parent folder")?;
        if self.meta.name == self.original_meta_name {
            self.meta.name = modified_save_name(&self.original_meta_name);
        }
        let encoded = self.save.encode();
        let new_id = kjk_saves::write_encoded(parent, None, &encoded, &self.meta, None)
            .map_err(|e| anyhow!("{e}"))?;
        let dest = parent.join(&new_id);
        if let Some(shot) = screenshot_path(&self.path) {
            if let Ok(bytes) = fs::read(shot) {
                let _ = kjk_saves::write_shot(parent, &new_id, SHOT, &bytes);
            }
        }
        self.path = dest.clone();
        self.original_meta_name = self.meta.name.clone();
        self.original_encoded = encoded;
        Ok(dest)
    }
}
