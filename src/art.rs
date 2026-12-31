//! Small illustration engine for the built-in scenes. Everything is drawn in a 200 x 250 space,
//! light on dark like a linocut, then sampled down to one value per stitch.
use std::f32::consts::{PI, TAU};

pub type P = (f32, f32);
/// Light yarn.
pub const L: bool = true;
/// Dark yarn.
pub const D: bool = false;
pub const W: f32 = 200.0;
pub const H: f32 = 250.0;
const SS: usize = 3;

struct Layer {
    /// 0 empty, 1 dark, 2 light.
    px: Vec<u8>,
    /// Painted area: left, top, right, bottom (exclusive).
    area: [usize; 4],
}

impl Layer {
    fn new(n: usize) -> Self {
        Self { px: vec![0; n], area: [usize::MAX, usize::MAX, 0, 0] }
    }
}

/// Affine map: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Clone, Copy)]
struct Map([f32; 6]);

impl Map {
    fn at(&self, p: P) -> P {
        let m = self.0;
        (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5])
    }
    fn then(&self, n: [f32; 6]) -> Map {
        let m = self.0;
        Map([
            m[0] * n[0] + m[2] * n[1],
            m[1] * n[0] + m[3] * n[1],
            m[0] * n[2] + m[2] * n[3],
            m[1] * n[2] + m[3] * n[3],
            m[0] * n[4] + m[2] * n[5] + m[4],
            m[1] * n[4] + m[3] * n[5] + m[5],
        ])
    }
    fn scale(&self) -> f32 {
        (self.0[0] * self.0[3] - self.0[1] * self.0[2]).abs().sqrt()
    }
}

pub struct Canvas {
    w: usize,
    h: usize,
    top: Layer,
    map: Map,
}

/// Repeatable random numbers, so a design is the same every time.
pub struct Rnd(u64);
impl Rnd {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn f(&mut self, lo: f32, hi: f32) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * ((self.0 >> 40) as f32 / (1u32 << 24) as f32)
    }
    pub fn n(&mut self, n: usize) -> usize {
        (self.f(0.0, n as f32) as usize).min(n - 1)
    }
}

/// Smooth curve through the points.
pub fn curve(p: &[P], closed: bool) -> Vec<P> {
    let n = p.len() as i32;
    let get = |i: i32| if closed { p[i.rem_euclid(n) as usize] } else { p[i.clamp(0, n - 1) as usize] };
    let mut out = vec![];
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        for k in 0..10 {
            let t = k as f32 / 10.0;
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            out.push((f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1)));
        }
    }
    if !closed {
        out.push(p[p.len() - 1]);
    }
    out
}

pub fn polar(c: P, r: f32, deg: f32) -> P {
    let a = deg * PI / 180.0;
    (c.0 + r * a.cos(), c.1 + r * a.sin())
}

impl Canvas {
    pub fn new(cells_w: usize, cells_h: usize) -> Self {
        let (w, h) = (cells_w * SS, cells_h * SS);
        let mut top = Layer::new(w * h);
        top.px.fill(1);
        top.area = [0, 0, w, h];
        Self { w, h, top, map: Map([w as f32 / W, 0.0, 0.0, h as f32 / H, 0.0, 0.0]) }
    }

    /// Share of light in each stitch, top row first.
    pub fn cells(&self) -> Vec<f32> {
        let (cw, ch) = (self.w / SS, self.h / SS);
        let mut out = vec![0.0; cw * ch];
        for (i, v) in self.top.px.iter().enumerate() {
            if *v == 2 {
                out[(i / self.w / SS) * cw + (i % self.w) / SS] += 1.0 / (SS * SS) as f32;
            }
        }
        out
    }

    // ---- placing -----------------------------------------------------------------------------

    fn mapped(&mut self, m: [f32; 6], f: impl FnOnce(&mut Self)) {
        let old = self.map;
        self.map = old.then(m);
        f(self);
        self.map = old;
    }
    /// Draw with the origin at `(x, y)`, turned by `deg` and scaled.
    pub fn put(&mut self, x: f32, y: f32, deg: f32, s: f32, f: impl FnOnce(&mut Self)) {
        let (sn, cs) = (deg * PI / 180.0).sin_cos();
        self.mapped([cs * s, sn * s, -sn * s, cs * s, x, y], f);
    }
    /// Draw mirrored left to right about `x`.
    pub fn flip(&mut self, x: f32, f: impl FnOnce(&mut Self)) {
        self.mapped([-1.0, 0.0, 0.0, 1.0, 2.0 * x, 0.0], f);
    }
    /// Draw twice: as is, and mirrored about `x`.
    pub fn both(&mut self, x: f32, f: impl Fn(&mut Self)) {
        f(self);
        self.flip(x, &f);
    }

    /// Draw upside down below the line `y`, squashed by `k`: a reflection.
    pub fn mirror_y(&mut self, y: f32, k: f32, f: impl FnOnce(&mut Self)) {
        self.mapped([1.0, 0.0, 0.0, -k, 0.0, y + k * y], f);
    }

    fn layer(&mut self, f: impl FnOnce(&mut Self)) -> Layer {
        let old = std::mem::replace(&mut self.top, Layer::new(self.w * self.h));
        f(self);
        std::mem::replace(&mut self.top, old)
    }
    fn grow(&mut self, a: [usize; 4]) {
        let b = &mut self.top.area;
        *b = [b[0].min(a[0]), b[1].min(a[1]), b[2].max(a[2]), b[3].max(a[3])];
    }
    /// Draw something with an outline of `ink` around all of it, so it stands clear of what is behind.
    pub fn halo(&mut self, ink: bool, width: f32, f: impl FnOnce(&mut Self)) {
        let l = self.layer(f);
        if l.area[2] <= l.area[0] {
            return;
        }
        let r = (width * self.map.scale()).max(1.3 * SS as f32);
        let pad = r.ceil() as usize + 1;
        let [x0, y0, x1, y1] = [l.area[0].saturating_sub(pad), l.area[1].saturating_sub(pad), (l.area[2] + pad).min(self.w), (l.area[3] + pad).min(self.h)];
        let (w, h) = (x1 - x0, y1 - y0);
        // Chamfer distance to the painted area.
        let mut d = vec![1e6f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut v = if l.px[(y + y0) * self.w + x + x0] > 0 { 0.0 } else { 1e6 };
                if x > 0 { v = f32::min(v, d[y * w + x - 1] + 1.0); }
                if y > 0 {
                    v = v.min(d[(y - 1) * w + x] + 1.0);
                    if x > 0 { v = v.min(d[(y - 1) * w + x - 1] + 1.414); }
                    if x + 1 < w { v = v.min(d[(y - 1) * w + x + 1] + 1.414); }
                }
                d[y * w + x] = v;
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let mut v = d[y * w + x];
                if x + 1 < w { v = v.min(d[y * w + x + 1] + 1.0); }
                if y + 1 < h {
                    v = v.min(d[(y + 1) * w + x] + 1.0);
                    if x > 0 { v = v.min(d[(y + 1) * w + x - 1] + 1.414); }
                    if x + 1 < w { v = v.min(d[(y + 1) * w + x + 1] + 1.414); }
                }
                d[y * w + x] = v;
                let i = (y + y0) * self.w + x + x0;
                if l.px[i] > 0 {
                    self.top.px[i] = l.px[i];
                } else if v <= r {
                    self.top.px[i] = 1 + ink as u8;
                }
            }
        }
        self.grow([x0, y0, x1, y1]);
    }
    /// Draw `shape`, then `detail` only where the shape is.
    pub fn inside(&mut self, shape: impl FnOnce(&mut Self), detail: impl FnOnce(&mut Self)) {
        let s = self.layer(shape);
        let t = self.layer(detail);
        let a = s.area;
        if a[2] <= a[0] {
            return;
        }
        for y in a[1]..a[3] {
            for i in y * self.w + a[0]..y * self.w + a[2] {
                if s.px[i] > 0 {
                    self.top.px[i] = if t.px[i] > 0 { t.px[i] } else { s.px[i] };
                }
            }
        }
        self.grow(a);
    }

    /// Draw everywhere except inside `shape`.
    pub fn outside(&mut self, shape: impl FnOnce(&mut Self), draw: impl FnOnce(&mut Self)) {
        let s = self.layer(shape);
        let t = self.layer(draw);
        for (i, v) in t.px.iter().enumerate() {
            if *v > 0 && s.px[i] == 0 {
                self.top.px[i] = *v;
            }
        }
        self.grow([0, 0, self.w, self.h]);
    }

    // ---- shapes ------------------------------------------------------------------------------

    /// Filled polygon.
    pub fn poly(&mut self, p: &[P], ink: bool) {
        let q: Vec<P> = p.iter().map(|p| self.map.at(*p)).collect();
        let (mut lo, mut hi, mut le, mut ri) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &q {
            lo = lo.min(p.1);
            hi = hi.max(p.1);
            le = le.min(p.0);
            ri = ri.max(p.0);
        }
        let (y0, y1) = (lo.floor().max(0.0) as usize, (hi.ceil().max(0.0) as usize).min(self.h));
        let v = 1 + ink as u8;
        let mut xs = vec![];
        for y in y0..y1 {
            let c = y as f32 + 0.5;
            xs.clear();
            for i in 0..q.len() {
                let (a, b) = (q[i], q[(i + 1) % q.len()]);
                if (a.1 <= c) != (b.1 <= c) {
                    xs.push((a.0 + (c - a.1) / (b.1 - a.1) * (b.0 - a.0), if a.1 < b.1 { 1 } else { -1 }));
                }
            }
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for k in 0..xs.len().saturating_sub(1) {
                wind += xs[k].1;
                if wind != 0 {
                    let (a, b) = ((xs[k].0 + 0.5).floor().clamp(0.0, self.w as f32) as usize, (xs[k + 1].0 + 0.5).floor().clamp(0.0, self.w as f32) as usize);
                    self.top.px[y * self.w + a..y * self.w + b.max(a)].fill(v);
                }
            }
        }
        if y1 > y0 && ri > 0.0 {
            let x0 = (le.floor().max(0.0) as usize).min(self.w);
            self.grow([x0, y0, ((ri.ceil().max(0.0) as usize) + 1).min(self.w).max(x0), y1]);
        }
    }
    /// Smooth closed shape through the points.
    pub fn blob(&mut self, p: &[P], ink: bool) {
        self.poly(&curve(p, true), ink);
    }
    pub fn oval(&mut self, x: f32, y: f32, rx: f32, ry: f32, ink: bool) {
        let p: Vec<P> = (0..36).map(|k| (x + rx * (k as f32 * TAU / 36.0).cos(), y + ry * (k as f32 * TAU / 36.0).sin())).collect();
        self.poly(&p, ink);
    }
    pub fn disc(&mut self, x: f32, y: f32, r: f32, ink: bool) {
        self.oval(x, y, r, r, ink);
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, ink: bool) {
        self.poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], ink);
    }
    /// Straight-segment stroke whose width runs from `w0` to `w1`. Never thinner than can be crocheted.
    pub fn stroke(&mut self, p: &[P], w0: f32, w1: f32, ink: bool) {
        let least = 1.45 * SS as f32 / self.map.scale();
        let total: f32 = p.windows(2).map(|s| (s[1].0 - s[0].0).hypot(s[1].1 - s[0].1)).sum::<f32>().max(1e-3);
        let mut run = 0.0;
        for s in p.windows(2) {
            let (a, b) = (s[0], s[1]);
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            let ra = (w0 + (w1 - w0) * run / total).max(least) / 2.0;
            run += len;
            let rb = (w0 + (w1 - w0) * run / total).max(least) / 2.0;
            if len > 1e-3 {
                let (nx, ny) = (-(b.1 - a.1) / len, (b.0 - a.0) / len);
                self.poly(&[(a.0 + nx * ra, a.1 + ny * ra), (b.0 + nx * rb, b.1 + ny * rb), (b.0 - nx * rb, b.1 - ny * rb), (a.0 - nx * ra, a.1 - ny * ra)], ink);
            }
            if ra * self.map.scale() > 1.5 {
                self.round(a, ra, ink);
                self.round(b, rb, ink);
            }
        }
    }
    fn round(&mut self, c: P, r: f32, ink: bool) {
        let p: Vec<P> = (0..12).map(|k| polar(c, r, k as f32 * 30.0)).collect();
        self.poly(&p, ink);
    }
    /// Smooth stroke through the points.
    pub fn line(&mut self, p: &[P], w: f32, ink: bool) {
        self.stroke(&curve(p, false), w, w, ink);
    }
    /// Smooth stroke that narrows.
    pub fn taper(&mut self, p: &[P], w0: f32, w1: f32, ink: bool) {
        self.stroke(&curve(p, false), w0, w1, ink);
    }
    pub fn ring(&mut self, x: f32, y: f32, r: f32, w: f32, ink: bool) {
        self.arc(x, y, r, 0.0, 360.0, w, ink);
    }
    pub fn arc(&mut self, x: f32, y: f32, r: f32, from: f32, to: f32, w: f32, ink: bool) {
        let n = ((to - from).abs() / 8.0).ceil().max(2.0) as usize;
        let p: Vec<P> = (0..=n).map(|k| polar((x, y), r, from + (to - from) * k as f32 / n as f32)).collect();
        self.stroke(&p, w, w, ink);
    }

    // ---- props -------------------------------------------------------------------------------

    pub fn star(&mut self, x: f32, y: f32, r: f32, ink: bool) {
        let p: Vec<P> = (0..8).map(|k| polar((x, y), if k % 2 == 0 { r } else { r * 0.26 }, k as f32 * 45.0 - 90.0)).collect();
        self.poly(&p, ink);
    }
    /// Night sky between two heights: spaced stars of mixed sizes.
    pub fn sky(&mut self, seed: u64, y0: f32, y1: f32, n: usize) {
        let mut r = Rnd::new(seed);
        let mut put: Vec<(P, f32)> = vec![];
        for _ in 0..n * 12 {
            if put.len() >= n {
                break;
            }
            let p = (r.f(12.0, 188.0), r.f(y0, y1));
            let size = [1.1, 1.1, 1.1, 3.2, 1.1, 5.2][put.len() % 6];
            if put.iter().any(|(q, s)| (q.0 - p.0).hypot(q.1 - p.1) < 7.0 + size + s) {
                continue;
            }
            put.push((p, size));
            if size < 2.0 { self.disc(p.0, p.1, size, L) } else { self.star(p.0, p.1, size, L) }
        }
    }
    pub fn moon(&mut self, x: f32, y: f32, r: f32) {
        self.disc(x, y, r, L);
        self.put(x, y, 0.0, r / 30.0, |c| {
            for (a, b, s) in [(-10.0, -8.0, 6.5), (8.0, 9.0, 5.0), (12.0, -13.0, 3.4), (-9.0, 13.0, 3.6)] {
                c.arc(a, b, s, 20.0, 250.0, 1.6, D);
            }
            for (a, b) in [(-1.0, 2.0), (1.0, -18.0), (18.0, 0.0), (-20.0, 4.0), (1.0, 20.0)] {
                c.disc(a, b, 1.3, D);
            }
        });
    }
    pub fn cloud(&mut self, x: f32, y: f32, w: f32) {
        self.put(x, y, 0.0, w / 60.0, |c| {
            c.halo(D, 1.8, |c| {
                for (a, b, r) in [(-20.0, -4.0, 9.0), (-7.0, -11.0, 13.0), (10.0, -8.0, 11.0), (22.0, -3.0, 8.0)] {
                    c.disc(a, b, r, L);
                }
                c.poly(&[(-28.0, -4.0), (29.0, -4.0), (26.0, 5.0), (-26.0, 5.0)], L);
            });
            c.arc(-7.0, -9.0, 6.0, 150.0, 390.0, 1.6, D);
            c.arc(12.0, -5.0, 5.0, 170.0, 390.0, 1.6, D);
            c.stroke(&[(-20.0, 0.0), (0.0, 0.0)], 1.6, 1.6, D);
        });
    }
    /// Leaf from the origin along +x.
    pub fn leaf(&mut self, x: f32, y: f32, deg: f32, len: f32, wide: f32, ink: bool) {
        self.put(x, y, deg, 1.0, |c| {
            let mut p: Vec<P> = (0..=10).map(|k| (len * k as f32 / 10.0, -wide / 2.0 * (PI * (k as f32 / 10.0).powf(0.8)).sin())).collect();
            p.extend((1..10).rev().map(|k| (len * k as f32 / 10.0, wide / 2.0 * (PI * (k as f32 / 10.0).powf(0.8)).sin())));
            c.poly(&p, ink);
            if wide > 5.0 {
                c.stroke(&[(len * 0.12, 0.0), (len * 0.8, 0.0)], 1.0, 1.0, !ink);
            }
        });
    }
    /// Curved stem with paired leaves. Returns the tip.
    pub fn sprig(&mut self, p: &[P], leaf: f32, pairs: usize, ink: bool) -> P {
        let c = curve(p, false);
        self.stroke(&c, 1.8, 1.4, ink);
        for k in 0..pairs {
            let i = ((k as f32 + 0.8) / (pairs as f32 + 0.6) * (c.len() - 2) as f32) as usize;
            let (a, b) = (c[i], c[i + 1]);
            let deg = (b.1 - a.1).atan2(b.0 - a.0) * 180.0 / PI;
            let s = leaf * (1.0 - 0.35 * k as f32 / pairs as f32);
            self.leaf(a.0, a.1, deg - 52.0, s, s * 0.5, ink);
            self.leaf(a.0, a.1, deg + 52.0, s, s * 0.5, ink);
        }
        *c.last().unwrap()
    }
    pub fn fern(&mut self, p: &[P], size: f32, ink: bool) {
        let c = curve(p, false);
        self.stroke(&c, 1.8, 1.0, ink);
        let n = c.len();
        let len: f32 = c.windows(2).map(|s| (s[1].0 - s[0].0).hypot(s[1].1 - s[0].1)).sum();
        let count = (len / 4.2) as usize;
        for k in 1..count {
            let f = k as f32 / count as f32;
            let i = ((f * (n - 2) as f32) as usize).min(n - 2);
            let deg = (c[i + 1].1 - c[i].1).atan2(c[i + 1].0 - c[i].0) * 180.0 / PI;
            let s = size * (1.05 - f).powf(0.7) * (f * 6.0).min(1.0);
            for side in [-62.0, 62.0] {
                let e = polar(c[i], s, deg + side);
                self.stroke(&[c[i], e], 2.2, 1.0, ink);
            }
        }
    }
    /// Blades of grass along a base line.
    pub fn grass(&mut self, seed: u64, x0: f32, x1: f32, y: f32, h: f32, ink: bool) {
        let mut r = Rnd::new(seed);
        let mut x = x0;
        while x < x1 {
            let (t, lean) = (h * r.f(0.5, 1.0), r.f(-5.0, 5.0));
            self.taper(&[(x, y + 2.0), (x + lean * 0.3, y - t * 0.6), (x + lean, y - t)], 2.6, 0.8, ink);
            x += r.f(3.0, 5.0);
        }
    }
    /// Layered evergreen standing on `y`.
    pub fn fir(&mut self, x: f32, y: f32, h: f32, ink: bool) {
        let tiers = (h / 9.0).round().clamp(3.0, 9.0) as usize;
        self.halo(!ink, 1.6, |c| {
            c.rect(x - h * 0.03, y - h * 0.12, h * 0.06, h * 0.12, ink);
            for t in (0..tiers).rev() {
                let f = (t + 1) as f32 / tiers as f32;
                let bottom = y - h * 0.08 - (1.0 - f) * h * 0.84;
                let top = bottom - h * (0.12 + 0.88 / tiers as f32);
                let half = h * 0.31 * f.powf(0.85);
                let teeth = (2.0 + 3.0 * f) as i32 * 2;
                let mut p = vec![(x, top)];
                p.push((x + half, bottom + h * 0.025));
                for k in 1..teeth {
                    let u = 1.0 - 2.0 * k as f32 / teeth as f32;
                    p.push((x + half * u * 0.93, bottom - if k % 2 == 1 { h * 0.035 } else { -h * 0.02 * (1.0 - u.abs()) }));
                }
                p.push((x - half, bottom + h * 0.025));
                if t + 1 < tiers {
                    let q: Vec<P> = p.iter().map(|p| (x + (p.0 - x) * 1.04, p.1 + 1.9)).collect();
                    c.inside(|c| c.poly(&q, !ink), |_| {});
                }
                c.poly(&p, ink);
            }
        });
    }
    /// Bare branching tree growing from `p`.
    pub fn branches(&mut self, r: &mut Rnd, p: P, deg: f32, len: f32, wide: f32, depth: usize, ink: bool, tips: &mut Vec<(P, f32)>) {
        let e = polar(p, len, deg);
        let m = polar(polar(p, len * 0.5, deg), len * r.f(-0.1, 0.1), deg + 90.0);
        self.taper(&[p, m, e], wide, wide * 0.68, ink);
        if depth == 0 {
            tips.push((e, deg));
            return;
        }
        let spread = r.f(20.0, 34.0);
        let (l1, l2, turn) = (len * r.f(0.68, 0.84), len * r.f(0.68, 0.84), r.f(18.0, 32.0));
        self.branches(r, e, deg - spread, l1, wide * 0.68, depth - 1, ink, tips);
        self.branches(r, e, deg + turn, l2, wide * 0.68, depth - 1, ink, tips);
        if depth > 2 && r.f(0.0, 1.0) < 0.35 {
            let side = if r.f(0.0, 1.0) < 0.5 { -48.0 } else { 48.0 };
            self.branches(r, m, deg + side, len * 0.6, wide * 0.42, depth - 2, ink, tips);
        }
    }
    pub fn daisy(&mut self, x: f32, y: f32, r: f32, petals: usize) {
        self.halo(D, 1.5, |c| {
            for k in 0..petals {
                let a = k as f32 * 360.0 / petals as f32 - 90.0;
                c.put(x, y, a, 1.0, |c| c.oval(r * 0.62, 0.0, r * 0.4, r * 2.1 / petals as f32, L));
            }
            c.disc(x, y, r * 0.42, D);
            c.disc(x, y, r * 0.27, L);
        });
    }
    /// Dark flower for use on light ground.
    pub fn daisy_dark(&mut self, x: f32, y: f32, r: f32) {
        for k in 0..8 {
            self.put(x, y, k as f32 * 45.0, 1.0, |c| c.oval(r * 0.62, 0.0, r * 0.38, r * 0.2, D));
        }
        self.disc(x, y, r * 0.24, D);
    }
    /// Rose seen from above: rolled petals.
    pub fn rose(&mut self, x: f32, y: f32, r: f32) {
        self.halo(D, 1.5, |c| {
            c.put(x, y, 0.0, r / 14.0, |c| {
                for k in 0..5 {
                    let q = polar((0.0, 0.0), 7.5, k as f32 * 72.0 - 90.0);
                    c.disc(q.0, q.1, 7.2, L);
                }
                for k in 0..5 {
                    let a = k as f32 * 72.0 - 54.0;
                    c.arc(0.0, 0.0, 9.0, a - 26.0, a + 40.0, 1.6, D);
                }
                for k in 0..3 {
                    let a = k as f32 * 120.0;
                    c.arc(0.0, 0.0, 5.2, a, a + 88.0, 1.6, D);
                }
                c.arc(0.0, 0.0, 1.9, 0.0, 280.0, 1.5, D);
            });
        });
    }
    pub fn tulip(&mut self, x: f32, y: f32, s: f32, deg: f32) {
        self.put(x, y, deg, s, |c| {
            c.halo(D, 1.5, |c| {
                c.blob(&[(0.0, 0.0), (-6.0, -4.0), (-7.0, -11.0), (-6.0, -18.0), (-3.0, -13.5), (0.0, -19.0), (3.0, -13.5), (6.0, -18.0), (7.0, -11.0), (6.0, -4.0)], L);
            });
            c.line(&[(-2.6, -12.0), (-2.4, -6.0), (0.0, -2.5)], 1.4, D);
            c.line(&[(2.6, -12.0), (2.4, -6.0), (0.0, -2.5)], 1.4, D);
        });
    }
    /// Toadstool standing on `(x, y)`: cap width `w`, total height `h`.
    pub fn toadstool(&mut self, x: f32, y: f32, w: f32, h: f32, lean: f32) {
        let ct = w * 0.5;
        let top = (x + lean, y - h);
        self.halo(D, 1.8, |c| {
            let neck = top.1 + ct * 0.95;
            c.poly(&curve(&[(x - w * 0.13, y), (x - w * 0.08 + lean * 0.5, (y + neck) / 2.0), (top.0 - w * 0.08, neck)], false).into_iter().chain(curve(&[(top.0 + w * 0.08, neck), (x + w * 0.08 + lean * 0.5, (y + neck) / 2.0), (x + w * 0.15, y)], false)).collect::<Vec<_>>(), L);
            // Gills under the cap.
            c.halo(D, 1.4, |c| c.oval(top.0, neck - ct * 0.08, w * 0.42, ct * 0.2, L));
            let n = (w / 5.0) as i32;
            for k in -n..=n {
                let u = k as f32 / n as f32;
                c.stroke(&[(top.0 + u * w * 0.12, neck - ct * 0.18), (top.0 + u * w * 0.4, neck + ct * 0.08)], 1.3, 1.3, D);
            }
            c.halo(D, 1.6, |c| {
                let cap = |c: &mut Self| {
                    let p: Vec<P> = (0..=24).map(|k| {
                        let a = PI + PI * k as f32 / 24.0;
                        (top.0 + w * 0.5 * a.cos(), top.1 + ct * 0.85 + ct * 0.85 * a.sin() * (1.0 + 0.12 * (a.sin() + 1.0)))
                    }).collect();
                    c.poly(&p, L);
                    c.oval(top.0, top.1 + ct * 0.83, w * 0.5, ct * 0.14, L);
                };
                c.inside(cap, |c| {
                    for (u, v, r) in [(-0.02, 0.32, 0.17), (-0.3, 0.55, 0.12), (0.27, 0.5, 0.13), (-0.13, 0.75, 0.07), (0.12, 0.76, 0.08), (0.42, 0.78, 0.08), (-0.45, 0.82, 0.07)] {
                        c.oval(top.0 + u * w, top.1 + v * ct, r * w * 0.62, r * w * 0.5, D);
                    }
                });
            });
        });
        self.arc(x, y - h * 0.3, w * 0.1, 20.0, 150.0, 1.4, D);
    }
    /// Trailing leafy vine just inside the frame.
    pub fn vine_frame(&mut self, inset: f32) {
        let (a, b) = (W - 2.0 * inset, H - 2.0 * inset);
        let n = 44;
        let total = 2.0 * (a + b);
        let at = |t: f32| -> (P, f32) {
            let d = (t * total).rem_euclid(total);
            if d < a { ((inset + d, inset), 0.0) } else if d < a + b { ((inset + a, inset + d - a), 90.0) } else if d < 2.0 * a + b { ((inset + a - (d - a - b), inset + b), 180.0) } else { ((inset, inset + b - (d - 2.0 * a - b)), 270.0) }
        };
        let pts: Vec<P> = (0..n * 4).map(|k| {
            let (p, deg) = at(k as f32 / (n * 4) as f32);
            polar(p, 2.4 * (k as f32 * TAU / 8.0).sin(), deg + 90.0)
        }).collect();
        let mut loops = curve(&pts, true);
        loops.push(loops[0]);
        self.stroke(&loops, 1.5, 1.5, L);
        for k in 0..n * 2 {
            let (p, deg) = at((k as f32 + 0.5) / (n * 2) as f32);
            let side = if k % 2 == 0 { -1.0 } else { 1.0 };
            self.leaf(p.0, p.1, deg + side * 58.0, 8.0, 4.6, L);
        }
    }
}
