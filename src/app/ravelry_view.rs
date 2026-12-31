//! Looking through Ravelry without leaving the app.
use super::detail::Origin;
use super::importer::{Loaded, read_file};
use super::theme::{heading_family, pal};
use super::widgets::*;
use super::{Action, App, Page};
use crate::ravelry::{Client, Details, KEYS_PAGE, Key, Listing, Makes, Query, Results, Sort, new_pdf, picture};
use crate::ravelry_account::{Account, File, Found, REDIRECT, SignIn, Site};
use eframe::egui::{self, ColorImage, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

enum News {
    Connected(Key, Result<(), String>),
    Found(u64, Result<Results, String>),
    Opened(u64, Result<Details, String>),
    Photo(String, Option<ColorImage>),
    SignedIn(Result<Account, String>),
    /// The number says which "Get" the answer belongs to.
    Located(u64, Result<Found, String>),
    Downloaded(u64, Result<PathBuf, String>),
    Read(u64, PathBuf, Box<Loaded>),
}

/// How long to keep an eye on the Downloads folder.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
const TOPICS: [&str; 10] = ["Animals", "Flowers", "Christmas", "Halloween", "Geometric", "Hearts", "Stars", "Forest", "Celtic", "Baby"];

#[derive(Clone, PartialEq)]
enum Stage {
    Looking,
    Choose(Vec<File>),
    Downloading,
    /// Waiting for a PDF to land in the Downloads folder.
    Watching,
    Reading,
    /// Here, but no complete pattern came out of it.
    Unclear(PathBuf, String),
    Failed(String),
}

/// The pattern being fetched. It carries on while the person looks at other pages.
struct Get {
    number: u64,
    listing: Listing,
    /// Where a browser can get it.
    url: String,
    stage: Stage,
    note: &'static str,
    /// Set while watching: only files newer than this count.
    since: Option<SystemTime>,
    started: Instant,
    /// Seen a second ago with this size. A file that still grows is not finished.
    seen: Option<(PathBuf, u64)>,
}

pub struct State {
    pub site: Site,
    key: Option<Key>,
    pub user: String,
    pub password: String,
    pub query: Query,
    pub results: Option<Results>,
    trouble: Option<String>,
    /// Number of the latest question; older answers are ignored.
    asked: u64,
    waiting: bool,
    connecting: bool,
    pub open: Option<Listing>,
    pub details: Option<Details>,
    shown_photo: usize,
    photos: HashMap<String, Option<TextureHandle>>,
    loading: HashSet<String>,
    pub downloads: Option<PathBuf>,
    get: Option<Get>,
    gets: u64,
    account: Option<Arc<Mutex<Account>>>,
    /// Showing the page that sets up direct downloads.
    pub setup: bool,
    pub client_id: String,
    pub client_secret: String,
    signing: Option<Arc<AtomicBool>>,
    /// Ravelry's page for approving the sign-in.
    pub visit: Option<String>,
    refused: Option<String>,
    looked: Instant,
    news: (Sender<News>, Receiver<News>),
}
impl Default for State {
    fn default() -> Self {
        Self {
            site: Site::default(),
            key: Key::load(),
            user: String::new(),
            password: String::new(),
            query: Query::default(),
            results: None,
            trouble: None,
            asked: 0,
            waiting: false,
            connecting: false,
            open: None,
            details: None,
            shown_photo: 0,
            photos: HashMap::new(),
            loading: HashSet::new(),
            downloads: directories::UserDirs::new().and_then(|d| d.download_dir().map(Into::into)),
            get: None,
            gets: 0,
            account: Account::load(Site::default()).map(|a| Arc::new(Mutex::new(a))),
            setup: false,
            client_id: String::new(),
            client_secret: String::new(),
            signing: None,
            visit: None,
            refused: None,
            looked: Instant::now(),
            news: channel(),
        }
    }
}

impl State {
    pub fn connected(&self) -> bool {
        self.key.is_some()
    }
    pub fn busy(&self) -> bool {
        self.waiting || self.connecting || !self.loading.is_empty() || self.get.as_ref().is_some_and(|g| matches!(g.stage, Stage::Looking | Stage::Downloading | Stage::Reading))
    }
    pub fn direct(&self) -> bool {
        self.account.is_some()
    }
    fn client(&self) -> Option<Client> {
        self.key.clone().map(|key| Client { base: self.site.api.clone(), key })
    }
    fn send(&self, ctx: &egui::Context, work: impl FnOnce() -> News + Send + 'static) {
        let (tx, ctx) = (self.news.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    fn search(&mut self, ctx: &egui::Context, page: usize) {
        let Some(c) = self.client() else { return };
        self.asked += 1;
        (self.waiting, self.trouble, self.query.page) = (true, None, page);
        (self.open, self.details) = (None, None);
        let (n, q) = (self.asked, self.query.clone());
        self.send(ctx, move || News::Found(n, c.search(&q)));
    }

    fn look_at(&mut self, ctx: &egui::Context, l: Listing) {
        let Some(c) = self.client() else { return };
        self.asked += 1;
        (self.waiting, self.trouble, self.details, self.shown_photo) = (true, None, None, 0);
        let (n, id) = (self.asked, l.id);
        self.open = Some(l);
        self.send(ctx, move || News::Opened(n, c.details(id)));
    }

    fn start_get(&mut self, ctx: &egui::Context, listing: Listing, url: String, in_browser: bool) {
        self.gets += 1;
        let (number, id) = (self.gets, listing.id);
        let get = Get { number, listing, url, stage: Stage::Looking, note: "", since: None, started: Instant::now(), seen: None };
        self.get = Some(get);
        match self.account.clone().filter(|_| !in_browser) {
            Some(a) => self.send(ctx, move || News::Located(number, a.lock().unwrap_or_else(|e| e.into_inner()).find(id))),
            None => self.watch(ctx, ""),
        }
    }

    /// Open the browser and wait for the PDF to arrive in the Downloads folder.
    fn watch(&mut self, ctx: &egui::Context, note: &'static str) {
        let Some(g) = &mut self.get else { return };
        // A few seconds of slack, because file times can be rounded down.
        (g.stage, g.note, g.since, g.started) = (Stage::Watching, note, Some(SystemTime::now() - Duration::from_secs(2)), Instant::now());
        ctx.open_url(egui::OpenUrl::new_tab(&g.url));
    }

    fn fetch(&mut self, ctx: &egui::Context, f: File) {
        let (Some(a), Some(g)) = (self.account.clone(), &mut self.get) else { return };
        g.stage = Stage::Downloading;
        let (n, dir) = (g.number, self.downloads.clone().unwrap_or_else(std::env::temp_dir));
        self.send(ctx, move || News::Downloaded(n, a.lock().unwrap_or_else(|e| e.into_inner()).download(&f, &dir)));
    }

    fn read(&mut self, ctx: &egui::Context, path: PathBuf, o: crate::written::ReadOptions) {
        let Some(g) = &mut self.get else { return };
        g.stage = Stage::Reading;
        let n = g.number;
        self.send(ctx, move || {
            let r = read_file(&path, o);
            News::Read(n, path, Box::new(r))
        });
    }

    /// Look in the Downloads folder once a second. Gives a new PDF once it is complete.
    fn arrived(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        let g = self.get.as_mut()?;
        let since = g.since.filter(|_| g.stage != Stage::Reading)?;
        if g.started.elapsed() > PATIENCE {
            self.get = None;
            return None;
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        if self.looked.elapsed() < Duration::from_secs(1) {
            return None;
        }
        self.looked = Instant::now();
        let now = new_pdf(self.downloads.as_ref()?, since).and_then(|p| Some((p.metadata().ok()?.len(), p))).map(|(n, p)| (p, n));
        let done = now.is_some() && now == g.seen;
        g.seen = now;
        if !done {
            return None;
        }
        g.since = Some(SystemTime::now());
        g.seen.take().map(|s| s.0)
    }

    /// The photo if it is here. Otherwise it is fetched, a few at a time.
    fn photo(&mut self, ctx: &egui::Context, url: &str) -> Option<TextureHandle> {
        if let Some(t) = self.photos.get(url) {
            return t.clone();
        }
        if self.loading.len() < 6 && self.loading.insert(url.into()) {
            let u = url.to_string();
            self.send(ctx, move || {
                let i = picture(&u).ok().map(|i| ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()));
                News::Photo(u, i)
            });
        }
        None
    }
}

impl App {
    /// A PDF from Ravelry has been read. Good ones go straight into the person's patterns.
    fn ravelry_read(&mut self, path: PathBuf, r: Loaded) {
        let Some(g) = &mut self.ravelry.get else { return };
        let (l, here) = (g.listing.clone(), self.page == Page::Ravelry);
        let name: String = l.name.chars().take(60).collect();
        let errors = r.errors();
        match r.result.as_ref().and_then(|i| i.pattern.clone()) {
            Some(mut p) if errors == 0 => {
                self.ravelry.get = None;
                if let Some(old) = self.store.patterns.iter().find(|q| q.width == p.width && q.rows == p.rows).cloned() {
                    self.say(format!("{} is already in your patterns", old.name));
                    if here {
                        self.ask(Action::Open(Box::new(old), Origin::Saved));
                    }
                    return;
                }
                p.name = name;
                p.notes = format!("{}{}", if l.designer.is_empty() { String::new() } else { format!("Designed by {}. ", l.designer) }, l.web_page());
                let saved = self.store.save_pattern(p.clone());
                if self.check(saved).is_some() {
                    self.say(format!("{} is now in your patterns", p.name));
                    if here {
                        self.ask(Action::Open(Box::new(p), Origin::Saved));
                    }
                }
            }
            Some(_) if here => {
                self.ravelry.get = None;
                self.place_import(r, name);
                self.page = Page::Import;
                self.say("The PDF is here, but some rows need checking");
            }
            found => {
                let why = if found.is_some() { "Some of its rows need checking." } else { "No written rows or X chart could be read from it." };
                g.stage = Stage::Unclear(path, why.into());
                if !here {
                    self.error(format!("The PDF for {name} arrived but needs a look. Open Browse Ravelry to check it."));
                }
            }
        }
    }

    pub fn ravelry_news(&mut self, ctx: &egui::Context) {
        let o = self.import.o;
        if let Some(p) = self.ravelry.arrived(ctx) {
            self.ravelry.read(ctx, p, o);
        }
        while let Ok(n) = self.ravelry.news.1.try_recv() {
            let s = &mut self.ravelry;
            match n {
                News::Connected(key, r) => {
                    s.connecting = false;
                    match r.and_then(|()| key.save()) {
                        Ok(()) => {
                            s.key = Some(key);
                            s.trouble = None;
                            s.user.clear();
                            s.password.clear();
                        }
                        Err(e) => s.trouble = Some(e),
                    }
                }
                News::Found(n, r) if n == s.asked => {
                    s.waiting = false;
                    match r {
                        Ok(r) => s.results = Some(r),
                        Err(e) => s.trouble = Some(e),
                    }
                }
                News::Opened(n, r) if n == s.asked => {
                    s.waiting = false;
                    match r {
                        Ok(d) => s.details = Some(d),
                        Err(e) => s.trouble = Some(e),
                    }
                }
                News::Found(..) | News::Opened(..) => {}
                News::SignedIn(r) => {
                    (s.signing, s.visit) = (None, None);
                    match r {
                        Ok(a) => {
                            s.account = Some(Arc::new(Mutex::new(a)));
                            (s.setup, s.refused) = (false, None);
                            s.client_id.clear();
                            s.client_secret.clear();
                            self.say("Direct downloads are on");
                        }
                        Err(e) => s.refused = Some(e),
                    }
                }
                News::Located(n, r) => {
                    let Some(g) = s.get.as_mut().filter(|g| g.number == n) else { continue };
                    match r {
                        Ok(Found::Files(f)) if f.len() == 1 => s.fetch(ctx, f[0].clone()),
                        Ok(Found::Files(f)) => g.stage = Stage::Choose(f),
                        Ok(Found::NotOwned) => s.watch(ctx, "This one is for sale. Buy it in your browser, then press the button again and it comes straight in."),
                        Ok(Found::Elsewhere) => s.watch(ctx, "The designer keeps this one on another website, so it has to be saved from your browser."),
                        Err(e) => g.stage = Stage::Failed(e),
                    }
                }
                News::Downloaded(n, r) => {
                    let Some(g) = s.get.as_mut().filter(|g| g.number == n) else { continue };
                    match r {
                        Ok(p) => s.read(ctx, p, o),
                        Err(e) => g.stage = Stage::Failed(e),
                    }
                }
                News::Read(n, path, r) => {
                    if s.get.as_ref().is_some_and(|g| g.number == n) {
                        self.ravelry_read(path, *r);
                    }
                }
                News::Photo(url, img) => {
                    s.loading.remove(&url);
                    if s.photos.len() > 300 {
                        s.photos.clear();
                    }
                    let t = img.map(|i| texture(ctx, &url, i, true));
                    s.photos.insert(url, t);
                }
            }
        }
    }

    pub fn ravelry_page(&mut self, ui: &mut Ui) {
        if !self.ravelry.connected() {
            self.ravelry_connect(ui);
        } else if self.ravelry.setup {
            self.ravelry_direct(ui);
        } else if self.ravelry.open.is_some() {
            self.ravelry_details(ui);
        } else {
            self.ravelry_results(ui);
        }
    }

    fn ravelry_connect(&mut self, ui: &mut Ui) {
        ui.heading("Browse Ravelry");
        ui.label(RichText::new("Search Ravelry's patterns here, with photos and details. It needs a free key, which takes a few minutes to set up once.").weak());
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(680.0));
            let s = &mut self.ravelry;
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Get your key"));
                ui.label("1. Open Ravelry's developer page and sign in. The first time, it asks you to create a free Pro account. Choose Developer as its purpose.");
                ui.label("2. Create an app there. Any name will do, such as Mosaica.");
                ui.label("3. Add credentials to it and choose Basic Auth: read only. That kind can look at patterns but cannot change your account.");
                if ui.button("Open Ravelry's developer page").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(KEYS_PAGE));
                }
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Connect"));
                let e = ui.add(egui::TextEdit::singleline(&mut s.user).hint_text("User name of the key").desired_width(360.0));
                name(ui, &e, "Ravelry key user name");
                let e = ui.add(egui::TextEdit::singleline(&mut s.password).password(true).hint_text("Password of the key").desired_width(360.0));
                name(ui, &e, "Ravelry key password");
                let ready = !s.connecting && !s.user.trim().is_empty() && !s.password.trim().is_empty();
                ui.horizontal(|ui| {
                    if ui.add_enabled_ui(ready, |ui| primary(ui, "Connect")).inner.clicked() {
                        (s.connecting, s.trouble) = (true, None);
                        let key = Key { user: s.user.trim().into(), password: s.password.trim().into() };
                        let c = Client { base: s.site.api.clone(), key: key.clone() };
                        s.send(ui.ctx(), move || {
                            let r = c.search(&Query::default());
                            News::Connected(key, r.map(|_| ()))
                        });
                    }
                    if s.connecting {
                        ui.spinner();
                    }
                });
                if let Some(e) = &s.trouble {
                    ui.label(RichText::new(e).color(pal(ui).bad));
                }
                ui.label(RichText::new("Use the key's own user name and password, never your Ravelry sign-in. They are saved in a plain file on this computer, outside your shared pattern folder.").small().weak());
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Or search in your browser"));
                ui.horizontal(|ui| {
                    let e = ui.add(egui::TextEdit::singleline(&mut s.query.words).hint_text("Mosaic blankets").desired_width(260.0));
                    name(ui, &e, "Ravelry search words");
                    if ui.button("Search in browser").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(browser_search(&s.query)));
                    }
                    ui.checkbox(&mut s.query.free, "Free only");
                });
                ui.label(RichText::new("Download the pattern's PDF, then drop it on this window.").small().weak());
            });
        });
    }

    /// Setting up the sign-in that lets PDFs come in without a browser.
    fn ravelry_direct(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let (mut back, mut off) = (false, false);
        back |= ui.button("Back to results").clicked();
        ui.heading("Direct downloads");
        ui.label(RichText::new("Ravelry only hands PDFs to apps you have signed in to. After this one-time setup, free patterns on Ravelry and ones you have bought there come in with one press.").weak());
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(680.0));
            let s = &mut self.ravelry;
            if s.direct() {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(title("Direct downloads are on"));
                    ui.label("Getting a free pattern adds it to your Ravelry library, which is how Ravelry gives access to its PDF. PDFs are saved in your Downloads folder.");
                    off = ui.button("Turn off").on_hover_text("Removes the sign-in from this computer").clicked();
                });
                return;
            }
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Make a second key"));
                ui.label("1. Open Ravelry's developer page and add credentials of the kind OAuth 2.1. Your read only key cannot download files, so this is a separate one.");
                ui.label("2. Where it asks for a redirect or callback address, paste this exactly:");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(REDIRECT).monospace());
                    if ui.button("Copy address").clicked() {
                        ui.ctx().copy_text(REDIRECT.into());
                    }
                });
                if ui.button("Open Ravelry's developer page").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(KEYS_PAGE));
                }
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Sign in"));
                let e = ui.add(egui::TextEdit::singleline(&mut s.client_id).hint_text("Client ID").desired_width(360.0));
                name(ui, &e, "Ravelry client ID");
                let e = ui.add(egui::TextEdit::singleline(&mut s.client_secret).password(true).hint_text("Client secret").desired_width(360.0));
                name(ui, &e, "Ravelry client secret");
                if let Some(stop) = s.signing.clone() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Approve Mosaica in your browser");
                        if ui.button("Stop").clicked() {
                            stop.store(true, Ordering::Relaxed);
                        }
                    });
                } else {
                    let ready = !s.client_id.trim().is_empty() && !s.client_secret.trim().is_empty();
                    if ui.add_enabled_ui(ready, |ui| primary(ui, "Sign in with Ravelry")).inner.clicked() {
                        s.refused = None;
                        match SignIn::start(s.site.clone(), s.client_id.trim(), s.client_secret.trim()) {
                            Ok(i) => {
                                let stop = Arc::new(AtomicBool::new(false));
                                (s.signing, s.visit) = (Some(stop.clone()), Some(i.visit.clone()));
                                ctx.open_url(egui::OpenUrl::new_tab(&i.visit));
                                s.send(&ctx, move || News::SignedIn(i.finish(Duration::from_secs(300), &stop)));
                            }
                            Err(e) => s.refused = Some(e),
                        }
                    }
                }
                if let Some(e) = &s.refused {
                    ui.label(RichText::new(e).color(pal(ui).bad));
                }
                ui.label(RichText::new("Your Ravelry password is only ever typed on Ravelry's own page. The key and sign-in are saved in a plain file on this computer, outside your shared pattern folder.").small().weak());
            });
        });
        if off {
            let r = Account::forget();
            if self.check(r).is_some() {
                self.ravelry.account = None;
            }
        }
        if back {
            if let Some(stop) = &self.ravelry.signing {
                stop.store(true, Ordering::Relaxed);
            }
            (self.ravelry.setup, self.ravelry.refused) = (false, None);
        }
    }

    fn ravelry_results(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let (mut forget, direct) = (false, self.ravelry.direct());
        ui.horizontal(|ui| {
            ui.heading("Browse Ravelry");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                forget = ui.button("Disconnect").on_hover_text("Removes the key and any sign-in from this computer").clicked();
                if ui.button(if direct { "Direct downloads: on" } else { "Turn on direct downloads" }).on_hover_text("Bring PDFs in without going through your browser").clicked() {
                    self.ravelry.setup = true;
                }
            });
        });
        let s = &mut self.ravelry;
        let mut go = (s.results.is_none() && !s.waiting && s.trouble.is_none()).then_some(1);
        ui.horizontal_wrapped(|ui| {
            let e = ui.add(egui::TextEdit::singleline(&mut s.query.words).hint_text("Search, or leave empty to see all").desired_width(260.0));
            name(ui, &e, "Ravelry search words");
            let enter = e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Search").clicked() || enter {
                go = Some(1);
            }
            let q = &mut s.query;
            let before = (q.makes, q.mosaic, q.overlay, q.free, q.hosted, q.sort);
            combo(ui, "Project", 130.0, q.makes.label(), |ui| {
                for k in Makes::ALL {
                    ui.selectable_value(&mut q.makes, k, k.label());
                }
            });
            combo(ui, "Sort by", 140.0, q.sort.label(), |ui| {
                for k in Sort::ALL {
                    ui.selectable_value(&mut q.sort, k, k.label());
                }
            });
            ui.toggle_value(&mut q.mosaic, "Mosaic only").on_hover_text("Only patterns marked as mosaic on Ravelry");
            ui.toggle_value(&mut q.overlay, "Says overlay").on_hover_text("Only patterns that mention overlay. Some overlay patterns do not say so and will be hidden.");
            ui.toggle_value(&mut q.free, "Free only");
            ui.toggle_value(&mut q.hosted, "PDF on Ravelry").on_hover_text("Leaves out patterns that are kept on other websites");
            if before != (q.makes, q.mosaic, q.overlay, q.free, q.hosted, q.sort) {
                go = Some(1);
            }
            if s.waiting {
                ui.spinner();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Ideas").weak());
            for t in TOPICS {
                let on = s.query.words.trim().eq_ignore_ascii_case(t);
                if ui.selectable_label(on, t).clicked() {
                    // Pressing it again goes back to everything.
                    s.query.words = if on { String::new() } else { t.into() };
                    go = Some(1);
                }
            }
        });
        if let Some(e) = s.trouble.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(e).color(pal(ui).bad));
                if ui.button("Try again").clicked() {
                    go = Some(s.query.page);
                }
            });
        }
        let mut open = None;
        if let Some(r) = s.results.clone() {
            if r.patterns.is_empty() {
                empty(ui, "Nothing found", "Try fewer words, or switch off some of the filters.");
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} patterns", r.total)).weak());
                    if r.pages > 1 {
                        if ui.add_enabled(r.page > 1 && !s.waiting, egui::Button::new("Previous page")).clicked() {
                            go = Some(r.page - 1);
                        }
                        ui.label(format!("Page {} of {}", r.page, r.pages));
                        if ui.add_enabled(r.page < r.pages && !s.waiting, egui::Button::new("Next page")).clicked() {
                            go = Some(r.page + 1);
                        }
                    }
                    ui.label(RichText::new("Photos and patterns belong to their designers.").small().weak());
                });
                let (gap, ch) = (14.0, 300.0);
                let room = ui.available_width() - 18.0;
                let cols = (((room + gap) / (220.0 + gap)) as usize).max(1);
                let cw = ((room + gap) / cols as f32 - gap).floor();
                egui::ScrollArea::vertical().id_salt(("ravelry", s.asked)).auto_shrink([false, false]).show_rows(ui, ch, r.patterns.len().div_ceil(cols), |ui, range| {
                    ui.spacing_mut().item_spacing = vec2(gap, 8.0);
                    for row in range {
                        ui.horizontal(|ui| {
                            for l in r.patterns.iter().skip(row * cols).take(cols) {
                                if s.listing_card(ui, l, vec2(cw, ch)) {
                                    open = Some(l.clone());
                                }
                            }
                        });
                    }
                });
            }
        }
        if let Some(l) = open {
            s.look_at(&ctx, l);
        } else if let Some(page) = go {
            s.search(&ctx, page);
        }
        if forget {
            let r = Key::forget().and_then(|()| Account::forget());
            if self.check(r).is_some() {
                let s = &mut self.ravelry;
                (s.key, s.results, s.trouble, s.waiting) = (None, None, None, false);
                (s.account, s.get) = (None, None);
                s.asked += 1;
            }
        }
    }

    fn ravelry_details(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let s = &mut self.ravelry;
        let Some(l) = s.open.clone() else { return };
        let (mut back, mut again, mut import) = (false, false, None);
        let direct = s.direct();
        ui.horizontal(|ui| {
            back = ui.button("Back to results").clicked();
            if s.waiting {
                ui.spinner();
            }
        });
        ui.heading(&l.name);
        if !l.designer.is_empty() {
            ui.label(format!("by {}", l.designer));
        }
        if let Some(e) = &s.trouble {
            ui.label(RichText::new(e).color(pal(ui).bad));
            again = ui.button("Try again").clicked();
        }
        let d = s.details.clone();
        let photos: Vec<String> = d.as_ref().map(|d| d.photos.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| l.photo.iter().cloned().collect());
        side_panel(ui, "ravelry-side", true, 340.0, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                let get = d.as_ref().and_then(|d| d.get.clone()).unwrap_or_else(|| l.web_page());
                let mine = s.get.as_ref().filter(|g| g.listing.id == l.id).map(|g| (g.stage.clone(), g.note));
                let busy = matches!(mine, Some((Stage::Looking | Stage::Downloading | Stage::Reading, _)));
                let hint = match (direct, l.free) {
                    (true, true) => "Adds it to your Ravelry library and brings the PDF in here",
                    (true, false) => "Brings the PDF in here if you own it. Otherwise its shop page opens in your browser.",
                    _ => "Opens in your browser",
                };
                let mut in_browser = false;
                let pressed = ui.add_enabled_ui(!busy, |ui| primary(ui, if l.free { "Get the pattern" } else { "Buy or get the pattern" })).inner.on_hover_text(hint).clicked();
                if ui.button("Open its Ravelry page").clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(l.web_page()));
                }
                let working = |ui: &mut Ui, t: &str| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t);
                    });
                };
                let mut chosen = None;
                match &mine {
                    None => {}
                    Some((Stage::Looking, _)) => working(ui, "Asking Ravelry for the PDF"),
                    Some((Stage::Downloading, _)) => working(ui, "Downloading"),
                    Some((Stage::Reading, _)) => working(ui, "Reading the pattern"),
                    Some((Stage::Watching, note)) => {
                        working(ui, "Waiting for your download");
                        if !note.is_empty() {
                            ui.label(*note);
                        }
                        ui.label(RichText::new("Save the PDF to your Downloads folder and it is imported by itself. Mosaica looks for new PDFs there for 30 minutes.").small().weak());
                    }
                    Some((Stage::Choose(files), _)) => {
                        card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(title("Which file?"));
                        for f in files {
                            if ui.button(&f.name).clicked() {
                                chosen = Some(f.clone());
                            }
                        }
                        });
                    }
                    Some((Stage::Unclear(p, why), _)) => {
                        card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(title("Your download is here"));
                        ui.add(egui::Label::new(p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())).truncate());
                        ui.label(why);
                        if ui.button("Check it").clicked() {
                            import = Some(p.clone());
                        }
                        if s.get.as_ref().is_some_and(|g| g.since.is_some()) {
                            ui.label(RichText::new("Not the right file? Mosaica is still looking for new PDFs in your Downloads folder.").small().weak());
                        }
                        });
                    }
                    Some((Stage::Failed(e), _)) => {
                        ui.label(RichText::new(e).color(pal(ui).bad));
                        in_browser = ui.button("Get it in the browser instead").clicked();
                    }
                }
                if pressed || in_browser {
                    s.start_get(&ctx, l.clone(), get, in_browser);
                } else if let Some(f) = chosen {
                    s.fetch(&ctx, f);
                }
                ui.label(RichText::new("Mosaica can import written rows, and charts drawn with an X in each tall stitch. Scanned charts cannot be read.").small().weak());
                ui.add_space(6.0);
                if let Some(d) = &d {
                    egui::Grid::new("ravelry-facts").num_columns(2).spacing([14.0, 5.0]).show(ui, |ui| {
                        for (k, v) in &d.facts {
                            ui.label(RichText::new(*k).weak());
                            ui.add(egui::Label::new(v).wrap());
                            ui.end_row();
                        }
                    });
                    if !d.notes.is_empty() {
                        ui.add_space(6.0);
                        ui.label(title("Designer's notes"));
                        ui.label(&d.notes);
                    }
                }
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            if photos.is_empty() {
                empty(ui, "No photo", "The designer has not added one.");
                return;
            }
            if photos.len() > 1 {
                ui.horizontal(|ui| {
                    if ui.button("Previous photo").clicked() {
                        s.shown_photo = (s.shown_photo + photos.len() - 1) % photos.len();
                    }
                    ui.label(format!("{} of {}", s.shown_photo.min(photos.len() - 1) + 1, photos.len()));
                    if ui.button("Next photo").clicked() {
                        s.shown_photo = (s.shown_photo + 1) % photos.len();
                    }
                });
            }
            let space = ui.available_size() - vec2(12.0, 4.0);
            let url = &photos[s.shown_photo.min(photos.len() - 1)];
            match s.photo(&ctx, url).or_else(|| l.photo.as_ref().filter(|_| s.shown_photo == 0).and_then(|u| s.photo(&ctx, u))) {
                Some(t) => {
                    let z = t.resolution_vec2();
                    // Small photos are not blown up into a blur.
                    fit_image(ui, &t, z.x / z.y, space.min(z * 1.6).max(vec2(80.0, 80.0)), Sense::hover());
                }
                None if s.photos.contains_key(url) => empty(ui, "This photo could not be loaded", "It may still show on the Ravelry page."),
                None => {
                    ui.centered_and_justified(|ui| ui.spinner());
                }
            }
        });
        if back {
            (s.open, s.details, s.trouble, s.waiting) = (None, None, None, false);
            // Ignore an answer that is still on its way.
            s.asked += 1;
        } else if again {
            s.look_at(&ctx, l);
        }
        if let Some(p) = import {
            self.ravelry.get = None;
            self.page = Page::Import;
            self.load_import(&p);
        }
    }
}

impl State {
    fn listing_card(&mut self, ui: &mut Ui, l: &Listing, size: egui::Vec2) -> bool {
        let c = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let edge = if resp.hovered() || resp.has_focus() { Stroke::new(2.0, c.accent) } else { Stroke::new(1.0, c.line) };
        ui.painter().rect(rect, 8, c.card, edge, StrokeKind::Inside);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut inner;
        ui.spacing_mut().item_spacing.y = 3.0;
        let space = vec2(size.x - 20.0, 212.0);
        match l.photo.as_ref().and_then(|u| self.photo(ui.ctx(), u)) {
            Some(t) => {
                let z = t.resolution_vec2();
                fit_image(ui, &t, z.x / z.y, space, Sense::hover());
            }
            None => {
                let (r, _) = ui.allocate_exact_size(space, Sense::hover());
                ui.painter().rect_filled(r, 6, c.soft);
                if l.photo.is_none() {
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "No photo", egui::FontId::proportional(14.0), c.muted);
                }
            }
        }
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(&l.name).family(heading_family())).truncate().selectable(false));
        ui.add(egui::Label::new(RichText::new(&l.designer).small().weak()).truncate().selectable(false));
        ui.add(egui::Label::new(RichText::new(if l.free { "Free" } else { "Paid" }).small().color(if l.free { c.accent } else { c.warm })).selectable(false));
        resp.clicked()
    }
}

/// Ravelry's own search page, for anyone without a key.
fn browser_search(q: &Query) -> String {
    format!("https://www.ravelry.com/patterns/search#{}", q.terms())
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_words_cannot_change_the_address() {
        assert_eq!(super::browser_search(&super::Query { words: "no\u{eb}l  & #x".into(), free: true, ..Default::default() }), "https://www.ravelry.com/patterns/search#craft=crochet&query=no%C3%ABl%20%26%20%23x&pa=mosaic&pc=blanket&availability=free&sort=popularity");
    }
}
