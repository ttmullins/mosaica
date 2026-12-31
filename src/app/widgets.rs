//! Shared drawing: the chart, the fabric preview, yarn controls and small helpers.
use super::theme::{Palette, heading_family, pal};
use crate::pattern::{Pattern, Rgb, Yarn};
use crate::pdf::ink_on;
use crate::project::Mark;
use crate::yarn::shelf;
use eframe::egui::{self, Align2, Color32, ColorImage, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2};

pub fn col(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn title(text: &str) -> RichText {
    RichText::new(text).size(17.0).family(heading_family())
}

pub fn primary(ui: &mut Ui, text: &str) -> Response {
    let p = pal(ui);
    ui.add(egui::Button::new(RichText::new(text).color(p.on_accent).family(heading_family())).fill(p.accent).stroke(Stroke::new(1.0, p.accent)).min_size(vec2(0.0, 36.0)))
}

pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> Response {
    let p = pal(ui);
    egui::Frame::new().fill(p.card).stroke(Stroke::new(1.0, p.line)).corner_radius(8).inner_margin(14).show(ui, add).response
}

pub fn chart_pixels(p: &Pattern, scale: usize) -> ColorImage {
    let (w, h) = (p.width, p.height());
    let mut px = Vec::with_capacity(w * h * scale * scale);
    for r in (0..h).rev() {
        let row: Vec<Color32> = (0..w).flat_map(|x| std::iter::repeat_n(col(p.shown_rgb(r, x)), scale)).collect();
        for _ in 0..scale {
            px.extend_from_slice(&row);
        }
    }
    ColorImage::new([w * scale, h * scale], px)
}

/// A drawing of the worked fabric: small V-shaped tops for sc, long posts for mosaic dc.
pub fn fabric_pixels(p: &Pattern) -> ColorImage {
    let (w, h) = (p.width, p.height());
    let s = (1600 / w.max(h)).clamp(4, 12);
    let mut tile = [vec![0f32; s * s], vec![0f32; s * s], vec![0f32; s * s]];
    for y in 0..s {
        for x in 0..s {
            let (fx, fy) = ((x as f32 + 0.5) / s as f32, (y as f32 + 0.5) / s as f32);
            let side = (fx - 0.5).abs() * 2.0;
            // sc: a V across the cell with a shaded groove under it.
            let v = (fy - (0.72 - side * 0.45)).abs();
            tile[0][y * s + x] = 1.05 - (v * 0.75).min(0.34) - if side > 0.86 { 0.13 } else { 0.0 };
            // Post of a dc: rounded, darker at the sides, with a slanting yarn-over.
            let round = 1.08 - side.powi(3) * 0.42;
            let twist = (((fx + fy) * 2.0).fract() - 0.5).abs() * 0.16;
            tile[1][y * s + x] = round - twist;
            // Foot of the post, where it enters the loop.
            tile[2][y * s + x] = round - twist - if fy > 0.8 { 0.22 } else { 0.0 };
        }
    }
    let mut px = vec![Color32::BLACK; w * s * h * s];
    for r in 0..h {
        for x in 0..w {
            let c = p.shown_rgb(r, x);
            let t = if p.dc(r + 1, x) { &tile[2] } else if p.dc(r, x) { &tile[1] } else { &tile[0] };
            // A little irregularity keeps large plain areas from looking printed.
            let wobble = 1.0 + (((x * 31 + r * 17) % 7) as f32 - 3.0) * 0.008;
            let top = (h - 1 - r) * s;
            for y in 0..s {
                for i in 0..s {
                    let k = t[y * s + i] * wobble;
                    let f = |v: u8| (v as f32 * k + 6.0 * (k - 0.8).max(0.0)).clamp(0.0, 255.0) as u8;
                    px[(top + y) * w * s + x * s + i] = Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]));
                }
            }
        }
    }
    ColorImage::new([w * s, h * s], px)
}

pub fn texture(ctx: &egui::Context, name: &str, img: ColorImage, smooth: bool) -> TextureHandle {
    ctx.load_texture(name, img, if smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST })
}

/// Draw an image as large as fits, centred, honouring the fabric's proportions.
pub fn fit_image(ui: &mut Ui, tex: &TextureHandle, aspect: f32, space: Vec2, sense: Sense) -> (Response, Rect) {
    let (outer, resp) = ui.allocate_exact_size(space, sense);
    let size = if space.x / space.y > aspect { vec2(space.y * aspect, space.y) } else { vec2(space.x, space.x / aspect) };
    let rect = Rect::from_center_size(outer.center(), size);
    ui.painter().image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    (resp, rect)
}

/// Width divided by height of the finished piece.
pub fn aspect(p: &Pattern) -> f32 {
    (p.width as f32 / p.gauge.stitches) / (p.height() as f32 / p.gauge.rows)
}

#[derive(Clone)]
pub struct ChartView {
    pub zoom: f32,
    tex: Option<TextureHandle>,
}
impl Default for ChartView {
    fn default() -> Self {
        Self { zoom: 14.0, tex: None }
    }
}
impl ChartView {
    pub fn invalidate(&mut self) {
        self.tex = None;
    }
}

#[derive(Default)]
pub struct ChartOptions<'a> {
    pub left_handed: bool,
    /// Row being worked, with the range of stitches (working order) in the current group.
    pub current: Option<(usize, std::ops::Range<usize>)>,
    pub done: &'a [bool],
    pub marks: &'a [Mark],
    pub scroll_to_row: bool,
    /// The wheel is steering stitches, so it must not scroll the chart.
    pub wheel_taken: bool,
}

pub struct ChartHit {
    pub row: usize,
    pub col: usize,
}

/// Zoomable chart. Only visible cells get symbols, so large blankets stay smooth.
pub fn chart(ui: &mut Ui, p: &Pattern, view: &mut ChartView, o: &ChartOptions) -> (Response, Option<ChartHit>) {
    let c = pal(ui);
    if view.tex.is_none() {
        view.tex = Some(texture(ui.ctx(), "chart", chart_pixels(p, 1), false));
    }
    let tex = view.tex.clone().unwrap();
    let pinch = ui.input(|i| i.zoom_delta());
    if pinch != 1.0 && ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
        view.zoom = (view.zoom * pinch).clamp(3.0, 40.0);
    }
    let z = view.zoom;
    let (gl, gb) = (54.0, 24.0); // gutters: row numbers and stitch numbers
    let (w, h) = (p.width as f32 * z, p.height() as f32 * z);
    let mut source = egui::scroll_area::ScrollSource::default();
    source.mouse_wheel = !o.wheel_taken;
    let out = egui::ScrollArea::both().auto_shrink([false, false]).scroll_source(source).show(ui, |ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(w + 2.0 * gl, h + gb + 8.0), Sense::click_and_drag());
        let grid = Rect::from_min_size(rect.min + vec2(gl, 4.0), vec2(w, h));
        let clip = ui.clip_rect();
        let paint = ui.painter().clone();
        paint.image(tex.id(), grid, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        let cell = |r: usize, x: usize| Rect::from_min_size(pos2(grid.left() + x as f32 * z, grid.bottom() - (r + 1) as f32 * z), Vec2::splat(z));
        let row_at = |y: f32| ((grid.bottom() - y) / z).floor();
        let r_lo = row_at(clip.bottom()).max(0.0) as usize;
        let r_hi = (row_at(clip.top()).max(-1.0) + 1.0).min(p.height() as f32) as usize;
        let x_lo = ((clip.left() - grid.left()) / z).floor().max(0.0) as usize;
        let x_hi = (((clip.right() - grid.left()) / z).ceil().max(0.0) as usize).min(p.width);

        if z >= 7.0 {
            let k = z * 0.26;
            for r in r_lo..r_hi {
                for x in x_lo..x_hi {
                    if p.dc(r, x) {
                        let b = cell(r, x);
                        let s = Stroke::new((z * 0.09).max(1.0), col(ink_on(p.shown_rgb(r, x))));
                        paint.line_segment([b.min + Vec2::splat(k), b.max - Vec2::splat(k)], s);
                        paint.line_segment([pos2(b.right() - k, b.top() + k), pos2(b.left() + k, b.bottom() - k)], s);
                    }
                }
            }
            let line = |n: usize| Stroke::new(if n.is_multiple_of(10) { 1.4 } else { 0.6 }, Color32::from_rgba_unmultiplied(110, 122, 128, if n.is_multiple_of(10) { 230 } else { 130 }));
            for r in r_lo..=r_hi {
                let y = grid.bottom() - r as f32 * z;
                paint.line_segment([pos2(grid.left(), y), pos2(grid.right(), y)], line(r));
            }
            for x in x_lo..=x_hi {
                let n = if o.left_handed { x } else { p.width - x };
                let px = grid.left() + x as f32 * z;
                paint.line_segment([pos2(px, grid.top()), pos2(px, grid.bottom())], line(n));
            }
        }

        for (r, _) in o.done.iter().enumerate().filter(|(r, d)| **d && (r_lo..r_hi).contains(r)) {
            let b = cell(r, 0);
            paint.rect_filled(Rect::from_min_max(b.min, pos2(grid.right(), b.bottom())), 0, c.bg.gamma_multiply(0.45));
        }
        if let Some((r, range)) = &o.current
            && *r < p.height()
        {
            let row = Rect::from_min_max(cell(*r, 0).min, cell(*r, p.width - 1).max);
            paint.rect_stroke(row.expand(1.0), 2, Stroke::new(3.0, c.warm), StrokeKind::Outside);
            if !range.is_empty() {
                let (a, b) = (p.column(range.start, o.left_handed), p.column(range.end - 1, o.left_handed));
                let g = cell(*r, a).union(cell(*r, b));
                paint.rect_stroke(g.expand(2.0), 3, Stroke::new(4.0, c.accent), StrokeKind::Outside);
            }
            if o.scroll_to_row {
                let n = range.start.min(p.width - 1);
                ui.scroll_to_rect(cell(*r, p.column(n, o.left_handed)).expand(z * 6.0), Some(egui::Align::Center));
            }
        }
        for m in o.marks {
            if m.row < p.height() && m.col < p.width {
                let b = cell(m.row, m.col);
                paint.circle(b.center(), (z * 0.42).max(4.0), c.warm, Stroke::new(1.5, Color32::WHITE));
            }
        }

        // Row numbers stay in view while scrolling sideways; colour chips show each row's yarn.
        let gutter = |left: bool| {
            let x = if left { grid.left().max(clip.left() + gl) - gl } else { grid.right().min(clip.right() - gl) };
            paint.rect_filled(Rect::from_min_size(pos2(x, clip.top()), vec2(gl, clip.height())), 0, c.bg);
            let every = if z >= 11.0 { 1 } else if z >= 6.0 { 5 } else { 10 };
            for r in r_lo..r_hi {
                let b = cell(r, 0);
                let chip = if left { x + gl - 12.0 } else { x + 3.0 };
                paint.rect_filled(Rect::from_min_size(pos2(chip, b.top()), vec2(9.0, z)), 0, col(p.row_yarn(r).rgb));
                if (r + 1).is_multiple_of(every) || r == 0 {
                    let (pos, al) = if left { (pos2(x + gl - 16.0, b.center().y), Align2::RIGHT_CENTER) } else { (pos2(x + 16.0, b.center().y), Align2::LEFT_CENTER) };
                    let here = o.current.as_ref().is_some_and(|(k, _)| *k == r);
                    paint.text(pos, al, r + 1, FontId::proportional(if here { 14.0 } else { 11.5 }), if here { c.warm } else { c.muted });
                }
            }
        };
        gutter(true);
        gutter(false);
        let y = grid.bottom().min(clip.bottom() - gb);
        paint.rect_filled(Rect::from_min_size(pos2(clip.left(), y), vec2(clip.width(), gb + 6.0)), 0, c.bg);
        for x in x_lo..x_hi {
            let n = if o.left_handed { x + 1 } else { p.width - x };
            if n.is_multiple_of(10) || n == 1 {
                let px = grid.left() + (x as f32 + 0.5) * z;
                paint.text(pos2(px, y + 12.0), Align2::CENTER_CENTER, n, FontId::proportional(11.5), c.muted);
            }
        }

        let hit = resp.interact_pointer_pos().or(resp.hover_pos()).filter(|q| grid.contains(*q)).map(|q| ChartHit {
            row: (((grid.bottom() - q.y) / z) as usize).min(p.height() - 1),
            col: (((q.x - grid.left()) / z) as usize).min(p.width - 1),
        });
        (resp, hit)
    });
    out.inner
}

pub fn zoom_buttons(ui: &mut Ui, view: &mut ChartView) {
    if ui.button("−").on_hover_text("Zoom out (Ctrl + scroll)").clicked() {
        view.zoom = (view.zoom / 1.25).max(3.0);
    }
    if ui.button("+").on_hover_text("Zoom in (Ctrl + scroll)").clicked() {
        view.zoom = (view.zoom * 1.25).min(40.0);
    }
}

/// Colour and name for one yarn, with the shelf of ready-made colours. True if changed.
pub fn yarn_row(ui: &mut Ui, y: &mut Yarn, tag: &str) -> bool {
    let before = y.clone();
    ui.horizontal(|ui| {
        let picked = ui.color_edit_button_srgb(&mut y.rgb).on_hover_text("Mix any color");
        name(ui, &picked, &format!("Color of {}", y.name));
        // A name from the shelf should keep describing the color; a name typed in is left alone.
        if y.rgb != before.rgb && shelf().any(|s| y.name.starts_with(&s.name)) {
            y.name = crate::yarn::nearest_name(y.rgb).into();
        }
        ui.add(egui::TextEdit::singleline(&mut y.name).desired_width(118.0).char_limit(28)).on_hover_text(tag);
        ui.menu_button("Shelf", |ui| {
            ui.set_width(276.0);
            ui.label(RichText::new("Pick a yarn color").small().weak());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(5.0);
                for s in shelf() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                    let c = pal(ui);
                    let edge = if resp.hovered() || s.rgb == y.rgb { Stroke::new(2.5, c.accent) } else { Stroke::new(1.0, c.line) };
                    ui.painter().rect(r, 5, col(s.rgb), edge, StrokeKind::Inside);
                    if resp.on_hover_text(&s.name).clicked() {
                        *y = s;
                        ui.close();
                    }
                }
            });
        });
    });
    *y != before
}

pub fn progress_bar(ui: &mut Ui, frac: f32, width: f32) {
    let c = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
    ui.painter().rect_filled(r, 4, c.line);
    let mut f = r;
    f.set_width(r.width() * frac.clamp(0.0, 1.0));
    if frac > 0.0 {
        ui.painter().rect_filled(f, 4, c.accent);
    }
    resp.on_hover_text(format!("{:.0}% complete", frac * 100.0));
}

pub fn tab<T: PartialEq + Copy>(ui: &mut Ui, now: &mut T, value: T, text: &str) {
    if ui.selectable_label(*now == value, text).clicked() {
        *now = value;
    }
}

pub fn size_text(p: &Pattern, metric: bool) -> String {
    let (w, h) = p.size_in();
    if metric { format!("{:.0} x {:.0} cm", w * 2.54, h * 2.54) } else { format!("{w:.0} x {h:.0} in") }
}

pub fn length_text(yards: f32, metric: bool) -> String {
    if metric { format!("{:.0} m", yards * 0.9144) } else { format!("{yards:.0} yd") }
}

pub fn empty(ui: &mut Ui, head: &str, body: &str) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| {
        ui.label(title(head));
        ui.label(RichText::new(body).weak());
    });
}

/// Hook-and-loop teaching diagram. `tall` shows the mosaic dc, otherwise the sc. `t` runs 0..1.
pub fn stitch_diagram(ui: &mut Ui, tall: bool, t: f32, a: Rgb, b: Rgb) {
    let c: Palette = pal(ui);
    let width = ui.available_width().min(560.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 262.0), Sense::hover());
    let paint = ui.painter().with_clip_rect(rect);
    paint.rect(rect, 8, c.side, Stroke::new(1.0, c.line), StrokeKind::Inside);
    let n = 7;
    let step = (rect.width() - 120.0) / n as f32;
    let left = rect.left() + 60.0;
    let base = rect.bottom() - 66.0;
    let gap = 58.0;
    let target = 3usize;
    let x_of = |i: usize| left + (i as f32 + 0.5) * step;
    let thick = 7.0;
    let outline = |pts: Vec<Pos2>, colour: Rgb, w: f32| {
        paint.add(egui::Shape::line(pts.clone(), Stroke::new(w + 3.0, c.text.gamma_multiply(0.55))));
        paint.add(egui::Shape::line(pts, Stroke::new(w, col(colour))));
    };
    // Top of a stitch: two strands. Back loop is the upper one, front loop the lower one.
    let loops = |i: usize, y: f32, colour: Rgb| {
        let x = x_of(i);
        let arc = |lift: f32| (0..=8).map(|k| {
            let u = k as f32 / 8.0;
            pos2(x - step * 0.46 + u * step * 0.92, y - lift * (u * std::f32::consts::PI).sin())
        }).collect::<Vec<_>>();
        outline(arc(13.0), colour, thick);
        outline(arc(-9.0), colour, thick);
    };
    let post = |i: usize, from: f32, to: f32, colour: Rgb| {
        for s in [-1.0, 1.0] {
            outline(vec![pos2(x_of(i) + s * 5.0, from), pos2(x_of(i) + s * step * 0.26, to)], colour, thick);
        }
    };
    let ys = [base, base - gap, base - 2.0 * gap];
    let colours = [a, b, a];
    for r in 0..2 {
        for i in 0..n {
            if r == 1 {
                post(i, ys[0] - 12.0, ys[1] + 8.0, colours[1]);
            }
            loops(i, ys[r], colours[r]);
        }
        paint.text(pos2(rect.left() + 10.0, ys[r] - 2.0), Align2::LEFT_CENTER, format!("Row {}", r + 1), FontId::proportional(12.5), c.muted);
    }
    // Row 3, stitches already worked.
    for i in 0..target {
        post(i, ys[1] - 12.0, ys[2] + 8.0, colours[2]);
        loops(i, ys[2], colours[2]);
    }
    paint.text(pos2(rect.left() + 10.0, ys[2] - 2.0), Align2::LEFT_CENTER, "Row 3", FontId::proportional(12.5), c.muted);

    let entry = if tall { pos2(x_of(target), ys[0] + 9.0) } else { pos2(x_of(target), ys[1] - 13.0) };
    let grow = ((t - 0.5) / 0.3).clamp(0.0, 1.0);
    if grow > 0.0 {
        let from = if tall { ys[0] + 6.0 } else { ys[1] - 12.0 };
        let to = from + (ys[2] + 8.0 - from) * grow;
        post(target, from, to, colours[2]);
        if grow >= 1.0 {
            loops(target, ys[2], colours[2]);
        }
    }
    if t < 0.9 {
        let pulse = 15.0 + 3.0 * (t * 40.0).sin();
        paint.circle_stroke(entry, pulse, Stroke::new(3.0, c.warm));
        // Hook sliding in, then lifting the yarn.
        let slide = (t / 0.35).clamp(0.0, 1.0);
        let tip = if grow > 0.0 { pos2(x_of(target), entry.y + (ys[2] - 14.0 - entry.y) * grow) } else { entry + vec2((1.0 - slide) * 90.0, (1.0 - slide) * 34.0) };
        let tail = tip + vec2(118.0, 40.0);
        paint.line_segment([tip, tail], Stroke::new(9.0, c.text));
        paint.line_segment([tip, tail], Stroke::new(6.0, Color32::from_rgb(190, 198, 204)));
        paint.circle(tip, 6.5, Color32::from_rgb(190, 198, 204), Stroke::new(1.5, c.text));
    }
    let what = if tall { "front loop, two rows below" } else { "back loop, row below" };
    paint.text(pos2(rect.right() - 14.0, rect.top() + 18.0), Align2::RIGHT_CENTER, format!("Hook goes into the {what}"), FontId::proportional(13.5), c.warm);
}

/// Fabric built up to a given stitch, for the lessons.
pub fn fabric_so_far(ui: &mut Ui, p: &Pattern, row: usize, stitch: usize, left_handed: bool, size: f32) {
    let c = pal(ui);
    let z = size / p.width as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(size, z * p.height() as f32), Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(rect, 4, c.side);
    let worked = |r: usize, x: usize| r < row || (r == row && if left_handed { x } else { p.width - 1 - x } < stitch);
    for r in 0..=row.min(p.height() - 1) {
        for x in 0..p.width {
            if !worked(r, x) {
                continue;
            }
            let over = r + 1 < p.height() && worked(r + 1, x) && p.dc(r + 1, x);
            let yarn = p.row_yarn(if over { r + 1 } else { r });
            let b = Rect::from_min_size(pos2(rect.left() + x as f32 * z, rect.bottom() - (r + 1) as f32 * z), Vec2::splat(z));
            paint.rect_filled(b.shrink(0.5), 2, col(yarn.rgb));
            let shade = Stroke::new(z * 0.08, Color32::from_black_alpha(70));
            if over || p.dc(r, x) {
                for k in [0.32, 0.68] {
                    paint.line_segment([pos2(b.left() + z * k, b.top()), pos2(b.left() + z * k, b.bottom())], shade);
                }
            } else {
                paint.line_segment([pos2(b.left() + z * 0.12, b.top() + z * 0.35), pos2(b.center().x, b.top() + z * 0.72)], shade);
                paint.line_segment([pos2(b.right() - z * 0.12, b.top() + z * 0.35), pos2(b.center().x, b.top() + z * 0.72)], shade);
            }
        }
    }
}

/// Give a control a name for screen readers when nothing visible labels it.
pub fn name(ui: &Ui, r: &Response, text: &str) {
    ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(text));
}

/// Drop-down with a spoken name.
pub fn combo(ui: &mut Ui, spoken: &str, width: f32, now: &str, add: impl FnOnce(&mut Ui)) {
    let r = egui::ComboBox::from_id_salt(spoken).width(width).selected_text(now).show_ui(ui, add);
    name(ui, &r.response, spoken);
}

/// Slider with its label above, so it always fits a narrow panel.
pub fn slider<N: egui::emath::Numeric>(ui: &mut Ui, label: &str, v: &mut N, range: std::ops::RangeInclusive<N>, number: bool) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(label).small().weak());
        ui.spacing_mut().slider_width = ui.available_width() - if number { 64.0 } else { 4.0 };
        let r = ui.add(egui::Slider::new(v, range).show_value(number));
        name(ui, &r, label);
        r
    })
    .inner
}

/// Fixed-width column beside the main view. Contents must fit: egui answers an overflow by moving
/// the column's edge, which lets the main view slide underneath it.
pub fn side_panel(ui: &mut Ui, id: &str, right: bool, width: f32, add: impl FnOnce(&mut Ui)) {
    let id = id.to_owned();
    let what = id.clone();
    let (panel, margin) = if right {
        (egui::Panel::right(id), egui::Margin { left: 14, ..Default::default() })
    } else {
        (egui::Panel::left(id), egui::Margin { right: 14, ..Default::default() })
    };
    panel.resizable(false).exact_size(width).show_separator_line(false).frame(egui::Frame::new().inner_margin(margin)).show(ui, |ui| {
        let room = ui.available_width();
        ui.set_min_width(room);
        add(ui);
        debug_assert!(ui.min_rect().width() <= room + 1.0, "{what} is {} wide but has {room}", ui.min_rect().width());
    });
}
