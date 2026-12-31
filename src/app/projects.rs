use super::theme::pal;
use super::widgets::*;
use super::{Action, App, Page};
use crate::project::clock;
use eframe::egui::{self, RichText, Sense, TextureHandle, Ui, vec2};
use std::collections::HashMap;

#[derive(Default)]
pub struct State {
    pub finished: bool,
    delete: Option<String>,
    photos: HashMap<String, Option<TextureHandle>>,
}

impl App {
    /// A stored photo as a texture, or None if it is missing.
    pub fn photo(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        if let Some(t) = self.projects.photos.get(name) {
            return t.clone();
        }
        let t = self.store.photo(name).and_then(|p| crate::convert::load(&p).ok()).map(|i| {
            let i = image::DynamicImage::ImageRgba8(i).thumbnail(700, 700).to_rgba8();
            texture(ctx, name, egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()), true)
        });
        self.projects.photos.insert(name.into(), t.clone());
        t
    }

    pub fn add_photos(&mut self, id: &str) {
        let Some(files) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"]).pick_files() else { return };
        for f in files {
            let r = self.store.add_photo(&f);
            if let Some(name) = self.check(r) {
                if let Some(p) = self.project(id) {
                    p.photos.push(name);
                }
                self.touch_project(id);
            }
        }
    }

    pub fn projects_page(&mut self, ui: &mut Ui) {
        ui.heading("My projects");
        let (open, done): (Vec<_>, Vec<_>) = self.store.projects.iter().map(|p| (p.updated, p.id.clone(), p.finished.is_some())).partition(|p| !p.2);
        ui.horizontal(|ui| {
            tab(ui, &mut self.projects.finished, false, &format!("In progress ({})", open.len()));
            tab(ui, &mut self.projects.finished, true, &format!("Finished ({})", done.len()));
        });
        ui.add_space(6.0);
        let mut list = if self.projects.finished { done } else { open };
        list.sort_by_key(|p| std::cmp::Reverse(p.0));
        if list.is_empty() {
            if self.projects.finished {
                empty(ui, "No finished projects yet", "Finished blankets move here, with room for photos.");
            } else {
                empty(ui, "No projects yet", "Open any pattern and choose Start this project.");
                ui.vertical_centered(|ui| {
                    if primary(ui, "Browse patterns").clicked() {
                        self.ask(Action::Go(Page::Library));
                    }
                });
            }
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (_, id, _) in list {
                ui.push_id(&id, |ui| self.project_card(ui, &id));
                ui.add_space(4.0);
            }
        });
        if let Some(id) = self.projects.delete.clone() {
            let name = self.project(&id).map_or(String::new(), |p| p.name.clone());
            let m = egui::Modal::new(egui::Id::unique("delete-project")).show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                ui.label(title(&format!("Delete \"{name}\"?")));
                ui.label("Its progress moves to the trash folder inside your Mosaica folder. The pattern itself is not affected.");
                ui.horizontal(|ui| {
                    if ui.button("Delete project").clicked() {
                        return Some(true);
                    }
                    ui.button("Keep it").clicked().then_some(false)
                })
                .inner
            });
            if m.inner == Some(true) {
                self.flush();
                let r = self.store.delete_project(&id);
                if self.check(r).is_some() {
                    self.say("Moved to the trash folder.");
                }
            }
            if m.should_close() || m.inner.is_some() {
                self.projects.delete = None;
            }
        }
    }

    fn project_card(&mut self, ui: &mut Ui, id: &str) {
        let Some(j) = self.project(id).cloned() else { return };
        let thumb = self.thumb(ui.ctx(), &format!("project-{id}"), &j.pattern);
        let photo = j.photos.first().and_then(|n| self.photo(ui.ctx(), n));
        card(ui, |ui| {
            ui.set_width(ui.available_width() - 14.0);
            ui.horizontal_top(|ui| {
                match photo {
                    Some(t) => {
                        let a = t.resolution_vec2();
                        fit_image(ui, &t, a.x / a.y, vec2(130.0, 130.0), Sense::hover());
                    }
                    None => {
                        fit_image(ui, &thumb, aspect(&j.pattern), vec2(130.0, 130.0), Sense::hover());
                    }
                }
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(title(&j.name));
                    ui.label(RichText::new(format!("{} of {} rows, {} worked", j.rows_done(), j.rows(), clock(j.seconds))).weak());
                    progress_bar(ui, j.progress(), 300.0);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if j.finished.is_none() {
                            if primary(ui, if j.rows_done() == 0 && j.stitch == 0 { "Start" } else { "Continue" }).clicked() {
                                self.ask(Action::Follow(id.into()));
                            }
                        } else {
                            if ui.button("Add photos").clicked() {
                                self.add_photos(id);
                            }
                            if ui.button("Make it again").clicked() {
                                self.ask(Action::Start(Box::new(j.pattern.clone())));
                            }
                            if ui.button("Move back to in progress").clicked() {
                                if let Some(p) = self.project(id) {
                                    p.finished = None;
                                }
                                self.touch_project(id);
                            }
                        }
                        if ui.button("Delete").clicked() {
                            self.projects.delete = Some(id.into());
                        }
                    });
                    if j.finished.is_some() && !j.notes.is_empty() {
                        ui.label(RichText::new(&j.notes).color(pal(ui).muted));
                    }
                });
            });
            if j.finished.is_some() && j.photos.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for n in j.photos.iter().skip(1) {
                        if let Some(t) = self.photo(ui.ctx(), n) {
                            let a = t.resolution_vec2();
                            fit_image(ui, &t, a.x / a.y, vec2(90.0, 90.0), Sense::hover());
                        }
                    }
                });
            }
        });
    }
}
