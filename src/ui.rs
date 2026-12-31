use crate::{
    catalog::Catalog,
    edit::{Collection, Field},
    gff::Gff,
    kjk::{self, KjkAction, KjkField, KjkPage, KjkSave, KjkTab},
    pages::{character, Action, AreaTab, Page, Tab},
    save::{child, discover, root, Part::*, Save, INFO},
};
use anyhow::{ensure, Context, Result};
use gtk::{
    glib,
    prelude::*,
    Align, Box as Panel, Button, Label,
    Orientation::{Horizontal, Vertical},
    ResponseType,
};
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};
const PER_PAGE: usize = 35;

fn label(s: &str, class: &str) -> Label {
    let l = Label::new(Some(s));
    l.set_xalign(0.0);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    if !class.is_empty() {
        l.add_css_class(class)
    }
    l
}
fn button(text: &str, action: impl Fn() + 'static) -> Button {
    let b = Button::with_label(text);
    b.connect_clicked(move |_| action());
    b
}
fn icon(name: &str, tip: &str, action: impl Fn() + 'static) -> Button {
    let b = button("", action);
    b.set_icon_name(name);
    b.set_tooltip_text(Some(tip));
    b.add_css_class("flat");
    b
}
fn scroll(child: &Panel) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build()
}
fn clear(panel: &Panel) {
    while let Some(c) = panel.first_child() {
        panel.remove(&c)
    }
}
fn data_dir() -> PathBuf {
    glib::user_data_dir().join("kse-linux")
}
fn game_path_file_for(tsl: bool) -> PathBuf {
    data_dir().join(if tsl { "kotor2.path" } else { "kotor.path" })
}
fn game_path_file(save: &Save) -> PathBuf {
    game_path_file_for(save.tsl())
}
fn title(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn slot_name(p: &Path) -> String {
    if kjk::is_kjk_slot(p) {
        return kjk::slot_name(p).unwrap_or_else(|| title(p));
    }
    child(p, INFO)
        .filter(|f| f.metadata().is_ok_and(|m| m.len() < 4 << 20))
        .and_then(|f| fs::read(f).ok())
        .and_then(|b| crate::save::decompress(&b).ok().map(|d| d.into_owned()))
        .and_then(|b| Gff::read(&b).ok())
        .map(|g| g.root.text("SAVEGAMENAME"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| title(p))
}
fn screenshot_picture(slot: &Path, width: i32, height: i32) -> Option<gtk::Picture> {
    let pic = if let Some(png) = kjk::screenshot_path(slot) {
        gtk::Picture::for_filename(png)
    } else {
        let img = crate::save::screenshot(slot)?;
        let tex = gtk::gdk::MemoryTexture::new(
            img.width as i32,
            img.height as i32,
            gtk::gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(img.rgba),
            (img.width as usize) * 4,
        );
        gtk::Picture::for_paintable(&tex)
    };
    pic.set_content_fit(gtk::ContentFit::Cover);
    pic.set_can_shrink(true);
    pic.set_size_request(width, height);
    pic.set_halign(Align::Start);
    pic.set_valign(Align::Center);
    pic.add_css_class("thumb");
    Some(pic)
}
fn steam_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ];
    let vdfs: Vec<PathBuf> = roots
        .iter()
        .map(|s| s.join("steamapps/libraryfolders.vdf"))
        .collect();
    for vdf in vdfs {
        if let Ok(text) = fs::read_to_string(vdf) {
            roots.extend(crate::save::steam_libraries(&text));
        }
    }
    roots
}
fn find_game_data(tsl: bool) -> Option<PathBuf> {
    let home = glib::home_dir();
    let mut candidates = vec![];
    for lib in steam_roots(&home) {
        if tsl {
            candidates.push(lib.join("steamapps/common/Knights of the Old Republic II/steamassets"));
            candidates.push(lib.join("steamapps/common/Knights of the Old Republic II"));
        } else {
            candidates.push(lib.join("steamapps/common/swkotor"));
        }
    }
    if tsl {
        candidates.push(home.join(".local/share/aspyr-media/kotor2"));
    } else {
        candidates.push(home.join(".local/share/aspyr-media/kotor"));
    }
    candidates
        .into_iter()
        .find(|d| child(d, "chitin.key").is_some())
}
fn recent() -> Vec<PathBuf> {
    let home = glib::home_dir();
    let mut slots: Vec<PathBuf> = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut push = |p: PathBuf| {
        let key = p.canonicalize().unwrap_or_else(|_| p.clone());
        if seen.insert(key) {
            slots.push(p);
        }
    };
    for p in fs::read_to_string(data_dir().join("recent"))
        .unwrap_or_default()
        .lines()
        .map(PathBuf::from)
        .filter(|p| child(p, INFO).is_some() || kjk::is_kjk_slot(p))
    {
        push(p);
    }
    let mut roots = vec![
        glib::user_config_dir().join("Brotor"),
        home.join(".config/Brotor"),
        home.join(".local/share/Brotor"),
        home.join(".local/share/godot/app_userdata/Brotor"),
        home.join(".local/share/aspyr-media/kotor2"),
        home.join(".local/share/aspyr-media/kotor"),
    ];
    for lib in steam_roots(&home) {
        for game in [
            "steamapps/common/swkotor",
            "steamapps/common/Knights of the Old Republic II",
            "steamapps/common/Knights of the Old Republic II/steamassets",
        ] {
            roots.push(lib.join(game));
        }
    }
    let mut seen_roots = std::collections::HashSet::new();
    for base in roots {
        if !base.is_dir() {
            continue;
        }
        let key = base.canonicalize().unwrap_or_else(|_| base.clone());
        if !seen_roots.insert(key) {
            continue;
        }
        for p in discover(&base) {
            push(p);
        }
    }
    let mut kjk_roots = vec![
        glib::user_config_dir().join("kjk/saves"),
        home.join(".config/kjk/saves"),
    ];
    if let Some(dir) = kjk::default_saves_dir() {
        kjk_roots.insert(0, dir);
    }
    for base in kjk_roots {
        if !base.is_dir() {
            continue;
        }
        let key = base.canonicalize().unwrap_or_else(|_| base.clone());
        if !seen_roots.insert(key) {
            continue;
        }
        for p in kjk::discover(&base) {
            push(p);
        }
    }
    slots
}
#[derive(Clone, Copy)]
enum Folder {
    Open,
    Game,
    Import,
}
struct Draft {
    field: Field,
    title: String,
    value: String,
    original: String,
}
struct KjkDraft {
    field: KjkField,
    title: String,
    value: String,
    original: String,
}
struct Ui {
    window: gtk::ApplicationWindow,
    body: Panel,
    rail: Panel,
    main: Panel,
    fields: Panel,
    footer: Label,
    back: Button,
    save_btn: Button,
    reload: Button,
    game: Button,
    save: RefCell<Option<Save>>,
    kjk: RefCell<Option<KjkSave>>,
    cat: RefCell<Catalog>,
    page: Cell<Page>,
    kjk_page: Cell<KjkPage>,
    drafts: RefCell<Vec<Draft>>,
    kjk_drafts: RefCell<Vec<KjkDraft>>,
    offset: Cell<usize>,
    filter: RefCell<String>,
    allow_close: Cell<bool>,
    chooser: RefCell<Option<gtk::FileChooserDialog>>,
}
// Signal handlers only keep a weak reference. Rebuilding a page drops its widgets.
macro_rules! act {
    ($ui:ident,$code:expr) => {{
        let weak = Rc::downgrade(&$ui);
        move || {
            if let Some($ui) = weak.upgrade() {
                $code;
            }
        }
    }};
}
impl Ui {
    fn start(app: &gtk::Application, path: Option<&Path>) -> Rc<Self> {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(format!("KotOR Save Editor v{}", env!("CARGO_PKG_VERSION")))
            .default_width(980)
            .default_height(710)
            .build();
        let css = gtk::CssProvider::new();
        css.load_from_data(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let head = gtk::HeaderBar::new();
        window.set_titlebar(Some(&head));
        let layout = Panel::new(Vertical, 0);
        window.set_child(Some(&layout));
        let body = Panel::new(Horizontal, 0);
        body.set_vexpand(true);
        layout.append(&body);
        let footer = label("", "foot");
        footer.set_selectable(true);
        footer.set_focusable(false);
        if let Some(image) = crate::update::running_image() {
            let button = Button::from_icon_name("software-update-available-symbolic");
            button.set_tooltip_text(Some("Check for updates"));
            head.pack_end(&button);
            let message = label("", "foot");
            message.set_visible(false);
            layout.append(&message);
            let available = Rc::new(Cell::new(false));
            let note = message.clone();
            let avail = available.clone();
            button.connect_clicked(move |b| {
                let install = avail.get();
                run_update(b, &note, &avail, install, true);
            });
            if std::env::var_os("KSE_NO_UPDATE").is_none()
                && !image.as_os_str().as_encoded_bytes().ends_with(b".previous")
            {
                run_update(&button, &message, &available, false, false);
            }
        }
        layout.append(&footer);
        let rail = Panel::new(Vertical, 3);
        rail.add_css_class("rail");
        rail.set_width_request(206);
        let main = Panel::new(Vertical, 12);
        main.add_css_class("panel");
        main.set_hexpand(true);
        let fields = Panel::new(Vertical, 0);
        fields.set_valign(Align::Start);
        let back = Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back to save list"));
        let save_btn = Button::with_label("Save changes");
        save_btn.add_css_class("primary");
        let reload = Button::from_icon_name("view-refresh-symbolic");
        reload.set_tooltip_text(Some("Reload from disk"));
        let game = Button::with_label("Game data…");
        game.set_tooltip_text(Some("Choose a game installation to load names and items"));
        let open = Button::with_label("Open…");
        let parent = window.downgrade();
        let credits = button("Credits", move || {
            if let Some(window) = parent.upgrade() {
                credits_dialog(&window).present();
            }
        });
        head.pack_start(&back);
        head.pack_start(&open);
        head.pack_end(&credits);
        head.pack_start(&reload);
        head.pack_end(&save_btn);
        head.pack_end(&game);
        let ui = Rc::new(Self {
            window,
            body,
            rail,
            main,
            fields,
            footer,
            back,
            save_btn,
            reload,
            game,
            save: Default::default(),
            kjk: Default::default(),
            cat: Default::default(),
            page: Cell::new(Page::Overview),
            kjk_page: Cell::new(KjkPage::Overview),
            drafts: Default::default(),
            kjk_drafts: Default::default(),
            offset: Cell::new(0),
            filter: Default::default(),
            allow_close: Cell::new(false),
            chooser: Default::default(),
        });
        let cb = act!(ui, ui.discard(|ui| ui.home(recent(), false)));
        ui.back.connect_clicked(move |_| cb());
        let cb = act!(ui, ui.choose(Folder::Open));
        open.connect_clicked(move |_| cb());
        let cb = act!(ui, ui.choose(Folder::Game));
        ui.game.connect_clicked(move |_| cb());
        let cb = act!(ui, ui.commit());
        ui.save_btn.connect_clicked(move |_| cb());
        let cb = act!(
            ui,
            ui.discard(|ui| {
                let path = ui
                    .save
                    .borrow()
                    .as_ref()
                    .map(|s| s.path.clone())
                    .or_else(|| ui.kjk.borrow().as_ref().map(|k| k.path.clone()));
                if let Some(p) = path {
                    ui.open(&p)
                }
            })
        );
        ui.reload.connect_clicked(move |_| cb());
        let weak = Rc::downgrade(&ui);
        ui.window.connect_close_request(move |_| {
            if let Some(ui) = weak.upgrade() {
                if !ui.allow_close.get() && ui.pending() {
                    ui.discard(|ui| {
                        ui.allow_close.set(true);
                        ui.window.close()
                    });
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
        ui.home(recent(), false);
        ui.window.present();
        if let Some(p) = path {
            ui.browse(p)
        }
        ui
    }
    fn status(&self, s: &str) {
        self.footer.set_text(s);
        self.footer.set_tooltip_text(Some(s))
    }
    fn error(&self, e: anyhow::Error) {
        let dlg = gtk::MessageDialog::builder()
            .transient_for(&self.window)
            .modal(true)
            .text("Couldn’t complete the edit")
            .secondary_text(format!("{e:#}"))
            .buttons(gtk::ButtonsType::Close)
            .build();
        dlg.connect_response(|d, _| d.close());
        dlg.present()
    }
    fn pending(&self) -> bool {
        self.drafts.borrow().iter().any(|v| v.original != v.value)
            || self.kjk_drafts.borrow().iter().any(|v| v.original != v.value)
            || self.save.borrow().as_ref().is_some_and(Save::dirty)
            || self.kjk.borrow().as_ref().is_some_and(KjkSave::dirty)
    }
    fn dirty(&self) {
        self.save_btn.set_sensitive(true);
        self.status("Unsaved changes   ·   Saving creates a backup of the original files.")
    }
    fn discard(self: &Rc<Self>, next: impl Fn(&Rc<Self>) + 'static) {
        if !self.pending() {
            next(self);
            return;
        }
        let dlg = gtk::MessageDialog::builder()
            .transient_for(&self.window)
            .modal(true)
            .text("Discard unsaved changes?")
            .secondary_text("The changes you made in this window will be lost.")
            .build();
        dlg.add_button("Cancel", ResponseType::Cancel);
        dlg.add_button("Discard", ResponseType::Accept);
        let weak = Rc::downgrade(self);
        dlg.connect_response(move |d, r| {
            d.close();
            if r == ResponseType::Accept {
                if let Some(ui) = weak.upgrade() {
                    next(&ui)
                }
            }
        });
        dlg.present()
    }
    fn choose(self: &Rc<Self>, mode: Folder) {
        let dialog = gtk::FileChooserDialog::builder()
            .action(gtk::FileChooserAction::SelectFolder)
            .title(match mode {
                Folder::Game => "Choose game installation",
                Folder::Import => "Copy items from another save slot",
                Folder::Open => "Open a save slot, saves folder or game folder",
            })
            .transient_for(&self.window)
            .modal(true)
            .build();
        let weak = Rc::downgrade(self);
        dialog.add_button("Cancel", ResponseType::Cancel);
        dialog.add_button("Select", ResponseType::Accept);
        dialog.connect_response(move |d, r| {
            d.close();
            if let Some(ui) = weak.upgrade() {
                ui.chooser.take();
            }
            if r != ResponseType::Accept {
                return;
            }
            if let (Some(ui), Some(p)) = (weak.upgrade(), d.file().and_then(|f| f.path())) {
                match mode {
                    Folder::Open => ui.discard(move |ui| ui.browse(&p)),
                    Folder::Game => {
                        if ui.apply() {
                            match Catalog::load(&p) {
                                Ok(c) => {
                                    if let Some(save) = ui.save.borrow().as_ref() {
                                        let _ = fs::write(
                                            game_path_file(save),
                                            p.to_string_lossy().as_bytes(),
                                        );
                                    } else if let Some(kjk) = ui.kjk.borrow().as_ref() {
                                        let _ = fs::write(
                                            game_path_file_for(kjk.tsl()),
                                            p.to_string_lossy().as_bytes(),
                                        );
                                    }
                                    ui.cat.replace(c);
                                    ui.refresh();
                                    ui.status(&format!("Loaded game data from {}", p.display()))
                                }
                                Err(e) => ui.error(e),
                            }
                        }
                    }
                    Folder::Import => ui.change(|save, _| {
                        let from = Save::open(&p)?;
                        ensure!(
                            from.path != save.path && save.tsl() == from.tsl(),
                            "Choose another save from the same game"
                        );
                        let list = Collection::Items.list(&from.docs);
                        ensure!(!list.is_empty(), "No items to import");
                        crate::save::root_mut(&mut save.docs, Inventory)?
                            .list_mut("ItemList")?
                            .extend_from_slice(list);
                        Ok(())
                    }),
                }
            }
        });
        self.chooser.replace(Some(dialog.clone()));
        dialog.present();
    }
    fn browse(self: &Rc<Self>, p: &Path) {
        let mut slots = discover(p);
        for k in kjk::discover(p) {
            if !slots.contains(&k) {
                slots.push(k);
            }
        }
        match slots.len() {
            0 => self.error(anyhow::anyhow!(
                "No KotOR (SAVENFO.res) or kjk (save.kjkv) save slot in {}",
                p.display()
            )),
            1 => self.open(&slots[0]),
            _ => self.home(slots, true),
        }
    }
    fn home(self: &Rc<Self>, slots: Vec<PathBuf>, selected: bool) {
        clear(&self.body);
        self.save.take();
        self.kjk.take();
        self.drafts.borrow_mut().clear();
        self.kjk_drafts.borrow_mut().clear();
        self.back.set_visible(false);
        self.reload.set_visible(false);
        self.save_btn.set_visible(false);
        self.game.set_visible(false);
        let outer = Panel::new(Vertical, 18);
        outer.set_halign(Align::Center);
        outer.set_valign(Align::Center);
        outer.set_width_request(590);
        outer.set_margin_top(24);
        outer.set_margin_bottom(24);
        let hero = Panel::new(Vertical, 12);
        hero.add_css_class("hero");
        let brand = label(
            &format!("KSE   /   LINUX   ·   v{}", env!("CARGO_PKG_VERSION")),
            "eyebrow",
        );
        brand.set_margin_start(0);
        hero.append(&brand);
        hero.append(&label("KotOR Save Editor", "title"));
        hero.append(&label("Knights of the Old Republic  I  &  II", "subtitle"));
        let ui = self;
        let btn = button("Open save folder…", act!(ui, ui.choose(Folder::Open)));
        btn.add_css_class("primary");
        btn.set_halign(Align::Start);
        btn.set_margin_top(16);
        hero.append(&btn);
        let cover = gtk::Overlay::new();
        cover.set_child(Some(&hero));
        let art = gtk::DrawingArea::new();
        art.set_content_width(192);
        art.set_content_height(200);
        art.set_can_target(false);
        art.set_halign(Align::End);
        art.set_valign(Align::Center);
        art.set_margin_end(18);
        art.set_draw_func(|_, cr, w, h| {
            use std::f64::consts::TAU;
            cr.translate(w as f64 / 2.0, h as f64 / 2.0);
            cr.set_line_width(1.0);
            for r in [29.0, 57.0, 84.0] {
                cr.set_source_rgba(0.53, 0.9, 0.87, 0.32);
                cr.arc(0.0, 0.0, r, 0.0, TAU);
                let _ = cr.stroke();
            }
            for i in 0..60 {
                cr.rotate(TAU / 60.0);
                cr.move_to(0.0, 88.0);
                cr.line_to(0.0, if i % 5 == 0 { 95.0 } else { 90.0 });
                let _ = cr.stroke();
            }
            for (x, y, r) in [(-71.0, 45.0, 4.0), (48.0, -31.0, 6.0), (18.0, 22.7, 3.0)] {
                cr.set_source_rgb(0.6, 0.87, 0.85);
                cr.arc(x, y, r, 0.0, TAU);
                let _ = cr.fill();
            }
            cr.rotate(0.28);
            for _ in 0..4 {
                cr.move_to(0.0, -55.0);
                cr.line_to(10.0, -10.0);
                cr.line_to(0.0, 0.0);
                cr.set_source_rgb(0.64, 0.94, 0.87);
                let _ = cr.fill();
                cr.move_to(0.0, -55.0);
                cr.line_to(-10.0, -10.0);
                cr.line_to(0.0, 0.0);
                cr.set_source_rgb(0.27, 0.64, 0.67);
                let _ = cr.fill();
                cr.rotate(TAU / 4.0);
            }
        });
        cover.add_overlay(&art);
        outer.append(&cover);
        outer.append(&label(
            "Based on KotOR Savegame Editor by tk102, later maintained by Fair Strides.",
            "subtitle",
        ));
        if slots.is_empty() {
            outer.append(&label(
                "Choose a save slot, a saves folder, or a game installation.",
                "subtitle",
            ));
        } else {
            outer.append(&label(
                if selected {
                    "Choose a save"
                } else {
                    "Recent and detected saves"
                },
                "heading",
            ));
            for p in slots {
                let text = slot_name(&p);
                let path = p.display().to_string();
                let pic = screenshot_picture(&p, 84, 60);
                let b = button("", act!(ui, ui.open(&p)));
                let row = Panel::new(Horizontal, 12);
                if let Some(pic) = pic {
                    row.append(&pic);
                }
                let info = Panel::new(Vertical, 4);
                info.set_valign(Align::Center);
                info.set_hexpand(true);
                info.append(&label(&text, "heading"));
                info.append(&label(&path, "subtitle"));
                row.append(&info);
                b.set_tooltip_text(Some(&path));
                b.set_child(Some(&row));
                outer.append(&b)
            }
        }
        let view = scroll(&outer);
        view.set_hexpand(true);
        self.body.append(&view);
        self.status("PC saves   ·   Close the game before writing changes.");
    }
    fn open(self: &Rc<Self>, path: &Path) {
        if kjk::is_kjk_slot(path) {
            self.open_kjk(path);
            return;
        }
        let save = match Save::open(path) {
            Ok(s) => s,
            Err(e) => {
                self.error(e);
                return;
            }
        };
        let mut paths = vec![save.path.clone()];
        paths.extend(recent().into_iter().filter(|p| p != &save.path).take(7));
        let _ = fs::create_dir_all(data_dir());
        let _ = fs::write(
            data_dir().join("recent"),
            paths
                .iter()
                .map(|p| p.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n"),
        );
        let cat = save
            .path
            .ancestors()
            .skip(1)
            .take(4)
            .find(|d| child(d, "chitin.key").is_some())
            .map(Path::to_owned)
            .or_else(|| {
                fs::read_to_string(game_path_file(&save))
                    .ok()
                    .map(PathBuf::from)
            })
            .or_else(|| find_game_data(save.tsl()))
            .and_then(|dir| Catalog::load(&dir).ok())
            .unwrap_or_default();
        self.cat.replace(cat);
        self.status(&if save.warnings.is_empty() {
            save.path.display().to_string()
        } else {
            save.warnings.join("  ·  ")
        });
        self.kjk.take();
        self.kjk_drafts.borrow_mut().clear();
        self.save.replace(Some(save));
        self.drafts.borrow_mut().clear();
        self.page.set(Page::Overview);
        self.filter.take();
        self.offset.set(0);
        clear(&self.body);
        let side = scroll(&self.rail);
        side.set_width_request(230);
        self.body.append(&side);
        self.body.append(&self.main);
        self.back.set_visible(true);
        self.save_btn.set_visible(true);
        self.game.set_visible(true);
        self.reload.set_visible(true);
        self.save_btn.set_sensitive(false);
        self.refresh()
    }
    fn open_kjk(self: &Rc<Self>, path: &Path) {
        let kjk = match KjkSave::open(path) {
            Ok(s) => s,
            Err(e) => {
                self.error(e);
                return;
            }
        };
        let mut paths = vec![kjk.path.clone()];
        paths.extend(recent().into_iter().filter(|p| p != &kjk.path).take(7));
        let _ = fs::create_dir_all(data_dir());
        let _ = fs::write(
            data_dir().join("recent"),
            paths
                .iter()
                .map(|p| p.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n"),
        );
        let cat = fs::read_to_string(game_path_file_for(kjk.tsl()))
            .ok()
            .map(PathBuf::from)
            .or_else(|| find_game_data(kjk.tsl()))
            .and_then(|dir| Catalog::load(&dir).ok())
            .unwrap_or_default();
        self.cat.replace(cat);
        self.status(&format!("kjk (experimental)   ·   {}", kjk.path.display()));
        self.save.take();
        self.drafts.borrow_mut().clear();
        self.kjk.replace(Some(kjk));
        self.kjk_drafts.borrow_mut().clear();
        self.kjk_page.set(KjkPage::Overview);
        self.filter.take();
        self.offset.set(0);
        clear(&self.body);
        let side = scroll(&self.rail);
        side.set_width_request(230);
        self.body.append(&side);
        self.body.append(&self.main);
        self.back.set_visible(true);
        self.save_btn.set_visible(true);
        self.game.set_visible(true);
        self.reload.set_visible(true);
        self.save_btn.set_sensitive(false);
        self.refresh()
    }
    fn apply(&self) -> bool {
        if self.kjk.borrow().is_some() {
            return self.apply_kjk();
        }
        let drafts = self.drafts.borrow();
        if !drafts.iter().any(|v| v.original != v.value) {
            return true;
        }
        let mut guard = self.save.borrow_mut();
        let Some(save) = guard.as_mut() else {
            return false;
        };
        let mut docs = save.docs.clone();
        for v in drafts.iter().filter(|v| v.original != v.value) {
            if let Err(e) = v
                .field
                .write(&mut docs, &self.cat.borrow(), &v.value)
                .with_context(|| v.title.clone())
            {
                self.error(e);
                return false;
            }
        }
        save.docs = docs;
        drop(drafts);
        self.drafts
            .borrow_mut()
            .iter_mut()
            .for_each(|d| d.original = d.value.clone());
        true
    }
    fn apply_kjk(&self) -> bool {
        let drafts = self.kjk_drafts.borrow();
        if !drafts.iter().any(|v| v.original != v.value) {
            return true;
        }
        let mut guard = self.kjk.borrow_mut();
        let Some(kjk) = guard.as_mut() else {
            return false;
        };
        for v in drafts.iter().filter(|v| v.original != v.value) {
            if let Err(e) = kjk
                .write_field(&v.field, &v.value)
                .with_context(|| v.title.clone())
            {
                self.error(e);
                return false;
            }
        }
        drop(drafts);
        self.kjk_drafts
            .borrow_mut()
            .iter_mut()
            .for_each(|d| d.original = d.value.clone());
        true
    }
    fn change_kjk(self: &Rc<Self>, op: impl FnOnce(&mut KjkSave) -> Result<()>) {
        if !self.apply_kjk() {
            return;
        }
        let result = {
            let mut guard = self.kjk.borrow_mut();
            let Some(kjk) = guard.as_mut() else { return };
            op(kjk)
        };
        match result {
            Ok(()) => {
                self.dirty();
                self.refresh()
            }
            Err(e) => self.error(e),
        }
    }
    fn change(self: &Rc<Self>, op: impl FnOnce(&mut Save, &Catalog) -> Result<()>) {
        if !self.apply() {
            return;
        }
        let result = {
            let mut s = self.save.borrow_mut();
            let Some(save) = s.as_mut() else { return };
            op(save, &self.cat.borrow())
        };
        match result {
            Ok(()) => {
                self.dirty();
                self.refresh()
            }
            Err(e) => self.error(e),
        }
    }
    fn commit(self: &Rc<Self>) {
        if !self.apply() {
            return;
        }
        let result = if self.kjk.borrow().is_some() {
            let mut guard = self.kjk.borrow_mut();
            let Some(kjk) = guard.as_mut() else { return };
            if !kjk.dirty() {
                self.save_btn.set_sensitive(false);
                self.status("No changes to save");
                return;
            }
            kjk.commit_copy()
        } else {
            let mut s = self.save.borrow_mut();
            let Some(save) = s.as_mut() else { return };
            if !save.dirty() {
                self.save_btn.set_sensitive(false);
                self.status("No changes to save");
                return;
            }
            save.commit_copy()
        };
        match result {
            Ok(p) => {
                let mut paths = vec![p.clone()];
                paths.extend(recent().into_iter().filter(|old| old != &p).take(7));
                let _ = fs::create_dir_all(data_dir());
                let _ = fs::write(
                    data_dir().join("recent"),
                    paths
                        .iter()
                        .map(|d| d.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                self.save_btn.set_sensitive(false);
                self.status(&format!("Saved modified copy to {}", p.display()));
                self.refresh()
            }
            Err(e) => self.error(e),
        }
    }
    fn navigate(self: &Rc<Self>, p: Page) {
        if self.apply() {
            self.offset.set(0);
            self.filter.take();
            self.page.set(p);
            self.refresh()
        }
    }
    fn navigate_kjk(self: &Rc<Self>, p: KjkPage) {
        if self.apply_kjk() {
            self.offset.set(0);
            self.filter.take();
            self.kjk_page.set(p);
            self.refresh()
        }
    }
    fn refresh(self: &Rc<Self>) {
        if self.kjk.borrow().is_some() {
            self.refresh_kjk();
            return;
        }
        let guard = self.save.borrow();
        let Some(save) = guard.as_ref() else { return };
        let d = &save.docs;
        let cat = self.cat.borrow();
        let page = self.page.get();
        let ui = self;
        clear(&self.rail);
        clear(&self.main);
        let info = root(d, Info).unwrap();
        self.rail.append(&label(
            &format!(
                "{}   ·   v{}",
                if save.tsl() { "KOTOR II" } else { "KOTOR" },
                env!("CARGO_PKG_VERSION")
            ),
            "eyebrow",
        ));
        let name = info.text("SAVEGAMENAME");
        self.rail.append(&label(
            if name.is_empty() { "Saved game" } else { &name },
            "slot",
        ));
        let nav = |p: Page, icon_name: &str| {
            let b = button("", act!(ui, ui.navigate(p)));
            let line = Panel::new(Horizontal, 12);
            line.append(&gtk::Image::from_icon_name(icon_name));
            let l = label(&p.title(d, &cat), "");
            l.set_max_width_chars(18);
            line.append(&l);
            b.set_child(Some(&line));
            if page == p
                || matches!((page,p),(Page::Character(a,_),Page::Character(b,_)) if a==b)
                || matches!((page, p), (Page::Area(_), Page::Area(_)))
            {
                b.add_css_class("current")
            }
            self.rail.append(&b)
        };
        nav(Page::Overview, "view-grid-symbolic");
        if d.contains_key(&Area)
            || root(d, Player).is_some_and(|p| p.get("XPosition").is_some())
        {
            nav(Page::Area(AreaTab::Doors), "mark-location-symbolic")
        }
        if d.contains_key(&Party) {
            nav(Page::PartyList, "system-users-symbolic");
            nav(Page::Journal, "view-list-symbolic")
        }
        if d.contains_key(&Inventory) {
            nav(Page::Bag, "folder-symbolic")
        }
        if d.contains_key(&Globals) {
            nav(Page::Variables, "preferences-system-symbolic")
        }
        self.rail.append(&label("CHARACTERS", "eyebrow"));
        for &part in d.keys().filter(|&p| matches!(p, Player | Npc(_) | Pc)) {
            nav(
                Page::Character(part, Tab::Stats),
                if part == Player {
                    "starred-symbolic"
                } else {
                    "avatar-default-symbolic"
                },
            )
        }
        let top = Panel::new(Horizontal, 8);
        let heading = label(&page.title(d, &cat), "title");
        heading.set_hexpand(true);
        top.append(&heading);
        if let Some(c) = page.add() {
            top.append(&button(c.caption(), act!(ui, ui.pick(Action::Add(c)))))
        }
        if let Page::Character(p, Tab::Training) = page {
            top.append(&button(
                "Add class",
                act!(ui, ui.pick(Action::Add(Collection::Classes(p)))),
            ));
        }
        if page == Page::Bag {
            top.append(&button("Import…", act!(ui, ui.choose(Folder::Import))))
        }
        self.main.append(&top);
        if page == Page::Overview {
            let area = [
                info.text("AREANAME"),
                info.text("LASTMODULE"),
                title(&save.path),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("   ·   ");
            self.main.append(&label(&area, "subtitle"));
            if let Some(pic) = screenshot_picture(&save.path, 224, 160) {
                pic.set_margin_top(4);
                pic.set_margin_bottom(4);
                self.main.append(&pic);
            }
            if !save.warnings.is_empty() {
                let l = label(&save.warnings.join(" · "), "warning");
                l.set_wrap(true);
                l.set_ellipsize(gtk::pango::EllipsizeMode::None);
                self.main.append(&l);
            }
        }
        if let Page::Area(tab) = page {
            let tabs = Panel::new(Horizontal, 0);
            tabs.add_css_class("linked");
            for (t, text) in [
                (AreaTab::Doors, "Position & doors"),
                (AreaTab::Placeables, "Placeables"),
                (AreaTab::Stores, "Stores"),
                (AreaTab::Creatures, "Creatures"),
            ] {
                let b = button(text, act!(ui, ui.navigate(Page::Area(t))));
                b.set_hexpand(true);
                if tab == t {
                    b.add_css_class("suggested-action")
                }
                tabs.append(&b)
            }
            self.main.append(&tabs)
        }
        if let Page::Character(p, tab) = page {
            let tabs = Panel::new(Horizontal, 0);
            tabs.add_css_class("linked");
            for (t, text) in [
                (Tab::Stats, "Profile"),
                (Tab::Skills, "Attributes & skills"),
                (Tab::Training, "Classes & feats"),
                (Tab::Gear, "Equipment"),
            ] {
                let b = button(text, act!(ui, ui.navigate(Page::Character(p, t))));
                b.set_hexpand(true);
                if tab == t {
                    b.add_css_class("suggested-action")
                }
                tabs.append(&b)
            }
            self.main.append(&tabs)
        }
        if matches!(
            page,
            Page::Area(_)
                | Page::Variables
                | Page::Bag
                | Page::Journal
                | Page::Character(_, Tab::Training)
        ) {
            let search = gtk::SearchEntry::new();
            search.set_placeholder_text(Some("Filter by name or ID"));
            search.set_text(&self.filter.borrow());
            let weak = Rc::downgrade(self);
            search.connect_search_changed(move |s| {
                if let Some(ui) = weak.upgrade() {
                    if s.root().is_some() && ui.apply() {
                        ui.filter.replace(s.text().to_lowercase());
                        ui.offset.set(0);
                        ui.render()
                    }
                }
            });
            self.main.append(&search)
        }
        let sc = scroll(&self.fields);
        sc.set_min_content_height(200);
        self.main.append(&sc);
        self.render()
    }
    fn render(self: &Rc<Self>) {
        if self.kjk.borrow().is_some() {
            self.render_kjk();
            return;
        }
        clear(&self.fields);
        self.drafts.borrow_mut().clear();
        let s = self.save.borrow();
        let Some(save) = s.as_ref() else { return };
        let cat = self.cat.borrow();
        let ui = self;
        let filter = self.filter.borrow();
        let rows = self
            .page
            .get()
            .rows(&save.docs, &cat)
            .into_iter()
            .filter(|r| {
                filter.is_empty()
                    || format!("{} {}", r.title, r.detail)
                        .to_lowercase()
                        .contains(&*filter)
            })
            .collect::<Vec<_>>();
        let count = rows.len();
        let off = self
            .offset
            .get()
            .min(count.saturating_sub(1) / PER_PAGE * PER_PAGE);
        self.offset.set(off);
        if count > PER_PAGE {
            let bar = Panel::new(Horizontal, 12);
            bar.set_margin_bottom(10);
            let counter = label(
                &format!("{}–{} of {count}", off + 1, (off + PER_PAGE).min(count)),
                "subtitle",
            );
            counter.set_hexpand(true);
            bar.append(&counter);
            for (ico, tip, to) in [
                (
                    "go-previous-symbolic",
                    "Previous",
                    off.saturating_sub(PER_PAGE),
                ),
                ("go-next-symbolic", "Next", off + PER_PAGE),
            ] {
                let b = icon(
                    ico,
                    tip,
                    act!(
                        ui,
                        if ui.apply() {
                            ui.offset.set(to);
                            ui.render()
                        }
                    ),
                );
                b.set_sensitive(to != off && to < count);
                bar.append(&b)
            }
            self.fields.append(&bar)
        }
        if count == 0 {
            self.fields.append(&label(
                if filter.is_empty() {
                    "No entries in this save."
                } else {
                    "No matching entries."
                },
                "subtitle",
            ));
            return;
        }
        let group = Panel::new(Vertical, 0);
        group.add_css_class("fields");
        self.fields.append(&group);
        for row in rows.into_iter().skip(off).take(PER_PAGE) {
            let line = Panel::new(Horizontal, 10);
            line.add_css_class("record");
            let desc = Panel::new(Vertical, 3);
            desc.set_hexpand(true);
            desc.set_valign(Align::Center);
            desc.append(&label(&row.title, ""));
            if !row.detail.is_empty() {
                desc.append(&label(&row.detail, "subtitle"))
            }
            desc.set_tooltip_text(Some(&format!("{}  {}", row.title, row.detail)));
            line.append(&desc);
            if let Some(f) = row.field {
                let Some(v) = f.read(&save.docs) else {
                    continue;
                };
                let wide = matches!(f, Field::Direct(_, "SAVEGAMENAME" | "FirstName"))
                    || matches!(&f, Field::Nested(_, "Door List", _, k) if k == "Conversation");
                let i = self.drafts.borrow().len();
                self.drafts.borrow_mut().push(Draft {
                    title: row.title,
                    field: f,
                    value: v.clone(),
                    original: v.clone(),
                });
                let weak = Rc::downgrade(self);
                let changed = move |s: String| {
                    if let Some(ui) = weak.upgrade() {
                        if let Some(d) = ui.drafts.borrow_mut().get_mut(i) {
                            d.value = s;
                            ui.dirty()
                        }
                    }
                };
                if row.toggle {
                    let switch = gtk::Switch::new();
                    switch.set_active(v != "0");
                    switch.set_valign(Align::Center);
                    switch.connect_active_notify(move |s| {
                        changed(u8::from(s.is_active()).to_string())
                    });
                    line.append(&switch)
                } else {
                    let e = gtk::Entry::new();
                    e.set_width_chars(if wide { 23 } else { 10 });
                    e.set_max_width_chars(if wide { 28 } else { 12 });
                    e.set_text(&v);
                    e.connect_changed(move |e| changed(e.text().to_string()));
                    if let Some(options) = cat.names.get(&row.table) {
                        let entry = e.clone();
                        let choices = options
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect::<Vec<_>>();
                        line.append(&icon(
                            "system-search-symbolic",
                            "Choose from game data",
                            act!(ui, {
                                let entry = entry.clone();
                                ui.picker("Choose value", choices.clone(), move |v| {
                                    entry.set_text(v)
                                })
                            }),
                        ))
                    }
                    line.append(&e)
                }
            }
            if let Some(a) = row.action {
                let b = match a {
                    Action::Remove(c, i) => icon(
                        "user-trash-symbolic",
                        "Remove",
                        act!(ui, ui.change(|s, _| c.remove(&mut s.docs, i))),
                    ),
                    Action::Replace(..) => button("Replace…", act!(ui, ui.pick(a.clone()))),
                    Action::Add(c) => button(c.caption(), act!(ui, ui.pick(a.clone()))),
                };
                line.append(&b)
            }
            group.append(&line)
        }
        if self.page.get() == Page::Overview {
            let line = Panel::new(Horizontal, 10);
            line.add_css_class("record");
            let desc = Panel::new(Vertical, 3);
            desc.set_hexpand(true);
            desc.set_valign(Align::Center);
            desc.append(&label("Nintendo Switch format (Aspyr zlib)", ""));
            desc.append(&label(
                "Compress save files for Switch · turn off for PC/Mac/Xbox",
                "subtitle",
            ));
            line.append(&desc);
            let switch = gtk::Switch::new();
            switch.set_active(save.compressed);
            switch.set_valign(Align::Center);
            let weak = Rc::downgrade(self);
            switch.connect_active_notify(move |sw| {
                if let Some(ui) = weak.upgrade() {
                    if let Some(s) = ui.save.borrow_mut().as_mut() {
                        s.compressed = sw.is_active();
                    }
                    ui.dirty();
                }
            });
            line.append(&switch);
            group.append(&line);
        }
    }
    fn refresh_kjk(self: &Rc<Self>) {
        let guard = self.kjk.borrow();
        let Some(kjk) = guard.as_ref() else { return };
        let page = self.kjk_page.get();
        let ui = self;
        clear(&self.rail);
        clear(&self.main);
        self.rail.append(&label(
            &format!(
                "{} [kjk]  ·  v{}",
                if kjk.tsl() { "KOTOR II" } else { "KOTOR" },
                env!("CARGO_PKG_VERSION")
            ),
            "eyebrow",
        ));
        let name = if kjk.meta.name.is_empty() {
            "Saved game"
        } else {
            &kjk.meta.name
        };
        self.rail.append(&label(name, "slot"));
        let nav = |p: KjkPage, icon_name: &str| {
            let b = button("", act!(ui, ui.navigate_kjk(p)));
            let line = Panel::new(Horizontal, 12);
            line.append(&gtk::Image::from_icon_name(icon_name));
            let l = label(&kjk.page_title(p), "");
            l.set_max_width_chars(18);
            line.append(&l);
            b.set_child(Some(&line));
            if page == p
                || matches!((page, p), (KjkPage::Character(a, _), KjkPage::Character(b, _)) if a == b)
            {
                b.add_css_class("current")
            }
            self.rail.append(&b)
        };
        nav(KjkPage::Overview, "view-grid-symbolic");
        nav(KjkPage::Journal, "view-list-symbolic");
        nav(KjkPage::Bag, "folder-symbolic");
        nav(KjkPage::Variables, "preferences-system-symbolic");
        let chars = kjk.characters();
        if !chars.is_empty() {
            self.rail.append(&label("CHARACTERS", "eyebrow"));
            for (i, ch) in chars.iter().enumerate() {
                nav(
                    KjkPage::Character(i, KjkTab::Profile),
                    if matches!(ch.who, kjk_edit::Who::Player(_)) {
                        "starred-symbolic"
                    } else {
                        "avatar-default-symbolic"
                    },
                )
            }
        }
        let top = Panel::new(Horizontal, 8);
        let heading = label(&kjk.page_title(page), "title");
        heading.set_hexpand(true);
        top.append(&heading);
        if page == KjkPage::Journal {
            top.append(&button(
                "Add quest",
                act!(ui, ui.pick_kjk(KjkAction::AddQuest)),
            ));
        }
        self.main.append(&top);
        if page == KjkPage::Overview {
            let area = [
                kjk.meta.area.clone(),
                kjk.meta.module.clone(),
                title(&kjk.path),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("   ·   ");
            self.main.append(&label(&area, "subtitle"));
            let warn = label(
                "Experimental kjk (.kjkv) support — largely untested. Use with caution and keep backups.",
                "warning",
            );
            warn.set_wrap(true);
            warn.set_ellipsize(gtk::pango::EllipsizeMode::None);
            self.main.append(&warn);
            if let Some(pic) = screenshot_picture(&kjk.path, 224, 160) {
                pic.set_margin_top(4);
                pic.set_margin_bottom(4);
                self.main.append(&pic);
            }
        }
        if let KjkPage::Character(ci, tab) = page {
            let tabs = Panel::new(Horizontal, 0);
            tabs.add_css_class("linked");
            for (t, text) in [
                (KjkTab::Profile, "Profile"),
                (KjkTab::Skills, "Attributes & skills"),
                (KjkTab::Training, "Feats & powers"),
            ] {
                let b = button(text, act!(ui, ui.navigate_kjk(KjkPage::Character(ci, t))));
                b.set_hexpand(true);
                if tab == t {
                    b.add_css_class("suggested-action")
                }
                tabs.append(&b)
            }
            self.main.append(&tabs);
        }
        if matches!(
            page,
            KjkPage::Variables
                | KjkPage::Bag
                | KjkPage::Journal
                | KjkPage::Character(_, KjkTab::Training)
        ) {
            let search = gtk::SearchEntry::new();
            search.set_placeholder_text(Some("Filter by name or ID"));
            search.set_text(&self.filter.borrow());
            let weak = Rc::downgrade(self);
            search.connect_search_changed(move |s| {
                if let Some(ui) = weak.upgrade() {
                    if s.root().is_some() && ui.apply_kjk() {
                        ui.filter.replace(s.text().to_lowercase());
                        ui.offset.set(0);
                        ui.render_kjk()
                    }
                }
            });
            self.main.append(&search);
        }
        let sc = scroll(&self.fields);
        sc.set_min_content_height(200);
        self.main.append(&sc);
        drop(guard);
        self.render_kjk()
    }
    fn render_kjk(self: &Rc<Self>) {
        clear(&self.fields);
        self.kjk_drafts.borrow_mut().clear();
        let guard = self.kjk.borrow();
        let Some(kjk) = guard.as_ref() else { return };
        let cat = self.cat.borrow();
        let ui = self;
        let filter = self.filter.borrow();
        let rows = kjk
            .rows(self.kjk_page.get(), &cat)
            .into_iter()
            .filter(|r| {
                filter.is_empty()
                    || format!("{} {}", r.title, r.detail)
                        .to_lowercase()
                        .contains(&*filter)
            })
            .collect::<Vec<_>>();
        let count = rows.len();
        let off = self
            .offset
            .get()
            .min(count.saturating_sub(1) / PER_PAGE * PER_PAGE);
        self.offset.set(off);
        if count > PER_PAGE {
            let bar = Panel::new(Horizontal, 12);
            bar.set_margin_bottom(10);
            let counter = label(
                &format!("{}–{} of {count}", off + 1, (off + PER_PAGE).min(count)),
                "subtitle",
            );
            counter.set_hexpand(true);
            bar.append(&counter);
            for (ico, tip, to) in [
                ("go-previous-symbolic", "Previous", off.saturating_sub(PER_PAGE)),
                ("go-next-symbolic", "Next", off + PER_PAGE),
            ] {
                let b = icon(
                    ico,
                    tip,
                    act!(
                        ui,
                        if ui.apply_kjk() {
                            ui.offset.set(to);
                            ui.render_kjk()
                        }
                    ),
                );
                b.set_sensitive(to != off && to < count);
                bar.append(&b)
            }
            self.fields.append(&bar)
        }
        if count == 0 {
            self.fields.append(&label(
                if filter.is_empty() {
                    "No entries in this save."
                } else {
                    "No matching entries."
                },
                "subtitle",
            ));
            return;
        }
        let group = Panel::new(Vertical, 0);
        group.add_css_class("fields");
        self.fields.append(&group);
        for row in rows.into_iter().skip(off).take(PER_PAGE) {
            let line = Panel::new(Horizontal, 10);
            line.add_css_class("record");
            let desc = Panel::new(Vertical, 3);
            desc.set_hexpand(true);
            desc.set_valign(Align::Center);
            desc.append(&label(&row.title, ""));
            if !row.detail.is_empty() {
                desc.append(&label(&row.detail, "subtitle"))
            }
            line.append(&desc);
            if let Some(f) = row.field {
                let Some(v) = kjk.read_field(&f) else {
                    continue;
                };
                let wide = matches!(f, KjkField::SaveName | KjkField::GlobalStr(_));
                let i = self.kjk_drafts.borrow().len();
                self.kjk_drafts.borrow_mut().push(KjkDraft {
                    title: row.title,
                    field: f,
                    value: v.clone(),
                    original: v.clone(),
                });
                let weak = Rc::downgrade(self);
                let changed = move |s: String| {
                    if let Some(ui) = weak.upgrade() {
                        if let Some(d) = ui.kjk_drafts.borrow_mut().get_mut(i) {
                            d.value = s;
                            ui.dirty()
                        }
                    }
                };
                if row.toggle {
                    let switch = gtk::Switch::new();
                    switch.set_active(v != "0");
                    switch.set_valign(Align::Center);
                    switch.connect_active_notify(move |s| {
                        changed(u8::from(s.is_active()).to_string())
                    });
                    line.append(&switch)
                } else {
                    let e = gtk::Entry::new();
                    e.set_width_chars(if wide { 23 } else { 10 });
                    e.set_max_width_chars(if wide { 28 } else { 12 });
                    e.set_text(&v);
                    e.connect_changed(move |e| changed(e.text().to_string()));
                    line.append(&e)
                }
            }
            if let Some(a) = row.action {
                let b = match a {
                    KjkAction::RemoveItem(id) => icon(
                        "user-trash-symbolic",
                        "Remove",
                        act!(ui, ui.change_kjk(|k| k.remove_item(id))),
                    ),
                    KjkAction::RemoveFeat(ci, feat) => icon(
                        "user-trash-symbolic",
                        "Remove feat",
                        act!(ui, ui.change_kjk(|k| k.remove_feat(ci, feat))),
                    ),
                    KjkAction::RemovePower(ci, row) => icon(
                        "user-trash-symbolic",
                        "Remove power",
                        act!(ui, ui.change_kjk(|k| k.remove_power(ci, row))),
                    ),
                    KjkAction::AddQuest => {
                        button("Add quest", act!(ui, ui.pick_kjk(KjkAction::AddQuest)))
                    }
                    KjkAction::AddFeat(ci) => {
                        button("Add feat", act!(ui, ui.pick_kjk(KjkAction::AddFeat(ci))))
                    }
                    KjkAction::AddPower(ci) => {
                        button("Add power", act!(ui, ui.pick_kjk(KjkAction::AddPower(ci))))
                    }
                };
                line.append(&b)
            }
            group.append(&line)
        }
    }
    fn pick_kjk(self: &Rc<Self>, action: KjkAction) {
        if !self.apply_kjk() {
            return;
        }
        let (title, table) = match &action {
            KjkAction::AddQuest => ("Add quest", "quests"),
            KjkAction::AddFeat(_) => ("Add feat", "feat"),
            KjkAction::AddPower(_) => ("Add power", "spells"),
            _ => return,
        };
        let options = self
            .cat
            .borrow()
            .names
            .get(table)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let weak = Rc::downgrade(self);
        self.picker(title, options, move |choice| {
            let Some(ui) = weak.upgrade() else { return };
            let choice = choice.to_string();
            let action = action.clone();
            ui.change_kjk(move |k| match action {
                KjkAction::AddQuest => k.add_quest(&choice),
                KjkAction::AddFeat(ci) => k.grant_feat(ci, &choice),
                KjkAction::AddPower(ci) => k.grant_power(ci, &choice),
                _ => Ok(()),
            })
        });
    }
    fn pick(self: &Rc<Self>, action: Action) {
        if !self.apply() {
            return;
        }
        let c = match action {
            Action::Add(c) | Action::Replace(c, _) => c,
            _ => return,
        };
        let cat = self.cat.borrow();
        let mut options = cat
            .names
            .get(c.table())
            .map(|m| {
                m.iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if matches!(c, Collection::Members) {
            if let Some(s) = self.save.borrow().as_ref() {
                if let Some(p) = root(&s.docs, Party) {
                    for (i, n) in p.list("PT_AVAIL_NPCS").iter().enumerate() {
                        if n.text("PT_NPC_AVAIL") == "1" {
                            options.push((i.to_string(), character(&s.docs, &cat, Npc(i))))
                        }
                    }
                }
            }
        }
        if let Action::Replace(collection, i) = action {
            if let Some(save) = self.save.borrow().as_ref() {
                if let Some(n) = collection.list(&save.docs).get(i) {
                    options.retain(|(key, _)| cat.fits(key, n.id));
                }
            }
        }
        if c.table() == "items" && options.is_empty() {
            self.error(anyhow::anyhow!(
                "Choose Game data… and select your game installation to load item templates."
            ));
            return;
        }
        let weak = Rc::downgrade(self);
        self.picker(c.caption(), options, move |id| {
            if let Some(ui) = weak.upgrade() {
                ui.change(|s, cat| {
                    let tsl = s.tsl();
                    match action {
                        Action::Add(c) => c.add(&mut s.docs, cat, id, tsl),
                        Action::Replace(c, i) => c.replace(&mut s.docs, i, cat, id, tsl),
                        _ => Ok(()),
                    }
                })
            }
        })
    }
    fn picker(
        &self,
        title: &str,
        mut options: Vec<(String, String)>,
        select: impl Fn(&str) + 'static,
    ) {
        let dlg = gtk::Dialog::builder()
            .transient_for(&self.window)
            .modal(true)
            .title(title)
            .default_width(440)
            .build();
        dlg.add_button("Cancel", ResponseType::Cancel);
        dlg.add_button("Apply", ResponseType::Accept);
        dlg.set_default_response(ResponseType::Accept);
        let content = dlg.content_area();
        content.add_css_class("panel");
        content.set_spacing(10);
        let entry = gtk::Entry::new();
        entry.set_activates_default(true);
        entry.set_placeholder_text(Some("ID or resource tag"));
        content.append(&entry);
        if options.is_empty() {
            content.append(&label(
                "Load Game data… to browse available IDs.",
                "subtitle",
            ))
        } else {
            options
                .sort_by_cached_key(|(k, v)| (v.to_lowercase(), k.parse::<usize>().unwrap_or(0)));
            let values: Vec<_> = options
                .iter()
                .map(|(k, v)| {
                    if v.is_empty() {
                        k.clone()
                    } else {
                        format!("{k}   {}", v.chars().take(58).collect::<String>())
                    }
                })
                .collect();
            let dd =
                gtk::DropDown::from_strings(&values.iter().map(String::as_str).collect::<Vec<_>>());
            dd.set_enable_search(true);
            dd.set_selected(gtk::INVALID_LIST_POSITION);
            let e = entry.clone();
            dd.connect_selected_notify(move |d| {
                if let Some((k, _)) = options.get(d.selected() as usize) {
                    e.set_text(k)
                }
            });
            content.append(&dd)
        }
        if title == "Replace equipment" {
            content.append(&label(
                "Choose an item compatible with this slot.",
                "subtitle",
            ))
        }
        dlg.connect_response(move |d, r| {
            d.close();
            if r == ResponseType::Accept {
                select(entry.text().as_str())
            }
        });
        dlg.present()
    }
}
fn credits_dialog(parent: &gtk::ApplicationWindow) -> gtk::Dialog {
    let dialog = gtk::Dialog::builder()
        .transient_for(parent)
        .modal(true)
        .title("Original KSE credits")
        .default_width(490)
        .build();
    let content = dialog.content_area();
    content.add_css_class("panel");
    content.set_spacing(12);
    content.append(&label("KotOR Savegame Editor", "title"));
    content.append(&label(
        &format!("KSE-Linux v{}", env!("CARGO_PKG_VERSION")),
        "subtitle",
    ));
    let intro = Label::new(Some("The original KSE 3.3.7a editor and its Perl libraries guided this independent Linux rewrite."));
    intro.set_wrap(true);
    intro.set_xalign(0.0);
    content.append(&intro);
    let contributors = Panel::new(Vertical, 0);
    contributors.add_css_class("fields");
    for (name, role) in [
        ("tk102", "Created KSE and its programming libraries."),
        (
            "Fair Strides",
            "Continued development and maintenance of KSE.",
        ),
        ("Darth333", "Added sound set editing."),
        ("Chev Chelios", "Created KPF to locate game installations."),
        (
            "Pazuzu156",
            "Redesigned KPF and created and hosted the original KSE updater and mirror.",
        ),
        (
            "nadrino",
            "Documented and implemented Aspyr/Switch zlib compression, screenshot previews, and current-area editing.",
        ),
    ] {
        let row = Panel::new(Vertical, 2);
        row.add_css_class("record");
        row.append(&label(name, "heading"));
        let detail = Label::new(Some(role));
        detail.set_xalign(0.0);
        detail.set_wrap(true);
        detail.add_css_class("subtitle");
        row.append(&detail);
        contributors.append(&row);
    }
    content.append(&contributors);
    let link = gtk::LinkButton::with_label(
        "https://www.nexusmods.com/kotor/mods/103",
        "View the original KSE on Nexus Mods",
    );
    link.set_halign(Align::Start);
    content.append(&link);
    dialog.add_button("Close", ResponseType::Close);
    dialog.connect_response(|d, _| d.close());
    dialog
}

// Keep update messages separate from the save status and never install automatically.
fn run_update(
    button: &Button,
    message: &Label,
    available: &Rc<Cell<bool>>,
    install: bool,
    manual: bool,
) {
    let busy = if install {
        "Downloading and installing update…"
    } else {
        "Checking GitHub for updates…"
    };
    button.set_sensitive(false);
    button.set_tooltip_text(Some(busy));
    if manual {
        message.set_text(busy);
        message.set_visible(true)
    }
    let button = button.clone();
    let message = message.clone();
    let available = available.clone();
    glib::spawn_future_local(async move {
        let result = gtk::gio::spawn_blocking(move || crate::update::run(install))
            .await
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Update worker stopped")));
        let mut installed = false;
        let mut has_update = false;
        let text = match result {
            Ok(crate::update::Status::Available(version)) => {
                has_update = true;
                format!("Update available: v{version} — click the update button to install.")
            }
            Ok(crate::update::Status::Installed(version)) => {
                installed = true;
                format!("Installed v{version}. Reopen the editor to use it.")
            }
            Ok(status) => status.to_string(),
            Err(err) => format!(
                "{} · {err:#}",
                if install {
                    "Update failed"
                } else {
                    "Update check failed"
                }
            ),
        };
        available.set(has_update);
        if has_update {
            button.add_css_class("suggested-action");
        } else {
            button.remove_css_class("suggested-action");
        }
        button.set_sensitive(!installed);
        button.set_tooltip_text(Some(&text));
        if manual || installed || has_update {
            message.set_text(&text);
            message.set_tooltip_text(Some(&text));
            message.set_visible(true);
        }
    });
}

pub fn run(path: Option<PathBuf>) {
    glib::set_application_name("KotOR Save Editor");
    let app = gtk::Application::builder()
        .application_id("io.github.kse_linux.Editor")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        let state = Ui::start(app, path.as_deref());
        let hold = RefCell::new(Some(state));
        app.connect_shutdown(move |_| {
            hold.take();
        });
    });
    app.run_with_args(&["kse-linux"]);
}

#[test]
#[ignore = "requires a display, run under xvfb-run"]
fn gtk_edit_and_save() {
    let temp = tempfile::tempdir().unwrap();
    let slot = temp.path().join("000001 - Test");
    crate::tests::fixture(&slot, true).unwrap();
    std::env::set_var("XDG_DATA_HOME", temp.path());
    glib::set_prgname(Some("kse-linux"));
    gtk::init().unwrap();
    glib::set_application_name("KotOR Save Editor");
    let app = gtk::Application::builder()
        .application_id("io.github.kse_linux.Test")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gtk::gio::Cancellable>).unwrap();
    let ui = Ui::start(&app, None);
    assert!(ui
        .window
        .title()
        .is_some_and(|t| t.contains(env!("CARGO_PKG_VERSION"))));
    fn snapshot(w: &impl IsA<gtk::Window>, name: &str) {
        let ctx = glib::MainContext::default();
        for _ in 0..16 {
            while ctx.pending() {
                ctx.iteration(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        if let Some(dir) = std::env::var_os("KSE_SCREENSHOTS") {
            let w = w.as_ref();
            let paint = gtk::WidgetPaintable::new(Some(w));
            let snap = gtk::Snapshot::new();
            paint.snapshot(&snap, w.width() as f64, w.height() as f64);
            let node = snap.to_node().unwrap();
            let texture = w.renderer().unwrap().render_texture(&node, None);
            texture
                .save_to_png(PathBuf::from(dir).join(format!("{name}.png")))
                .unwrap()
        }
    }
    snapshot(&ui.window, "home");
    let credits = credits_dialog(&ui.window);
    credits.present();
    snapshot(&credits, "credits");
    assert!(credits.is_visible());
    credits.response(ResponseType::Close);
    assert!(!credits.is_visible());
    ui.choose(Folder::Open);
    {
        let dialog = ui.chooser.borrow().as_ref().unwrap().clone();
        assert!(dialog.is_visible());
        dialog
            .set_current_folder(Some(&gtk::gio::File::for_path(&slot)))
            .unwrap();
        snapshot(&ui.window, "chooser");
        dialog.response(ResponseType::Accept);
    }
    assert!(ui.save.borrow().is_some());
    snapshot(&ui.window, "overview");
    let entry = ui
        .fields
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .last_child()
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    entry.set_text("GTK test");
    assert!(ui.pending());
    assert!(ui.save_btn.is_sensitive());
    for p in [
        Page::Area(AreaTab::Doors),
        Page::Area(AreaTab::Placeables),
        Page::Area(AreaTab::Stores),
        Page::Area(AreaTab::Creatures),
        Page::Journal,
        Page::Bag,
        Page::Variables,
        Page::PartyList,
        Page::Character(Npc(0), Tab::Skills),
        Page::Character(Player, Tab::Training),
        Page::Character(Player, Tab::Gear),
        Page::Character(Player, Tab::Stats),
    ] {
        ui.navigate(p);
        assert_eq!(
            ui.page
                .get()
                .title(&ui.save.borrow().as_ref().unwrap().docs, &ui.cat.borrow()),
            p.title(&ui.save.borrow().as_ref().unwrap().docs, &ui.cat.borrow())
        );
    }
    snapshot(&ui.window, "player");
    ui.navigate(Page::Variables);
    let switch = ui
        .fields
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .last_child()
        .unwrap()
        .downcast::<gtk::Switch>()
        .unwrap();
    switch.set_active(true);
    ui.save_btn.emit_clicked();
    // Original slot is preserved untouched; edits live in the new sibling copy.
    assert_eq!(slot_name(&slot), "The Enclave");
    assert_eq!(
        Field::Global(true, 0)
            .read(&Save::open(&slot).unwrap().docs)
            .as_deref(),
        Some("0")
    );
    let saved_copy = ui.save.borrow().as_ref().unwrap().path.clone();
    assert_ne!(saved_copy, slot);
    assert_eq!(slot_name(&saved_copy), "GTK test");
    assert_eq!(
        Field::Global(true, 0)
            .read(&Save::open(&saved_copy).unwrap().docs)
            .as_deref(),
        Some("1")
    );
    ui.reload.emit_clicked();
    assert!(matches!(ui.page.get(), Page::Overview));
    assert!(!ui.pending());
    ui.back.emit_clicked();
    assert!(ui.save.borrow().is_none());
    assert!(!ui.back.is_visible());
    ui.window.close();
}
