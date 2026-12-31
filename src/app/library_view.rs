use super::detail::Origin;
use super::theme::pal;
use super::widgets::*;
use super::{Action, App, Page};
use crate::library::{DESIGNS, THEMES, generate};
use crate::pattern::{Kind, Pattern, now};
use eframe::egui::{self, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Newest,
    Name,
}

pub struct State {
    pub search: String,
    pub theme: Option<String>,
    pub kind: Option<Kind>,
    pub sort: Sort,
    pub favourites: bool,
    pub mine: bool,
    /// Baby blankets, throws and anything of your own that wide.
    pub blankets: bool,
    /// Built-in charts are worked out on first sight and kept.
    built: HashMap<(usize, u8), Pattern>,
    /// Time spent on them this frame.
    spent: std::time::Duration,
}
impl Default for State {
    fn default() -> Self {
        Self { search: String::new(), theme: None, kind: None, sort: Sort::Newest, favourites: false, mine: false, blankets: false, built: HashMap::new(), spent: Default::default() }
    }
}

enum Entry {
    BuiltIn(usize, Kind),
    Catalog(usize),
    Mine(usize),
}

impl App {
    pub fn library_page(&mut self, ui: &mut Ui) {
        self.library.spent = Default::default();
        ui.horizontal(|ui| {
            ui.heading("Pattern library");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary(ui, "Surprise me").on_hover_text("Generate a brand-new geometric design").clicked() {
                    let kind = self.library.kind.filter(|k| *k != Kind::Custom).unwrap_or(Kind::Baby);
                    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(now() as u64, |d| d.as_nanos() as u64);
                    self.ask(Action::Open(Box::new(generate(seed, kind)), Origin::New));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let s = &mut self.library;
            ui.add(egui::TextEdit::singleline(&mut s.search).hint_text("Search").desired_width(170.0));
            let theme = s.theme.clone().unwrap_or("All themes".into());
            combo(ui, "Theme", 140.0, &theme, |ui| {
                ui.selectable_value(&mut s.theme, None, "All themes");
                let extra: std::collections::BTreeSet<&str> = self.store.catalog.iter().map(|p| p.theme.as_str()).filter(|t| !THEMES.contains(t)).collect();
                for t in THEMES.into_iter().chain(extra).chain(["My designs", "Imported"]) {
                    ui.selectable_value(&mut s.theme, Some(t.into()), t);
                }
            });
            if ui.toggle_value(&mut s.blankets, "Blankets").on_hover_text("Baby blankets, throws and other big pieces").clicked() {
                s.kind = None;
            }
            combo(ui, "Size", 130.0, s.kind.map_or("All sizes", Kind::label), |ui| {
                ui.selectable_value(&mut s.kind, None, "All sizes");
                for k in Kind::ALL {
                    ui.selectable_value(&mut s.kind, Some(k), k.label());
                }
            });
            combo(ui, "Sort by", 120.0, if s.sort == Sort::Newest { "Newest first" } else { "By name" }, |ui| {
                ui.selectable_value(&mut s.sort, Sort::Newest, "Newest first");
                ui.selectable_value(&mut s.sort, Sort::Name, "By name");
            });
            ui.toggle_value(&mut s.favourites, "Favorites");
            ui.toggle_value(&mut s.mine, "Only mine");
            if s.kind.is_some() {
                s.blankets = false;
            }
            if ui.button("Blankets on Ravelry").on_hover_text("Thousands more, from Ravelry's designers").clicked() {
                self.ask(Action::Go(Page::Ravelry));
            }
        });
        ui.add_space(6.0);

        let s = &self.library;
        let needle = s.search.trim().to_lowercase();
        let hit = |name: &str, theme: &str| needle.is_empty() || name.to_lowercase().contains(&needle) || theme.to_lowercase().contains(&needle);
        let in_theme = |t: &str| s.theme.as_deref().is_none_or(|w| w == t);
        let big = |p: &Pattern| !s.blankets || matches!(p.kind, Kind::Baby | Kind::Throw) || p.kind == Kind::Custom && p.width >= 100;
        let mut list: Vec<(i64, String, Entry)> = vec![];
        for (i, p) in self.store.patterns.iter().enumerate() {
            if hit(&p.name, &p.theme) && in_theme(&p.theme) && s.kind.is_none_or(|k| k == p.kind) && big(p) && (!s.favourites || self.store.favourites.contains(&p.id)) {
                list.push((p.created, p.name.clone(), Entry::Mine(i)));
            }
        }
        if !s.mine {
            for (i, p) in self.store.catalog.iter().enumerate() {
                if hit(&p.name, &p.theme) && in_theme(&p.theme) && s.kind.is_none_or(|k| k == p.kind) && big(p) && (!s.favourites || self.store.favourites.contains(&p.id)) {
                    list.push((p.created, p.name.clone(), Entry::Catalog(i)));
                }
            }
            for (i, d) in DESIGNS.iter().enumerate() {
                let kind = match s.kind {
                    None if s.blankets => match [Kind::Throw, Kind::Baby].into_iter().find(|k| d.kinds.contains(k)) {
                        Some(k) => k,
                        None => continue,
                    },
                    None => d.kinds[0],
                    Some(k) if d.kinds.contains(&k) => k,
                    Some(_) => continue,
                };
                if hit(d.name, d.theme) && in_theme(d.theme) && (!s.favourites || self.store.favourites.contains(d.key)) {
                    list.push((-(i as i64), d.name.into(), Entry::BuiltIn(i, kind)));
                }
            }
        }
        match s.sort {
            Sort::Newest => list.sort_by_key(|e| std::cmp::Reverse(e.0)),
            Sort::Name => list.sort_by_key(|e| e.1.to_lowercase()),
        }
        if list.is_empty() {
            empty(ui, "No patterns match", "Clear the search or filters to see everything.");
            return;
        }

        let (gap, ch) = (14.0, 372.0);
        let room = ui.available_width() - 18.0;
        let cols = (((room + gap) / (236.0 + gap)) as usize).max(1);
        let cw = ((room + gap) / cols as f32 - gap).floor();
        let rows = list.len().div_ceil(cols);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ch, rows, |ui, range| {
            ui.spacing_mut().item_spacing = vec2(gap, 8.0);
            for r in range {
                ui.horizontal(|ui| {
                    for (_, _, e) in list.iter().skip(r * cols).take(cols) {
                        self.library_card(ui, e, vec2(cw, ch));
                    }
                });
            }
        });
    }

    fn library_card(&mut self, ui: &mut Ui, e: &Entry, size: egui::Vec2) {
        let (p, fav_key, origin) = match *e {
            Entry::BuiltIn(i, kind) => {
                // Working out a big chart takes a moment, so a page of them is spread over frames.
                if !self.library.built.contains_key(&(i, kind as u8)) {
                    if self.library.spent > std::time::Duration::from_millis(12) {
                        ui.allocate_exact_size(size, Sense::hover());
                        ui.ctx().request_repaint();
                        return;
                    }
                    let t = std::time::Instant::now();
                    self.library.built.insert((i, kind as u8), DESIGNS[i].pattern(kind));
                    self.library.spent += t.elapsed();
                }
                (self.library.built[&(i, kind as u8)].clone(), DESIGNS[i].key.to_string(), Origin::BuiltIn(i))
            }
            Entry::Catalog(i) => {
                let p = self.store.catalog[i].clone();
                let id = p.id.clone();
                (p, id, Origin::Catalog)
            }
            Entry::Mine(i) => {
                let p = self.store.patterns[i].clone();
                let id = p.id.clone();
                (p, id, Origin::Saved)
            }
        };
        let tex = self.thumb(ui.ctx(), &p.id, &p);
        let c = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &p.name));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let edge = if resp.hovered() || resp.has_focus() { Stroke::new(2.0, c.accent) } else { Stroke::new(1.0, c.line) };
        ui.painter().rect(rect, 8, c.card, edge, StrokeKind::Inside);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut inner;
        ui.spacing_mut().item_spacing.y = 3.0;
        fit_image(ui, &tex, aspect(&p), vec2(size.x - 20.0, 284.0), Sense::hover());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(vec2(size.x - 60.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(size.x - 60.0);
                ui.add(egui::Label::new(RichText::new(&p.name).family(super::theme::heading_family())).truncate().selectable(false));
            });
            let on = self.store.favourites.contains(&fav_key);
            let heart = RichText::new(if on { "♥" } else { "♡" }).size(18.0).color(if on { c.warm } else { c.muted });
            let b = ui.add(egui::Button::new(heart).frame(false).min_size(vec2(26.0, 24.0))).on_hover_text(if on { "Remove from favorites" } else { "Add to favorites" });
            if b.clicked() {
                let r = self.store.toggle_favourite(&fav_key);
                self.check(r);
            }
        });
        ui.label(RichText::new(format!("{}, {}", p.theme, p.kind.label().to_lowercase())).small().weak());
        if resp.clicked() {
            self.ask(Action::Open(Box::new(p), origin));
        }
    }
}
