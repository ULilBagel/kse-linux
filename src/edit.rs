use crate::{
    catalog::Catalog,
    gff::{Node, Value},
    save::{
        root, root_mut, Docs,
        Part::{self, *},
    },
};
use anyhow::{bail, ensure, Context, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaKind {
    Placeables,
    Stores,
    Creatures,
}
impl AreaKind {
    pub fn list_key(self) -> &'static str {
        match self {
            Self::Placeables => "Placeable List",
            Self::Stores => "StoreList",
            Self::Creatures => "Creature List",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Collection {
    Members,
    Quests,
    Feats(Part),
    Classes(Part),
    Powers(Part, usize),
    Items,
    Equipment(Part),
    AreaItems(AreaKind, usize),
}
use Collection::*;
impl Collection {
    fn location(self) -> (Part, &'static str) {
        match self {
            Members => (Party, "PT_MEMBERS"),
            Quests => (Party, "JNL_Entries"),
            Feats(p) => (p, "FeatList"),
            Classes(p) => (p, "ClassList"),
            Powers(p, _) => (p, "KnownList0"),
            Items => (Inventory, "ItemList"),
            Equipment(p) => (p, "Equip_ItemList"),
            AreaItems(..) => (Area, "ItemList"),
        }
    }
    pub fn list(self, docs: &Docs) -> &[Node] {
        let (p, k) = self.location();
        let Some(mut n) = root(docs, p) else {
            return &[];
        };
        if let Powers(_, i) = self {
            let Some(class) = n.list("ClassList").get(i) else {
                return &[];
            };
            n = class;
        } else if let AreaItems(kind, i) = self {
            let Some(container) = n.list(kind.list_key()).get(i) else {
                return &[];
            };
            n = container;
        }
        n.list(k)
    }
    fn list_mut(self, docs: &mut Docs) -> Result<&mut Vec<Node>> {
        let (p, k) = self.location();
        let mut n = root_mut(docs, p)?;
        if let Powers(_, i) = self {
            n = n
                .list_mut("ClassList")?
                .get_mut(i)
                .context("Missing class")?;
        } else if let AreaItems(kind, i) = self {
            n = n
                .list_mut(kind.list_key())?
                .get_mut(i)
                .context("Missing area container")?;
            if n.get(k).is_none() {
                n.set(k, Value::List(vec![]));
            }
        }
        n.list_mut(k)
    }
    pub fn table(self) -> &'static str {
        match self {
            Members => "party",
            Quests => "quests",
            Feats(_) => "feat",
            Classes(_) => "classes",
            Powers(..) => "spells",
            Items | Equipment(_) | AreaItems(..) => "items",
        }
    }
    pub fn caption(self) -> &'static str {
        match self {
            Members => "Add companion",
            Quests => "Add quest",
            Feats(_) => "Add feat",
            Classes(_) => "Add class",
            Powers(..) => "Add power",
            Items | AreaItems(..) => "Add item",
            Equipment(_) => "Replace equipment",
        }
    }
    fn sync(self, docs: &mut Docs) -> Result<()> {
        if matches!(self, Members) {
            let n = self.list(docs).len();
            let party = root_mut(docs, Party)?;
            if party.get("PT_NUM_MEMBERS").is_some() {
                party.edit("PT_NUM_MEMBERS", &n.to_string())?
            }
        }
        Ok(())
    }
    pub fn remove(self, docs: &mut Docs, i: usize) -> Result<()> {
        let list = self.list_mut(docs)?;
        ensure!(i < list.len(), "No such entry");
        ensure!(
            !matches!(self, Classes(_)) || list.len() > 1,
            "Keep at least one class"
        );
        list.remove(i);
        self.sync(docs)
    }
    pub fn add(self, docs: &mut Docs, cat: &Catalog, id: &str, tsl: bool) -> Result<()> {
        let id = id.trim();
        ensure!(!id.is_empty(), "Enter a value");
        let mut n = Node::new(0);
        let list = self.list(docs);
        match self {
            Members => {
                ensure!(
                    list.len() < 2,
                    "The active party already has two companions"
                );
                let num = id.parse::<usize>()?;
                let npc = root(docs, Party)
                    .and_then(|p| p.list("PT_AVAIL_NPCS").get(num))
                    .context("Unknown companion")?;
                ensure!(npc.text("PT_NPC_AVAIL") == "1", "Companion is unavailable");
                ensure!(
                    !list
                        .iter()
                        .any(|e| e.text("PT_MEMBER_ID") == num.to_string()),
                    "Already in party"
                );
                n.set("PT_MEMBER_ID", Value::number(5, num as i32));
                n.set("PT_IS_LEADER", Value::number(0, 0));
            }
            Quests => {
                ensure!(
                    !list
                        .iter()
                        .any(|e| e.text("JNL_PlotID").eq_ignore_ascii_case(id)),
                    "Quest already present"
                );
                n.set("JNL_PlotID", Value::string(id)?);
                n.set("JNL_State", Value::number(5, 10));
                for key in ["JNL_Date", "JNL_Time"] {
                    n.set(
                        key,
                        list.last()
                            .and_then(|l| l.get(key))
                            .cloned()
                            .unwrap_or(Value::number(4, 0)),
                    )
                }
            }
            Classes(_) => {
                let num = id.parse::<u16>()?;
                ensure!(
                    !list.iter().any(|e| e.text("Class") == num.to_string()),
                    "Class already present"
                );
                n.id = 2;
                n.set("Class", Value::number(5, num as i32));
                n.set("ClassLevel", Value::number(3, 1));
                set_caster(&mut n, cat)?;
            }
            Feats(_) | Powers(..) => {
                let (ty, k) = if matches!(self, Feats(_)) {
                    (1, "Feat")
                } else {
                    (3, "Spell")
                };
                let num = id.parse::<u16>()?;
                ensure!(
                    !list.iter().any(|e| e.text(k) == num.to_string()),
                    "Already learned"
                );
                n.id = ty;
                n.set(k, Value::number(2, num as i32));
            }
            Items | AreaItems(..) => n = cat.item(id, tsl)?,
            Equipment(_) => bail!("Select an equipment slot first"),
        }
        self.list_mut(docs)?.push(n);
        self.sync(docs)
    }
    pub fn replace(
        self,
        docs: &mut Docs,
        i: usize,
        cat: &Catalog,
        tag: &str,
        tsl: bool,
    ) -> Result<()> {
        ensure!(matches!(self, Equipment(_)), "Invalid slot");
        let template = cat.item(tag, tsl)?;
        let slot = self
            .list_mut(docs)?
            .get_mut(i)
            .context("Missing equipment slot")?;
        ensure!(
            cat.fits(tag, slot.id),
            "Item incompatible with this equipment slot"
        );
        for (k, v) in template.fields {
            if slot.get(&k).is_some()
                && !matches!(
                    k.as_str(),
                    "XPosition"
                        | "YPosition"
                        | "ZPosition"
                        | "XOrientation"
                        | "YOrientation"
                        | "ZOrientation"
                        | "DELETING"
                        | "NewItem"
                )
            {
                slot.set(&k, v)
            }
        }
        Ok(())
    }
}
fn set_caster(n: &mut Node, cat: &Catalog) -> Result<()> {
    let id = n.text("Class");
    let caster = if cat.names.contains_key("classes") {
        cat.casters.contains(&id)
    } else {
        matches!(
            id.as_str(),
            "3" | "4" | "5" | "11" | "12" | "13" | "14" | "15" | "16" | "17" | "18"
        )
    };
    if caster && n.get("KnownList0").is_none() {
        let mut count = Node::new(17767);
        count.set("NumSpellsLeft", Value::number(0, 0));
        n.set("SpellsPerDayList", Value::List(vec![count]));
        n.set("KnownList0", Value::List(vec![]));
    } else if !caster {
        ensure!(
            n.list("KnownList0").is_empty(),
            "Remove this class’s Force powers first"
        );
        n.fields
            .retain(|(k, _)| k != "KnownList0" && k != "SpellsPerDayList");
    }
    Ok(())
}
#[derive(Clone, Debug)]
pub enum Field {
    Direct(Part, &'static str),
    Nested(Part, &'static str, usize, String),
    AreaItem(AreaKind, usize, usize, &'static str),
    Global(bool, usize),
}
impl Field {
    pub fn read(&self, docs: &Docs) -> Option<String> {
        match self {
            Self::Direct(p, k) => root(docs, *p)?.get(k)?.text(),
            Self::Nested(p, l, i, k) => root(docs, *p)?.list(l).get(*i)?.get(k)?.text(),
            Self::AreaItem(kind, ci, ii, k) => root(docs, Area)?
                .list(kind.list_key())
                .get(*ci)?
                .list("ItemList")
                .get(*ii)?
                .get(k)?
                .text(),
            Self::Global(flag, i) => {
                let Value::Raw(13, b) =
                    root(docs, Globals)?.get(if *flag { "ValBoolean" } else { "ValNumber" })?
                else {
                    return None;
                };
                Some(
                    if *flag {
                        (*b.get(4 + i / 8)? >> (7 - i % 8)) & 1
                    } else {
                        *b.get(4 + i)?
                    }
                    .to_string(),
                )
            }
        }
    }
    pub fn write(&self, docs: &mut Docs, cat: &Catalog, s: &str) -> Result<()> {
        match self {
            Self::Direct(p, k) => {
                let n = root_mut(docs, *p)?;
                if matches!(*k, "GoodEvil") {
                    ensure!(s.parse::<u8>()? <= 100, "Use 0 to 100")
                }
                n.edit(k, s)?;
                let alias = match *k {
                    "HitPoints" => "CurrentHitPoints",
                    "ForcePoints" => "CurrentForce",
                    _ => "",
                };
                if n.get(alias).is_some() {
                    n.edit(alias, s)?
                }
                let mirrors: &[(Part, &str)] = match (*p, *k) {
                    (Player, "FirstName") => {
                        &[(Party, "PT_PCNAME"), (Party, "PCNAME"), (Info, "PCNAME")]
                    }
                    (Info, "CHEATUSED") => &[(Party, "PT_CHEAT_USED")],
                    _ => &[],
                };
                for &(part, label) in mirrors {
                    if root(docs, part).and_then(|n| n.get(label)).is_some() {
                        root_mut(docs, part)?.edit(label, s)?
                    }
                }
            }
            Self::Nested(p, l, i, k) => {
                let list = root_mut(docs, *p)?.list_mut(l)?;
                if k == "Class" {
                    let num = s.parse::<u16>()?;
                    ensure!(
                        !list
                            .iter()
                            .enumerate()
                            .any(|(j, n)| *i != j && n.text(k) == num.to_string()),
                        "Duplicate class"
                    )
                }
                if k == "StackSize" || k == "ClassLevel" {
                    ensure!(s.parse::<u16>()? > 0, "Value must be positive")
                }
                let n = list.get_mut(*i).context("Entry no longer present")?;
                n.edit(k, s)?;
                if k == "Class" {
                    set_caster(n, cat)?
                }
            }
            Self::AreaItem(kind, ci, ii, k) => {
                if *k == "StackSize" {
                    ensure!(s.parse::<u16>()? > 0, "Value must be positive")
                }
                if *k == "Dropable" {
                    ensure!(s.parse::<u8>()? <= 1, "Use 0 or 1")
                }
                let n = root_mut(docs, Area)?
                    .list_mut(kind.list_key())?
                    .get_mut(*ci)
                    .context("Area container no longer present")?
                    .list_mut("ItemList")?
                    .get_mut(*ii)
                    .context("Item no longer present")?;
                n.edit(k, s)?;
            }
            Self::Global(flag, i) => {
                let Value::Raw(13, b) = root_mut(docs, Globals)?.get_mut(if *flag {
                    "ValBoolean"
                } else {
                    "ValNumber"
                })?
                else {
                    bail!("Unexpected global format")
                };
                let v = s.parse::<u8>()?;
                if *flag {
                    ensure!(v <= 1, "Use 0 or 1");
                    let byte = b.get_mut(4 + i / 8).context("Missing global bit")?;
                    let mask = 0x80 >> (i % 8);
                    *byte = (*byte & !mask) | if v == 1 { mask } else { 0 };
                } else {
                    *b.get_mut(4 + i).context("Missing global number")? = v;
                }
            }
        }
        Ok(())
    }
}
