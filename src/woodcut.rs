//! Redrawing a photo the way a chart designer would: find the main shapes, fill each with a flat
//! texture that differs from its neighbours, and draw a line where textures alone are not enough.
//!
//! Thresholding each stitch by brightness loses everything that differs only in colour (a green
//! door in a green hill) and turns texture into noise. Working on whole shapes avoids both.
use crate::yarn::oklab;
use image::{RgbImage, imageops::FilterType};
use std::collections::{HashMap, HashSet};

pub struct Look {
    /// 0..1, how many shapes and inner lines are kept.
    pub detail: f32,
    /// 0..1, how much texture is wiped away first.
    pub smooth: f32,
    /// -1..1, more light areas when raised.
    pub balance: f32,
    /// How strongly neighbours are given different textures.
    pub pull: f32,
    /// 0..2, how much ragged edges are rounded off, in stitches.
    pub round: f32,
    /// Leave a plain gap beside the main outlines.
    pub gap: bool,
    /// How much a shadow splits a shape; low keeps lit and shaded parts together.
    pub shade: f32,
}

type Lab = [f32; 3];

/// Colour counts for more than brightness: it is what separates shapes in a photo.
const CHROMA: f32 = 2.2;

fn gap(a: Lab, b: Lab) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Edge-keeping smoothing of a whole picture, for showing what the first step does.
pub fn calm_picture(px: &[[f32; 3]], w: usize, h: usize, r: usize) -> Vec<[f32; 3]> {
    calm(px, w, h, r)
}

/// Edge-keeping smoothing: each pixel takes the mean of whichever surrounding square is calmest.
fn calm(px: &[Lab], w: usize, h: usize, r: usize) -> Vec<Lab> {
    if r == 0 {
        return px.to_vec();
    }
    let sw = w + 1;
    let mut sum = vec![[0f64; 4]; sw * (h + 1)];
    for y in 0..h {
        let mut run = [0f64; 4];
        for x in 0..w {
            let p = px[y * w + x];
            for i in 0..3 {
                run[i] += p[i] as f64;
                run[3] += (p[i] * p[i]) as f64;
            }
            for i in 0..4 {
                sum[(y + 1) * sw + x + 1][i] = sum[y * sw + x + 1][i] + run[i];
            }
        }
    }
    let area = |x0: usize, y0: usize, x1: usize, y1: usize| {
        let n = ((x1 - x0) * (y1 - y0)) as f64;
        let mut m = [0f64; 4];
        for (i, v) in m.iter_mut().enumerate() {
            *v = (sum[y1 * sw + x1][i] - sum[y0 * sw + x1][i] - sum[y1 * sw + x0][i] + sum[y0 * sw + x0][i]) / n;
        }
        (m[3] - m[0] * m[0] - m[1] * m[1] - m[2] * m[2], [m[0] as f32, m[1] as f32, m[2] as f32])
    };
    let mut out = Vec::with_capacity(px.len());
    let half = r / 2;
    for y in 0..h {
        for x in 0..w {
            let (l, t) = (x.saturating_sub(r), y.saturating_sub(r));
            let (e, b) = ((x + r + 1).min(w), (y + r + 1).min(h));
            let (cl, cr) = (x.saturating_sub(half), (x + half + 1).min(w));
            let (ct, cb) = (y.saturating_sub(half), (y + half + 1).min(h));
            // Four corners and four sides.
            let best = [
                area(l, t, x + 1, y + 1),
                area(x, t, e, y + 1),
                area(l, y, x + 1, b),
                area(x, y, e, b),
                area(cl, t, cr, y + 1),
                area(cl, y, cr, b),
                area(l, ct, x + 1, cb),
                area(x, ct, e, cb),
            ]
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
            out.push(best.1);
        }
    }
    out
}

struct Sets(Vec<u32>);
impl Sets {
    fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] as usize != a {
            self.0[a] = self.0[self.0[a] as usize];
            a = self.0[a] as usize;
        }
        a
    }
}

struct Shape {
    n: f32,
    sum: [f32; 3],
}
impl Shape {
    fn mean(&self) -> Lab {
        [self.sum[0] / self.n, self.sum[1] / self.n, self.sum[2] / self.n]
    }
}

/// Split into shapes. Returns a shape number per pixel and the shapes.
fn shapes(px: &[Lab], w: usize, h: usize, cell: f32, detail: f32) -> (Vec<u32>, Vec<Shape>) {
    let mut edges: Vec<(f32, u32, u32)> = Vec::with_capacity(px.len() * 2);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if x + 1 < w {
                edges.push((gap(px[i], px[i + 1]), i as u32, i as u32 + 1));
            }
            if y + 1 < h {
                edges.push((gap(px[i], px[i + w]), i as u32, (i + w) as u32));
            }
        }
    }
    edges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    // Felzenszwalb and Huttenlocher: join while the step is no rougher than the shapes' insides.
    let mut s = Sets((0..px.len() as u32).collect());
    let mut size = vec![1f32; px.len()];
    let mut rough = vec![0f32; px.len()];
    let k = 0.10 * cell * cell;
    for &(d, a, b) in &edges {
        let (a, b) = (s.find(a as usize), s.find(b as usize));
        if a != b && d <= (rough[a] + k / size[a]).min(rough[b] + k / size[b]) {
            s.0[b] = a as u32;
            size[a] += size[b];
            rough[a] = d;
        }
    }
    let small = cell * cell * 2.0;
    for &(_, a, b) in &edges {
        let (a, b) = (s.find(a as usize), s.find(b as usize));
        if a != b && (size[a] < small || size[b] < small) {
            s.0[b] = a as u32;
            size[a] += size[b];
        }
    }
    let mut names: HashMap<usize, u32> = HashMap::new();
    let mut of = vec![0u32; px.len()];
    let mut list: Vec<Shape> = vec![];
    for i in 0..px.len() {
        let r = s.find(i);
        let id = *names.entry(r).or_insert_with(|| {
            list.push(Shape { n: 0.0, sum: [0.0; 3] });
            list.len() as u32 - 1
        });
        of[i] = id;
        let q = &mut list[id as usize];
        q.n += 1.0;
        for c in 0..3 {
            q.sum[c] += px[i][c];
        }
    }
    // Then join the pairs whose difference matters least, by area and colour, until few remain.
    let cells = px.len() as f32 / (cell * cell);
    let keep = ((cells / 18500.0).sqrt() * (18.0 + detail * detail * 200.0)) as usize;
    let mut next: Vec<HashSet<u32>> = vec![HashSet::new(); list.len()];
    borders(&of, w, h, |a, b| {
        next[a as usize].insert(b);
        next[b as usize].insert(a);
    });
    let price = |a: &Shape, b: &Shape| {
        let d = gap(a.mean(), b.mean());
        d * d * (a.n * b.n / (a.n + b.n) / (cell * cell)).powf(0.75)
    };
    let mut heap: std::collections::BinaryHeap<Pair> = Default::default();
    let mut age = vec![0u32; list.len()];
    for (a, n) in next.iter().enumerate() {
        for &b in n {
            if (a as u32) < b {
                heap.push(Pair(price(&list[a], &list[b as usize]), a as u32, b, 0, 0));
            }
        }
    }
    let mut left = list.len();
    let mut into: Vec<u32> = (0..list.len() as u32).collect();
    while left > 2 {
        let Some(Pair(p, a, b, ga, gb)) = heap.pop() else { break };
        if into[a as usize] != a || into[b as usize] != b || age[a as usize] != ga || age[b as usize] != gb {
            continue;
        }
        if left <= keep && p > 0.0025 {
            break;
        }
        let (a, b) = if list[a as usize].n >= list[b as usize].n { (a, b) } else { (b, a) };
        into[b as usize] = a;
        left -= 1;
        let (bn, bs) = (list[b as usize].n, list[b as usize].sum);
        let q = &mut list[a as usize];
        q.n += bn;
        for c in 0..3 {
            q.sum[c] += bs[c];
        }
        age[a as usize] += 1;
        for c in std::mem::take(&mut next[b as usize]) {
            next[c as usize].remove(&b);
            if c != a {
                next[a as usize].insert(c);
                next[c as usize].insert(a);
            }
        }
        for &c in &next[a as usize] {
            heap.push(Pair(price(&list[a as usize], &list[c as usize]), a, c, age[a as usize], age[c as usize]));
        }
    }
    let mut new = vec![u32::MAX; list.len()];
    let mut out = vec![];
    let mut old: Vec<Option<Shape>> = list.into_iter().map(Some).collect();
    for v in &mut of {
        let mut r = *v;
        while into[r as usize] != r {
            r = into[r as usize];
        }
        if new[r as usize] == u32::MAX {
            new[r as usize] = out.len() as u32;
            out.push(old[r as usize].take().unwrap());
        }
        *v = new[r as usize];
    }
    (of, out)
}

/// Cheapest first out of the heap.
struct Pair(f32, u32, u32, u32, u32);
impl PartialEq for Pair {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o).is_eq()
    }
}
impl Eq for Pair {}
impl PartialOrd for Pair {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Pair {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        // Ties are broken by shape number, so the same picture always gives the same pattern.
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1)).then(o.2.cmp(&self.2))
    }
}

fn borders(of: &[u32], w: usize, h: usize, mut f: impl FnMut(u32, u32)) {
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if x + 1 < w && of[i] != of[i + 1] {
                f(of[i], of[i + 1]);
            }
            if y + 1 < h && of[i] != of[i + w] {
                f(of[i], of[i + w]);
            }
        }
    }
}

/// Flat textures a shape can be filled with, by how light they look from a distance: plain dark,
/// dots, stripes, upright stripes, dark dots, plain light.
pub const TONES: [f32; 6] = [0.0, 0.13, 0.5, 0.5, 0.75, 1.0];
const PLAIN_LIGHT: u8 = TONES.len() as u8 - 1;

/// Which way a texture runs: 0 none, 1 dots, 2 along the rows, 3 upright.
const RUNS: [u8; 6] = [0, 1, 2, 3, 1, 0];

/// 1 for textures that cannot be told apart, 0 for ones that clearly differ.
fn alike(a: u8, b: u8) -> f32 {
    let (i, j) = (a as usize, b as usize);
    let close = (1.0 - (TONES[i] - TONES[j]).abs() / 0.5).max(0.0);
    if RUNS[i] != RUNS[j] && RUNS[i] != 0 && RUNS[j] != 0 { close * 0.45 } else { close }
}

/// Two shapes and how strongly they meet: length of the shared edge in cells, or less for shapes
/// that are only close to each other.
struct Meet {
    a: u32,
    b: u32,
    len: f32,
}

/// A texture for every shape: close to its own brightness, but clearly different from the shapes
/// around it. `eye` is how much each shape draws the eye, from 0 to 1, and `tall` its usual height in
/// stitches.
fn tones(list: &[Shape], meets: &[Meet], eye: &[f32], tall: &[f32], cell: f32, o: &Look) -> Vec<u8> {
    let n = list.len();
    let mut near: Vec<Vec<(usize, f32, f32)>> = vec![vec![]; n];
    for m in meets {
        let (a, b) = (m.a as usize, m.b as usize);
        let d = gap(list[a].mean(), list[b].mean());
        near[a].push((b, m.len, d));
        near[b].push((a, m.len, d));
    }
    // Spread brightness over the whole range by area, half way to an even spread.
    let mut by: Vec<usize> = (0..n).collect();
    by.sort_by(|a, b| list[*a].mean()[0].total_cmp(&list[*b].mean()[0]));
    let all: f32 = list.iter().map(|s| s.n).sum();
    let mut rank = vec![0.0; n];
    let mut run = 0.0;
    for i in by {
        rank[i] = (run + list[i].n / 2.0) / all;
        run += list[i].n;
    }
    let goal: Vec<f32> = (0..n)
        .map(|i| {
            let l = list[i].mean()[0];
            // Push away from the surroundings, as the eye does.
            let (s, k) = near[i].iter().fold((0.0, 0.0), |(s, k), &(j, len, _)| (s + list[j].mean()[0] * len, k + len));
            let around = if k > 0.0 { s / k } else { l };
            0.6 * l + 0.4 * rank[i] + 0.5 * (l - around) + 0.35 * o.balance - 0.06
        })
        .collect();
    let own = |i: usize, t: u8| {
        // Upright textures take more double crochet and suit small shapes, not whole fields.
        // In a low band they would break up into dashes.
        let effort = if RUNS[t as usize] == 3 { 6.0 * (list[i].n / (cell * cell) / 600.0).powf(1.5) + 12.0 * (10.0 - tall[i]).max(0.0) } else { 0.0 };
        (TONES[t as usize] - goal[i]).powi(2) * 9.0 * (list[i].n.sqrt() / cell).min(45.0) + effort
    };
    let kinds = TONES.len() as u8;
    let price = |i: usize, k: u8, t: &[u8]| {
        let clash: f32 = near[i]
            .iter()
            .map(|&(j, len, d)| o.pull * len * (d / 0.16).min(1.5) * (1.0 + 8.0 * eye[i].max(eye[j])) * alike(k, t[j]))
            .sum();
        own(i, k) + clash
    };
    let mut t: Vec<u8> = (0..n).map(|i| (0..kinds).min_by(|a, b| own(i, *a).total_cmp(&own(i, *b))).unwrap()).collect();
    // Start loose and settle slowly, so a poor first choice can still be undone. The numbers are
    // random but always the same, so a picture always gives the same pattern.
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut roll = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 24) as f32
    };
    const ROUNDS: usize = 500;
    for round in 0..ROUNDS + 30 {
        let heat = 30.0 * (0.002f32).powf(round as f32 / ROUNDS as f32);
        for i in 0..n {
            let k = ((roll() * kinds as f32) as u8).min(kinds - 1);
            let worse = price(i, k, &t) - price(i, t[i], &t);
            if worse < 0.0 || (round < ROUNDS && roll() < (-worse / heat).exp()) {
                t[i] = k;
            }
        }
    }
    for i in 0..n {
        t[i] = (0..kinds).min_by(|a, b| price(i, *a, &t).total_cmp(&price(i, *b, &t))).unwrap();
    }
    t
}

/// How much each shape draws the eye: vivid against the rest of the picture, and near the middle.
fn draws_eye(list: &[Shape], of: &[u32], w: usize, h: usize) -> Vec<f32> {
    let all: f32 = list.iter().map(|s| s.n).sum();
    let mut mid = vec![[0f32; 2]; list.len()];
    for (i, &s) in of.iter().enumerate() {
        mid[s as usize][0] += (i % w) as f32 / w as f32 - 0.5;
        mid[s as usize][1] += (i / w) as f32 / h as f32 - 0.5;
    }
    list.iter()
        .zip(&mid)
        .map(|(s, m)| {
            let (x, y) = (m[0] / s.n, m[1] / s.n);
            let central = (1.0 - 1.6 * x.hypot(y)).max(0.0);
            // Average colour distance to the rest: rare colours score high.
            let rare: f32 = list.iter().map(|t| t.n * gap(s.mean(), t.mean())).sum::<f32>() / all;
            // Tiny scraps and the backdrop are not the subject.
            let part = s.n / all;
            let size = (part / 0.012).min(1.0) * (1.0 - (part - 0.18).max(0.0) * 4.0).max(0.0);
            (rare / 0.45).min(1.0) * central * size
        })
        .collect()
}

/// Round off ragged shape edges: every pixel joins the shape that is most common around it.
fn round_off(of: &mut Vec<u32>, w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    // Only pixels near an edge can change.
    let mut edge = vec![false; of.len()];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            edge[i] = (x + 1 < w && of[i] != of[i + 1]) || (y + 1 < h && of[i] != of[i + w]) || (x > 0 && of[i] != of[i - 1]) || (y > 0 && of[i] != of[i - w]);
        }
    }
    let was = of.clone();
    let ri = r as i32;
    let disc: Vec<(i32, i32)> = (-ri..=ri).flat_map(|y| (-ri..=ri).map(move |x| (x, y))).filter(|(x, y)| x * x + y * y <= ri * ri).collect();
    let mut todo = vec![false; of.len()];
    for i in 0..edge.len() {
        if edge[i] {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            for &(dx, dy) in &disc {
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                    todo[ny as usize * w + nx as usize] = true;
                }
            }
        }
    }
    let mut seen: Vec<(u32, u32)> = vec![];
    for i in 0..of.len() {
        if !todo[i] {
            continue;
        }
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        seen.clear();
        for &(dx, dy) in &disc {
            let (nx, ny) = (x + dx, y + dy);
            if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                let s = was[ny as usize * w + nx as usize];
                match seen.iter_mut().find(|q| q.0 == s) {
                    Some(q) => q.1 += 1,
                    None => seen.push((s, 1)),
                }
            }
        }
        of[i] = seen.iter().max_by_key(|q| (q.1, q.0 == was[i], q.0)).unwrap().0;
    }
}

/// A picture reduced to textures and lines.
///
/// In overlay mosaic a colour can only start and stop on its own rows, so every shape and line here
/// is laid out on pairs of rows, one of each yarn. That way it can be crocheted exactly as drawn.
pub struct Drawing {
    w: usize,
    h: usize,
    /// Index into `TONES`, for each stitch across and each pair of rows, top first.
    tone: Vec<u8>,
    line: Vec<Option<Line>>,
}

#[derive(Clone, Copy, PartialEq)]
struct Line {
    light: bool,
    /// Keep the stitches beside it plain.
    gap: bool,
}

impl Drawing {
    /// How light a cell looks from a distance, 0 to 1. Cells run along the rows, top row first.
    pub fn share(&self, cell: usize) -> f32 {
        let at = cell / self.w / 2 * self.w + cell % self.w;
        self.line[at].map_or(TONES[self.tone[at] as usize], |l| f32::from(u8::from(l.light)))
    }

    pub fn line_at(&self, cell: usize) -> Option<bool> {
        self.line[cell / self.w / 2 * self.w + cell % self.w].map(|l| l.light)
    }

    /// Wanted colour per cell: positive is light, and the size says how much it matters.
    /// `light_row` tells which rows are worked in the light yarn.
    pub fn want(&self, light_row: impl Fn(usize) -> bool) -> Vec<f32> {
        let (w, h) = (self.w, self.h);
        let mut out: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let k = y / 2;
                let on = match self.tone[k * w + x] {
                    0 => return -0.5,
                    PLAIN_LIGHT => return 0.5,
                    1 => light_row(y) && (x + 2 * (k % 2)) % 4 == 0,
                    // Plain stripes: calm to look at and nothing but single crochet.
                    2 => light_row(y),
                    3 => x % 2 == 0,
                    _ => light_row(y) || (x + k) % 2 == 0,
                };
                if on { 0.25 } else { -0.25 }
            })
            .collect();
        // A line sits on its own yarn's row of the pair, and runs through to the next pair.
        let mut ink: Vec<(usize, Line)> = vec![];
        for (at, l) in self.line.iter().enumerate() {
            let Some(l) = l else { continue };
            let (x, k) = (at % w, at / w);
            let Some(y) = (2 * k..(2 * k + 2).min(h)).find(|y| light_row(*y) == l.light) else { continue };
            ink.push((y * w + x, *l));
            if y + 2 < h && self.line.get(at + w).copied().flatten().is_some_and(|m| m.light == l.light) {
                ink.push(((y + 1) * w + x, *l));
            }
        }
        for &(i, l) in ink.iter().filter(|q| q.1.gap) {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                    let (nx, ny) = (nx as usize, ny as usize);
                    if !matches!(self.tone[ny / 2 * w + nx], 0 | PLAIN_LIGHT) {
                        out[ny * w + nx] = if l.light { -0.6 } else { 0.6 };
                    }
                }
            }
        }
        for (i, l) in ink {
            out[i] = if l.light { 1.0 } else { -1.0 };
        }
        out
    }

    pub fn flip(&mut self) {
        self.tone.iter_mut().for_each(|t| *t = [5, 4, 2, 3, 1, 0][*t as usize]);
        self.line.iter_mut().flatten().for_each(|l| l.light = !l.light);
    }
}

pub fn draw(part: &RgbImage, w: usize, h: usize, o: &Look) -> Drawing {
    stages(part, w, h, o).0
}

/// The drawing plus the shape number of every fine pixel, with that picture's width and height.
pub fn stages(part: &RgbImage, w: usize, h: usize, o: &Look) -> (Drawing, Vec<u32>, usize, usize) {
    let k = ((900_000.0 / (w * h) as f32).sqrt() as usize).clamp(2, 4);
    let (pw, ph) = (w * k, h * k);
    let cell = k as f32;
    let big = image::imageops::resize(part, pw as u32, ph as u32, FilterType::Triangle);
    let mut px: Vec<Lab> = big
        .pixels()
        .map(|p| {
            let l = oklab([p[0], p[1], p[2]]);
            [l[0], l[1] * CHROMA, l[2] * CHROMA]
        })
        .collect();
    // Use the whole range, so a hazy photo is treated like a clear one.
    let mut order: Vec<f32> = px.iter().step_by(7).map(|p| p[0]).collect();
    order.sort_by(f32::total_cmp);
    let (lo, hi) = (order[order.len() / 100], order[order.len() - 1 - order.len() / 100]);
    let gain = (0.95 / (hi - lo).max(0.05)).clamp(1.0, 3.0);
    for p in &mut px {
        p[0] = ((p[0] - lo) * gain).clamp(-0.05, 1.05);
        p[1] *= gain.sqrt();
        p[2] *= gain.sqrt();
    }
    let mut soft = calm(&px, pw, ph, (cell * 0.5).round() as usize);
    for _ in 0..3 {
        soft = calm(&soft, pw, ph, (cell * (1.3 + o.smooth * 2.4)).round() as usize);
    }
    // Shapes are found mostly by hue, so sun and shadow on one surface stay one shape. Colour fades
    // in the dark, so it is scaled back up there.
    let hue: Vec<Lab> = soft
        .iter()
        .map(|p| {
            let up = 1.0 / (0.35 + 0.65 * p[0].clamp(0.0, 1.0));
            [p[0] * o.shade, p[1] * up, p[2] * up]
        })
        .collect();
    let (mut of, mut list) = shapes(&hue, pw, ph, cell, o.detail);
    round_off(&mut of, pw, ph, (cell * (1.0 + o.round)).round() as usize);
    // From here on shapes are compared by how they look.
    for s in &mut list {
        s.sum = [0.0; 3];
        s.n = 1e-6;
    }
    for (i, &s) in of.iter().enumerate() {
        list[s as usize].n += 1.0;
        for c in 0..3 {
            list[s as usize].sum[c] += soft[i][c];
        }
    }
    let mut touch: HashMap<(u32, u32), f32> = HashMap::new();
    borders(&of, pw, ph, |a, b| *touch.entry((a.min(b), a.max(b))).or_default() += 1.0 / cell);
    // Shapes a few stitches apart are seen together too, so they should differ as well.
    let far = (cell * 6.0) as usize;
    let mut close: HashMap<(u32, u32), f32> = HashMap::new();
    for y in (0..ph).step_by(k) {
        for x in (0..pw).step_by(k) {
            let a = of[y * pw + x];
            for (nx, ny) in [(x + far, y), (x, y + far)] {
                if nx < pw && ny < ph {
                    let b = of[ny * pw + nx];
                    if a != b {
                        *close.entry((a.min(b), a.max(b))).or_default() += 1.0 / 6.0;
                    }
                }
            }
        }
    }
    for (p, len) in close {
        *touch.entry(p).or_default() += len;
    }
    let mut meets: Vec<Meet> = touch.into_iter().map(|((a, b), len)| Meet { a, b, len }).collect();
    meets.sort_by_key(|m| (m.a, m.b));
    let eye = draws_eye(&list, &of, pw, ph);
    let mut columns: Vec<(u32, u32)> = of.iter().enumerate().map(|(i, &s)| (s, (i % pw) as u32)).collect();
    columns.sort_unstable();
    columns.dedup();
    let mut wide = vec![0f32; list.len()];
    for (s, _) in columns {
        wide[s as usize] += 1.0;
    }
    let tall: Vec<f32> = list.iter().zip(&wide).map(|(s, w)| s.n / w.max(1.0) / cell).collect();
    let tone = tones(&list, &meets, &eye, &tall, cell, o);

    // Which shape fills most of each stitch, taking rows in pairs.
    let pairs = h.div_ceil(2);
    let mut cells = vec![0u32; w * pairs];
    let mut here: Vec<(u32, u32)> = vec![];
    for (i, c) in cells.iter_mut().enumerate() {
        let (x, y) = (i % w * k, i / w * 2 * k);
        here.clear();
        for fy in y..(y + 2 * k).min(ph) {
            for fx in x..x + k {
                let s = of[fy * pw + fx];
                match here.iter_mut().find(|q| q.0 == s) {
                    Some(q) => q.1 += 1,
                    None => here.push((s, 1)),
                }
            }
        }
        *c = here.iter().max_by_key(|q| (q.1, q.0)).unwrap().0;
    }
    let level: Vec<u8> = cells.iter().map(|&s| tone[s as usize]).collect();

    // A line between shapes that textures alone do not separate clearly, on the side where it
    // stands out more. Corners count as touching, which keeps the line unbroken.
    let least = 0.15 - 0.09 * o.detail;
    let mut line = vec![None; cells.len()];
    for y in 0..pairs {
        for x in 0..w {
            let i = y * w + x;
            let a = cells[i] as usize;
            let mut found: Option<(f32, Line)> = None;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1i32)] {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= pairs as i32 {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                let b = cells[j] as usize;
                if a == b {
                    continue;
                }
                let d = gap(list[a].mean(), list[b].mean());
                let (ta, tb) = (TONES[level[i] as usize], TONES[level[j] as usize]);
                if d < least || (ta - tb).abs() > 0.7 {
                    continue;
                }
                let light = ta + tb < 1.0;
                let away = |t: f32| if light { 1.0 - t } else { t };
                let mine = if ta == tb { a < b } else { away(ta) > away(tb) };
                if mine && found.is_none_or(|f| d > f.0) {
                    found = Some((d, Line { light, gap: o.gap && (d > 0.2 || eye[a].max(eye[b]) > 0.25) }));
                }
            }
            line[i] = found.map(|f| f.1);
        }
    }
    (Drawing { w, h, tone: level, line }, of, pw, ph)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every texture and outline has to be workable as drawn, whichever yarn starts.
    #[test]
    fn drawings_follow_the_rows() {
        let (w, h) = (60, 48);
        for tone in 0..TONES.len() as u8 {
            for light in [false, true] {
                let mut d = Drawing { w, h, tone: vec![tone; w * h / 2], line: vec![None; w * h / 2] };
                // A slanted line, stepping sideways and up.
                for k in 4..20 {
                    for x in [k * 2, k * 2 + 1, k * 2 + 2] {
                        d.line[k * w + x] = Some(Line { light, gap: true });
                    }
                }
                for start in 0..2 {
                    let light_row = |y: usize| (y + start) % 2 == 0;
                    let v = d.want(light_row);
                    for x in 0..w {
                        // From the top: a cell shows the other yarn only if the row above it reaches
                        // down, and a row that reaches down cannot itself be covered.
                        for y in 2..h - 2 {
                            let off = |y: usize| (v[y * w + x] > 0.0) != light_row(y);
                            assert!(!(off(y) && off(y - 1)), "tone {tone} light {light} start {start} at {x},{y}");
                        }
                    }
                }
            }
        }
    }
}
