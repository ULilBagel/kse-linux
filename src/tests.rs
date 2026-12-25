use crate::{
    catalog::Catalog,
    edit::{Collection::*, Field::*},
    erf::Archive,
    gff::{
        Gff, Node,
        Value::{self, *},
    },
    save::{discover, root, Part::*, Save},
};
use anyhow::Result;
use std::{fs, path::Path};
fn set(b: &mut [u8], i: usize, v: usize) {
    b[i..i + 4].copy_from_slice(&(v as u32).to_le_bytes())
}
fn erf(entries: Vec<(&str, usize, Vec<u8>)>) -> Vec<u8> {
    let n = entries.len();
    let mut bytes = vec![0; 160 + 32 * n];
    bytes[..8].copy_from_slice(b"MOD V1.0");
    set(&mut bytes, 16, n);
    set(&mut bytes, 24, 160);
    set(&mut bytes, 28, 160 + n * 24);
    for (i, (name, ty, data)) in entries.into_iter().enumerate() {
        let at = 160 + 24 * i;
        let r = 160 + n * 24 + 8 * i;
        let pos = bytes.len();
        bytes[at..at + name.len()].copy_from_slice(name.as_bytes());
        set(&mut bytes, at + 16, i);
        set(&mut bytes, at + 20, ty);
        set(&mut bytes, r, pos);
        set(&mut bytes, r + 4, data.len());
        bytes.extend(data)
    }
    bytes
}
fn node(id: u32, fields: Vec<(&str, Value)>) -> Node {
    let mut n = Node::new(id);
    for (k, v) in fields {
        n.set(k, v)
    }
    n
}
fn string(s: &str) -> Value {
    Value::string(s).unwrap()
}
fn loc(s: &str) -> Value {
    let mut v = Raw(12, vec![8, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0]);
    v.edit(s).unwrap();
    v
}
fn gff(header: &[u8; 8], root: Node) -> Vec<u8> {
    Gff {
        header: *header,
        root,
    }
    .write()
    .unwrap()
}
fn num(v: i32) -> Value {
    Value::number(5, v)
}
pub fn fixture(path: &Path, tsl: bool) -> Result<()> {
    fs::create_dir_all(path)?;
    let info = node(
        u32::MAX,
        vec![
            ("SAVEGAMENAME", string("The Enclave")),
            ("PCNAME", string("Mira")),
            ("AREANAME", string("Dantooine")),
            ("LASTMODULE", string("dan_01")),
            ("TIMEPLAYED", num(13045)),
            ("CHEATUSED", Value::number(0, 0)),
        ],
    );
    let mut party = node(
        u32::MAX,
        vec![
            ("PT_GOLD", num(4250)),
            ("PT_XP_POOL", num(19800)),
            ("PT_CHEAT_USED", num(0)),
            ("PT_MEMBERS", List(vec![])),
            ("PT_NUM_MEMBERS", num(0)),
            (
                "PT_AVAIL_NPCS",
                List(vec![node(0, vec![("PT_NPC_AVAIL", num(1))])]),
            ),
            ("JNL_Entries", List(vec![])),
        ],
    );
    if tsl {
        party.set("PT_PCNAME", string("Mira"));
        party.set("PT_ITEM_COMPONEN", num(12));
        party.set("PT_ITEM_CHEMICAL", num(65));
        party.set(
            "PT_INFLUENCE",
            List(vec![node(0, vec![("PT_NPC_INFLUENCE", num(60))])]),
        )
    }
    let globals = node(
        u32::MAX,
        vec![
            (
                "CatBoolean",
                List(
                    (0..9)
                        .map(|i| node(0, vec![("Name", string(&format!("QUEST_{i}")))]))
                        .collect(),
                ),
            ),
            ("ValBoolean", Raw(13, vec![2, 0, 0, 0, 0x41, 0])),
            (
                "CatNumber",
                List(vec![node(0, vec![("Name", string("COUNT"))])]),
            ),
            ("ValNumber", Raw(13, vec![1, 0, 0, 0, 42])),
        ],
    );
    let mut pc = node(
        0,
        vec![
            ("FirstName", loc("Mira")),
            ("HitPoints", num(38)),
            ("CurrentHitPoints", num(31)),
            ("MaxHitPoints", num(40)),
            ("Experience", num(3000)),
            ("GoodEvil", num(50)),
            ("Gender", num(1)),
            ("Str", num(15)),
            ("SkillList", List(vec![node(0, vec![("Rank", num(5))])])),
            ("FeatList", List(vec![])),
            (
                "ClassList",
                List(vec![node(
                    2,
                    vec![("Class", num(0)), ("ClassLevel", num(4))],
                )]),
            ),
            ("Equip_ItemList", List(vec![])),
        ],
    );
    let ifo = node(
        u32::MAX,
        vec![
            ("Mod_PlayerList", List(vec![pc.clone()])),
            (
                "Extra",
                Struct(node(12, vec![("Vector", Raw(17, vec![45; 12]))])),
            ),
        ],
    );
    pc.id = u32::MAX;
    pc.set("FirstName", loc("T3-M4"));
    let inv = node(
        u32::MAX,
        vec![(
            "ItemList",
            List(vec![node(
                0,
                vec![
                    ("StackSize", Value::number(2, 4)),
                    ("Tag", string("medpack")),
                ],
            )]),
        )],
    );
    let nested = erf(vec![
        ("module", 2014, gff(b"IFO V3.2", ifo)),
        ("module", 2023, vec![3; 34]),
    ]);
    let outer = erf(vec![
        ("dan_01", 2057, nested),
        ("INVENTORY", 0, gff(b"INV V3.2", inv)),
        ("AVAILNPC0", 2027, gff(b"UTC V3.2", pc)),
        ("opaque", 123, vec![4; 120]),
    ]);
    fs::write(path.join("SAVENFO.res"), gff(b"NFO V3.2", info))?;
    fs::write(path.join("PARTYTABLE.RES"), gff(b"PT  V3.2", party))?;
    fs::write(path.join("globalvars.res"), gff(b"GVT V3.2", globals))?;
    fs::write(path.join("savegame.sav"), outer)?;
    Ok(())
}
#[test]
fn both_games_round_trip() -> Result<()> {
    for tsl in [false, true] {
        let t = tempfile::tempdir()?;
        let p = t.path().join("cloudsaves/player/000001 - Slot");
        fixture(&p, tsl)?;
        assert_eq!(discover(t.path()), vec![p.clone()]);
        let mut save = Save::open(&p)?;
        assert!(save.warnings.is_empty());
        assert_eq!(tsl, save.tsl());
        let old = fs::read(p.join("savegame.sav"))?;
        let c = Catalog::default();
        let d = &mut save.docs;
        for (f, v) in [
            (Direct(Info, "SAVEGAMENAME"), "My save"),
            (Direct(Info, "CHEATUSED"), "1"),
            (Direct(Player, "FirstName"), "Renée"),
            (Direct(Player, "HitPoints"), "44"),
            (Direct(Npc(0), "FirstName"), "Droid"),
            (Direct(Party, "PT_GOLD"), "99999"),
            (Global(true, 0), "1"),
            (Global(true, 8), "1"),
            (Global(false, 0), "254"),
            (Nested(Inventory, "ItemList", 0, "StackSize".into()), "300"),
        ] {
            f.write(d, &c, v)?;
            assert_eq!(f.read(d).as_deref(), Some(v))
        }
        for (l, id) in [
            (Feats(Player), "23"),
            (Classes(Player), "3"),
            (Powers(Player, 1), "77"),
            (Members, "0"),
            (Quests, "TEST_PLOT"),
        ] {
            l.add(d, &c, id, tsl)?;
        }
        assert!(Feats(Player).add(d, &c, "23", tsl).is_err());
        assert_eq!(root(d, Party).unwrap().text("PT_CHEAT_USED"), "1");
        assert_eq!(root(d, Player).unwrap().text("CurrentHitPoints"), "44");
        assert_eq!(
            root(d, Globals).unwrap().get("ValBoolean"),
            Some(&Raw(13, vec![2, 0, 0, 0, 0xc1, 0x80]))
        );
        if tsl {
            assert_eq!(root(d, Party).unwrap().text("PT_PCNAME"), "Renée")
        }
        let backup = save.commit(&t.path().join("backups"))?;
        assert_eq!(fs::read(backup.join("savegame.sav"))?, old);
        assert!(!save.dirty());
        let actual = Save::open(&p)?;
        assert_eq!(actual.docs, save.docs);
        let new = fs::read(p.join("savegame.sav"))?;
        let a = Archive::read(&new)?;
        assert_eq!(a.get(3), vec![4; 120]);
        assert_eq!(Archive::read(a.get(0))?.get(1), vec![3; 34]);
        Feats(Player).remove(&mut save.docs, 0)?;
        save.commit(&t.path().join("backups"))?;
        assert!(Feats(Player).list(&Save::open(&p)?.docs).is_empty());
    }
    Ok(())
}
#[test]
fn conflicting_write_and_signed_slot() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let p = tmp.path();
    fixture(p, true)?;
    let mut s = Save::open(p)?;
    let c = Catalog::default();
    assert!(Global(false, 0).write(&mut s.docs, &c, "256").is_err());
    assert!(Direct(Player, "FirstName")
        .write(&mut s.docs, &c, "🙂")
        .is_err());
    assert!(!s.dirty());
    Direct(Info, "SAVEGAMENAME").write(&mut s.docs, &c, "Other")?;
    fs::write(p.join("PARTYTABLE.RES"), b"changed")?;
    assert!(s.commit(&p.join("backups")).is_err());
    assert_eq!(fs::read(p.join("PARTYTABLE.RES"))?, b"changed");
    assert_eq!(
        Gff::read(&fs::read(p.join("SAVENFO.res"))?)?
            .root
            .text("SAVEGAMENAME"),
        "The Enclave"
    );
    fixture(p, false)?;
    fs::write(p.join("save.SIG"), b"signed")?;
    assert!(Save::open(p).is_err());
    Ok(())
}
#[test]
fn rejects_truncation_and_cycles() {
    let mut g = gff(b"UTC V3.2", node(1, vec![("Child", Struct(Node::new(0)))]));
    for i in 0..g.len() {
        assert!(Gff::read(&g[..i]).is_err())
    }
    set(&mut g, 56 + 24 + 8, 0);
    assert!(Gff::read(&g).is_err());
    let e = erf(vec![("test", 0, g)]);
    for i in 0..e.len() {
        assert!(Archive::read(&e[..i]).is_err())
    }
}
#[test]
fn game_data_and_templates() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("Override");
    fs::create_dir(&dir)?;
    fs::write(
        dir.join("feat.2da"),
        b"2DA V2.b\nlabel\t\0\x01\0\0\x000\t\0\0\x06\0Dodge\0",
    )?;
    let item = node(
        u32::MAX,
        vec![
            ("Tag", string("medpack")),
            ("BaseItem", num(9)),
            ("StackSize", num(4)),
        ],
    );
    fs::write(dir.join("medpack.uti"), gff(b"UTI V3.2", item))?;
    let cat = Catalog::load(temp.path())?;
    assert_eq!(cat.label("feat", "0"), "Dodge");
    let n = cat.item("medpack", true)?;
    assert_eq!(n.text("StackSize"), "1");
    assert_eq!(n.text("UpgradeSlot5"), "-1");
    Ok(())
}

#[test]
fn key_bif_tlk_and_override_precedence() -> Result<()> {
    // Independent fixture with a single packed text 2DA, string table and index.
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::create_dir(dir.join("Data"))?;
    let text = b"2DA V2.0\n\nlabel name\n0 skill_name 0\n";
    let mut bif = vec![0; 36];
    bif[..8].copy_from_slice(b"BIFFV1  ");
    set(&mut bif, 8, 1);
    set(&mut bif, 16, 20);
    set(&mut bif, 24, 36);
    set(&mut bif, 28, text.len());
    set(&mut bif, 32, 2017);
    bif.extend(text);
    fs::write(dir.join("Data/2DA.bif"), &bif)?;
    let filename = b"data\\2da.bif\0";
    let mut key = vec![0; 98];
    key[..8].copy_from_slice(b"KEY V1  ");
    set(&mut key, 8, 1);
    set(&mut key, 12, 1);
    set(&mut key, 16, 64);
    set(&mut key, 20, 76);
    set(&mut key, 64, bif.len());
    set(&mut key, 68, 98);
    set(&mut key, 72, filename.len());
    key[76..82].copy_from_slice(b"skills");
    set(&mut key, 92, 2017);
    key.extend(filename);
    fs::write(dir.join("CHITIN.KEY"), key)?;
    let mut tlk = vec![0; 60];
    tlk[..8].copy_from_slice(b"TLK V3.0");
    set(&mut tlk, 12, 1);
    set(&mut tlk, 16, 60);
    set(&mut tlk, 20, 1);
    set(&mut tlk, 52, 6);
    tlk.extend(b"Repair");
    fs::write(dir.join("dialog.tlk"), tlk)?;
    assert_eq!(Catalog::load(dir)?.label("skills", "0"), "Repair");
    fs::create_dir(dir.join("override"))?;
    fs::write(
        dir.join("override/SKILLS.2da"),
        b"2DA V2.0\nlabel\n0 Modified\n",
    )?;
    assert_eq!(Catalog::load(dir)?.label("skills", "0"), "Modified");
    Ok(())
}
#[test]
fn hand_encoded_gff_has_expected_layout() -> Result<()> {
    let mut data = vec![0; 96];
    data[..8].copy_from_slice(b"PT  V3.2");
    for (i, x) in [
        56, 1, 68, 1, 80, 1, 96, 0, 96, 0, 96, 0, 0xffffffff, 0, 1, 4, 0, 900,
    ]
    .into_iter()
    .enumerate()
    {
        set(&mut data, 8 + i * 4, x)
    }
    data[80..87].copy_from_slice(b"PT_GOLD");
    let mut g = Gff::read(&data)?;
    assert_eq!(g.root.text("PT_GOLD"), "900");
    g.root.edit("PT_GOLD", "4000000000")?;
    set(&mut data, 76, 4000000000);
    assert_eq!(data, g.write()?);
    Ok(())
}

#[test]
fn credit_only_edit_preserves_every_other_file() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let slot = temp.path().join("0001");
    fixture(&slot, false)?;
    let mut save = Save::open(&slot)?;
    Direct(Party, "PT_GOLD").write(&mut save.docs, &Catalog::default(), "70")?;
    let backup = save.commit(&temp.path().join("backups"))?;
    for file in ["globalvars.res", "savegame.sav", "SAVENFO.res"] {
        assert_eq!(fs::read(slot.join(file))?, fs::read(backup.join(file))?);
    }
    assert_eq!(
        root(&Save::open(&slot)?.docs, Party)
            .unwrap()
            .text("PT_GOLD"),
        "70"
    );
    Ok(())
}

#[test]
fn archive_order_and_size_changes() -> Result<()> {
    use std::collections::BTreeMap;
    let mut data = erf(vec![
        ("one", 0, vec![1; 13]),
        ("two", 0, vec![2; 10]),
        ("three", 0, vec![3; 12]),
    ]);
    set(&mut data, 176, 2);
    set(&mut data, 224, 0);
    let a = Archive::read(&data)?;
    assert_eq!(a.get(0), &[3; 12]);
    let result = a.replace(BTreeMap::from([(0, vec![55; 32]), (2, vec![12; 3])]))?;
    let b = Archive::read(&result)?;
    assert_eq!(b.get(0), &[55; 32]);
    assert_eq!(b.get(1), &[2; 10]);
    assert_eq!(b.get(2), &[12; 3]);
    Ok(())
}
