//! The desktop interface.
mod catalog_view;
mod create;
mod detail;
mod follow;
mod importer;
mod learn;
mod library_view;
mod projects;
mod ravelry_view;
mod settings_view;
pub mod theme;
pub mod widgets;

use crate::pattern::Pattern;
use crate::project::Project;
use crate::store::{Look, Settings, Store, default_data_dir, read_json, settings_path, write_json};
use eframe::egui::{self, RichText, TextureHandle, Ui};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use theme::pal;
use widgets::{chart_pixels, texture};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Library,
    Detail,
    Catalog,
    Ravelry,
    Create,
    Import,
    Projects,
    Follow,
    Learn,
    Settings,
}

struct Toast {
    text: String,
    bad: bool,
    until: Instant,
}

/// Things a page asks for that must wait until it has finished drawing.
pub enum Action {
    Open(Box<Pattern>, detail::Origin),
    Start(Box<Pattern>),
    Follow(String),
    Go(Page),
}

pub struct App {
    pub page: Page,
    pub settings: Settings,
    pub store: Store,
    toasts: Vec<Toast>,
    actions: Vec<Action>,
    thumbs: HashMap<String, TextureHandle>,
    pub library: library_view::State,
    pub detail: Option<detail::State>,
    pub catalog: catalog_view::State,
    pub ravelry: ravelry_view::State,
    pub create: create::State,
    pub import: importer::State,
    pub projects: projects::State,
    pub follow: Option<follow::State>,
    pub learn: learn::State,
    unsaved: Option<(String, Instant)>,
    last_check: Instant,
    was_focused: bool,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        theme::install(ctx);
        let path = settings_path();
        let (settings, trouble) = match read_json::<Settings>(&path) {
            Ok(s) => (s, None),
            Err(e) if path.exists() => (Settings::default(), Some(format!("Your settings file could not be read, so defaults are in use: {e}"))),
            Err(_) => (Settings::default(), None),
        };
        let root = settings.data_dir.clone().unwrap_or_else(default_data_dir);
        let store = Store::open(root);
        let mut app = Self {
            page: Page::Library,
            create: create::State::new(&settings),
            settings,
            store,
            toasts: vec![],
            actions: vec![],
            thumbs: HashMap::new(),
            library: Default::default(),
            detail: None,
            catalog: Default::default(),
            ravelry: Default::default(),
            import: Default::default(),
            projects: Default::default(),
            follow: None,
            learn: Default::default(),
            unsaved: None,
            last_check: Instant::now(),
            was_focused: true,
        };
        if let Some(t) = trouble {
            app.error(t);
        }
        app.report_unreadable();
        app.apply_look(ctx);
        if app.settings.check_sources {
            app.check_catalogs(ctx, false);
        }
        app
    }

    fn report_unreadable(&mut self) {
        if !self.store.unreadable.is_empty() {
            let n = self.store.unreadable.len();
            self.error(format!("{n} file(s) could not be opened and were left as they are. First: {}", self.store.unreadable[0]));
        }
    }

    pub fn apply_look(&self, ctx: &egui::Context) {
        ctx.set_theme(match self.settings.look {
            Look::System => egui::ThemePreference::System,
            Look::Light => egui::ThemePreference::Light,
            Look::Dark => egui::ThemePreference::Dark,
        });
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), bad: false, until: Instant::now() + Duration::from_secs(4) });
    }
    pub fn error(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), bad: true, until: Instant::now() + Duration::from_secs(12) });
    }
    /// Show an error if there was one. True on success.
    pub fn check<T>(&mut self, r: Result<T, String>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.error(e);
                None
            }
        }
    }

    pub fn save_settings(&mut self) {
        let r = write_json(&settings_path(), &self.settings);
        self.check(r);
    }

    /// Small chart picture, cached by pattern and colours.
    pub fn thumb(&mut self, ctx: &egui::Context, key: &str, p: &Pattern) -> TextureHandle {
        if let Some(t) = self.thumbs.get(key) {
            return t.clone();
        }
        if self.thumbs.len() > 400 {
            self.thumbs.clear();
        }
        let scale = (600 / p.width.max(p.height())).clamp(1, 6);
        let t = texture(ctx, key, chart_pixels(p, scale), true);
        self.thumbs.insert(key.into(), t.clone());
        t
    }
    pub fn forget_thumb(&mut self, key: &str) {
        self.thumbs.remove(key);
    }

    pub fn project(&mut self, id: &str) -> Option<&mut Project> {
        self.store.projects.iter_mut().find(|p| p.id == id)
    }

    /// Note a change; it is written shortly afterwards.
    pub fn touch_project(&mut self, id: &str) {
        if self.unsaved.as_ref().is_some_and(|(u, _)| u != id) {
            self.flush();
        }
        self.unsaved.get_or_insert_with(|| (id.to_string(), Instant::now()));
    }

    pub fn flush(&mut self) {
        if let Some((id, _)) = self.unsaved.take() {
            let r = self.store.save_project(&id);
            match r {
                Ok(Some(copy)) => self.say(format!("This project was also changed on another computer. That version was kept as \"{copy}\".")),
                Ok(None) => {}
                Err(e) => self.error(e),
            }
        }
    }

    pub fn ask(&mut self, a: Action) {
        self.actions.push(a);
    }

    fn act(&mut self) {
        for a in std::mem::take(&mut self.actions) {
            match a {
                Action::Open(p, origin) => {
                    self.detail = Some(detail::State::new(*p, origin));
                    self.page = Page::Detail;
                }
                Action::Start(p) => {
                    let j = Project::new(*p);
                    let id = j.id.clone();
                    self.store.projects.push(j);
                    let r = self.store.save_project(&id);
                    if self.check(r).is_some() {
                        self.follow = Some(follow::State::new(id));
                        self.page = Page::Follow;
                    } else {
                        self.store.projects.retain(|p| p.id != id);
                    }
                }
                Action::Follow(id) => {
                    self.follow = Some(follow::State::new(id));
                    self.page = Page::Follow;
                }
                Action::Go(p) => self.page = p,
            }
        }
    }

    pub fn open_data_dir(&mut self, dir: std::path::PathBuf) {
        self.flush();
        self.store = Store::open(dir);
        self.thumbs.clear();
        self.follow = None;
        self.report_unreadable();
    }

    fn sync(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let came_back = focused && !self.was_focused;
        self.was_focused = focused;
        if self.unsaved.is_none() && (came_back || self.last_check.elapsed() > Duration::from_secs(20)) {
            self.last_check = Instant::now();
            if self.store.changed_outside() {
                self.store.reload();
                self.thumbs.clear();
                if let Some(f) = &mut self.follow {
                    f.refresh();
                }
                self.report_unreadable();
            }
        }
        if self.unsaved.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(2)) {
            self.flush();
        }
        if self.unsaved.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn nav(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            // The mark: a tiny mosaic chart.
            for (i, on) in [1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 1, 0, 1, 1, 0, 1].iter().enumerate() {
                let b = egui::Rect::from_min_size(r.min + egui::vec2((i % 4) as f32 * 7.5, (i / 4) as f32 * 7.5), egui::vec2(7.0, 7.0));
                ui.painter().rect_filled(b, 1, if *on == 1 { c.accent } else { c.warm });
            }
            ui.label(RichText::new("Mosaica").size(22.0).family(theme::heading_family()));
        });
        ui.add_space(18.0);
        let mut go = None;
        for (page, text) in [
            (Page::Library, "Pattern library"),
            (Page::Catalog, "Get more patterns"),
            (Page::Ravelry, "Browse Ravelry"),
            (Page::Create, "Create from image"),
            (Page::Import, "Import a pattern"),
            (Page::Projects, "My projects"),
            (Page::Learn, "Learn"),
            (Page::Settings, "Settings"),
        ] {
            let here = match self.page {
                Page::Detail => page == Page::Library,
                Page::Follow => page == Page::Projects,
                p => p == page,
            };
            let text = RichText::new(text).size(16.0);
            let text = if here { text.family(theme::heading_family()).color(c.accent) } else { text };
            let b = egui::Button::selectable(here, text).min_size(egui::vec2(ui.available_width(), 38.0));
            if ui.add(b).clicked() {
                go = Some(page);
            }
        }
        if let Some(p) = go {
            self.page = p;
        }
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| t.until > Instant::now());
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        let mut close = None;
        egui::Area::new(egui::Id::unique("toasts")).anchor(egui::Align2::RIGHT_BOTTOM, [-18.0, -18.0]).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.set_max_width(420.0);
            for (i, t) in self.toasts.iter().enumerate().rev().take(4) {
                let c = pal(ui);
                egui::Frame::new().fill(c.card).stroke(egui::Stroke::new(1.5, if t.bad { c.bad } else { c.accent })).corner_radius(8).inner_margin(12).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width(320.0);
                            ui.label(&t.text);
                        });
                        if ui.small_button("Close").clicked() {
                            close = Some(i);
                        }
                    });
                });
            }
        });
        if let Some(i) = close {
            self.toasts.remove(i);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.sync(&ctx);
        self.catalog_news();
        self.ravelry_news(&ctx);
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            self.drop_file(f.path());
        }
        let c = pal(ui);
        egui::Panel::left("nav").resizable(false).exact_size(206.0).frame(egui::Frame::new().fill(c.side).inner_margin(12)).show(ui, |ui| self.nav(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(c.bg).inner_margin(egui::Margin::symmetric(22, 16))).show(ui, |ui| match self.page {
            Page::Library => self.library_page(ui),
            Page::Detail => self.detail_page(ui),
            Page::Catalog => self.catalog_page(ui),
            Page::Ravelry => self.ravelry_page(ui),
            Page::Create => self.create_page(ui),
            Page::Import => self.import_page(ui),
            Page::Projects => self.projects_page(ui),
            Page::Follow => self.follow_page(ui),
            Page::Learn => self.learn_page(ui),
            Page::Settings => self.settings_page(ui),
        });
        if self.page != Page::Follow {
            self.flush();
        }
        self.act();
        self.toasts(&ctx);
    }

    fn on_exit(&mut self) {
        self.flush();
    }
}

impl App {
    /// Files dropped on the window go to whichever tool understands them.
    pub fn drop_file(&mut self, path: &std::path::Path) {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "pdf" | "txt") {
            self.page = Page::Import;
            self.load_import(path);
        } else if ext == "json" {
            self.load_pattern_file(path);
        } else {
            self.page = Page::Create;
            self.load_image(path);
        }
    }
}

impl Page {
    /// Number of illustrated lessons; the page after the last is the stitch glossary.
    pub fn lessons() -> usize {
        learn::State::lessons()
    }
}
