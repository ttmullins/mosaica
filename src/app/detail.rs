//! One pattern: look at it, recolour it, edit its chart, export it, start it.
use super::theme::pal;
use super::widgets::*;
use super::{Action, App, Page};
use crate::catalog;
use crate::library::DESIGNS;
use crate::pattern::{Kind, Pattern, Yarn, new_id, now};
use crate::written::{full_text, row_text};
use crate::yarn::{YarnWeight, sc_length_in};
use crate::{pdf, written::Terms};
use eframe::egui::{self, RichText, Sense, TextureHandle, Ui, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    BuiltIn(usize),
    /// From a catalog; saving makes the user's own copy.
    Catalog,
    /// Already in the user's folder.
    Saved,
    /// Generated, converted or imported and not saved yet.
    New,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Fabric,
    Chart,
    Written,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Look,
    Stitch,
    Paint(usize),
}

pub struct State {
    pub p: Pattern,
    pub origin: Origin,
    pub tab: Tab,
    pub tool: Tool,
    pub view: ChartView,
    fabric: Option<TextureHandle>,
    undo: Vec<Pattern>,
    redo: Vec<Pattern>,
    pub dirty: bool,
    /// Pattern before the drag in progress.
    stroke: Option<Pattern>,
    stroke_value: bool,
    rows: (usize, usize, usize, usize),
    confirm_delete: bool,
    /// When the side panel last changed something, to group typing and dragging into one undo.
    last_edit: f64,
}

impl State {
    pub fn new(p: Pattern, origin: Origin) -> Self {
        let h = p.height();
        Self {
            dirty: origin == Origin::New,
            p,
            origin,
            tab: Tab::Fabric,
            tool: Tool::Look,
            view: ChartView::default(),
            fabric: None,
            undo: vec![],
            redo: vec![],
            stroke: None,
            stroke_value: false,
            rows: (1, h, 0, 1),
            confirm_delete: false,
            last_edit: f64::NEG_INFINITY,
        }
    }
    fn redraw(&mut self) {
        self.view.invalidate();
        self.fabric = None;
    }
    fn changed(&mut self, before: Pattern) {
        self.undo.push(before);
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.redraw();
    }
    fn after_step(&mut self) {
        // The yarn being painted with may be gone.
        if matches!(self.tool, Tool::Paint(i) if i >= self.p.yarns.len()) {
            self.tool = Tool::Look;
        }
        self.dirty = true;
        self.last_edit = f64::NEG_INFINITY;
        self.redraw();
    }
    pub fn undo(&mut self) {
        if let Some(q) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.p, q));
            self.after_step();
        }
    }
    pub fn redo(&mut self) {
        if let Some(q) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.p, q));
            self.after_step();
        }
    }
}

fn file_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
    let s = s.trim().to_string();
    if s.is_empty() { "pattern".into() } else { s }
}

impl App {
    pub fn detail_page(&mut self, ui: &mut Ui) {
        let Some(mut d) = self.detail.take() else {
            self.page = Page::Library;
            return;
        };
        let mut keep = true;
        ui.horizontal(|ui| {
            if ui.button("Back to library").clicked() {
                self.page = Page::Library;
                // Unsaved work stays reachable until something else is opened.
            }
            ui.heading(&d.p.name);
            if d.dirty {
                ui.label(RichText::new("Not saved").color(pal(ui).warm));
            }
        });
        ui.add_space(4.0);
        side_panel(ui, "detail-side", true, 338.0, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                keep = self.detail_side(ui, &mut d);
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.detail_main(ui, &mut d));
        if keep {
            // An action may already have opened another pattern; it is applied after this.
            self.detail = Some(d);
        }
    }

    fn detail_main(&mut self, ui: &mut Ui, d: &mut State) {
        ui.horizontal_wrapped(|ui| {
            tab(ui, &mut d.tab, Tab::Fabric, "Fabric");
            tab(ui, &mut d.tab, Tab::Chart, "Chart");
            tab(ui, &mut d.tab, Tab::Written, "Written");
            if d.tab == Tab::Chart {
                ui.separator();
                tab(ui, &mut d.tool, Tool::Look, "Look");
                tab(ui, &mut d.tool, Tool::Stitch, "Stitch");
                for (i, y) in d.p.yarns.clone().iter().enumerate() {
                    let on = d.tool == Tool::Paint(i);
                    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                    let c = pal(ui);
                    ui.painter().rect(r.shrink(2.0), 6, col(y.rgb), egui::Stroke::new(if on { 3.0 } else { 1.0 }, if on { c.accent } else { c.line }), egui::StrokeKind::Outside);
                    if resp.on_hover_text(format!("Paint with {}", y.name)).clicked() {
                        d.tool = Tool::Paint(i);
                    }
                }
                ui.separator();
                if ui.add_enabled(!d.undo.is_empty(), egui::Button::new("Undo")).clicked() {
                    d.undo();
                }
                if ui.add_enabled(!d.redo.is_empty(), egui::Button::new("Redo")).clicked() {
                    d.redo();
                }
                zoom_buttons(ui, &mut d.view);
            }
        });
        if !ui.ctx().egui_wants_keyboard_input() {
            let cmd = egui::Modifiers::COMMAND;
            if ui.input_mut(|i| i.consume_key(cmd, egui::Key::Z)) {
                d.undo();
            }
            if ui.input_mut(|i| i.consume_key(cmd, egui::Key::Y)) {
                d.redo();
            }
        }
        match d.tab {
            Tab::Fabric => {
                let t = d.fabric.get_or_insert_with(|| texture(ui.ctx(), "fabric", fabric_pixels(&d.p), true)).clone();
                let space = ui.available_size();
                fit_image(ui, &t, aspect(&d.p), space, Sense::hover());
            }
            Tab::Chart => {
                let hint = match d.tool {
                    Tool::Look => "X = mosaic dc. Read from the bottom row up.",
                    Tool::Stitch => "Click to add or remove an X. Conflicting neighbors are cleared for you.",
                    Tool::Paint(_) => "Drag to paint. A cell can only take its own row's yarn or the next row's.",
                };
                ui.label(RichText::new(hint).small().weak());
                let o = ChartOptions { left_handed: self.settings.left_handed, ..Default::default() };
                let (resp, hit) = chart(ui, &d.p, &mut d.view, &o);
                self.chart_edit(ui, d, &resp, hit);
            }
            Tab::Written => {
                let (left, terms) = (self.settings.left_handed, self.settings.terms);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 24.0, d.p.work_rows(), |ui, range| {
                    for r in range {
                        ui.horizontal(|ui| {
                            ui.set_height(24.0);
                            let y = d.p.work_yarn(r);
                            let (b, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            ui.painter().rect(b, 3, col(y.rgb), egui::Stroke::new(1.0, pal(ui).line), egui::StrokeKind::Inside);
                            ui.add_sized([62.0, 22.0], egui::Label::new(RichText::new(format!("Row {}", r + 1)).family(super::theme::heading_family())));
                            let text = row_text(&d.p, r, left, terms);
                            ui.add(egui::Label::new(&text).truncate()).on_hover_text(&text);
                        });
                    }
                });
            }
        }
    }

    fn chart_edit(&mut self, ui: &mut Ui, d: &mut State, resp: &egui::Response, hit: Option<ChartHit>) {
        if d.tool == Tool::Look {
            if let Some(h) = hit {
                let st = d.p.stitch(h.row, h.col);
                let n = d.p.column(h.col, self.settings.left_handed) + 1;
                resp.clone().on_hover_text_at_pointer(format!("Row {}, stitch {n}: {} in {}", h.row + 1, self.settings.terms.short(st), d.p.row_yarn(h.row).name));
            }
            return;
        }
        let down = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
        if down && let Some(h) = hit {
            let first = d.stroke.is_none();
            if first {
                d.stroke = Some(d.p.clone());
                d.stroke_value = !d.p.dc(h.row, h.col);
            }
            let before = d.p.dc(h.row, h.col);
            let shown = d.p.shown(h.row, h.col);
            match d.tool {
                Tool::Stitch => {
                    d.p.set_dc(h.row, h.col, d.stroke_value);
                }
                Tool::Paint(y) => {
                    d.p.paint(h.row, h.col, y);
                }
                Tool::Look => {}
            }
            if before != d.p.dc(h.row, h.col) || shown != d.p.shown(h.row, h.col) {
                d.view.invalidate();
                d.fabric = None;
                ui.ctx().request_repaint();
            }
        }
        if !down && let Some(before) = d.stroke.take()
            && before != d.p
        {
            d.changed(before);
        }
    }

    /// Returns false when the pattern was deleted.
    fn detail_side(&mut self, ui: &mut Ui, d: &mut State) -> bool {
        let metric = self.settings.metric;
        if primary(ui, "Start this project").clicked() {
            d.p.unique_names();
            self.ask(Action::Start(Box::new(d.p.clone())));
        }
        ui.horizontal_wrapped(|ui| {
            let label = match d.origin {
                Origin::Saved => "Save changes",
                _ => "Save to my patterns",
            };
            if ui.add_enabled(d.origin != Origin::Saved || d.dirty, egui::Button::new(label)).clicked() {
                self.save_detail(d, false);
            }
            if d.origin == Origin::Saved && ui.button("Save a copy").clicked() {
                self.save_detail(d, true);
            }
            ui.menu_button("Export", |ui| self.export_menu(ui, &d.p));
            if d.origin == Origin::Saved && ui.button("Delete").clicked() {
                d.confirm_delete = true;
            }
        });
        let mut keep = true;
        if d.confirm_delete {
            let m = egui::Modal::new(egui::Id::unique("delete-pattern")).show(ui.ctx(), |ui| {
                ui.set_width(340.0);
                ui.label(title(&format!("Delete \"{}\"?", d.p.name)));
                ui.label("It moves to the trash folder inside your Mosaica folder. Projects already started keep their own copy.");
                ui.horizontal(|ui| {
                    if ui.button("Delete pattern").clicked() {
                        return Some(true);
                    }
                    ui.button("Keep it").clicked().then_some(false)
                })
                .inner
            });
            if m.should_close() || m.inner == Some(false) {
                d.confirm_delete = false;
            }
            if m.inner == Some(true) {
                let r = self.store.delete_pattern(&d.p.id);
                if self.check(r).is_some() {
                    self.say("Moved to the trash folder.");
                    self.page = Page::Library;
                    keep = false;
                }
                d.confirm_delete = false;
            }
        }
        ui.add_space(6.0);

        let before = d.p.clone();
        let mut structural = false;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            if d.origin == Origin::Saved || d.origin == Origin::New {
                ui.add(egui::TextEdit::singleline(&mut d.p.name).char_limit(60).desired_width(f32::INFINITY)).on_hover_text("Pattern name");
            }
            if !d.p.notes.is_empty() {
                ui.label(RichText::new(&d.p.notes).weak());
            }
            ui.label(RichText::new(d.p.source.label()).small().weak());
            if let Origin::BuiltIn(i) = d.origin {
                let mut kind = d.p.kind;
                combo(ui, "Size", 190.0, kind.label(), |ui| {
                    for &k in DESIGNS[i].kinds {
                        ui.selectable_value(&mut kind, k, k.label());
                    }
                });
                if kind != d.p.kind {
                    let mut q = DESIGNS[i].pattern(kind);
                    q.yarns = d.p.yarns.clone();
                    (q.weight, q.gauge, q.reversible) = (d.p.weight, d.p.gauge, d.p.reversible);
                    d.p = q;
                    structural = true;
                }
            }
            egui::Grid::new("facts").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                ui.weak("Finished size");
                ui.label(size_text(&d.p, metric));
                ui.end_row();
                ui.weak("Chart");
                ui.label(format!("{} stitches x {} rows", d.p.width, d.p.height()));
                ui.end_row();
                ui.weak("Hook");
                ui.label(d.p.weight.hook());
                ui.end_row();
                ui.weak("Start chain");
                ui.label(format!("{} with {}", d.p.width + 1, d.p.row_yarn(0).name));
                ui.end_row();
            });
            ui.checkbox(&mut d.p.reversible, "Reversible version").on_hover_text("Adds anchored stitches so the design also shows on the back. Uses more yarn and two closing rows.");
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Yarn colors"));
            let yards = d.p.yards();
            let ball = d.p.weight.ball_yards();
            let mut remove = None;
            let count = d.p.yarns.len();
            for (i, y) in d.p.yarns.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    yarn_row(ui, y, "Yarn name");
                    ui.horizontal(|ui| {
                        let n = (yards[i] / ball).ceil();
                        ui.label(RichText::new(format!("about {} ({n:.0} ball{} of {})", length_text(yards[i], metric), if n == 1.0 { "" } else { "s" }, length_text(ball, metric))).small().weak());
                        if count > 2 && yards[i] < 0.01 && ui.small_button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                d.p.yarns.remove(i);
                for r in &mut d.p.rows {
                    if r.yarn as usize > i {
                        r.yarn -= 1;
                    }
                }
                d.tool = Tool::Look;
            }
            ui.horizontal(|ui| {
                if ui.button("Swap first two").clicked() {
                    let (a, b) = (d.p.yarns[0].clone(), d.p.yarns[1].clone());
                    d.p.yarns[0] = b;
                    d.p.yarns[1] = a;
                }
                if count < 12 && ui.button("Add a yarn").clicked() {
                    let y = crate::yarn::shelf().find(|s| !d.p.yarns.iter().any(|y| y.name == s.name)).unwrap_or(Yarn::new("New yarn", [150, 150, 150]));
                    d.p.yarns.push(y);
                }
            });
            egui::CollapsingHeader::new("Change yarns part-way up").show(ui, |ui| {
                ui.label(RichText::new("Pick a range of rows and the two yarns to alternate there.").small().weak());
                let h = d.p.height();
                let (from, to, a, b) = &mut d.rows;
                *to = (*to).min(h);
                ui.horizontal(|ui| {
                    ui.label("Rows");
                    ui.add(egui::DragValue::new(from).range(1..=*to));
                    ui.label("to");
                    ui.add(egui::DragValue::new(to).range(*from..=h));
                });
                for (label, v) in [("Odd rows", &mut *a), ("Even rows", &mut *b)] {
                    *v = (*v).min(d.p.yarns.len() - 1);
                    ui.horizontal(|ui| {
                        ui.label(label);
                        let shown = d.p.yarns[*v].name.clone();
                        combo(ui, label, 130.0, &shown, |ui| {
                            for (i, y) in d.p.yarns.iter().enumerate() {
                                ui.selectable_value(v, i, &y.name);
                            }
                        });
                    });
                }
                let (from, to, a, b) = d.rows;
                if ui.add_enabled(a != b, egui::Button::new("Apply to these rows")).clicked() {
                    d.p.recolour_rows(from - 1, to - 1, a as u8, b as u8);
                }
            });
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Gauge"));
            let mut w = d.p.weight;
            combo(ui, "Yarn weight", 220.0, w.label(), |ui| {
                for k in YarnWeight::ALL {
                    ui.selectable_value(&mut w, k, k.label());
                }
            });
            if w != d.p.weight {
                d.p.weight = w;
                d.p.gauge = w.gauge();
            }
            gauge_controls(ui, &mut d.p);
        });
        if before.yarns != d.p.yarns && !ui.ctx().egui_wants_keyboard_input() {
            d.p.unique_names();
        }
        if structural {
            d.undo.clear();
            d.redo.clear();
            d.rows = (1, d.p.height(), 0, 1);
            d.redraw();
            d.dirty = true;
        } else if before != d.p {
            // Group a run of small edits (typing, dragging a color) into one undo step.
            let now = ui.input(|i| i.time);
            if now - d.last_edit < 0.8 && !d.undo.is_empty() {
                d.redraw();
            } else {
                d.changed(before);
            }
            d.last_edit = now;
        }
        keep
    }

    fn save_detail(&mut self, d: &mut State, copy: bool) {
        if copy || d.origin != Origin::Saved {
            d.p.id = new_id();
            d.p.created = now();
            if matches!(d.origin, Origin::BuiltIn(_) | Origin::Catalog) {
                d.p.theme = "My designs".into();
            }
            if copy {
                d.p.name = format!("{} copy", d.p.name);
            }
        }
        if d.p.name.trim().is_empty() {
            d.p.name = "Untitled".into();
        }
        d.p.unique_names();
        self.forget_thumb(&d.p.id.clone());
        let r = self.store.save_pattern(d.p.clone());
        if self.check(r).is_some() {
            d.origin = Origin::Saved;
            d.dirty = false;
            self.say(format!("Saved \"{}\" to your patterns.", d.p.name));
        }
    }

    pub fn export_menu(&mut self, ui: &mut Ui, p: &Pattern) {
        let (left, terms): (bool, Terms) = (self.settings.left_handed, self.settings.terms);
        let mut out = None;
        if ui.button("Printable PDF (chart and rows)").clicked() {
            out = Some(("PDF", "pdf"));
        }
        if ui.button("Chart picture (PNG)").clicked() {
            out = Some(("PNG image", "png"));
        }
        if ui.button("Written rows (text)").clicked() {
            out = Some(("Text", "txt"));
        }
        ui.separator();
        if ui.button("Add to a catalog folder").on_hover_text("Share it with everyone who uses that catalog").clicked() {
            ui.close();
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                let r = catalog::publish(&dir, p);
                if self.check(r).is_some() {
                    self.say(format!("Added \"{}\" to the catalog in {}", p.name, dir.display()));
                }
            }
        }
        let Some((label, ext)) = out else { return };
        ui.close();
        let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.{ext}", file_name(&p.name))).add_filter(label, &[ext]).save_file() else { return };
        let r = match ext {
            "pdf" => std::fs::write(&path, pdf::export(p, left, terms)).map_err(|e| e.to_string()),
            "png" => pdf::chart_image(p, (6000 / p.width.max(p.height())).clamp(4, 16) as u32).save(&path).map_err(|e| e.to_string()),
            _ => std::fs::write(&path, full_text(p, left, terms)).map_err(|e| e.to_string()),
        };
        if self.check(r.map_err(|e| format!("Could not save the file: {e}"))).is_some() {
            self.say(format!("Saved {}", path.display()));
        }
    }
}

pub fn gauge_controls(ui: &mut Ui, p: &mut Pattern) {
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut p.gauge.stitches).range(3.0..=60.0).speed(0.1).max_decimals(1));
        ui.label("stitches and");
        ui.add(egui::DragValue::new(&mut p.gauge.rows).range(3.0..=60.0).speed(0.1).max_decimals(1));
        ui.label("rows");
    });
    ui.label(RichText::new("in a 4 in (10 cm) swatch").small().weak());
    let mut own = p.gauge.sc_length.is_some();
    ui.checkbox(&mut own, "I measured my yarn use").on_hover_text("Unravel 10 single crochets from a swatch and measure the yarn. Estimates then use your number.");
    match (own, &mut p.gauge.sc_length) {
        (true, None) => p.gauge.sc_length = Some(sc_length_in(p.gauge.stitches)),
        (false, l) => *l = None,
        (true, Some(l)) => {
            let mut ten = *l * 10.0;
            ui.horizontal(|ui| {
                ui.label("10 sc use");
                if ui.add(egui::DragValue::new(&mut ten).range(2.0..=200.0).speed(0.1).max_decimals(1).suffix(" in")).changed() {
                    *l = ten / 10.0;
                }
            });
        }
    }
}

impl State {
    /// Is this a custom-sized pattern? Used by tests.
    pub fn is_custom(&self) -> bool {
        self.p.kind == Kind::Custom
    }
}
