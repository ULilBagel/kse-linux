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
fn resref(s: &str) -> Value {
    let mut v = Raw(11, vec![0]);
    v.edit(s).unwrap();
    v
}
fn tga_24(w: u16, h: u16, bgr: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 18];
    out[2] = 2; // uncompressed true-color
    out[12..14].copy_from_slice(&w.to_le_bytes());
    out[14..16].copy_from_slice(&h.to_le_bytes());
    out[16] = 24;
    out.extend_from_slice(bgr);
    out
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
            ("XPosition", Value::float(12.5)),
            ("YPosition", Value::float(-4.25)),
            ("ZPosition", Value::float(1.0)),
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
    let git = node(
        u32::MAX,
        vec![
            (
                "Door List",
                List(vec![node(
                    8,
                    vec![
                        ("Tag", string("dan_enclave_door")),
                        ("TemplateResRef", resref("dan_door01")),
                        ("Locked", Value::number(0, 1)),
                        ("KeyRequired", Value::number(0, 1)),
                        ("OpenLockDC", Value::number(0, 25)),
                        ("Conversation", resref("door_dlg")),
                    ],
                )]),
            ),
            (
                "Placeable List",
                List(vec![
                    node(
                        9,
                        vec![
                            ("Tag", string("dan_footlocker")),
                            ("LocName", loc("Footlocker")),
                            ("HasInventory", Value::number(0, 1)),
                            (
                                "ItemList",
                                List(vec![node(
                                    0,
                                    vec![
                                        ("Tag", string("medpack")),
                                        ("LocalizedName", loc("Medpac")),
                                        ("StackSize", Value::number(2, 2)),
                                    ],
                                )]),
                            ),
                        ],
                    ),
                    node(9, vec![("Tag", string("dan_torch"))]),
                ]),
            ),
            (
                "StoreList",
                List(vec![node(
                    11,
                    vec![
                        ("Tag", string("dan_merchant")),
                        ("LocName", loc("Crattis Yurkal")),
                        (
                            "ItemList",
                            List(vec![node(
                                0,
                                vec![
                                    ("Tag", string("vibroblade")),
                                    ("LocalizedName", loc("Vibroblade")),
                                    ("StackSize", Value::number(2, 3)),
                                ],
                            )]),
                        ),
                    ],
                )]),
            ),
            (
                "Creature List",
                List(vec![node(
                    4,
                    vec![
                        ("Tag", string("dan_kath_hound")),
                        ("FirstName", loc("Kath Hound")),
                        (
                            "ItemList",
                            List(vec![node(
                                0,
                                vec![
                                    ("Tag", string("g_i_medeqpmnt01")),
                                    ("LocalizedName", loc("Medpac")),
                                    ("StackSize", Value::number(2, 1)),
                                    ("Dropable", Value::number(0, 0)),
                                ],
                            )]),
                        ),
                    ],
                )]),
            ),
        ],
    );
    let nested = erf(vec![
        ("module", 2014, gff(b"IFO V3.2", ifo)),
        ("opaque_mod", 2012, vec![3; 34]),
        ("dan_01", 2023, gff(b"GIT V3.2", git)),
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
    fs::write(
        path.join("Screen.tga"),
        tga_24(2, 2, &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120]),
    )?;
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

#[test]
fn tga_decode_uncompressed_and_rle_and_rejects_invalid() -> Result<()> {
    // 2x2 24-bit bottom-up uncompressed: bottom row = (R=30,G=20,B=10), (R=60,G=50,B=40);
    // top row = (R=90,G=80,B=70), (R=120,G=110,B=100).
    let raw = tga_24(2, 2, &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120]);
    let img = crate::tga::decode(&raw)?;
    assert_eq!((img.width, img.height), (2, 2));
    assert_eq!(
        img.rgba,
        vec![
            90, 80, 70, 255, 120, 110, 100, 255, // top row after vertical flip
            30, 20, 10, 255, 60, 50, 40, 255, // bottom row
        ]
    );

    // 2x1 32-bit top-down RLE (1 run packet of 2 pixels: BGRA = 1,2,3,4)
    let mut rle = vec![0u8; 18];
    rle[2] = 10;
    rle[12..14].copy_from_slice(&2u16.to_le_bytes());
    rle[14..16].copy_from_slice(&1u16.to_le_bytes());
    rle[16] = 32;
    rle[17] = 0x20; // top-down
    rle.extend_from_slice(&[0x81, 1, 2, 3, 4]);
    let img2 = crate::tga::decode(&rle)?;
    assert_eq!(img2.rgba, vec![3, 2, 1, 4, 3, 2, 1, 4]);

    assert!(crate::tga::decode(&[0; 10]).is_err());
    assert!(crate::tga::decode(&raw[..raw.len() - 1]).is_err());
    Ok(())
}

#[test]
fn area_coordinates_and_doors_round_trip() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let slot = temp.path().join("0002");
    fixture(&slot, false)?;
    assert!(crate::save::screenshot(&slot).is_some());

    let mut save = Save::open(&slot)?;
    assert!(save.warnings.is_empty());
    let cat = Catalog::default();

    // Non-finite floats must be rejected.
    assert!(Direct(Player, "XPosition")
        .write(&mut save.docs, &cat, "NaN")
        .is_err());
    assert!(Direct(Player, "YPosition")
        .write(&mut save.docs, &cat, "inf")
        .is_err());

    // Edit both Player (module.ifo) and Area (.git) in the same commit.
    Direct(Player, "XPosition").write(&mut save.docs, &cat, "42.75")?;
    Direct(Player, "YPosition").write(&mut save.docs, &cat, "-18.5")?;
    Direct(Player, "ZPosition").write(&mut save.docs, &cat, "3.25")?;
    Nested(Area, "Door List", 0, "Locked".into()).write(&mut save.docs, &cat, "0")?;
    Nested(Area, "Door List", 0, "KeyRequired".into()).write(&mut save.docs, &cat, "0")?;
    Nested(Area, "Door List", 0, "OpenLockDC".into()).write(&mut save.docs, &cat, "10")?;
    Nested(Area, "Door List", 0, "Conversation".into()).write(&mut save.docs, &cat, "new_dlg")?;

    save.commit(&temp.path().join("backups"))?;

    let reopened = Save::open(&slot)?;
    assert_eq!(
        Direct(Player, "XPosition").read(&reopened.docs).as_deref(),
        Some("42.75")
    );
    assert_eq!(
        Direct(Player, "YPosition").read(&reopened.docs).as_deref(),
        Some("-18.5")
    );
    assert_eq!(
        Direct(Player, "ZPosition").read(&reopened.docs).as_deref(),
        Some("3.25")
    );
    assert_eq!(
        Nested(Area, "Door List", 0, "Locked".into())
            .read(&reopened.docs)
            .as_deref(),
        Some("0")
    );
    assert_eq!(
        Nested(Area, "Door List", 0, "KeyRequired".into())
            .read(&reopened.docs)
            .as_deref(),
        Some("0")
    );
    assert_eq!(
        Nested(Area, "Door List", 0, "OpenLockDC".into())
            .read(&reopened.docs)
            .as_deref(),
        Some("10")
    );
    assert_eq!(
        Nested(Area, "Door List", 0, "Conversation".into())
            .read(&reopened.docs)
            .as_deref(),
        Some("new_dlg")
    );
    Ok(())
}

#[test]
fn switch_aspyr_compression_round_trip_and_conversion() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let slot = temp.path().join("0003");
    fixture(&slot, true)?;

    // Convert PC -> Switch (Aspyr zlib)
    let mut save = Save::open(&slot)?;
    assert!(!save.compressed);
    save.compressed = true;
    assert!(save.dirty());
    let backup1 = save.commit(&temp.path().join("backups"))?;
    assert!(!save.dirty());
    for file in ["SAVENFO.res", "PARTYTABLE.RES", "globalvars.res", "savegame.sav"] {
        assert!(crate::save::is_compressed(&fs::read(slot.join(file))?));
        assert!(!crate::save::is_compressed(&fs::read(backup1.join(file))?));
    }

    // Reopen Switch save, edit only credits, verify other files stay byte-identical and compressed
    let mut sw = Save::open(&slot)?;
    assert!(sw.compressed);
    assert!(sw.warnings.is_empty());
    let before_sav = fs::read(slot.join("savegame.sav"))?;
    let before_nfo = fs::read(slot.join("SAVENFO.res"))?;
    Direct(Party, "PT_GOLD").write(&mut sw.docs, &Catalog::default(), "9999")?;
    sw.commit(&temp.path().join("backups"))?;
    assert_eq!(fs::read(slot.join("savegame.sav"))?, before_sav);
    assert_eq!(fs::read(slot.join("SAVENFO.res"))?, before_nfo);
    assert!(crate::save::is_compressed(&fs::read(slot.join("PARTYTABLE.RES"))?));

    // Convert Switch -> PC (uncompressed)
    let mut back = Save::open(&slot)?;
    assert!(back.compressed);
    assert_eq!(
        Direct(Party, "PT_GOLD").read(&back.docs).as_deref(),
        Some("9999")
    );
    back.compressed = false;
    back.commit(&temp.path().join("backups"))?;
    for file in ["SAVENFO.res", "PARTYTABLE.RES", "globalvars.res", "savegame.sav"] {
        assert!(!crate::save::is_compressed(&fs::read(slot.join(file))?));
    }
    let final_save = Save::open(&slot)?;
    assert!(!final_save.compressed);
    assert_eq!(
        Direct(Party, "PT_GOLD").read(&final_save.docs).as_deref(),
        Some("9999")
    );
    Ok(())
}

#[test]
fn area_placeables_stores_and_creatures_round_trip() -> Result<()> {
    use crate::edit::AreaKind;
    let temp = tempfile::tempdir()?;
    let slot = temp.path().join("0004");
    fixture(&slot, false)?;

    // Build a minimal Override item template so we can test adding an item to an area container.
    let game = temp.path().join("game");
    fs::create_dir_all(game.join("Override"))?;
    let uti = node(
        u32::MAX,
        vec![
            ("Tag", string("stims")),
            ("LocalizedName", loc("Adrenal Strength")),
            ("BaseItem", Value::number(5, 0)),
            ("StackSize", Value::number(2, 1)),
        ],
    );
    fs::write(game.join("Override/stims.uti"), gff(b"UTI V3.2", uti))?;
    let cat = Catalog::load(&game)?;

    let mut save = Save::open(&slot)?;
    // Edit placeable item quantity and add a new item from template
    AreaItem(AreaKind::Placeables, 0, 0, "StackSize").write(&mut save.docs, &cat, "7")?;
    AreaItems(AreaKind::Placeables, 0).add(&mut save.docs, &cat, "stims", false)?;
    // Remove store's only item
    AreaItems(AreaKind::Stores, 0).remove(&mut save.docs, 0)?;
    // Mark creature's item dropable and raise its quantity
    AreaItem(AreaKind::Creatures, 0, 0, "Dropable").write(&mut save.docs, &cat, "1")?;
    AreaItem(AreaKind::Creatures, 0, 0, "StackSize").write(&mut save.docs, &cat, "4")?;
    // Reject invalid values
    assert!(AreaItem(AreaKind::Placeables, 0, 0, "StackSize")
        .write(&mut save.docs, &cat, "0")
        .is_err());
    assert!(AreaItem(AreaKind::Creatures, 0, 0, "Dropable")
        .write(&mut save.docs, &cat, "2")
        .is_err());

    save.commit(&temp.path().join("backups"))?;

    let reopened = Save::open(&slot)?;
    assert_eq!(AreaItems(AreaKind::Placeables, 0).list(&reopened.docs).len(), 2);
    assert_eq!(
        AreaItem(AreaKind::Placeables, 0, 0, "StackSize")
            .read(&reopened.docs)
            .as_deref(),
        Some("7")
    );
    assert_eq!(AreaItems(AreaKind::Stores, 0).list(&reopened.docs).len(), 0);
    assert_eq!(
        AreaItem(AreaKind::Creatures, 0, 0, "Dropable")
            .read(&reopened.docs)
            .as_deref(),
        Some("1")
    );
    assert_eq!(
        AreaItem(AreaKind::Creatures, 0, 0, "StackSize")
            .read(&reopened.docs)
            .as_deref(),
        Some("4")
    );
    Ok(())
}

#[test]
fn discover_nested_brotor_and_parse_steam_libraries() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let nested = temp.path().join("kotor1/saves/playthrough_1/000001 - Taris");
    fixture(&nested, false)?;
    assert_eq!(discover(temp.path()), vec![nested]);

    let vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"/var/home/joem/.local/share/Steam"
	}
	"1"
	{
		"path"		"/mnt/games/SteamLibrary"
	}
}
"#;
    let libs = crate::save::steam_libraries(vdf);
    assert_eq!(
        libs,
        vec![
            std::path::PathBuf::from("/var/home/joem/.local/share/Steam"),
            std::path::PathBuf::from("/mnt/games/SteamLibrary"),
        ]
    );
    Ok(())
}

#[test]
fn commit_copy_preserves_original_and_caps_modified_name() -> Result<()> {
    assert_eq!(
        crate::save::modified_save_name("Rancor time"),
        "Rancor time - Modified"
    );
    assert_eq!(
        crate::save::modified_save_name("Rancor time - Modified"),
        "Rancor time - Modified"
    );
    let capped = crate::save::modified_save_name("A very long save game name indeed");
    assert!(capped.ends_with(" - Modified"));
    assert!(capped.chars().count() <= 32);

    let temp = tempfile::tempdir()?;
    let saves = temp.path().join("saves");
    let slot = saves.join("000004 - Game3");
    fixture(&slot, false)?;
    fs::write(slot.join("brotor_extra.dat"), b"keep-me")?;

    let mut save = Save::open(&slot)?;
    Direct(Party, "PT_GOLD").write(&mut save.docs, &Catalog::default(), "7777")?;
    let copy = save.commit_copy()?;

    // New slot gets 000005 prefix and preserves original slot + extra files.
    assert!(copy
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("000005 - "));
    assert_eq!(fs::read(copy.join("brotor_extra.dat"))?, b"keep-me");
    assert!(crate::save::screenshot(&copy).is_some());

    // Original untouched.
    let orig = Save::open(&slot)?;
    assert_eq!(root(&orig.docs, Party).unwrap().text("PT_GOLD"), "4250");
    assert_eq!(
        root(&orig.docs, Info).unwrap().text("SAVEGAMENAME"),
        "The Enclave"
    );

    // Copy has edits and auto-suffixed name.
    let edited = Save::open(&copy)?;
    assert_eq!(root(&edited.docs, Party).unwrap().text("PT_GOLD"), "7777");
    assert_eq!(
        root(&edited.docs, Info).unwrap().text("SAVEGAMENAME"),
        "The Enclave - Modified"
    );
    Ok(())
}

#[test]
fn kjk_save_round_trip_and_copy() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let saves_dir = temp.path().join("saves");
    fs::create_dir_all(&saves_dir)?;

    // Build a real kjk Save from a proving-ground world, write it via kjk_saves,
    // then open, edit (overview, globals, quests, and player stats/feats/powers), and save a copy.
    let level = kjk_sim::determinism::proving_ground().with_stage_plugins(vec![]);
    let mut world = kjk_sim::SimWorld::new(kjk_sim::WorldConfig::one_seat(), level.clone())
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let rate = kjk_sim::TickRate::default();
    let mut sim_save = kjk_sim::Save {
        hz: rate.hz(),
        level: level.id(),
        snapshot: world.snapshot(),
        script: world.script_state().clone(),
        stances: world.stance_ids(),
        power_labels: world.power_labels(),
        feat_labels: world.feat_labels(),
        mods: world.saved_mods(),
    };
    sim_save.script.gold = 250;
    sim_save.script.booleans.insert("taris_done".into(), false);
    sim_save.script.numbers.insert("pazaak_wins".into(), 2);
    sim_save.script.strings.insert("tag".into(), "init".into());
    let meta = kjk_saves::Meta {
        name: "Taris Lower".into(),
        module: "tar_m03aa".into(),
        area: "Lower City".into(),
        saved: 1700000000,
        seats: 1,
        game: Some("k1".into()),
        ..Default::default()
    };
    let id = kjk_saves::write(&saves_dir, None, &sim_save, &meta)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let slot = saves_dir.join(&id);
    assert!(crate::kjk::is_kjk_slot(&slot));
    assert_eq!(crate::kjk::discover(&saves_dir), vec![slot.clone()]);

    let mut k = crate::kjk::KjkSave::open(&slot)?;
    assert!(!k.tsl());
    assert!(!k.dirty());
    k.write_field(&crate::kjk::KjkField::Credits, "9999")?;
    k.write_field(&crate::kjk::KjkField::PartyXp, "12000")?;
    k.write_field(&crate::kjk::KjkField::GlobalBool("taris_done".into()), "1")?;
    k.write_field(&crate::kjk::KjkField::GlobalNum("pazaak_wins".into()), "9")?;
    k.write_field(&crate::kjk::KjkField::GlobalStr("tag".into()), "edited")?;
    k.add_quest("k_tar_swoop")?;
    assert!(k.dirty());

    let copy = k.commit_copy()?;
    assert_ne!(copy, slot);
    assert!(!k.dirty());

    // Original kjk save untouched.
    let orig = crate::kjk::KjkSave::open(&slot)?;
    assert_eq!(orig.meta.name, "Taris Lower");
    assert_eq!(
        orig.read_field(&crate::kjk::KjkField::Credits).as_deref(),
        Some("250")
    );

    // Modified copy passes BLAKE3 check and preserves all edits + auto-suffixed name.
    let edited = crate::kjk::KjkSave::open(&copy)?;
    assert_eq!(edited.meta.name, "Taris Lower - Modified");
    assert_eq!(
        edited.read_field(&crate::kjk::KjkField::Credits).as_deref(),
        Some("9999")
    );
    assert_eq!(
        edited.read_field(&crate::kjk::KjkField::PartyXp).as_deref(),
        Some("12000")
    );
    assert_eq!(
        edited
            .read_field(&crate::kjk::KjkField::GlobalBool("taris_done".into()))
            .as_deref(),
        Some("1")
    );
    assert_eq!(
        edited
            .read_field(&crate::kjk::KjkField::GlobalNum("pazaak_wins".into()))
            .as_deref(),
        Some("9")
    );
    assert_eq!(
        edited
            .read_field(&crate::kjk::KjkField::GlobalStr("tag".into()))
            .as_deref(),
        Some("edited")
    );
    assert_eq!(
        edited
            .read_field(&crate::kjk::KjkField::Quest("k_tar_swoop".into()))
            .as_deref(),
        Some("10")
    );
    Ok(())
}
