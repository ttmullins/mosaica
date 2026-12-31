//! Bringing in patterns bought or written elsewhere.
use super::detail::Origin;
use super::theme::pal;
use super::widgets::*;
use super::{Action, App};
use crate::pdf;
use crate::written::{Import, ReadOptions, Severity, Terms, guess_terms, read};
use eframe::egui::{self, RichText, TextureHandle, Ui, vec2};

pub struct State {
    pub text: String,
    pub name: String,
    pub o: ReadOptions,
    /// Read from a chart instead of from text. Used while the text box is empty.
    chart: Option<Import>,
    result: Option<Import>,
    read_from: Option<(String, ReadOptions)>,
    tex: Option<TextureHandle>,
    pub problem: Option<String>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            text: String::new(),
            name: String::new(),
            o: ReadOptions { starts_right: true, terms: Terms::Us },
            chart: None,
            result: None,
            read_from: None,
            tex: None,
            problem: None,
        }
    }
}

const EXAMPLE: &str = "Row 1 (Navy): 11 sc
Row 2 (Cream): 11 sc
Row 3 (Navy): 2 sc, [1 dc, 1 sc] x 4, 1 sc
Row 4 (Cream): 1 sc, [1 dc, 1 sc] x 5
Row 5 (Navy): 2 sc, *1 dc, 1 sc; repeat from * to last st, 1 sc
Row 6 (Cream): 11 sc
";

/// A file that has been read, before anything is shown.
pub struct Loaded {
    text: Result<String, String>,
    chart: Option<Import>,
    o: ReadOptions,
    pub result: Option<Import>,
}
impl Loaded {
    pub fn errors(&self) -> usize {
        self.result.as_ref().map_or(0, |r| r.issues.iter().filter(|i| i.severity == Severity::Error).count())
    }
}

/// Read a PDF or text file. Large charts take a moment.
pub fn read_file(path: &std::path::Path, o: ReadOptions) -> Loaded {
    let is_pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let mut chart = None;
    let text = match std::fs::read(path) {
        Err(e) => Err(format!("Could not open that file: {e}")),
        Ok(b) if is_pdf => {
            let (text, c) = pdf::import(&b, "Imported", ReadOptions { terms: Terms::Us, ..o });
            chart = c;
            if chart.is_some() { Ok(String::new()) } else { text }
        }
        Ok(b) => Ok(String::from_utf8_lossy(&b).into_owned()),
    };
    let o = ReadOptions { terms: text.as_ref().map_or(o.terms, |t| guess_terms(t)), ..o };
    let result = match &text {
        Ok(t) if !t.trim().is_empty() => Some(read(t, "Imported", o)),
        _ => chart.clone(),
    };
    Loaded { text, chart, o, result }
}

impl App {
    pub fn load_import(&mut self, path: &std::path::Path) {
        let r = read_file(path, self.import.o);
        let name: String = path.file_stem().map_or(String::new(), |n| n.to_string_lossy().chars().take(60).collect());
        self.place_import(r, name);
    }

    pub fn place_import(&mut self, r: Loaded, name: String) {
        let s = &mut self.import;
        (s.chart, s.o, s.name) = (r.chart, r.o, name);
        // Read again even if the text box looks the same as before.
        s.read_from = None;
        match r.text {
            Ok(t) => (s.text, s.problem) = (t, None),
            Err(e) => (s.text, s.problem) = (String::new(), Some(e)),
        }
    }

    pub fn import_page(&mut self, ui: &mut Ui) {
        ui.heading("Import a pattern");
        ui.label(RichText::new("Open a PDF with written rows or a chart, or paste the text. Fix anything flagged on the right and the chart updates as you type.").weak());
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open PDF or text file").clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("Patterns", &["pdf", "txt"]).pick_file()
            {
                self.load_import(&p);
            }
            let s = &mut self.import;
            if ui.button("Show an example").clicked() {
                *s = State { text: EXAMPLE.into(), name: "Example".into(), ..Default::default() };
            }
            ui.separator();
            ui.label("First stitch is on the");
            ui.selectable_value(&mut s.o.starts_right, true, "right");
            ui.selectable_value(&mut s.o.starts_right, false, "left");
            ui.separator();
            ui.selectable_value(&mut s.o.terms, Terms::Us, "US terms");
            ui.selectable_value(&mut s.o.terms, Terms::Uk, "UK terms");
        });
        let s = &mut self.import;
        if let Some(p) = &s.problem {
            let c = pal(ui);
            ui.label(RichText::new(p).color(c.bad));
        }
        let key = (s.text.clone(), s.o);
        if s.read_from.as_ref() != Some(&key) {
            s.result = if s.text.trim().is_empty() { s.chart.clone() } else { Some(read(&s.text, "Imported", s.o)) };
            s.tex = None;
            s.read_from = Some(key);
        }
        ui.add_space(4.0);
        side_panel(ui, "import-side", true, 400.0, |ui| {
            self.import_side(ui);
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let size = ui.available_size();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let hint = if self.import.chart.is_some() { "This pattern was read from the chart in the PDF, so there is no text to check.\nTo use written rows instead, paste them here." } else { "Paste rows here, for example:\nRow 3: 2 sc, 1 dc, 5 sc" };
                ui.add(egui::TextEdit::multiline(&mut self.import.text).hint_text(hint).min_size(vec2(size.x - 16.0, size.y - 4.0)).desired_width(size.x - 16.0));
            });
        });
    }

    fn import_side(&mut self, ui: &mut Ui) {
        let c = pal(ui);
        let s = &mut self.import;
        let Some(r) = &s.result else {
            empty(ui, "Nothing to read yet", "Rows and problems will show here.");
            return;
        };
        let errors = r.issues.iter().filter(|i| i.severity == Severity::Error).count();
        let mut open = None;
        if let Some(p) = &r.pattern {
            ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("Name").char_limit(60).desired_width(f32::INFINITY));
            let label = if errors == 0 { "Use this pattern".to_string() } else { format!("Use it anyway, with {errors} problem{}", if errors == 1 { "" } else { "s" }) };
            let go = if errors == 0 { primary(ui, &label) } else { ui.button(&label).on_hover_text("Rows with problems will have plain sc where stitches are missing") };
            if go.clicked() {
                let mut q = p.clone();
                q.name = if s.name.trim().is_empty() { "Imported pattern".into() } else { s.name.trim().into() };
                open = Some(q);
            }
            ui.label(format!("{} rows read, {} stitches wide", r.rows_found, p.width));
            let tex = s.tex.get_or_insert_with(|| {
                let k = (800 / p.width.max(p.height())).clamp(1, 12);
                texture(ui.ctx(), "import", chart_pixels(p, k), true)
            });
            fit_image(ui, tex, aspect(p), vec2(ui.available_width(), (ui.available_height() * 0.5).min(330.0)), egui::Sense::hover());
        }
        if r.issues.is_empty() {
            ui.label(RichText::new("Every row adds up and can be worked.").color(c.accent));
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for i in &r.issues {
                ui.horizontal_top(|ui| {
                    let (tag, colour) = if i.severity == Severity::Error { ("Fix", c.bad) } else { ("Note", c.muted) };
                    ui.add_sized([38.0, 20.0], egui::Label::new(RichText::new(tag).color(colour).family(super::theme::heading_family())));
                    let place = i.row.map_or(String::new(), |r| format!("Row {r}: "));
                    ui.add(egui::Label::new(format!("{place}{}", i.text)).wrap());
                });
            }
        });
        if let Some(p) = open {
            self.ask(Action::Open(Box::new(p), Origin::New));
        }
    }
}
