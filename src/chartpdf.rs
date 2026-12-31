//! Reading charts that a PDF draws as shapes: squares or grid lines with an X in every stitch that
//! is worked tall. Big charts are split over pages, and the printed row and stitch numbers say
//! where each part belongs. Scanned charts are pictures and cannot be read this way.
use crate::pattern::{Kind, Pattern, Rgb, Row, Source, Yarn, default_yarns, new_id, now};
use crate::written::{Import, Issue, Severity, stated_widths};
use crate::yarn::YarnWeight;
use pdf_extract::{Dictionary, Document, MediaBox, Object, ObjectId, OutputDev, OutputError, Transform, content::Content};
use std::collections::{BTreeMap, BTreeSet, HashMap};

type Mat = [f64; 6];
const ID: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// First `a`, then `b`.
fn then(a: Mat, b: Mat) -> Mat {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}
fn put(m: Mat, x: f64, y: f64) -> (f64, f64) {
    (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5])
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}
impl Bounds {
    fn of(p: &[(f64, f64)]) -> Self {
        let f = |g: fn(f64, f64) -> f64, k: fn(&(f64, f64)) -> f64, s: f64| p.iter().map(k).fold(s, g);
        Self { x0: f(f64::min, |p| p.0, f64::MAX), y0: f(f64::min, |p| p.1, f64::MAX), x1: f(f64::max, |p| p.0, f64::MIN), y1: f(f64::max, |p| p.1, f64::MIN) }
    }
    fn w(&self) -> f64 {
        self.x1 - self.x0
    }
    fn h(&self) -> f64 {
        self.y1 - self.y0
    }
    fn mid(&self) -> (f64, f64) {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }
}

/// Text that belongs together, in page coordinates.
#[derive(Clone, Debug)]
struct Run {
    text: String,
    at: Bounds,
    size: f64,
}

#[derive(Default)]
struct Page {
    fills: Vec<(Bounds, Rgb)>,
    /// Straight stroked pieces.
    lines: Vec<((f64, f64), (f64, f64))>,
    runs: Vec<Run>,
}

fn num(o: &Object) -> f64 {
    match o {
        Object::Integer(i) => *i as f64,
        Object::Real(r) => *r as f64,
        _ => 0.0,
    }
}
fn real<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map_or(o, |p| p.1)
}

/// A page setting that may be kept further up the page tree.
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut d = page;
    for _ in 0..32 {
        if let Ok(o) = d.get(key) {
            return Some(real(doc, o));
        }
        d = real(doc, d.get(b"Parent").ok()?).as_dict().ok()?;
    }
    None
}

fn colour(v: &[f64]) -> Option<Rgb> {
    let b = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    match *v {
        [g] => Some([b(g); 3]),
        [r, g, bl] => Some([b(r), b(g), b(bl)]),
        [c, m, y, k] => Some([c, m, y].map(|q| b((1.0 - q) * (1.0 - k)))),
        _ => None,
    }
}

/// Collect the shapes a content stream draws.
fn shapes(doc: &Document, bytes: &[u8], res: Option<&Dictionary>, start: Mat, depth: usize, out: &mut Page) {
    let Ok(content) = Content::decode(bytes) else { return };
    let mut state = (start, [0u8; 3]);
    let mut stack = vec![];
    // Finished pieces of the current path, then the open one.
    let mut path: Vec<Vec<(f64, f64)>> = vec![];
    for op in &content.operations {
        let v: Vec<f64> = op.operands.iter().map(num).collect();
        let m = state.0;
        let (mut fill, mut stroke, mut done) = (false, false, false);
        match (op.operator.as_str(), v.as_slice()) {
            ("q", _) => stack.push(state),
            ("Q", _) => state = stack.pop().unwrap_or(state),
            ("cm", &[a, b, c, d, e, f]) => state.0 = then([a, b, c, d, e, f], m),
            ("g" | "rg" | "k" | "sc" | "scn", c) => state.1 = colour(c).unwrap_or(state.1),
            ("m", &[x, y]) => path.push(vec![put(m, x, y)]),
            ("l", &[x, y]) => {
                if let Some(p) = path.last_mut() {
                    p.push(put(m, x, y));
                }
            }
            // Only the outline's extent matters for curves.
            ("c" | "v" | "y", c) if c.len() >= 4 => {
                if let Some(p) = path.last_mut() {
                    p.push(put(m, c[c.len() - 2], c[c.len() - 1]));
                }
            }
            ("h", _) => {
                if let Some(p) = path.last_mut() {
                    p.extend(p.first().copied());
                }
            }
            ("re", &[x, y, w, h]) => path.push([(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)].map(|p| put(m, p.0, p.1)).to_vec()),
            ("f" | "F" | "f*", _) => fill = true,
            ("B" | "B*" | "b" | "b*", _) => (fill, stroke) = (true, true),
            ("S" | "s", _) => stroke = true,
            ("n", _) => done = true,
            ("Do", _) if depth < 6 => {
                let form = res
                    .and_then(|r| real(doc, r.get(b"XObject").ok()?).as_dict().ok())
                    .zip(op.operands.first().and_then(|n| n.as_name().ok()))
                    .and_then(|(x, n)| real(doc, x.get(n).ok()?).as_stream().ok());
                if let Some(s) = form.filter(|s| s.dict.get(b"Subtype").and_then(|n| n.as_name()).is_ok_and(|n| n == b"Form")) {
                    let own = s.dict.get(b"Matrix").ok().and_then(|o| real(doc, o).as_array().ok()).map(|a| a.iter().map(num).collect::<Vec<_>>());
                    let own: Mat = own.and_then(|a| a.try_into().ok()).unwrap_or(ID);
                    let inner = s.dict.get(b"Resources").ok().and_then(|o| real(doc, o).as_dict().ok()).or(res);
                    if let Ok(b) = s.decompressed_content() {
                        shapes(doc, &b, inner, then(own, m), depth + 1, out);
                    }
                }
            }
            _ => {}
        }
        if fill {
            out.fills.extend(path.iter().filter(|p| p.len() > 2).map(|p| (Bounds::of(p), state.1)));
        }
        if stroke {
            out.lines.extend(path.iter().flat_map(|p| p.windows(2).map(|w| (w[0], w[1]))));
        }
        if fill || stroke || done {
            path.clear();
        }
    }
}

struct Words {
    turn: Mat,
    runs: Vec<Run>,
}
impl OutputDev for Words {
    fn begin_page(&mut self, _: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, t: &Transform, width: f64, _: f64, font: f64, c: &str) -> Result<(), OutputError> {
        let m = then([t.m11, t.m12, t.m21, t.m22, t.m31, t.m32], self.turn);
        // Sideways text is never a row or stitch number.
        if m[0] <= 0.0 || m[1].abs() > 0.1 * m[0] {
            return Ok(());
        }
        let size = font * m[3].abs();
        let at = Bounds { x0: m[4], y0: m[5], x1: m[4] + width * font * m[0], y1: m[5] + 0.7 * size };
        match self.runs.last_mut() {
            Some(r) if (r.at.y0 - at.y0).abs() < 0.2 * size && (-0.3 * size..0.7 * size).contains(&(at.x0 - r.at.x1)) => {
                if at.x0 - r.at.x1 > 0.2 * size {
                    r.text.push(' ');
                }
                r.text.push_str(c);
                r.at.x1 = at.x1;
            }
            _ => self.runs.push(Run { text: c.into(), at, size }),
        }
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

fn page(doc: &Document, no: u32, id: ObjectId) -> Option<Page> {
    let dict = doc.get_dictionary(id).ok()?;
    let mb: Vec<f64> = inherited(doc, dict, b"MediaBox")?.as_array().ok()?.iter().map(|o| num(real(doc, o))).collect();
    let &[x0, y0, x1, y1] = mb.as_slice() else { return None };
    // Undo page rotation, so that up is up.
    let turn = match inherited(doc, dict, b"Rotate").map_or(0.0, num) as i64 {
        r if r.rem_euclid(360) == 90 => [0.0, -1.0, 1.0, 0.0, -y0, x1],
        r if r.rem_euclid(360) == 180 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
        r if r.rem_euclid(360) == 270 => [0.0, 1.0, -1.0, 0.0, y1, -x0],
        _ => ID,
    };
    let mut out = Page::default();
    let res = inherited(doc, dict, b"Resources").and_then(|o| o.as_dict().ok());
    shapes(doc, &doc.get_page_content(id).ok()?, res, turn, 0, &mut out);
    let mut words = Words { turn, runs: vec![] };
    pdf_extract::output_doc_page(doc, &mut words, no).ok()?;
    out.runs = words.runs;
    out.runs.iter_mut().for_each(|r| r.text = r.text.trim().into());
    Some(out)
}

/// Evenly spaced positions: start, spacing and how many.
#[derive(Clone, Copy, Debug)]
struct Steps {
    start: f64,
    pitch: f64,
    n: usize,
}
impl Steps {
    /// The longest evenly spaced stretch in a set of positions.
    fn find(mut v: Vec<f64>, near: f64) -> Option<Self> {
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < near);
        let mut gaps: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort_by(f64::total_cmp);
        let pitch = *gaps.get(gaps.len() / 2)?;
        let (mut best, mut from) = ((0, 1), 0);
        for i in 1..=v.len() {
            if i == v.len() || (v[i] - v[i - 1] - pitch).abs() > 0.15 * pitch {
                if i - from > best.1 {
                    best = (from, i - from);
                }
                from = i;
            }
        }
        // The average over the whole stretch, so that rounding does not add up.
        let (a, b) = (v[best.0], v[best.0 + best.1 - 1]);
        (best.1 > 1).then(|| Self { start: a, pitch: (b - a) / (best.1 - 1) as f64, n: best.1 })
    }
    fn index(&self, at: f64) -> Option<usize> {
        let i = ((at - self.start) / self.pitch).floor();
        (i >= 0.0 && i < self.n as f64).then_some(i as usize)
    }
    fn end(&self) -> f64 {
        self.start + self.pitch * self.n as f64
    }
}

/// Where the squares are: columns from the left and rows from the bottom.
fn grid(p: &Page) -> Option<(Steps, Steps)> {
    // Squares drawn one by one: the most common size of filled shape.
    let key = |b: &Bounds| ((b.w() * 10.0).round() as i64, (b.h() * 10.0).round() as i64);
    let mut sizes: HashMap<_, usize> = HashMap::new();
    let cells = p.fills.iter().map(|f| &f.0).filter(|b| (2.0..60.0).contains(&b.w()) && (0.4..2.5).contains(&(b.w() / b.h())));
    cells.clone().for_each(|b| *sizes.entry(key(b)).or_default() += 1);
    let fits = |c: &Steps, r: &Steps| c.n >= 8 && r.n >= 4 && c.n <= 1000 && r.n <= 1000 && (0.4..2.5).contains(&(c.pitch / r.pitch));
    if let Some((k, n)) = sizes.into_iter().max_by_key(|s| (s.1, s.0)) {
        let same: Vec<&Bounds> = cells.filter(|b| (key(b).0 - k.0).abs() <= 1 && (key(b).1 - k.1).abs() <= 1).collect();
        let near = k.0.min(k.1) as f64 * 0.02;
        if let (Some(c), Some(r)) = (Steps::find(same.iter().map(|b| b.x0).collect(), near), Steps::find(same.iter().map(|b| b.y0).collect(), near))
            && fits(&c, &r)
            && n * 10 >= c.n * r.n * 7
        {
            return Some((c, r));
        }
    }
    // Otherwise long lines, which some programs draw as thin filled strips.
    let mut lines = p.lines.clone();
    lines.extend(p.fills.iter().filter(|f| f.0.w().min(f.0.h()) < 1.5).map(|f| {
        let (b, (x, y)) = (f.0, f.0.mid());
        if b.w() > b.h() { ((b.x0, y), (b.x1, y)) } else { ((x, b.y0), (x, b.y1)) }
    }));
    let far = |up: bool| -> Vec<(f64, f64)> {
        lines.iter().filter_map(|(a, b)| {
            let (dx, dy) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
            if up { (dx < 0.1).then_some((a.0, dy)) } else { (dy < 0.1).then_some((a.1, dx)) }
        }).collect()
    };
    // Lines may come in pieces, so what counts is the length at each position.
    let spots = |v: Vec<(f64, f64)>| -> Vec<f64> {
        let mut sum: BTreeMap<i64, f64> = BTreeMap::new();
        v.iter().for_each(|(at, len)| *sum.entry((at * 5.0).round() as i64).or_default() += len);
        sum.into_iter().filter(|s| s.1 > 40.0).map(|s| s.0 as f64 / 5.0).collect()
    };
    let (mut c, mut r) = (Steps::find(spots(far(true)), 0.5)?, Steps::find(spots(far(false)), 0.5)?);
    (c.n, r.n) = (c.n - 1, r.n - 1);
    fits(&c, &r).then_some((c, r))
}

/// `12`, `12 A` or `R12`: the number and whatever letters follow it.
fn label(t: &str) -> Option<(usize, String)> {
    let t = t.trim_start_matches(['R', 'r', '#', ' ']);
    let n = t.chars().take_while(|c| c.is_ascii_digit()).count();
    let rest = t[n..].trim().trim_matches(['(', ')', '[', ']']);
    (n > 0 && n <= 4 && rest.len() <= 3 && rest.chars().all(|c| c.is_ascii_alphabetic())).then(|| (t[..n].parse().unwrap(), rest.to_uppercase()))
}

/// The numbering most labels agree on: the number of position 0 and the step (1 or -1).
fn numbering(seen: &[(usize, usize)]) -> Option<(i64, i64)> {
    let mut votes: HashMap<(i64, i64), BTreeSet<usize>> = HashMap::new();
    for &(at, n) in seen {
        for step in [1, -1] {
            votes.entry((n as i64 - step * at as i64, step)).or_default().insert(at);
        }
    }
    votes.into_iter().map(|(k, v)| (v.len(), k)).filter(|v| v.0 >= 2).max().map(|v| v.1)
}

struct Panel {
    page: u32,
    cols: usize,
    rows: usize,
    /// Row by row from the bottom, each from the left.
    marks: Vec<bool>,
    row_no: Option<(i64, i64)>,
    col_no: Option<(i64, i64)>,
    letters: HashMap<usize, String>,
    /// Colour of the marked squares in each row.
    shades: HashMap<usize, Rgb>,
}

fn panel(p: &Page, no: u32) -> Option<Panel> {
    let (c, r) = grid(p)?;
    let mut marks = vec![false; c.n * r.n];
    let inside = |b: &Bounds| {
        let (x, y) = b.mid();
        let (i, j) = (c.index(x)?, r.index(y)?);
        (b.w() <= 1.1 * c.pitch && b.h() <= 1.1 * r.pitch).then_some(j * c.n + i)
    };
    for (a, b) in &p.lines {
        let b = Bounds::of(&[*a, *b]);
        // Slanted strokes only, because upright and level ones are grid lines.
        if b.w() > 0.25 * c.pitch && b.h() > 0.25 * r.pitch && let Some(i) = inside(&b) {
            marks[i] = true;
        }
    }
    for (b, _) in &p.fills {
        let part = |v: f64, whole: f64| (0.15..0.85).contains(&(v / whole));
        if part(b.w(), c.pitch) && part(b.h(), r.pitch) && let Some(i) = inside(b) {
            marks[i] = true;
        }
    }
    for t in p.runs.iter().filter(|t| matches!(t.text.as_str(), "x" | "X" | "×" | "✕" | "✖" | "╳")) {
        if let Some(i) = inside(&t.at) {
            marks[i] = true;
        }
    }
    let (mut rows, mut cols, mut letters) = (vec![], vec![], HashMap::new());
    for t in &p.runs {
        let Some((n, l)) = label(&t.text) else { continue };
        let (x, y) = t.at.mid();
        let beside = (t.at.x1 <= c.start + 0.5 && t.at.x1 > c.start - 60.0) || (t.at.x0 >= c.end() - 0.5 && t.at.x0 < c.end() + 60.0);
        let above = (y < r.start && y > r.start - 40.0) || (y > r.end() && y < r.end() + 40.0);
        if beside && let Some(j) = r.index(y) {
            rows.push((j, n));
            if !l.is_empty() {
                letters.insert(j, l);
            }
        } else if above && l.is_empty() && t.size < 3.0 * c.pitch && let Some(i) = c.index(x) {
            cols.push((i, n));
        }
    }
    let mut shades = HashMap::new();
    for (b, rgb) in &p.fills {
        if b.w() > 0.85 * c.pitch && let Some(i) = inside(b).filter(|i| marks[*i]) {
            shades.entry(i / c.n).or_insert(*rgb);
        }
    }
    Some(Panel { page: no, cols: c.n, rows: r.n, marks, row_no: numbering(&rows), col_no: numbering(&cols), letters, shades })
}

/// `A - Oatmeal cream` in the key, with the colour of the swatch beside it.
fn named_yarn(pages: &[Page], letter: &str) -> Option<(String, Option<Rgb>)> {
    let mut plain = None;
    for p in pages {
        for t in &p.runs {
            let Some(rest) = t.text.strip_prefix(letter).map(str::trim_start) else { continue };
            let Some(name) = rest.strip_prefix(['-', '–', '=', ':']).map(str::trim) else { continue };
            if name.is_empty() || name.len() > 30 || !name.starts_with(char::is_alphabetic) {
                continue;
            }
            let (_, y) = t.at.mid();
            let swatch = p.fills.iter().filter(|(b, _)| b.y0 < y && b.y1 > y && b.h() < 60.0 && b.w() < 90.0 && b.x1 <= t.at.x0 + 1.0 && b.x1 > t.at.x0 - 40.0).max_by(|a, b| a.0.x1.total_cmp(&b.0.x1));
            if let Some(s) = swatch {
                return Some((name.into(), Some(s.1)));
            }
            plain.get_or_insert((name.to_string(), None));
        }
    }
    plain
}

/// `None` when the file has no chart drawn as shapes.
pub fn read(bytes: &[u8], text: &str, name: &str) -> Option<Import> {
    // Files come from anywhere, and the library can panic on odd ones.
    std::panic::catch_unwind(|| {
        let doc = Document::load_mem(bytes).ok()?;
        let pages: Vec<(u32, Page)> = doc.get_pages().into_iter().take(400).filter_map(|(no, id)| Some((no, page(&doc, no, id)?))).collect();
        let panels: Vec<Panel> = pages.iter().filter_map(|(no, p)| panel(p, *no)).collect();
        let pages: Vec<Page> = pages.into_iter().map(|p| p.1).collect();
        assemble(panels, &pages, text, name)
    })
    .ok()
    .flatten()
}

fn assemble(mut panels: Vec<Panel>, pages: &[Page], text: &str, name: &str) -> Option<Import> {
    let error = |text: &str| Import { pattern: None, issues: vec![Issue { severity: Severity::Error, row: None, text: text.into() }], rows_found: 0 };
    let marked = |p: &Panel| p.marks.contains(&true);
    // A preview of the finished piece has squares too, but no numbers and no marks.
    if panels.iter().any(|p| p.row_no.is_some()) {
        panels.retain(|p| p.row_no.is_some());
    } else {
        panels.retain(marked);
    }
    if panels.is_empty() {
        return None;
    }
    if !panels.iter().any(marked) {
        return Some(error("This PDF has a chart, but no X marks were found in its squares. Mosaica can only read charts that mark the tall stitches."));
    }
    if panels.len() > 1 && panels.iter().any(|p| p.row_no.is_none() || p.col_no.is_none()) {
        return Some(error("The chart is spread over several pages without row and stitch numbers on each, so the parts could not be joined."));
    }
    let mut issues = vec![];
    // Stitch 1 is at the right on most charts, for right-handed makers.
    let from_right = panels.iter().filter(|p| p.col_no.is_none_or(|n| n.1 < 0)).count() * 2 >= panels.len();
    let mut cells: HashMap<(i64, i64), bool> = HashMap::new();
    let (mut letters, mut shades, mut clash): (BTreeMap<i64, String>, BTreeMap<i64, Rgb>, BTreeSet<i64>) = Default::default();
    for p in &panels {
        let (r0, rs) = p.row_no.unwrap_or((1, 1));
        let (c0, cs) = p.col_no.unwrap_or((p.cols as i64, -1));
        for j in 0..p.rows {
            let row = r0 + rs * j as i64;
            if let Some(l) = p.letters.get(&j) {
                letters.entry(row).or_insert(l.clone());
            }
            if let Some(s) = p.shades.get(&j) {
                shades.entry(row).or_insert(*s);
            }
            for i in 0..p.cols {
                let v = p.marks[j * p.cols + i];
                // Parts may overlap, but then they have to agree.
                if *cells.entry((row, c0 + cs * i as i64)).or_insert(v) != v {
                    clash.insert(row);
                }
            }
        }
    }
    let (first, last) = (cells.keys().map(|k| k.0).min()?, cells.keys().map(|k| k.0).max()?);
    let (left, right) = (cells.keys().map(|k| k.1).min()?, cells.keys().map(|k| k.1).max()?);
    let (w, h) = ((right - left + 1) as usize, (last - first + 1) as usize);
    if first < 0 || w > 1000 || h > 1000 {
        return Some(error("The numbers beside the chart do not add up, so its parts could not be joined."));
    }

    let mut grid: Vec<Vec<bool>> = vec![];
    for r in first..=last {
        let mut row: Vec<bool> = (left..=right).map(|c| cells.get(&(r, c)).copied().unwrap_or(false)).collect();
        let gaps = (left..=right).filter(|c| !cells.contains_key(&(r, *c))).count();
        if gaps > 0 {
            issues.push(Issue { severity: Severity::Error, row: Some(r as usize), text: format!("{gaps} stitches of this row are not on any chart page.") });
        }
        if clash.contains(&r) {
            issues.push(Issue { severity: Severity::Error, row: Some(r as usize), text: "Two chart pages show this row differently. The first was kept.".into() });
        }
        if from_right {
            row.reverse();
        }
        grid.push(row);
    }
    let rows_found = grid.len();
    let mut note = |text: String| issues.push(Issue { severity: Severity::Warning, row: None, text });
    let used: Vec<String> = BTreeSet::from_iter(panels.iter().map(|p| p.page)).iter().map(u32::to_string).collect();
    note(match used.as_slice() {
        [one] => format!("Read from the chart on page {one}."),
        [a, .., b] => format!("Joined from {} chart pages, {a} to {b}.", used.len()),
        [] => String::new(),
    });

    // Plain edge stitches are often described in words instead of drawn.
    let stated = stated_widths(text).into_iter().filter(|s| *s > w && *s <= w + 12 && (*s - w) % 2 == 0).min();
    let touching = grid.iter().any(|r| r[0] || r[w - 1]);
    let edge = stated.map_or(usize::from(touching), |s| (s - w) / 2);
    if edge > 0 {
        note(format!("The chart leaves out the edge stitches, so {edge} plain sc {} added at each side. That makes {} stitches.", if edge == 1 { "was" } else { "were" }, w + 2 * edge));
    }
    let plain = vec![false; edge];
    let mut rows: Vec<Vec<bool>> = grid.into_iter().map(|r| [&plain[..], &r, &plain].concat()).collect();

    // Yarns by letter where the chart gives them, else two in turn.
    let mut order: Vec<String> = vec![];
    letters.values().for_each(|l| if !order.contains(l) { order.push(l.clone()) });
    let mut yarn: Vec<u8> = (first..=last).map(|r| letters.get(&r).and_then(|l| order.iter().position(|o| o == l)).map_or(255, |i| i.min(254) as u8)).collect();
    let mut yarns = default_yarns();
    if (2..=24).contains(&order.len()) {
        for i in 0..yarn.len() {
            if yarn[i] == 255 {
                yarn[i] = if i >= 2 { yarn[i - 2] } else { (i % 2) as u8 };
            }
        }
        yarns = order
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let named = named_yarn(pages, l);
                let shade = (first..=last).zip(&yarn).filter(|(_, y)| **y == i as u8).find_map(|(r, _)| shades.get(&r).copied());
                let rgb = named.as_ref().and_then(|n| n.1.or_else(|| crate::yarn::named(&n.0))).or(shade);
                Yarn::new(&named.map_or(format!("Yarn {l}"), |n| n.0), rgb.unwrap_or(yarns[i % 2].rgb))
            })
            .collect();
    } else {
        yarn.iter_mut().enumerate().for_each(|(i, y)| *y = (i % 2) as u8);
    }

    // A tall stitch in row 2 reaches down into a foundation row that the chart does not show.
    let mut notes = String::new();
    if first == 1 && h > 2 && rows[1].contains(&true) && !rows[0].contains(&true) {
        rows.insert(0, vec![false; w + 2 * edge]);
        yarn.insert(0, yarn[1]);
        let said = "The chart starts above a foundation row of plain sc, so that was added as row 1. Row numbers here are one higher than in the PDF.";
        note(said.into());
        notes = said.into();
    } else if first > 1 {
        note(format!("The chart starts at row {first}, so that is row 1 here."));
    }

    let weight = YarnWeight::Medium;
    let mut pattern = Pattern {
        id: new_id(),
        name: name.into(),
        theme: "Imported".into(),
        kind: Kind::Custom,
        source: Source::Imported,
        created: now(),
        width: w + 2 * edge,
        rows: rows.into_iter().zip(yarn).map(|(dc, yarn)| Row { yarn, dc }).collect(),
        yarns,
        weight,
        gauge: weight.gauge(),
        reversible: false,
        notes,
    };
    let mut bad: BTreeMap<usize, usize> = BTreeMap::new();
    pattern.problems().iter().for_each(|p| *bad.entry(p.0 + 1).or_default() += 1);
    issues.extend(bad.into_iter().map(|(r, n)| Issue { severity: Severity::Error, row: Some(r), text: format!("{n} dc cannot be worked here (above another dc, in the first two rows, or in an edge stitch).") }));
    issues.sort_by_key(|i| (i.severity != Severity::Error, i.row));
    pattern.repair();
    Some(Import { pattern: Some(pattern), issues, rows_found })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_extract::Stream;
    use std::fmt::Write;

    fn dict(v: Vec<(&str, Object)>) -> Dictionary {
        Dictionary::from_iter(v)
    }
    fn made(pages: &[String], rotate: i64) -> Vec<u8> {
        let mut d = Document::with_version("1.4");
        let tree = d.new_object_id();
        let font = d.add_object(dict(vec![("Type", "Font".into()), ("Subtype", "Type1".into()), ("BaseFont", "Helvetica".into()), ("Encoding", "WinAnsiEncoding".into())]));
        let kids: Vec<Object> = pages
            .iter()
            .map(|p| {
                let c = d.add_object(Stream::new(Dictionary::new(), p.clone().into_bytes()));
                d.add_object(dict(vec![("Type", "Page".into()), ("Parent", tree.into()), ("Contents", c.into())])).into()
            })
            .collect();
        let fonts = dict(vec![("F1", font.into())]);
        d.objects.insert(tree, dict(vec![
            ("Type", "Pages".into()), ("Count", (kids.len() as i64).into()), ("Kids", kids.into()), ("Rotate", rotate.into()),
            ("MediaBox", vec![0.into(), 0.into(), 612.into(), 792.into()].into()), ("Resources", dict(vec![("Font", fonts.into())]).into()),
        ]).into());
        let root = d.add_object(dict(vec![("Type", "Catalog".into()), ("Pages", tree.into())]));
        d.trailer.set("Root", root);
        let mut out = vec![];
        d.save_to(&mut out).unwrap();
        out
    }
    fn say(s: &mut String, x: f64, y: f64, t: &str) {
        write!(s, "BT /F1 6 Tf 1 0 0 1 {x} {y} Tm ({t}) Tj ET\n").unwrap();
    }

    const W: usize = 40;
    const H: usize = 24;
    /// Row 1 is plain, row 2 has marks (over a foundation), and nothing sits above a mark.
    fn tall(r: usize, c: usize) -> bool {
        r >= 2 && (r * 7 + c * 5 + (r / 3) * (c / 4)) % 9 < 4 && !tall(r - 1, c)
    }

    enum Draw {
        Squares,
        Lines,
    }
    /// Rows `r` and stitches `c` (from 1) with stitch 1 at the right.
    fn part(r: std::ops::RangeInclusive<usize>, c: std::ops::RangeInclusive<usize>, how: Draw) -> String {
        let (px, py, k) = (60.0, 100.0, 9.05);
        let mut s = String::from("0 0 1 RG n 40 700 m 570 700 l S\n");
        let (rows, cols) = (r.clone().count(), c.clone().count());
        for (j, row) in r.enumerate() {
            let y = py + j as f64 * k;
            say(&mut s, 40.0, y + 2.0, &row.to_string());
            say(&mut s, px + cols as f64 * k + 4.0, y + 2.0, &format!("{row} {}", if row % 2 == 1 { "A" } else { "B" }));
            for (i, col) in c.clone().rev().enumerate() {
                let x = px + i as f64 * k;
                if matches!(how, Draw::Squares) {
                    write!(s, "{} rg n {x:.3} {y:.3} {k} {k} re f*\n", if row % 2 == 1 { ".9 .8 .7" } else { ".5 .6 .5" }).unwrap();
                }
                if tall(row, col) {
                    match how {
                        Draw::Squares => write!(s, "n {} {} m {} {} l S n {} {} m {} {} l S\n", x + 2.0, y + 2.0, x + 7.0, y + 7.0, x + 2.0, y + 7.0, x + 7.0, y + 2.0).unwrap(),
                        Draw::Lines => say(&mut s, x + 2.5, y + 2.5, "X"),
                    }
                }
            }
        }
        for i in 0..=cols {
            let x = px + i as f64 * k;
            write!(s, "n {x:.3} {py} m {x:.3} {} l S\n", py + rows as f64 * k).unwrap();
        }
        for j in 0..=rows {
            let y = py + j as f64 * k;
            write!(s, "n {px} {y:.3} m {} {y:.3} l S\n", px + cols as f64 * k).unwrap();
        }
        for (i, col) in c.rev().enumerate().filter(|(_, c)| c % 5 == 0 || *c == 1) {
            say(&mut s, px + i as f64 * k + 1.5, py - 10.0, &col.to_string());
        }
        s
    }
    fn check(i: &Import) {
        assert!(!i.issues.iter().any(|i| i.severity == Severity::Error), "{:?}", i.issues);
        let p = i.pattern.as_ref().unwrap();
        assert_eq!((p.width, p.height(), i.rows_found), (W + 2, H + 1, H));
        for r in 1..=H {
            for c in 1..=W {
                assert_eq!(p.rows[r].dc[W + 1 - c], tall(r, c), "row {r} stitch {c}");
            }
        }
    }

    #[test]
    fn joins_the_parts_of_a_chart_in_any_order() {
        let cover = "0.95 0.92 0.8 rg n 50 300 20 20 re f\n0.1 0.25 0.17 rg 300 300 m 320 300 l 320 320 l 300 320 l h b\nBT /F1 10 Tf 1 0 0 1 78 306 Tm (A - Oatmeal cream) Tj ET BT /F1 10 Tf 1 0 0 1 328 306 Tm (B - Deep forest green) Tj ET\n".to_string();
        let pages = [cover, part(13..=24, 21..=40, Draw::Squares), part(1..=12, 1..=20, Draw::Squares), part(1..=12, 21..=40, Draw::Squares), part(13..=24, 1..=20, Draw::Squares)];
        let i = read(&made(&pages, 0), "Chain 43. 42 stitches.", "t").unwrap();
        check(&i);
        let p = i.pattern.unwrap();
        assert_eq!((p.row_yarn(1).name.as_str(), p.row_yarn(1).rgb), ("Oatmeal cream", [242, 235, 204]));
        assert_eq!((p.row_yarn(0).name.as_str(), p.row_yarn(2).rgb), ("Deep forest green", [26, 64, 43]));
        // A missing page is reported, not papered over.
        let i = read(&made(&pages[..4], 0), "", "t").unwrap();
        assert_eq!(i.issues.iter().filter(|i| i.severity == Severity::Error && i.text.contains("not on any chart page")).count(), 12);
    }

    #[test]
    fn reads_grid_lines_with_letters_and_turned_pages() {
        check(&read(&made(&[part(1..=24, 1..=40, Draw::Lines)], 0), "", "t").unwrap());
        let turned = format!("q 0 1 -1 0 612 0 cm\n{}Q\n", part(1..=24, 1..=40, Draw::Lines));
        check(&read(&made(&[turned], 90), "", "t").unwrap());
    }

    #[test]
    fn files_without_a_chart_are_left_to_the_text_reader() {
        assert!(read(b"not a pdf", "", "t").is_none());
        assert!(read(&made(&["BT /F1 9 Tf 50 700 Td (Row 1: sc 12) Tj ET".into()], 0), "", "t").is_none());
        let p = crate::library::design("trellis").pattern(Kind::Square);
        let own = crate::pdf::export(&p, false, Default::default());
        assert!(crate::pdf::import(&own, "t", crate::written::ReadOptions { starts_right: true, terms: Default::default() }).1.is_none(), "written rows come first");
    }
}
