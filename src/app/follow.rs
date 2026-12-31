//! Working a pattern: focus mode, chart and checklist, all sharing one position.
use super::theme::{heading_family, pal};
use super::widgets::*;
use super::{Action, App, Page};
use crate::pattern::now;
use crate::project::{Mark, Project, clock};
use crate::written::{row_text, where_to};
use eframe::egui::{self, Align2, FontId, Key, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Focus,
    Chart,
    Rows,
}

pub struct State {
    pub id: String,
    pub mode: Mode,
    pub view: ChartView,
    scroll: bool,
    /// Last place seen, to know when to scroll.
    seen: (usize, usize),
    last_input: Instant,
    last_tick: Instant,
    last_step: Instant,
    wheel: f32,
    pub paused: bool,
    marking: Option<(usize, usize, String)>,
    jump: usize,
}
impl State {
    pub fn new(id: String) -> Self {
        let t = Instant::now();
        Self {
            id,
            mode: Mode::Focus,
            view: ChartView::default(),
            scroll: true,
            seen: (usize::MAX, 0),
            last_input: t,
            last_tick: t,
            last_step: t,
            wheel: 0.0,
            paused: false,
            marking: None,
            jump: 1,
        }
    }
    pub fn refresh(&mut self) {
        self.view.invalidate();
        self.scroll = true;
    }
}

enum Step {
    Next,
    Back,
    Row,
    Count(i64),
}

impl App {
    pub fn follow_page(&mut self, ui: &mut Ui) {
        let Some(mut f) = self.follow.take() else {
            self.page = Page::Projects;
            return;
        };
        let Some(i) = self.store.projects.iter().position(|p| p.id == f.id) else {
            self.page = Page::Projects;
            return;
        };
        // Work on a copy so the rest of the app stays available, then store any change.
        let mut j = self.store.projects[i].clone();
        self.follow_steps(ui, &mut f, &mut j);
        let running = self.follow_timer(ui, &mut f, &mut j);
        self.follow_header(ui, &mut f, &mut j, running);

        side_panel(ui, "follow-side", true, 304.0, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                self.follow_side(ui, &mut f, &mut j);
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| match f.mode {
            Mode::Focus => self.focus_view(ui, &mut f, &mut j),
            Mode::Chart => self.follow_chart(ui, &mut f, &mut j),
            Mode::Rows => self.row_list(ui, &mut f, &mut j),
        });
        self.mark_window(ui, &mut f, &mut j);
        f.scroll = (j.row, j.stitch) != f.seen;
        f.seen = (j.row, j.stitch);
        if f.scroll {
            ui.ctx().request_repaint();
        }

        // Photos are added through the store, so merge instead of overwriting.
        if let Some(p) = self.store.projects.iter_mut().find(|p| p.id == f.id) {
            j.photos = p.photos.clone();
            let moved = Project { seconds: p.seconds, ..j.clone() } != *p;
            let ticked = (j.seconds / 30.0) as u64 != (p.seconds / 30.0) as u64;
            *p = j;
            if moved || ticked {
                self.touch_project(&f.id);
            }
        }
        self.follow = Some(f);
    }

    /// Keyboard, wheel and ring input. Taken before widgets see it.
    fn follow_steps(&mut self, ui: &mut Ui, f: &mut State, j: &mut Project) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| !i.events.is_empty()) {
            f.last_input = Instant::now();
        }
        if ctx.egui_wants_keyboard_input() || f.marking.is_some() || j.complete() {
            return;
        }
        let none = Modifiers::NONE;
        let mut steps: Vec<Step> = vec![];
        ctx.input_mut(|i| {
            for (key, step) in [
                (Key::Space, 0), (Key::ArrowRight, 0), (Key::ArrowDown, 0), (Key::PageDown, 0),
                (Key::ArrowLeft, 1), (Key::ArrowUp, 1), (Key::PageUp, 1), (Key::Backspace, 1),
                (Key::Enter, 2), (Key::Plus, 3), (Key::Equals, 3), (Key::Minus, 4),
            ] {
                for _ in 0..i.count_and_consume_key(none, key) {
                    steps.push(match step {
                        0 => Step::Next,
                        1 => Step::Back,
                        2 => Step::Row,
                        3 => Step::Count(1),
                        _ => Step::Count(-1),
                    });
                }
            }
        });
        if self.settings.ring && f.mode != Mode::Rows {
            let mut turn = 0.0;
            ctx.input(|i| {
                for e in &i.events {
                    if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = e
                        && !modifiers.command
                    {
                        turn += match unit {
                            egui::MouseWheelUnit::Point => delta.y / 40.0,
                            _ => delta.y,
                        };
                    }
                }
            });
            f.wheel += turn;
            // Rings send bursts; one flick should be one step.
            if f.wheel.abs() >= 0.9 {
                if f.last_step.elapsed().as_millis() > 130 {
                    steps.push(if f.wheel < 0.0 { Step::Next } else { Step::Back });
                    f.last_step = Instant::now();
                }
                f.wheel = 0.0;
            }
        }
        for s in steps {
            self.step(j, s);
        }
    }

    fn step(&self, j: &mut Project, s: Step) {
        let left = self.settings.left_handed;
        match s {
            Step::Next if self.settings.ring_single => {
                if j.stitch >= j.pattern.width { j.finish_row() } else { j.count(1) }
            }
            Step::Back if self.settings.ring_single && j.stitch > 0 => j.count(-1),
            Step::Next => j.next_group(left),
            Step::Back => j.previous_group(left),
            Step::Row => j.finish_row(),
            Step::Count(n) => j.count(n),
        }
    }

    fn follow_timer(&mut self, ui: &Ui, f: &mut State, j: &mut Project) -> bool {
        let dt = f.last_tick.elapsed().as_secs_f64();
        f.last_tick = Instant::now();
        let idle = f.last_input.elapsed().as_secs() > u64::from(self.settings.idle_minutes) * 60;
        let on = self.settings.timer && !f.paused && !idle && j.finished.is_none() && !j.complete();
        // A long gap means the computer slept.
        if on && dt < 5.0 {
            j.seconds += dt;
        }
        if on {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        on
    }

    fn follow_header(&mut self, ui: &mut Ui, f: &mut State, j: &mut Project, running: bool) {
        let c = pal(ui);
        ui.horizontal(|ui| {
            if ui.button("Back to projects").clicked() {
                self.ask(Action::Go(Page::Projects));
            }
            ui.add(egui::Label::new(RichText::new(&j.name).heading()).truncate());
        });
        ui.horizontal(|ui| {
            tab(ui, &mut f.mode, Mode::Focus, "Focus");
            tab(ui, &mut f.mode, Mode::Chart, "Chart");
            tab(ui, &mut f.mode, Mode::Rows, "Row list");
            ui.separator();
            progress_bar(ui, j.progress(), 150.0);
            ui.label(format!("{} of {} rows", j.rows_done(), j.rows()));
            ui.separator();
            ui.label(RichText::new(clock(j.seconds)).color(if running { c.accent } else { c.muted }));
            if self.settings.timer {
                let text = if f.paused { "Resume timer" } else { "Pause timer" };
                if ui.small_button(text).clicked() {
                    f.paused = !f.paused;
                }
            }
            if let Some(s) = j.remaining() {
                ui.label(RichText::new(format!("about {} left", clock(s))).weak());
            }
        });
        ui.add_space(4.0);
    }

    fn follow_side(&mut self, ui: &mut Ui, f: &mut State, j: &mut Project) {
        if j.complete() {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Every row is done"));
                ui.label("Weave in or cover the tails, then add a border if you like.");
                if primary(ui, "Mark as finished").clicked() {
                    j.finished = Some(now());
                    self.projects.finished = true;
                    self.say("Moved to your finished projects.");
                    self.ask(Action::Go(Page::Projects));
                }
            });
            ui.add_space(4.0);
        }
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Stitch counter"));
            ui.label(RichText::new(format!("{} of {}", j.stitch, j.pattern.width)).size(30.0).family(heading_family()));
            let big = |t: &str| egui::Button::new(RichText::new(t).size(17.0).family(heading_family())).min_size(vec2(70.0, 44.0));
            ui.horizontal(|ui| {
                for n in [1, 5, 10] {
                    if ui.add(big(&format!("+{n}"))).clicked() {
                        j.count(n);
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("−1").clicked() {
                    j.count(-1);
                }
                if ui.button("Restart row").clicked() {
                    j.count(-(j.pattern.width as i64));
                }
            });
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Row"));
            ui.horizontal(|ui| {
                if ui.add_enabled(j.row > 0, egui::Button::new("Previous")).clicked() {
                    j.go_to(j.row - 1);
                }
                if ui.add_enabled(!j.done[j.row], egui::Button::new("Row done")).clicked() {
                    j.finish_row();
                } else if j.done[j.row] && ui.add_enabled(j.row + 1 < j.rows(), egui::Button::new("Next")).clicked() {
                    j.go_to(j.row + 1);
                }
            });
            ui.horizontal(|ui| {
                f.jump = f.jump.clamp(1, j.rows());
                ui.add(egui::DragValue::new(&mut f.jump).range(1..=j.rows()).prefix("Row "));
                if ui.button("Go").clicked() {
                    j.go_to(f.jump - 1);
                }
                if ui.button("Done to here").on_hover_text("Tick this row and everything below it").clicked() {
                    j.mark_through(f.jump - 1);
                }
            });
        });
        ui.add_space(4.0);
        egui::CollapsingHeader::new("Yarn colors").show(ui, |ui| {
            let mut changed = false;
            for (i, y) in j.pattern.yarns.iter_mut().enumerate() {
                ui.push_id(i, |ui| changed |= yarn_row(ui, y, "Yarn name"));
            }
            if changed && !ui.ctx().egui_wants_keyboard_input() {
                j.pattern.unique_names();
            }
            if changed {
                f.view.invalidate();
                self.forget_thumb(&format!("project-{}", j.id));
            }
        });
        if !j.marks.is_empty() {
            egui::CollapsingHeader::new(format!("Reminders ({})", j.marks.len())).default_open(true).show(ui, |ui| {
                let mut remove = None;
                for (i, m) in j.marks.clone().iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button(format!("Row {}", m.row + 1)).clicked() {
                            j.go_to(m.row);
                        }
                        ui.add(egui::Label::new(if m.note.is_empty() { "Add color" } else { &m.note }).truncate());
                        if ui.small_button("×").on_hover_text("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    j.marks.remove(i);
                }
            });
        }
        egui::CollapsingHeader::new("Notes and photos").show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut j.name).char_limit(60).desired_width(f32::INFINITY)).on_hover_text("Project name");
            ui.add(egui::TextEdit::multiline(&mut j.notes).hint_text("Hook size, dye lots, who it is for").desired_rows(4).desired_width(f32::INFINITY));
            if ui.button("Add photos").clicked() {
                self.add_photos(&j.id.clone());
            }
            for n in j.photos.clone() {
                if let Some(t) = self.photo(ui.ctx(), &n) {
                    let a = t.resolution_vec2();
                    fit_image(ui, &t, a.x / a.y, vec2(ui.available_width(), 150.0), Sense::hover());
                }
            }
        });
    }

    fn focus_view(&mut self, ui: &mut Ui, f: &mut State, j: &mut Project) {
        let c = pal(ui);
        let (left, terms) = (self.settings.left_handed, self.settings.terms);
        let (groups, at, within) = j.current_group(left);
        let yarn = j.pattern.work_yarn(j.row).clone();
        let extra = j.row >= j.pattern.height();
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.05).max(4.0));
            ui.label(RichText::new(format!("Row {}{}", j.row + 1, if extra { " (closing row)" } else { "" })).size(26.0).family(heading_family()));
            ui.horizontal(|ui| {
                let text = format!("Work with {}", yarn.name);
                let w = 40.0 + text.len() as f32 * 8.0;
                ui.add_space((ui.available_width() - w).max(0.0) / 2.0);
                let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                ui.painter().rect(r, 5, col(yarn.rgb), Stroke::new(1.0, c.muted), StrokeKind::Inside);
                ui.label(RichText::new(text).size(17.0));
            });
            ui.add_space(ui.available_height() * 0.04);
        });

        let width = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(width - 6.0, (ui.available_height() * 0.52).clamp(150.0, 330.0)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Next stitches"));
        let paint = ui.painter().clone();
        paint.rect(r, 12, if resp.hovered() { c.soft } else { c.card }, Stroke::new(1.5, c.line), StrokeKind::Inside);
        let mid = r.center();
        match groups.get(at) {
            Some(g) => {
                paint.text(pos2(mid.x, r.top() + r.height() * 0.40), Align2::CENTER_CENTER, format!("{} {}", g.count - within, terms.short(g.stitch)), FontId::new((r.height() * 0.42).min(110.0), heading_family()), c.accent);
                paint.text(pos2(mid.x, r.top() + r.height() * 0.70), Align2::CENTER_CENTER, format!("{}, {}", terms.long(g.stitch), where_to(g.stitch)), FontId::proportional(17.0), c.text);
                let next = groups.get(at + 1).map_or("Then the row is done".to_string(), |n| format!("Then {} {}", n.count, terms.short(n.stitch)));
                paint.text(pos2(mid.x, r.top() + r.height() * 0.84), Align2::CENTER_CENTER, next, FontId::proportional(17.0), c.muted);
                if within > 0 {
                    paint.text(pos2(mid.x, r.top() + 18.0), Align2::CENTER_CENTER, format!("{within} of {} done", g.count), FontId::proportional(14.0), c.warm);
                }
            }
            None => {
                let (big, small) = if j.complete() { ("All done", "Every row is finished") } else { ("Row complete", "Cut the yarn and continue to the next row") };
                paint.text(pos2(mid.x, r.top() + r.height() * 0.42), Align2::CENTER_CENTER, big, FontId::new(54.0, heading_family()), c.accent);
                paint.text(pos2(mid.x, r.top() + r.height() * 0.72), Align2::CENTER_CENTER, small, FontId::proportional(17.0), c.muted);
            }
        }
        if resp.clicked() && !j.complete() {
            self.step(j, Step::Next);
        }

        // The row as a strip: colors as they will look, a marker at the hook.
        ui.add_space(8.0);
        let (s, strip) = ui.allocate_exact_size(vec2(width - 6.0, 46.0), Sense::click());
        let w = j.pattern.width;
        let z = s.width() / w as f32;
        let here = |x: usize| Rect::from_min_size(pos2(s.left() + x as f32 * z, s.top() + 8.0), vec2(z + 0.5, 24.0));
        for x in 0..w {
            let n = j.pattern.column(x, left);
            let b = here(x);
            paint.rect_filled(b, 0, col(yarn.rgb));
            if !extra && j.pattern.dc(j.row, x) {
                paint.rect_filled(Rect::from_center_size(b.center(), vec2((z * 0.5).max(1.0), 14.0)), 1, col(crate::pdf::ink_on(yarn.rgb)));
            }
            if n < j.stitch {
                paint.rect_filled(b, 0, c.accent.gamma_multiply(0.55));
            }
        }
        paint.rect_stroke(Rect::from_min_size(s.min + vec2(0.0, 8.0), vec2(s.width(), 24.0)), 2, Stroke::new(1.0, c.line), StrokeKind::Outside);
        if let Some(g) = groups.get(at) {
            let (a, b) = (here(j.pattern.column(g.start, left)), here(j.pattern.column(g.start + g.count - 1, left)));
            paint.rect_stroke(a.union(b).expand(3.0), 3, Stroke::new(3.0, c.warm), StrokeKind::Outside);
        }
        if let Some(p) = strip.interact_pointer_pos().filter(|_| strip.clicked()) {
            let x = (((p.x - s.left()) / z) as usize).min(w - 1);
            let n = j.pattern.column(x, left) as i64;
            j.count(n - j.stitch as i64);
        }
        strip.on_hover_text("Click to jump to a stitch. Marks show the mosaic stitches.");

        for m in j.marks.iter().filter(|m| m.row == j.row) {
            let n = j.pattern.column(m.col, left) + 1;
            ui.label(RichText::new(format!("Reminder at stitch {n}: {}", if m.note.is_empty() { "add color" } else { &m.note })).color(c.warm));
        }
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("Back").min_size(vec2(90.0, 38.0))).clicked() {
                self.step(j, Step::Back);
            }
            if !j.complete() && primary(ui, if at < groups.len() { "Next stitches" } else { "Next row" }).clicked() {
                self.step(j, Step::Next);
            }
            ui.label(RichText::new(if self.settings.ring { "Scroll, ring, Space or arrow keys also work" } else { "Space or arrow keys also work" }).small().weak());
        });
        let _ = f;
    }

    fn follow_chart(&mut self, ui: &mut Ui, f: &mut State, j: &mut Project) {
        let left = self.settings.left_handed;
        ui.horizontal(|ui| {
            zoom_buttons(ui, &mut f.view);
            if ui.button("Find my place").clicked() {
                f.scroll = true;
            }
            ui.label(RichText::new("Click a row to go there. Right-click a stitch to leave a reminder.").small().weak());
        });
        if j.row >= j.pattern.height() {
            ui.label(RichText::new("You are on the closing rows, which are not on the chart. Use Focus or Row list.").color(pal(ui).warm));
        }
        let (groups, at, _) = j.current_group(left);
        let range = groups.get(at).map_or(0..0, |g| g.start..g.start + g.count);
        let o = ChartOptions { left_handed: left, current: Some((j.row, range)), done: &j.done, marks: &j.marks, scroll_to_row: f.scroll, wheel_taken: self.settings.ring };
        let (resp, hit) = chart(ui, &j.pattern, &mut f.view, &o);
        if let Some(h) = hit {
            if resp.clicked() {
                j.go_to(h.row);
            }
            if resp.secondary_clicked() {
                let note = j.mark_at(h.row, h.col).map_or(String::new(), |i| j.marks[i].note.clone());
                f.marking = Some((h.row, h.col, note));
            }
            if let Some(i) = j.mark_at(h.row, h.col) {
                let n = &j.marks[i].note;
                resp.on_hover_text_at_pointer(if n.is_empty() { "Add color here" } else { n });
            }
        }
    }

    fn mark_window(&mut self, ui: &Ui, f: &mut State, j: &mut Project) {
        let Some((row, colm, note)) = &mut f.marking else { return };
        let old = j.mark_at(*row, *colm);
        let n = j.pattern.column(*colm, self.settings.left_handed) + 1;
        let m = egui::Modal::new(egui::Id::unique("mark")).show(ui.ctx(), |ui| {
            ui.set_width(330.0);
            ui.label(title(&format!("Reminder at row {}, stitch {n}", *row + 1)));
            let e = ui.add(egui::TextEdit::singleline(note).hint_text("Add color here").char_limit(80).desired_width(f32::INFINITY));
            if !e.has_focus() && note.is_empty() {
                e.request_focus();
            }
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                if primary(ui, "Save reminder").clicked() || enter {
                    return Some(true);
                }
                if old.is_some() && ui.button("Remove").clicked() {
                    return Some(false);
                }
                None
            })
            .inner
        });
        if let Some(save) = m.inner {
            if let Some(i) = old {
                j.marks.remove(i);
            }
            if save {
                j.marks.push(Mark { row: *row, col: *colm, note: note.trim().into() });
                j.marks.sort_by_key(|m| (m.row, m.col));
            }
        }
        if m.inner.is_some() || m.should_close() {
            f.marking = None;
        }
    }

    fn row_list(&mut self, ui: &mut Ui, f: &mut State, j: &mut Project) {
        let c = pal(ui);
        let (left, terms) = (self.settings.left_handed, self.settings.terms);
        let h = 40.0;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if f.scroll {
            area = area.vertical_scroll_offset((j.row as f32 - 4.0).max(0.0) * (h + ui.spacing().item_spacing.y));
        }
        let mut toggle = None;
        let mut go = None;
        area.show_rows(ui, h, j.rows(), |ui, range| {
            for r in range {
                let here = r == j.row;
                let (b, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                if here || resp.hovered() {
                    ui.painter().rect(b, 6, if here { c.soft } else { c.side }, Stroke::new(if here { 1.5 } else { 0.0 }, c.accent), StrokeKind::Inside);
                }
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(b.shrink2(vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                let mut done = j.done[r];
                if ui.checkbox(&mut done, "").changed() {
                    toggle = Some(r);
                }
                let y = j.pattern.work_yarn(r);
                let (s, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                ui.painter().rect(s, 4, col(y.rgb), Stroke::new(1.0, c.muted), StrokeKind::Inside);
                ui.add_sized([64.0, 24.0], egui::Label::new(RichText::new(format!("Row {}", r + 1)).family(heading_family())));
                let text = row_text(&j.pattern, r, left, terms);
                let shown = if done { RichText::new(&text).color(c.muted) } else { RichText::new(&text) };
                ui.add(egui::Label::new(shown).truncate().selectable(false)).on_hover_text(&text);
                if resp.clicked() {
                    go = Some(r);
                }
            }
        });
        if let Some(r) = go {
            j.go_to(r);
            f.seen = (j.row, j.stitch); // already in view, so do not jump the list
        }
        if let Some(r) = toggle {
            j.toggle_row(r);
        }
    }
}
