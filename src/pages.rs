use crate::{
    catalog::Catalog,
    edit::{
        AreaKind,
        Collection::{self, *},
        Field::{self, *},
    },
    gff::Node,
    save::{
        root, Docs,
        Part::{self, *},
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AreaTab {
    Doors,
    Placeables,
    Stores,
    Creatures,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Area(AreaTab),
    PartyList,
    Journal,
    Bag,
    Variables,
    Character(Part, Tab),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Stats,
    Skills,
    Training,
    Gear,
}
#[derive(Clone)]
pub enum Action {
    Remove(Collection, usize),
    Add(Collection),
    Replace(Collection, usize),
}
pub struct Row {
    pub title: String,
    pub detail: String,
    pub field: Option<Field>,
    pub toggle: bool,
    pub table: String,
    pub action: Option<Action>,
}
impl Row {
    fn new(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            field: None,
            toggle: false,
            table: String::new(),
            action: None,
        }
    }
    fn edit(mut self, f: Field) -> Self {
        self.field = Some(f);
        self
    }
    fn toggle(mut self) -> Self {
        self.toggle = true;
        self
    }
    fn action(mut self, a: Action) -> Self {
        self.action = Some(a);
        self
    }
}
pub fn character(d: &Docs, cat: &Catalog, p: Part) -> String {
    if let Some(n) = root(d, p) {
        let name = cat.localized(n, "FirstName");
        if !name.is_empty() {
            return name;
        }
        if !n.text("Tag").is_empty() {
            return n.text("Tag");
        }
    }
    match p {
        Npc(i) => format!("Companion {i}"),
        Pc => "Reserve PC".into(),
        _ => "Player".into(),
    }
}
pub fn item_name(n: &Node, cat: &Catalog) -> String {
    let name = cat.localized(n, "LocalizedName");
    if name.is_empty() {
        n.text("Tag")
    } else {
        name
    }
}
fn slot(id: u32) -> &'static str {
    match id {
        1 => "Head",
        2 => "Armor",
        8 => "Gloves",
        16 => "Right hand",
        32 => "Left hand",
        128 => "Left arm",
        256 => "Right arm",
        512 => "Implant",
        1024 => "Belt",
        262144 => "Alternate right",
        524288 => "Alternate left",
        _ => "Equipment",
    }
}
impl Page {
    pub fn title(self, d: &Docs, cat: &Catalog) -> String {
        match self {
            Self::Overview => "Overview",
            Self::Area(_) => "Current area",
            Self::PartyList => "Party",
            Self::Journal => "Quests",
            Self::Bag => "Inventory",
            Self::Variables => "Global variables",
            Self::Character(p, _) => return character(d, cat, p),
        }
        .into()
    }
    pub fn add(self) -> Option<Collection> {
        match self {
            Self::PartyList => Some(Members),
            Self::Journal => Some(Quests),
            Self::Bag => Some(Items),
            Self::Character(p, Tab::Training) => Some(Feats(p)),
            _ => None,
        }
    }
    pub fn rows(self, d: &Docs, cat: &Catalog) -> Vec<Row> {
        let mut rows = vec![];
        let mut direct = |p, k, title: &str| {
            let field = Direct(p, k);
            if let Some(v) = field.read(d) {
                let table = match k {
                    "Gender" => "gender",
                    "Appearance_Type" => "appearance",
                    "PortraitId" => "portraits",
                    "SoundSetFile" => "soundset",
                    _ => "",
                };
                let mut row = Row::new(title, cat.label(table, &v)).edit(field);
                row.table = table.into();
                row.toggle = matches!(k, "CHEATUSED" | "Min1HP");
                rows.push(row);
            }
        };
        match self {
            Self::Overview => {
                for (p, k, t) in [
                    (Info, "SAVEGAMENAME", "Save name"),
                    (Info, "TIMEPLAYED", "Time played (seconds)"),
                    (Info, "CHEATUSED", "Cheats used"),
                    (Party, "PT_GOLD", "Credits"),
                    (Party, "PT_XP_POOL", "Party experience"),
                    (Party, "PT_ITEM_COMPONEN", "Components"),
                    (Party, "PT_ITEM_CHEMICAL", "Chemicals"),
                ] {
                    direct(p, k, t)
                }
            }
            Self::Area(AreaTab::Doors) => {
                for (k, t) in [
                    ("XPosition", "Player X position"),
                    ("YPosition", "Player Y position"),
                    ("ZPosition", "Player Z position"),
                ] {
                    direct(Player, k, t)
                }
                if let Some(area) = root(d, Area) {
                    for (i, door) in area.list("Door List").iter().enumerate() {
                        let name = [door.text("Tag"), door.text("TemplateResRef")]
                            .into_iter()
                            .find(|s| !s.is_empty())
                            .unwrap_or_else(|| format!("Door #{i}"));
                        for (key, label, detail, toggle) in [
                            ("Locked", "Locked", "Door", true),
                            ("KeyRequired", "Key required", "Door", true),
                            ("OpenLockDC", "Open lock DC", "Door · 0–255", false),
                            ("Conversation", "Conversation", "Door dialog resource", false),
                        ] {
                            if door.get(key).is_some() {
                                let mut row = Row::new(format!("{name} · {label}"), detail)
                                    .edit(Nested(Area, "Door List", i, key.into()));
                                row.toggle = toggle;
                                rows.push(row);
                            }
                        }
                    }
                }
            }
            Self::Area(tab) => {
                let (kind, fallback) = match tab {
                    AreaTab::Placeables => (AreaKind::Placeables, "Placeable"),
                    AreaTab::Stores => (AreaKind::Stores, "Store"),
                    AreaTab::Creatures => (AreaKind::Creatures, "Creature"),
                    AreaTab::Doors => unreachable!(),
                };
                if let Some(area) = root(d, Area) {
                    for (ci, container) in area.list(kind.list_key()).iter().enumerate() {
                        if kind == AreaKind::Placeables
                            && container.get("ItemList").is_none()
                            && container.text("HasInventory") != "1"
                        {
                            continue;
                        }
                        let loc_name = match kind {
                            AreaKind::Creatures => cat.localized(container, "FirstName"),
                            _ => cat.localized(container, "LocName"),
                        };
                        let name = [
                            loc_name,
                            container.text("Tag"),
                            container.text("TemplateResRef"),
                            container.text("ResRef"),
                        ]
                        .into_iter()
                        .find(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("{fallback} #{ci}"));
                        let items = container.list("ItemList");
                        let tag = container.text("Tag");
                        let count_label = if items.len() == 1 {
                            "1 item".to_string()
                        } else {
                            format!("{} items", items.len())
                        };
                        let detail = if tag.is_empty() || tag == name {
                            count_label
                        } else {
                            format!("{count_label} · {tag}")
                        };
                        rows.push(
                            Row::new(&name, detail)
                                .action(Action::Add(AreaItems(kind, ci))),
                        );
                        for (ii, item) in items.iter().enumerate() {
                            let label = format!("{name} — {}", item_name(item, cat));
                            rows.push(
                                Row::new(&label, format!("Quantity   {}", item.text("Tag")))
                                    .edit(AreaItem(kind, ci, ii, "StackSize"))
                                    .action(Action::Remove(AreaItems(kind, ci), ii)),
                            );
                            if kind == AreaKind::Creatures && item.get("Dropable").is_some() {
                                rows.push(
                                    Row::new(format!("{label} · Dropable"), "Drops on defeat")
                                        .edit(AreaItem(kind, ci, ii, "Dropable"))
                                        .toggle(),
                                );
                            }
                        }
                    }
                }
            }
            Self::PartyList => {
                for (i, n) in Members.list(d).iter().enumerate() {
                    if let Ok(num) = n.text("PT_MEMBER_ID").parse() {
                        rows.push(
                            Row::new(character(d, cat, Npc(num)), "Active party")
                                .action(Action::Remove(Members, i)),
                        )
                    }
                }
                if let Some(party) = root(d, Party) {
                    for (i, n) in party.list("PT_AVAIL_NPCS").iter().enumerate() {
                        if n.get("PT_NPC_AVAIL").is_some() {
                            rows.push(
                                Row::new(
                                    character(d, cat, Npc(i)),
                                    format!("Available · slot {i}"),
                                )
                                .edit(Nested(Party, "PT_AVAIL_NPCS", i, "PT_NPC_AVAIL".into()))
                                .toggle(),
                            )
                        }
                    }
                }
            }
            Self::Journal => {
                for (i, n) in Quests.list(d).iter().enumerate() {
                    let id = n.text("JNL_PlotID").to_lowercase();
                    let mut row = Row::new(&id, format!("State   {}", cat.label("quests", &id)))
                        .edit(Nested(Party, "JNL_Entries", i, "JNL_State".into()))
                        .action(Action::Remove(Quests, i));
                    row.table = format!("quest/{id}");
                    rows.push(row)
                }
            }
            Self::Bag => {
                for (i, n) in Items.list(d).iter().enumerate() {
                    rows.push(
                        Row::new(item_name(n, cat), format!("Quantity   {}", n.text("Tag")))
                            .edit(Nested(Inventory, "ItemList", i, "StackSize".into()))
                            .action(Action::Remove(Items, i)),
                    )
                }
            }
            Self::Variables => {
                if let Some(g) = root(d, Globals) {
                    for (flag, key) in [(true, "CatBoolean"), (false, "CatNumber")] {
                        for (i, n) in g.list(key).iter().enumerate() {
                            let f = Global(flag, i);
                            if f.read(d).is_some() {
                                let title = n
                                    .fields
                                    .first()
                                    .and_then(|(_, v)| v.text())
                                    .unwrap_or_else(|| format!("#{i}"));
                                let mut row = Row::new(
                                    title,
                                    if flag { "Boolean" } else { "Number · 0–255" },
                                )
                                .edit(f);
                                row.toggle = flag;
                                rows.push(row)
                            }
                        }
                    }
                }
            }
            Self::Character(p, tab) => {
                let Some(ch) = root(d, p) else { return rows };
                match tab {
                    Tab::Stats => {
                        for (key, title) in [
                            ("FirstName", "Name"),
                            ("Experience", "Experience"),
                            ("GoodEvil", "Alignment · dark 0 to light 100"),
                            ("HitPoints", "Hit points"),
                            ("MaxHitPoints", "Maximum hit points"),
                            ("ForcePoints", "Force points"),
                            ("MaxForcePoints", "Maximum Force points"),
                            ("Min1HP", "Keep at least 1 HP"),
                            ("Gender", "Gender ID"),
                            ("Appearance_Type", "Appearance ID"),
                            ("PortraitId", "Portrait ID"),
                            ("SoundSetFile", "Sound set ID"),
                        ] {
                            direct(p, key, title)
                        }
                        if let Npc(i) = p {
                            if let Some((key, _)) = root(d, Party)
                                .and_then(|n| n.list("PT_INFLUENCE").get(i))
                                .and_then(|n| n.fields.first())
                            {
                                rows.insert(
                                    0,
                                    Row::new("Influence", "").edit(Nested(
                                        Party,
                                        "PT_INFLUENCE",
                                        i,
                                        key.clone(),
                                    )),
                                )
                            }
                        }
                    }
                    Tab::Skills => {
                        for (k, t) in [
                            ("Str", "Strength"),
                            ("Dex", "Dexterity"),
                            ("Con", "Constitution"),
                            ("Int", "Intelligence"),
                            ("Wis", "Wisdom"),
                            ("Cha", "Charisma"),
                        ] {
                            direct(p, k, t)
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
                        for (i, n) in ch.list("SkillList").iter().enumerate() {
                            let mut title = cat.label("skills", &i.to_string());
                            if title.is_empty() {
                                title = skills.get(i).unwrap_or(&"Skill").to_string()
                            }
                            if let Some((k, _)) = n.fields.first() {
                                rows.push(Row::new(title, "Rank").edit(Nested(
                                    p,
                                    "SkillList",
                                    i,
                                    k.clone(),
                                )))
                            }
                        }
                    }
                    Tab::Training => {
                        for (i, n) in Classes(p).list(d).iter().enumerate() {
                            let id = n.text("Class");
                            let mut row = Row::new("Class ID", cat.label("classes", &id))
                                .edit(Nested(p, "ClassList", i, "Class".into()))
                                .action(Action::Remove(Classes(p), i));
                            row.table = "classes".into();
                            rows.push(row);
                            rows.push(Row::new("Level", format!("Class {id}")).edit(Nested(
                                p,
                                "ClassList",
                                i,
                                "ClassLevel".into(),
                            )));
                            if n.get("KnownList0").is_some() {
                                rows.push(
                                    Row::new("Force powers", format!("Class {id}"))
                                        .action(Action::Add(Powers(p, i))),
                                );
                                for (j, power) in Powers(p, i).list(d).iter().enumerate() {
                                    let num = power.text("Spell");
                                    rows.push(
                                        Row::new(format!("Power {num}"), cat.label("spells", &num))
                                            .action(Action::Remove(Powers(p, i), j)),
                                    )
                                }
                            }
                        }
                        for (i, n) in Feats(p).list(d).iter().enumerate() {
                            let id = n.text("Feat");
                            rows.push(
                                Row::new(format!("Feat {id}"), cat.label("feat", &id))
                                    .action(Action::Remove(Feats(p), i)),
                            )
                        }
                    }
                    Tab::Gear => {
                        for (i, n) in Equipment(p).list(d).iter().enumerate() {
                            rows.push(
                                Row::new(slot(n.id), item_name(n, cat))
                                    .action(Action::Replace(Equipment(p), i)),
                            )
                        }
                    }
                }
            }
        }
        rows
    }
}
