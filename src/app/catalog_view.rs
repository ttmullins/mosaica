//! Getting more patterns: online catalogs, folders and single pattern files.
use super::detail::Origin;
use super::theme::pal;
use super::widgets::*;
use super::{Action, App};
use crate::catalog::{self, Report};
use crate::pattern::new_id;
use eframe::egui::{self, RichText, Ui};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Default)]
pub struct State {
    pub address: String,
    job: Option<Receiver<(String, Result<Report, String>)>>,
    /// What happened last time, by source.
    pub results: HashMap<String, Result<Report, String>>,
    /// Started by the person rather than on opening, so say how it went.
    asked: bool,
}
impl State {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn summary(r: &Report) -> String {
    let mut s = plural(r.total, "pattern");
    for (n, what) in [(r.added, "new"), (r.updated, "updated"), (r.removed, "removed")] {
        if n > 0 {
            s += &format!(", {n} {what}");
        }
    }
    s
}

impl App {
    pub fn check_catalogs(&mut self, ctx: &egui::Context, asked: bool) {
        if self.catalog.busy() || self.settings.sources.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let (sources, root, ctx) = (self.settings.sources.clone(), self.store.root.clone(), ctx.clone());
        self.catalog.job = Some(rx);
        self.catalog.asked = asked;
        self.catalog.results.clear();
        std::thread::spawn(move || {
            for s in sources {
                let r = catalog::sync(&s, &root);
                if tx.send((s, r)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            drop(tx);
            ctx.request_repaint();
        });
    }

    /// Collect finished work from the background.
    pub fn catalog_news(&mut self) {
        let Some(rx) = &self.catalog.job else { return };
        loop {
            match rx.try_recv() {
                Ok((s, r)) => {
                    self.catalog.results.insert(s, r);
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        self.catalog.job = None;
        let good = || self.catalog.results.values().flatten();
        let (fresh, changed) = (good().map(|r| r.added).sum::<usize>(), good().map(|r| r.added + r.updated + r.removed).sum::<usize>());
        let bad = self.catalog.results.values().filter(|r| r.is_err()).count();
        if changed > 0 {
            // A project being worked on may not have reached the disk yet.
            self.flush();
            self.store.reload();
            self.thumbs.clear();
        }
        if fresh > 0 {
            self.say(format!("{} added to your library.", plural(fresh, "new pattern")));
        } else if bad > 0 && self.catalog.asked {
            self.error(format!("{} could not be checked. The patterns you already have still work.", plural(bad, "catalog")));
        } else if self.catalog.asked {
            self.say("Your catalogs are up to date.");
        }
    }

    fn add_source(&mut self, ctx: &egui::Context, source: String) -> bool {
        let source = source.trim().to_string();
        let r = catalog::check_source(&source);
        if self.check(r).is_none() {
            return false;
        }
        if self.settings.sources.contains(&source) {
            self.error("That catalog is already on the list.");
            return false;
        }
        self.settings.sources.push(source);
        self.save_settings();
        self.check_catalogs(ctx, true);
        true
    }

    pub fn load_pattern_file(&mut self, path: &std::path::Path) {
        let r = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| catalog::parse(&b));
        if let Some(mut p) = self.check(r) {
            p.id = new_id();
            self.ask(Action::Open(Box::new(p), Origin::New));
        }
    }

    pub fn catalog_page(&mut self, ui: &mut Ui) {
        ui.heading("Get more patterns");
        ui.label(RichText::new("New patterns appear in your library without installing a new version, and stay available offline.").weak());
        ui.add_space(6.0);
        let busy = self.catalog.busy();
        let (mut add, mut remove) = (None, None);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(title("Your catalogs"));
                    if busy {
                        ui.spinner();
                        ui.label("Checking");
                    }
                });
                if self.settings.sources.is_empty() {
                    ui.label("None yet. Add a web address or a folder below.");
                }
                let c = pal(ui);
                for s in &self.settings.sources {
                    ui.separator();
                    let result = self.catalog.results.get(s);
                    let name = result.and_then(|r| r.as_ref().ok()).map(|r| r.name.as_str()).filter(|n| !n.is_empty());
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy, egui::Button::new("Remove")).on_hover_text("Also removes its patterns from the library. Patterns you saved and projects you started stay.").clicked() {
                            remove = Some(s.clone());
                        }
                        ui.vertical(|ui| {
                            if let Some(n) = name {
                                ui.label(RichText::new(n).family(super::theme::heading_family()));
                            }
                            ui.add(egui::Label::new(s).truncate());
                            match result {
                                None => {}
                                Some(Ok(r)) => {
                                    ui.label(RichText::new(summary(r)).small().weak());
                                    for f in r.failed.iter().take(5) {
                                        ui.label(RichText::new(format!("Skipped {f}")).small().color(c.bad));
                                    }
                                    if r.failed.len() > 5 {
                                        ui.label(RichText::new(format!("and {} more", r.failed.len() - 5)).small().color(c.bad));
                                    }
                                }
                                Some(Err(e)) => {
                                    ui.label(RichText::new(e).small().color(c.bad));
                                }
                            }
                        });
                    });
                }
                if !self.settings.sources.is_empty() {
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy, egui::Button::new("Check now")).clicked() {
                            self.check_catalogs(ui.ctx(), true);
                        }
                        if ui.checkbox(&mut self.settings.check_sources, "Check when Mosaica opens").changed() {
                            self.save_settings();
                        }
                    });
                }
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Add a catalog"));
                ui.horizontal(|ui| {
                    let e = ui.add(egui::TextEdit::singleline(&mut self.catalog.address).hint_text("https:// address or GitHub repository").desired_width(ui.available_width() - 190.0));
                    name(ui, &e, "Catalog address");
                    let enter = e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.add_enabled(!busy && !self.catalog.address.trim().is_empty(), egui::Button::new("Add")).clicked() || enter) && !busy {
                        add = Some(self.catalog.address.clone());
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Choose folder")).clicked() {
                        add = rfd::FileDialog::new().pick_folder().map(|d| d.display().to_string());
                    }
                });
                ui.label(RichText::new("A folder can be shared through OneDrive, Dropbox or Google Drive. Only add catalogs from people you trust to share patterns they have the right to share.").small().weak());
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Open one pattern"));
                ui.label("Someone sent you a Mosaica pattern file? Open it here, or drop it on the window.");
                if ui.button("Open pattern file").clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("Mosaica pattern", &["json"]).pick_file()
                {
                    self.load_pattern_file(&p);
                }
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Make your own catalog"));
                ui.label("Open any pattern, choose Export, then Add to a catalog folder. Put that folder in a shared drive, or upload it to a public GitHub repository, and add its address on each computer.");
            });
        });
        if let Some(s) = add
            && self.add_source(ui.ctx(), s)
        {
            self.catalog.address.clear();
        }
        if let Some(s) = remove {
            let r = catalog::remove(&s, &self.store.root);
            if self.check(r).is_some() {
                self.settings.sources.retain(|x| *x != s);
                self.catalog.results.remove(&s);
                self.save_settings();
                self.flush();
                self.store.reload();
                self.thumbs.clear();
            }
        }
    }
}
