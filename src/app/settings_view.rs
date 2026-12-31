use super::App;
use super::widgets::*;
use crate::store::{Look, default_data_dir};
use crate::written::Terms;
use crate::yarn::YarnWeight;
use eframe::egui::{self, RichText, Ui};

impl App {
    pub fn settings_page(&mut self, ui: &mut Ui) {
        ui.heading("Settings");
        let before = self.settings.clone();
        let mut folder = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(620.0);
            let s = &mut self.settings;
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Reading patterns"));
                ui.horizontal(|ui| {
                    ui.label("I crochet");
                    ui.selectable_value(&mut s.left_handed, false, "right-handed");
                    ui.selectable_value(&mut s.left_handed, true, "left-handed");
                });
                ui.horizontal(|ui| {
                    ui.label("Stitch names");
                    ui.selectable_value(&mut s.terms, Terms::Us, "US");
                    ui.selectable_value(&mut s.terms, Terms::Uk, "UK");
                });
                ui.horizontal(|ui| {
                    ui.label("Measurements");
                    ui.selectable_value(&mut s.metric, false, "inches and yards");
                    ui.selectable_value(&mut s.metric, true, "centimeters and meters");
                });
                ui.horizontal(|ui| {
                    ui.label("Usual yarn");
                    combo(ui, "Usual yarn", 210.0, s.weight.label(), |ui| {
                        for w in YarnWeight::ALL {
                            ui.selectable_value(&mut s.weight, w, w.label());
                        }
                    });
                });
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("While you crochet"));
                ui.checkbox(&mut s.ring, "Scroll wheel and scrolling rings move through stitches");
                ui.label(RichText::new("Works with Bluetooth rings and page turners that act as a mouse wheel, arrow keys or Page Up and Page Down. Pair the ring in Windows Bluetooth settings first.").small().weak());
                ui.horizontal(|ui| {
                    ui.label("Each step moves");
                    ui.selectable_value(&mut s.ring_single, false, "one group");
                    ui.selectable_value(&mut s.ring_single, true, "one stitch");
                });
                ui.checkbox(&mut s.timer, "Track my time automatically");
                ui.add_enabled(s.timer, egui::Slider::new(&mut s.idle_minutes, 1..=60).text("minutes without input before pausing"));
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Appearance"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut s.look, Look::System, "Match Windows");
                    ui.selectable_value(&mut s.look, Look::Light, "Light");
                    ui.selectable_value(&mut s.look, Look::Dark, "Dark");
                });
            });
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Where your work is kept"));
                ui.label(self.store.root.display().to_string());
                ui.label(RichText::new("To share projects between computers, choose a folder inside OneDrive, Dropbox or Google Drive on each one. Existing work is not moved; copy the old folder's contents first.").small().weak());
                ui.horizontal(|ui| {
                    if ui.button("Choose folder").clicked() {
                        folder = rfd::FileDialog::new().set_directory(&self.store.root).pick_folder().map(Some);
                    }
                    if self.settings.data_dir.is_some() && ui.button("Use default folder").clicked() {
                        folder = Some(None);
                    }
                });
            });
        });
        if let Some(f) = folder {
            self.settings.data_dir = f.clone();
            self.open_data_dir(f.unwrap_or_else(default_data_dir));
        }
        if before != self.settings {
            if before.look != self.settings.look {
                self.apply_look(ui.ctx());
            }
            if before.weight != self.settings.weight {
                self.create.o.weight = self.settings.weight;
                self.create.o.gauge = self.settings.weight.gauge();
            }
            self.save_settings();
        }
    }
}
