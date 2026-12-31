//! Picture in, workable chart out.
use super::detail::Origin;
use super::theme::pal;
use super::widgets::*;
use super::{Action, App};
use crate::convert::{self, Converted, Options, Style, extract_colours, match_yarns};
use crate::pattern::Yarn;
use crate::store::Settings;
use crate::yarn::YarnWeight;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use image::RgbaImage;
use std::sync::{Arc, mpsc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Fabric,
    Chart,
    Picture,
}

pub struct State {
    pub o: Options,
    pub name: String,
    pub img: Option<Arc<RgbaImage>>,
    pub tab: Tab,
    pub result: Option<Converted>,
    /// Options the shown (or running) result was made from.
    made_with: Option<Options>,
    job: Option<mpsc::Receiver<(Converted, Option<Vec<Yarn>>)>>,
    /// How many yarns the next conversion should pick from the picture.
    matching: Option<usize>,
    pic: Option<TextureHandle>,
    fabric: Option<TextureHandle>,
    view: ChartView,
    picked: Vec<Yarn>,
    /// The last yarns the app chose for many-yarn pictures, and whether that was for Photographic.
    chosen: (Vec<Yarn>, bool),
    two: Vec<Yarn>,
    corner: Option<usize>,
}

impl State {
    pub fn new(s: &Settings) -> Self {
        let o = Options { weight: s.weight, gauge: s.weight.gauge(), ..Default::default() };
        Self {
            two: o.yarns.clone(),
            o,
            name: String::new(),
            img: None,
            tab: Tab::Fabric,
            result: None,
            made_with: None,
            job: None,
            matching: None,
            pic: None,
            fabric: None,
            view: ChartView::default(),
            picked: vec![],
            chosen: (vec![], false),
            corner: None,
        }
    }

    /// Start or collect background conversions. Always ends on the latest options.
    fn work(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok((c, yarns)) => {
                    // Yarns changed by hand in the meantime win; the loop below then runs again.
                    if let (Some(y), Some(made)) = (yarns, &mut self.made_with)
                        && made.yarns == self.o.yarns
                        && made.bands == self.o.bands
                    {
                        if made.bands {
                            self.chosen = (y.clone(), made.style == Style::Photo);
                        }
                        made.yarns = y.clone();
                        self.o.yarns = y;
                    }
                    self.result = Some(c);
                    self.view.invalidate();
                    self.fabric = None;
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.job = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let Some(img) = &self.img else { return };
        // Yarns nobody has touched follow the style, because Photographic mixes them differently.
        let photo = self.o.style == Style::Photo;
        if self.o.bands && self.o.yarns == self.chosen.0 && self.chosen.1 != photo {
            self.matching.get_or_insert(5);
        }
        if self.job.is_none() && (self.matching.is_some() || self.made_with.as_ref() != Some(&self.o)) {
            let (tx, rx) = mpsc::channel();
            let (img, mut o, ctx) = (img.clone(), self.o.clone(), ctx.clone());
            let matching = self.matching.take();
            self.made_with = Some(o.clone());
            self.job = Some(rx);
            std::thread::spawn(move || {
                let yarns = matching.map(|n| match_yarns(&img, &o, n)).filter(|y| y.len() >= 2);
                if let Some(y) = &yarns {
                    o.yarns = y.clone();
                }
                let _ = tx.send((convert::convert(&img, &o, "New design"), yarns));
                ctx.request_repaint();
            });
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
}

impl App {
    pub fn load_image(&mut self, path: &std::path::Path) {
        let r = convert::load(path);
        if let Some(img) = self.check(r) {
            let s = &mut self.create;
            s.name = path.file_stem().map_or("My design".into(), |n| n.to_string_lossy().chars().take(50).collect());
            s.picked = extract_colours(&img, 5);
            s.chosen = (s.picked.clone(), false);
            if s.o.bands {
                s.o.yarns = s.picked.clone();
            }
            s.o.style = convert::suggest_style(&img);
            s.img = Some(Arc::new(img));
            s.pic = None;
            s.result = None;
            s.made_with = None;
            s.job = None;
            s.matching = None;
            s.o.crop = [0.0, 0.0, 1.0, 1.0];
        }
    }

    fn pick_image(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"]).pick_file() {
            self.load_image(&p);
        }
    }

    pub fn create_page(&mut self, ui: &mut Ui) {
        self.create.work(ui.ctx());
        ui.heading("Create from image");
        if self.create.img.is_none() {
            ui.add_space(20.0);
            let c = pal(ui);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), (ui.available_height() - 20.0).min(420.0)), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Choose a picture"));
            let hot = resp.hovered() || ui.input(|i| !i.raw.hovered_files.is_empty());
            ui.painter().rect(r, 10, if hot { c.soft } else { c.card }, Stroke::new(2.0, if hot { c.accent } else { c.line }), StrokeKind::Inside);
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Center)));
            inner.add_space(r.height() / 2.0 - 62.0);
            inner.label(title("Drop a picture here"));
            inner.label(RichText::new("Bold shapes with strong contrast make the clearest blankets.\nPhotos can be redrawn as simple shapes, or matched light for light.").weak());
            inner.add_space(8.0);
            if primary(&mut inner, "Choose a picture").clicked() || resp.clicked() {
                self.pick_image();
            }
            return;
        }
        side_panel(ui, "create-side", false, 330.0, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                self.create_controls(ui);
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.create_preview(ui));
        self.create.work(ui.ctx());
    }

    fn create_controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let ready = self.create.result.is_some() && !self.create.busy();
            if ui.add_enabled_ui(ready, |ui| primary(ui, "Use this pattern")).inner.clicked()
                && let Some(c) = &self.create.result
            {
                let mut p = c.pattern.clone();
                p.unique_names();
                p.name = if self.create.name.trim().is_empty() { "My design".into() } else { self.create.name.trim().into() };
                self.ask(Action::Open(Box::new(p), Origin::New));
            }
            if ui.button("Other picture").clicked() {
                self.pick_image();
            }
        });
        let metric = self.settings.metric;
        let s = &mut self.create;
        ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("Name").char_limit(60).desired_width(f32::INFINITY));
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Size"));
            ui.horizontal_wrapped(|ui| {
                // Widths in inches for common projects.
                for (name, inches) in [("Pillow", 18.0), ("Baby", 34.0), ("Throw", 50.0)] {
                    if ui.button(name).clicked() {
                        s.o.width = ((inches * s.o.gauge.stitches / 4.0) as usize | 1).clamp(21, 400);
                    }
                }
            });
            slider(ui, "Stitches wide", &mut s.o.width, 21..=300, true).on_hover_text("More stitches show more detail and take longer to make");
            let before = s.o.weight;
            combo(ui, "Yarn weight", 210.0, s.o.weight.label(), |ui| {
                for w in YarnWeight::ALL {
                    ui.selectable_value(&mut s.o.weight, w, w.label());
                }
            });
            if before != s.o.weight {
                s.o.gauge = s.o.weight.gauge();
            }
            slider(ui, "Border stitches", &mut s.o.frame, 0..=12, true);
            if let Some(c) = &s.result {
                ui.label(RichText::new(format!("{} x {} stitches, about {}", c.pattern.width, c.pattern.height(), size_text(&c.pattern, metric))).weak());
                if c.pattern.height() + 1 >= convert::MAX_ROWS {
                    ui.label(RichText::new("The picture is very tall, so it was squeezed to fit 501 rows. Crop it or use fewer stitches.").color(pal(ui).warm));
                }
            }
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Yarn colors"));
            let mut bands = s.o.bands;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut bands, false, "Two yarns");
                ui.selectable_value(&mut bands, true, "Many yarns").on_hover_text("Changes the pair of yarns as you go up, following the picture's colors");
            });
            if bands != s.o.bands {
                s.o.bands = bands;
                if bands {
                    s.two = std::mem::replace(&mut s.o.yarns, s.picked.clone());
                } else {
                    s.picked = std::mem::replace(&mut s.o.yarns, s.two.clone());
                }
            }
            let mut remove = None;
            let n = s.o.yarns.len();
            for (i, y) in s.o.yarns.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        yarn_row(ui, y, if bands { "Yarn name" } else { ["Dark areas", "Light areas"][i.min(1)] });
                        if bands && n > 3 && ui.small_button("×").on_hover_text("Remove this yarn").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                s.o.yarns.remove(i);
            }
            if bands {
                ui.horizontal(|ui| {
                    if n < 8 && ui.button("Add a yarn").clicked() {
                        s.o.yarns.push(Yarn::new("Silver", [196, 200, 204]));
                    }
                    if ui.button("Match picture").clicked() {
                        s.matching = Some(n.max(3));
                    }
                });
                if n < 3 {
                    ui.label(RichText::new("This picture has only two clear colors. Add a third yarn to use bands.").small().weak());
                }
                slider(ui, "Rows before the yarns may change", &mut s.o.band_rows, 2..=40, true);
                ui.label(RichText::new("Only two yarns can show in the same rows, so colors change in bands from bottom to top.").small().weak());
            } else {
                ui.horizontal(|ui| {
                    if ui.button("Swap").clicked() {
                        s.o.yarns.swap(0, 1);
                    }
                    if ui.button("Match picture").clicked() {
                        s.matching = Some(2);
                    }
                });
            }
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Picture style"));
            ui.horizontal_wrapped(|ui| {
                for k in Style::ALL {
                    ui.selectable_value(&mut s.o.style, k, k.label());
                }
            });
            ui.label(RichText::new(match s.o.style {
                Style::Woodcut => "Best for photos. Finds the main shapes and gives each its own texture.",
                Style::Photo => "Mixes the yarns stitch by stitch to match the photo's light and shade. Best from a few steps back, at 150 stitches or more.",
                Style::Crisp => "Best for logos and drawings. Two flat tones.",
                Style::Shaded => "Dots that get denser as the picture gets darker.",
                Style::Outline => "Only the edges.",
            }).small().weak());
            slider(ui, "Darker or lighter", &mut s.o.balance, -1.0..=1.0, false);
            if matches!(s.o.style, Style::Shaded | Style::Outline) {
                slider(ui, "Strength", &mut s.o.contrast, 0.0..=1.0, false);
            }
            slider(ui, "Simplify", &mut s.o.smooth, 0.0..=1.0, false);
            slider(ui, if matches!(s.o.style, Style::Woodcut | Style::Photo) { "Detail" } else { "Sharpen" }, &mut s.o.detail, 0.0..=1.0, false);
            ui.checkbox(&mut s.o.invert, "Swap light and dark areas");
        });
        if ui.button("Reset picture settings").clicked() {
            let d = Options::default();
            (s.o.balance, s.o.contrast, s.o.smooth, s.o.detail, s.o.invert, s.o.crop, s.o.style) = (d.balance, d.contrast, d.smooth, d.detail, d.invert, d.crop, d.style);
            if let Some(img) = &s.img {
                s.o.style = convert::suggest_style(img);
            }
        }
    }

    fn create_preview(&mut self, ui: &mut Ui) {
        let left_handed = self.settings.left_handed;
        let s = &mut self.create;
        ui.horizontal_wrapped(|ui| {
            tab(ui, &mut s.tab, Tab::Fabric, "Fabric");
            tab(ui, &mut s.tab, Tab::Chart, "Chart");
            tab(ui, &mut s.tab, Tab::Picture, "Picture and crop");
            if s.tab == Tab::Chart {
                zoom_buttons(ui, &mut s.view);
            }
            // Photographic never adjusts a stitch afterwards, so the figure would always be 100%.
            if let Some(c) = s.result.as_ref().filter(|_| s.o.style != Style::Photo) {
                ui.label(RichText::new(format!("{:.0}% match", c.fidelity * 100.0)).weak()).on_hover_text("Share of cells that came out as drawn. The rest were adjusted so that every stitch can be worked. It does not measure how much the design looks like the photo.");
            }
            if s.job.is_some() {
                ui.spinner();
            }
        });
        if s.tab == Tab::Picture {
            s.crop_view(ui);
            return;
        }
        let Some(c) = &s.result else {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        if s.tab == Tab::Fabric {
            let t = s.fabric.get_or_insert_with(|| texture(ui.ctx(), "new-fabric", fabric_pixels(&c.pattern), true)).clone();
            let space = ui.available_size();
            fit_image(ui, &t, aspect(&c.pattern), space, Sense::hover());
        } else {
            chart(ui, &c.pattern, &mut s.view, &ChartOptions { left_handed, ..Default::default() });
        }
    }
}

impl State {
    fn crop_view(&mut self, ui: &mut Ui) {
        let Some(img) = self.img.clone() else { return };
        let tex = self
            .pic
            .get_or_insert_with(|| texture(ui.ctx(), "picture", ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), true))
            .clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Drag the corners to crop. Drag inside to move.").small().weak());
            if ui.small_button("Use whole picture").clicked() {
                self.o.crop = [0.0, 0.0, 1.0, 1.0];
            }
        });
        let space = ui.available_size() - vec2(16.0, 16.0);
        let (resp, r) = fit_image(ui, &tex, img.width() as f32 / img.height() as f32, space, Sense::click_and_drag());
        let c = pal(ui);
        let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
        let k = self.o.crop;
        let corners = [at(k[0], k[1]), at(k[2], k[1]), at(k[2], k[3]), at(k[0], k[3])];
        if resp.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.corner = Some(corners.iter().position(|q| q.distance(p) < 24.0).unwrap_or(4));
        }
        if let Some(i) = self.corner
            && resp.dragged()
        {
            let d = resp.drag_delta() / r.size();
            const MIN: f32 = 0.05;
            let n = &mut self.o.crop;
            if i == 4 {
                let dx = d.x.clamp(-n[0], 1.0 - n[2]);
                let dy = d.y.clamp(-n[1], 1.0 - n[3]);
                *n = [n[0] + dx, n[1] + dy, n[2] + dx, n[3] + dy];
            } else {
                if i == 0 || i == 3 { n[0] = (n[0] + d.x).clamp(0.0, n[2] - MIN) } else { n[2] = (n[2] + d.x).clamp(n[0] + MIN, 1.0) }
                if i < 2 { n[1] = (n[1] + d.y).clamp(0.0, n[3] - MIN) } else { n[3] = (n[3] + d.y).clamp(n[1] + MIN, 1.0) }
            }
        }
        if resp.drag_stopped() {
            self.corner = None;
        }
        let k = self.o.crop;
        let keep = Rect::from_min_max(at(k[0], k[1]), at(k[2], k[3]));
        let paint = ui.painter();
        let veil = Color32::from_black_alpha(140);
        for b in [
            Rect::from_min_max(r.min, pos2(r.right(), keep.top())),
            Rect::from_min_max(pos2(r.left(), keep.bottom()), r.max),
            Rect::from_min_max(pos2(r.left(), keep.top()), pos2(keep.left(), keep.bottom())),
            Rect::from_min_max(pos2(keep.right(), keep.top()), pos2(r.right(), keep.bottom())),
        ] {
            paint.rect_filled(b, 0, veil);
        }
        paint.rect_stroke(keep, 0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Middle);
        let dots: [Pos2; 4] = [keep.left_top(), keep.right_top(), keep.right_bottom(), keep.left_bottom()];
        for d in dots {
            paint.circle(d, 8.0, c.accent, Stroke::new(2.0, Color32::WHITE));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(s: &mut State) {
        let ctx = egui::Context::default();
        for _ in 0..3000 {
            s.work(&ctx);
            if !s.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("never finished");
    }

    #[test]
    fn yarns_follow_the_style_until_changed_by_hand() {
        let img = RgbaImage::from_fn(160, 120, |x, y| image::Rgba([(60 + x) as u8, (200 - y) as u8, (40 + (x + y) / 2) as u8, 255]));
        let mut s = State::new(&Settings::default());
        (s.o.width, s.o.bands, s.o.style) = (41, true, Style::Woodcut);
        s.picked = extract_colours(&img, 5);
        s.o.yarns = s.picked.clone();
        s.chosen = (s.picked.clone(), false);
        s.img = Some(Arc::new(img.clone()));
        settle(&mut s);
        assert_eq!(s.o.yarns, extract_colours(&img, 5));
        s.o.style = Style::Photo;
        settle(&mut s);
        let photo = s.o.yarns.clone();
        assert_eq!(photo, match_yarns(&img, &s.o, 5));
        assert_ne!(photo, extract_colours(&img, 5), "the two ways of picking differ here, or this proves nothing");
        assert_eq!(s.result.as_ref().unwrap().pattern.yarns, photo);
        s.o.style = Style::Woodcut;
        settle(&mut s);
        assert_eq!(s.o.yarns, extract_colours(&img, 5));
        // By hand: kept through a change of style, and not overwritten by a late answer.
        s.o.yarns[0].rgb = [1, 2, 3];
        s.o.style = Style::Photo;
        settle(&mut s);
        assert_eq!(s.o.yarns[0].rgb, [1, 2, 3]);
        s.matching = Some(5);
        s.work(&egui::Context::default());
        s.o.yarns[0].rgb = [4, 5, 6];
        settle(&mut s);
        assert_eq!(s.o.yarns[0].rgb, [4, 5, 6]);
        assert_eq!(s.result.as_ref().unwrap().pattern.yarns[0].rgb, [4, 5, 6]);
    }
}
