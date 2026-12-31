//! Photographic conversion: stitches are chosen so that the finished fabric, seen from a little way
//! off, looks like the photo.
//!
//! This is direct binary search, known from printing, with crochet stitches instead of ink dots.
//! Every step goes from one workable chart to another, so nothing ever needs repairing:
//!  1. `aim` turns the photo into the colours the two yarns of each row could blend to,
//!  2. stitches are flipped one at a time, keeping flips that bring the blended fabric closer to
//!     that aim, with a price on every change between sc and dc along a row.
use crate::convert::{Converted, MAX_ROWS, Options, blur, rows_for, sample, solve};
use crate::pattern::{Kind, Pattern, Row, Source, Yarn, new_id, now};
use crate::quality::{lab_of, linear};
use crate::woodcut::calm_picture;
use crate::yarn::oklab;
use image::RgbaImage;

type V3 = [f32; 3];

#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Passes of edge-keeping smoothing, which removes grass and grain.
    pub calm: usize,
    /// 0..1, lifts local contrast so that neighbouring things separate.
    pub local: f32,
    /// 0..1, shares the tones out more evenly, so a bright sky cannot crowd everything else into
    /// the darkest few.
    pub even: f32,
    /// Tones this close to plain dark or plain light become plain, which avoids stray dots.
    pub clean: f32,
    /// 0..1, lets differences in colour show as differences in lightness when there are two yarns.
    pub hue: f32,
    /// 0..1, lifts contrast right at the borders between things.
    pub crisp: f32,
    /// How yarn colours blend: 1 is a plain average of light, 2 a fuzzy yarn that scatters light and
    /// so makes mixed areas look darker (the Yule-Nielsen model from printing).
    pub spread: f32,
    /// Extra weight along strong edges.
    pub edge: f32,
    /// Weight of fine structure against smooth shading.
    pub fine: f32,
    /// Price of a change between sc and dc. Higher makes longer runs that are easier to count.
    pub easy: f32,
    pub sweeps: usize,
}
impl Default for Look {
    fn default() -> Self {
        Self { calm: 1, local: 0.2, even: 0.5, clean: 0.08, hue: 0.25, crisp: 0.6, spread: 1.6, edge: 1.0, fine: 0.35, easy: 0.12, sweeps: 40 }
    }
}

impl Look {
    /// The sliders on the Create page. Left where they start, they give the default look.
    pub fn from_options(o: &Options) -> Self {
        let (base, d) = (Self::default(), Options::default());
        let (smooth, detail) = (o.smooth.clamp(0.0, 1.0), o.detail.clamp(0.0, 1.0) / d.detail);
        Self {
            calm: (smooth / d.smooth).round().min(5.0) as usize,
            easy: base.easy * (0.5 + 0.5 * smooth / d.smooth),
            crisp: base.crisp * detail,
            local: base.local * detail,
            ..base
        }
    }
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mix(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Oklab of a blend that is stored as light to the power 1/n.
fn seen(c: V3, n: f32) -> V3 {
    lab_of(c.map(|v| v.max(0.0).powf(n)))
}

/// Turns a small difference in linear light near `c` into perceived difference: rows are Oklab
/// lightness and the two colour axes, the latter scaled by `chroma`.
fn sense(c: V3, chroma: f32, n: f32) -> [V3; 3] {
    // Very dark cells would otherwise dominate, because the eye's response is steepest there.
    let c = c.map(|v| (v.max(0.0).powf(n) + 0.02).powf(1.0 / n));
    let base = seen(c, n);
    let mut m = [[0.0; 3]; 3];
    for i in 0..3 {
        let step = 0.02 * c[i] + 1e-3;
        let mut d = c;
        d[i] += step;
        let l = seen(d, n);
        m[0][i] = (l[0] - base[0]) / step;
        m[1][i] = (l[1] - base[1]) / step * chroma;
        m[2][i] = (l[2] - base[2]) / step * chroma;
    }
    m
}
fn gauss(s: f32) -> Vec<f32> {
    let r = (s * 2.5).ceil() as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * s * s)).exp()).collect();
    let n: f32 = k.iter().sum();
    k.iter().map(|v| v / n).collect()
}

/// How steeply `v` changes at cell `i`.
fn slope(v: &[f32], w: usize, h: usize, i: usize) -> f32 {
    let (x, y) = (i % w, i / w);
    let at = |x: usize, y: usize| v[y.min(h - 1) * w + x.min(w - 1)];
    (at(x + 1, y) - at(x.saturating_sub(1), y)).hypot(at(x, y + 1) - at(x, y.saturating_sub(1)))
}

/// The photo's lightness and colour per cell, cleaned up and stretched. Oklab, lightness 0..1.
fn tones(px: &[[u8; 3]], w: usize, h: usize, o: &Options, k: &Look, two: bool) -> Vec<V3> {
    let mut lab: Vec<V3> = px.iter().map(|c| oklab(*c)).collect();
    for _ in 0..k.calm {
        lab = calm_picture(&lab, w, h, 1);
    }
    let mut l: Vec<f32> = lab.iter().map(|p| p[0]).collect();
    if two && k.hue > 0.0 {
        // The colour direction that varies most, signed to agree with lightness.
        let n = lab.len() as f32;
        let m = [0, 1, 2].map(|i| lab.iter().map(|p| p[i]).sum::<f32>() / n);
        let (mut aa, mut bb, mut ab, mut la, mut lb) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for p in &lab {
            let d = sub(*p, m);
            aa += d[1] * d[1];
            bb += d[2] * d[2];
            ab += d[1] * d[2];
            la += d[0] * d[1];
            lb += d[0] * d[2];
        }
        let t = 0.5 * (2.0 * ab).atan2(aa - bb);
        let (mut c, mut s) = (t.cos(), t.sin());
        if la * c + lb * s < 0.0 {
            (c, s) = (-c, -s);
        }
        for (v, p) in l.iter_mut().zip(&lab) {
            *v += k.hue * 2.0 * ((p[1] - m[1]) * c + (p[2] - m[2]) * s);
        }
    }
    let stretch = |l: &mut Vec<f32>, cut: usize| {
        let mut s = l.clone();
        s.sort_by(f32::total_cmp);
        // Half way between ignoring outliers and keeping them: a sun is tiny but must stay visible.
        let at = |cut: usize| (s[s.len() * cut / 1000], s[s.len() - 1 - s.len() * cut / 1000]);
        let (a, b) = (at(cut), at(1));
        let (lo, hi) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        l.iter_mut().for_each(|v| *v = ((*v - lo) / (hi - lo).max(0.02)).clamp(0.0, 1.0));
    };
    stretch(&mut l, 5);
    // With many yarns colour already tells things apart, so the light can stay truer.
    let even = if two { k.even } else { k.even * 0.6 };
    if even > 0.0 {
        let mut hist = [0f32; 257];
        // Cells count by how much goes on around them, so a plain sky or backdrop claims no range.
        let soft = blur(&l, w, h, 1.0);
        let busy: Vec<f32> = (0..l.len()).map(|i| slope(&soft, w, h, i).min(0.3)).collect();
        let total = busy.iter().sum::<f32>().max(1e-3 * l.len() as f32);
        l.iter().zip(&busy).for_each(|(v, b)| hist[(v * 255.0) as usize + 1] += b / total);
        let cap = 3.0 / 256.0;
        hist.iter_mut().skip(1).for_each(|v| *v = v.min(cap) + 0.4 / 256.0);
        for i in 1..257 {
            hist[i] += hist[i - 1];
        }
        let top = hist[256];
        for v in &mut l {
            let (i, f) = ((*v * 255.0) as usize, (*v * 255.0).fract());
            let rank = (hist[i] + (hist[i + 1] - hist[i]) * f) / top;
            *v += (rank - *v) * even;
        }
        stretch(&mut l, 5);
    }
    if k.local > 0.0 {
        let wide = blur(&l, w, h, w as f32 * 0.07);
        let sq: Vec<f32> = l.iter().zip(&wide).map(|(a, b)| (a - b) * (a - b)).collect();
        let spread = blur(&sq, w, h, w as f32 * 0.07);
        for i in 0..l.len() {
            // Quiet areas gain most, but a smooth sky is not stretched into noise.
            let gain = (0.35 / (spread[i].sqrt() + 0.09)).clamp(1.0, 3.0);
            l[i] += (l[i] - wide[i]) * (gain - 1.0) * k.local;
        }
        stretch(&mut l, 5);
    }
    if k.crisp > 0.0 {
        let near = blur(&l, w, h, 2.5);
        l.iter_mut().zip(near).for_each(|(v, n)| *v += (*v - n) * k.crisp);
        stretch(&mut l, 20);
    }
    for v in &mut l {
        *v = (*v + o.balance * 0.4 * 4.0 * *v * (1.0 - *v)).clamp(0.0, 1.0);
        *v = ((*v - k.clean) / (1.0 - 2.0 * k.clean)).clamp(0.0, 1.0);
        if o.invert {
            *v = 1.0 - *v;
        }
    }
    lab.iter().zip(l).map(|(p, l)| [l, p[1], p[2]]).collect()
}

/// Share of the light yarn that blends to lightness `l`.
fn share_for(d: V3, l: V3, light: f32, n: f32) -> f32 {
    // Someone may have swapped the yarns, so the "light" one can be the darker of the two.
    let up = seen(l, n)[0] >= seen(d, n)[0];
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..14 {
        let m = (lo + hi) / 2.0;
        if (seen(mix(d, l, m), n)[0] < light) == up { lo = m } else { hi = m }
    }
    (lo + hi) / 2.0
}

struct Field {
    w: usize,
    h: usize,
    k: Vec<f32>,
    weight: f32,
    /// Blended fabric minus aim, linear light.
    e: Vec<V3>,
}
impl Field {
    fn new(diff: &[V3], w: usize, h: usize, sigma: f32, weight: f32) -> Self {
        let k = gauss(sigma);
        let r = k.len() / 2;
        let mut mid = vec![[0f32; 3]; w * h];
        let mut e = vec![[0f32; 3]; w * h];
        for y in 0..h {
            for x in 0..w {
                for (i, kv) in k.iter().enumerate() {
                    if let Some(q) = (x + i).checked_sub(r).filter(|q| *q < w) {
                        (0..3).for_each(|c| mid[y * w + x][c] += kv * diff[y * w + q][c]);
                    }
                }
            }
        }
        for y in 0..h {
            for (i, kv) in k.iter().enumerate() {
                if let Some(q) = (y + i).checked_sub(r).filter(|q| *q < h) {
                    for x in 0..w {
                        (0..3).for_each(|c| e[y * w + x][c] += kv * mid[q * w + x][c]);
                    }
                }
            }
        }
        Self { w, h, k, weight, e }
    }
    fn span(&self, c: usize, n: usize) -> std::ops::Range<usize> {
        let r = self.k.len() / 2;
        c.saturating_sub(r)..(c + r + 1).min(n)
    }
    /// Change in squared error if the cells in `ch` (same column) shift by the given light.
    fn gain(&self, x: usize, ch: &[(usize, V3)], see: &[[V3; 3]]) -> f32 {
        let r = self.k.len() / 2;
        let (top, bottom) = (ch.iter().map(|c| c.0).min().unwrap(), ch.iter().map(|c| c.0).max().unwrap());
        let mut sum = 0.0;
        for y in top.saturating_sub(r)..(bottom + r + 1).min(self.h) {
            let mut d = [0f32; 3];
            for (cy, v) in ch {
                if y + r >= *cy && y <= *cy + r {
                    let kv = self.k[y + r - cy];
                    (0..3).for_each(|c| d[c] += kv * v[c]);
                }
            }
            for q in self.span(x, self.w) {
                let i = y * self.w + q;
                let kx = self.k[q + r - x];
                for row in &see[i] {
                    let a = dot(*row, d) * kx;
                    sum += a * (a + 2.0 * dot(*row, self.e[i]));
                }
            }
        }
        sum * self.weight
    }
    fn apply(&mut self, x: usize, ch: &[(usize, V3)]) {
        let r = self.k.len() / 2;
        for (cy, v) in ch {
            for y in self.span(*cy, self.h) {
                for q in self.span(x, self.w) {
                    let kv = self.k[y + r - cy] * self.k[q + r - x];
                    let e = &mut self.e[y * self.w + q];
                    (0..3).for_each(|c| e[c] += kv * v[c]);
                }
            }
        }
    }
}

/// How far each pair of yarns is from every two rows of the picture. Rows count from the top.
fn pair_costs(aim: &[V3], iw: usize, ih: usize, pairs: &[(V3, V3)], n: f32) -> Vec<Vec<f32>> {
    let soft: Vec<Vec<f32>> = (0..3).map(|c| blur(&aim.iter().map(|p| p[c]).collect::<Vec<_>>(), iw, ih, 1.5)).collect();
    pairs
        .iter()
        .map(|&(d, l)| {
            // The blends this pair can make, from all dark to all light.
            let made: Vec<V3> = (0..=16).map(|i| seen(mix(d, l, (i as f32 / 16.0).powf(1.5)), n)).collect();
            let ends = [made[0], made[16]];
            (0..ih.div_ceil(2))
                .map(|q| {
                    let y = (2 * q).min(ih - 1);
                    let mut sum = 0.0;
                    for x in (0..iw).step_by(2) {
                        let i = y * iw + x;
                        let t = [soft[0][i], soft[1][i], soft[2][i]];
                        let far = |m: V3, light: f32| {
                            let g = sub(m, t);
                            light * g[0] * g[0] + 3.0 * (g[1] * g[1] + g[2] * g[2])
                        };
                        let (mut best, mut share) = (f32::MAX, 0.0);
                        for (j, m) in made.iter().enumerate() {
                            let f = far(*m, 1.2);
                            if f < best {
                                (best, share) = (f, j as f32 / 16.0);
                            }
                        }
                        // Up close each yarn is seen by itself, so where one of them dominates it
                        // should have the picture's colour too: green yarn, not yellow, for grass.
                        sum += best + 0.6 * share * share * far(ends[1], 0.25) + 0.3 * (1.0 - share) * (1.0 - share) * far(ends[0], 0.25);
                    }
                    sum / iw.div_ceil(2) as f32
                })
                .collect()
        })
        .collect()
}

/// The picture as it is, only stretched to the range of lightness that yarn can show.
fn true_colours(px: &[[u8; 3]], w: usize, h: usize, o: &Options, k: &Look) -> Vec<V3> {
    let plain = Look { local: 0.0, even: 0.0, crisp: 0.0, clean: 0.0, ..*k };
    tones(px, w, h, &Options { balance: 0.0, ..o.clone() }, &plain, false).iter().map(|p| [0.12 + 0.85 * p[0], p[1], p[2]]).collect()
}

fn yarn_pairs(yarns: &[V3], n: f32) -> Vec<(usize, usize)> {
    let light = |i: usize| seen(yarns[i], n)[0];
    let mut out = vec![];
    for d in 0..yarns.len() {
        for l in 0..yarns.len() {
            if light(l) - light(d) > 0.12 {
                out.push((d, l));
            }
        }
    }
    out
}

/// Colours from the picture and the yarn shelf that together come closest to the photo when only
/// two can be used in any row.
pub fn choose_yarns(img: &RgbaImage, o: &Options, k: &Look, n: usize) -> Vec<Yarn> {
    let (iw, ih) = inner_size(img, o);
    let px = sample(img, o, iw, ih);
    let aim = true_colours(&px, iw, ih, o, k);
    let mut shelf: Vec<Yarn> = crate::yarn::shelf().collect();
    shelf.extend(crate::convert::extract_colours(img, 12));
    let lin: Vec<V3> = shelf.iter().map(|y| linear(y.rgb).map(|v| v.powf(1.0 / k.spread))).collect();
    let pairs = yarn_pairs(&lin, k.spread);
    let costs = pair_costs(&aim, iw, ih, &pairs.iter().map(|p| (lin[p.0], lin[p.1])).collect::<Vec<_>>(), k.spread);
    let m = shelf.len();
    let mut index = vec![usize::MAX; m * m];
    for (i, p) in pairs.iter().enumerate() {
        index[p.0 * m + p.1] = i;
        index[p.1 * m + p.0] = i;
    }
    let price = |set: &[usize]| -> f32 {
        let own: Vec<usize> = (0..set.len()).flat_map(|a| (0..a).map(move |b| (a, b))).map(|(a, b)| index[set[a] * m + set[b]]).filter(|i| *i != usize::MAX).collect();
        if own.is_empty() {
            return f32::MAX;
        }
        (0..costs[0].len()).map(|q| own.iter().map(|i| costs[*i][q]).fold(f32::MAX, f32::min)).sum()
    };
    let first = (0..pairs.len()).min_by(|a, b| costs[*a].iter().sum::<f32>().total_cmp(&costs[*b].iter().sum::<f32>())).unwrap();
    let mut set = vec![pairs[first].0, pairs[first].1];
    let labs: Vec<V3> = shelf.iter().map(|y| oklab(y.rgb)).collect();
    // Two near-identical yarns are a waste of a ball.
    let fresh = |set: &[usize], i: usize| set.iter().all(|j| crate::yarn::hue_gap(labs[*j], labs[i]) > 0.09);
    let best_add = |set: &[usize]| (0..m).filter(|i| fresh(set, *i)).map(|i| { let mut s = set.to_vec(); s.push(i); (price(&s), i) }).min_by(|a, b| a.0.total_cmp(&b.0));
    while set.len() < n.max(2) {
        let Some((_, i)) = best_add(&set) else { break };
        set.push(i);
    }
    // Swap yarns one at a time while that helps.
    for _ in 0..4 {
        let before = price(&set);
        for i in 0..set.len() {
            let old = set.remove(i);
            let now = { let mut s = set.clone(); s.push(old); price(&s) };
            let (p, new) = best_add(&set).unwrap_or((f32::MAX, old));
            set.insert(i, if p < now - 1e-6 { new } else { old });
        }
        if price(&set) >= before - 1e-6 {
            break;
        }
    }
    let mut out: Vec<Yarn> = set.iter().map(|i| shelf[*i].clone()).collect();
    out.sort_by(|a, b| oklab(a.rgb)[0].total_cmp(&oklab(b.rgb)[0]));
    out
}

/// Which two yarns each picture row uses, top row first. Bands start and end wherever that suits
/// the picture; every change has a price that grows with how sudden it would look.
fn plan_bands(aim: &[V3], iw: usize, ih: usize, yarns: &[V3], least: usize, light: f32) -> Vec<(usize, usize)> {
    let mut pairs = yarn_pairs(yarns, light);
    if pairs.is_empty() {
        pairs.push((0, 1));
    }
    let cost = pair_costs(aim, iw, ih, &pairs.iter().map(|p| (yarns[p.0], yarns[p.1])).collect::<Vec<_>>(), light);
    let labs: Vec<V3> = yarns.iter().map(|y| seen(*y, light)).collect();
    let n = cost[0].len();
    // How much the picture itself changes between one pair of rows and the next.
    let row = |q: usize| -> V3 { [0, 1, 2].map(|c| (0..iw).map(|x| aim[(2 * q).min(ih - 1) * iw + x][c]).sum::<f32>() / iw as f32) };
    let jump = |a: V3, b: V3| crate::yarn::colour_distance(a, b);
    let nature: Vec<f32> = (0..n).map(|q| jump(row(q.saturating_sub(2)), row((q + 1).min(n - 1)))).collect();
    let step = |a: usize, b: usize, q: usize| {
        let ((ad, al), (bd, bl)) = (pairs[a], pairs[b]);
        let sudden = jump(labs[ad], labs[bd]) + jump(labs[al], labs[bl]);
        0.008 * (usize::from(ad != bd) + usize::from(al != bl)) as f32 + 0.03 * (sudden - 2.0 * nature[q]).max(0.0)
    };
    // State: pair and how many row pairs it has run, capped at the shortest band allowed.
    let cap = least.div_ceil(2).max(1);
    let mut total = vec![vec![f32::INFINITY; cap]; pairs.len()];
    let mut back = vec![vec![vec![(0usize, 0usize); cap]; pairs.len()]; n];
    for (i, t) in total.iter_mut().enumerate() {
        t[0] = cost[i][0];
    }
    for q in 1..n {
        let mut next = vec![vec![f32::INFINITY; cap]; pairs.len()];
        for i in 0..pairs.len() {
            for a in 0..cap {
                let to = (a + 1).min(cap - 1);
                if total[i][a] < next[i][to] {
                    next[i][to] = total[i][a];
                    back[q][i][to] = (i, a);
                }
            }
            for j in (0..pairs.len()).filter(|j| *j != i) {
                let t = total[j][cap - 1] + step(j, i, q);
                if t < next[i][0] {
                    next[i][0] = t;
                    back[q][i][0] = (j, cap - 1);
                }
            }
            next[i].iter_mut().for_each(|v| *v += cost[i][q]);
        }
        total = next;
    }
    let mut s = (0, 0);
    for i in 0..pairs.len() {
        // The last band must be long enough too, unless the picture is shorter than one band.
        for a in if n >= cap { cap - 1..cap } else { 0..cap } {
            if total[i][a] < total[s.0][s.1] || !total[s.0][s.1].is_finite() {
                s = (i, a);
            }
        }
    }
    let mut out = vec![(0, 0); ih];
    for q in (0..n).rev() {
        for y in 2 * q..(2 * q + 2).min(ih) {
            out[y] = pairs[s.0];
        }
        s = back[q][s.0][s.1];
    }
    out
}

fn inner_size(img: &RgbaImage, o: &Options) -> (usize, usize) {
    let w = o.width.clamp(9, 400);
    let h = rows_for(img, o).min(MAX_ROWS);
    (w - 2 * o.frame.min((w - 5) / 2), h - 2 * o.frame.min((w - 5) / 2).min((h - 3) / 2))
}

pub fn convert(img: &RgbaImage, o: &Options, k: &Look, name: &str) -> Converted {
    let w = o.width.clamp(9, 400);
    let h = rows_for(img, o);
    let (iw, ih) = inner_size(img, o);
    let (fx, fy) = ((w - iw) / 2, (h - ih) / 2);
    let mut yarns = o.yarns.clone();
    while yarns.len() < 2 {
        yarns.push(Yarn::new("Cream", [244, 236, 217]));
    }
    let many = o.bands && yarns.len() > 2;
    if !many {
        yarns.truncate(2);
    }
    let lin: Vec<V3> = yarns.iter().map(|y| linear(y.rgb).map(|v| v.powf(1.0 / k.spread))).collect();
    let labs: Vec<V3> = lin.iter().map(|c| seen(*c, k.spread)).collect();
    let px = sample(img, o, iw, ih);
    let t = tones(&px, iw, ih, o, k, !many);

    // Picture row for a chart row, frame rows following the nearest picture row.
    let pic = |r: usize| (h - 1 - r).clamp(fy, fy + ih - 1) - fy;
    // With two yarns the first stands for dark areas, whichever is darker, so swapping them gives
    // the negative.
    let (lo, hi) = if many { labs.iter().fold((1f32, 0f32), |a, l| (a.0.min(l[0]), a.1.max(l[0]))) } else { (labs[0][0], labs[1][0]) };
    let wish: Vec<V3> = t.iter().map(|p| [lo + (hi - lo) * p[0], p[1], p[2]]).collect();
    let bands = if many { plan_bands(&true_colours(&px, iw, ih, o, k), iw, ih, &lin, o.band_rows.max(2), k.spread) } else { vec![(0, 1); ih] };
    let yarn_of = |r: usize| {
        let (d, l) = bands[pic(r)];
        if r % 2 == 1 { l } else { d }
    };
    let ry: Vec<u8> = (0..h).map(|r| yarn_of(r) as u8).collect();

    // What each cell should blend to: the nearest colour its own two yarns can make.
    let share: Vec<f32> = (0..iw * ih)
        .map(|i| {
            let (d, l) = bands[i / iw];
            if !many {
                return share_for(lin[d], lin[l], wish[i][0], k.spread);
            }
            let far = |s: f32| {
                let g = sub(seen(mix(lin[d], lin[l], s), k.spread), wish[i]);
                g[0] * g[0] + 1.5 * (g[1] * g[1] + g[2] * g[2])
            };
            (0..=32).map(|j| (j as f32 / 32.0).powi(2)).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap()
        })
        .collect();
    let aim: Vec<V3> = (0..iw * ih).map(|i| mix(lin[bands[i / iw].0], lin[bands[i / iw].1], share[i])).collect();
    let light: Vec<f32> = aim.iter().map(|c| seen(*c, k.spread)[0]).collect();
    let soft = blur(&light, iw, ih, 1.0);
    let see: Vec<[V3; 3]> = (0..iw * ih)
        .map(|i| {
            let s = (1.0 + k.edge * (slope(&soft, iw, ih, i) / 0.25).min(1.0) * 2.0).sqrt();
            sense(aim[i], if many { 1.2 } else { 0.0 }, k.spread).map(|r| r.map(|v| v * s))
        })
        .collect();

    // A legal start: the frame exactly, and the picture as plain light and dark.
    let inner = |r: usize, x: usize| (x >= fx && x < fx + iw && h - 1 - r >= fy && h - 1 - r < fy + ih).then(|| (h - 1 - r - fy) * iw + x - fx);
    let rows = solve(w, &ry, |r, x, y| {
        let is_light = (y == ry[r] as usize) == (r % 2 == 1);
        match inner(r, x) {
            Some(i) => 0.2 * f32::from(is_light != (share[i] > 0.45)),
            None => f32::from(is_light != (x.min(w - 1 - x).min(r).min(h - 1 - r) % 2 == 1)),
        }
    });
    // over[r * w + x]: cell (r, x) is hidden by a dc of the row above it.
    let mut over = vec![false; w * h];
    for r in 0..h - 1 {
        over[r * w..(r + 1) * w].copy_from_slice(&rows[r + 1].dc);
    }
    let own = |r: usize| lin[ry[r] as usize];
    let diff: Vec<V3> = (0..iw * ih)
        .map(|i| {
            let (r, x) = (h - 1 - fy - i / iw, fx + i % iw);
            sub(own(if over[r * w + x] { r + 1 } else { r }), aim[i])
        })
        .collect();
    let mut fields = [Field::new(&diff, iw, ih, 0.75, k.fine), Field::new(&diff, iw, ih, 1.7, 1.0)];

    let cells: Vec<(usize, usize)> = (1..h - 1).flat_map(|r| (1..w - 1).map(move |x| (r, x))).filter(|(r, x)| inner(*r, *x).is_some()).collect();
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 24) as f32
    };
    let changes = |over: &[bool], r: usize, x: usize| u8::from(over[r * w + x] != over[r * w + x - 1]) + u8::from(over[r * w + x] != over[r * w + x + 1]);
    let hot = 0.03f32;
    for sweep in 0..k.sweeps + 6 {
        // Cooling: early on, flips that make things a little worse are allowed, to escape bad spots.
        let heat = if sweep < k.sweeps { hot * 0.004f32.powf(sweep as f32 / k.sweeps.max(1) as f32) } else { 0.0 };
        let mut moved = 0;
        for _ in 0..cells.len() {
            let (r, x) = cells[((random() * cells.len() as f32) as usize).min(cells.len() - 1)];
            // Flip this cell; covering it uncovers the cells above and below, as the rules demand.
            let mut set = [(0usize, false); 3];
            let mut n = 0;
            let on = !over[r * w + x];
            set[n] = (r, on);
            n += 1;
            if on {
                let mut blocked = false;
                for q in [r - 1, r + 1] {
                    if over[q * w + x] {
                        blocked |= inner(q, x).is_none();
                        set[n] = (q, false);
                        n += 1;
                    }
                }
                if blocked {
                    continue;
                }
            }
            let mut ch = [(0usize, [0f32; 3]); 3];
            for (c, (q, v)) in ch.iter_mut().zip(&set[..n]) {
                let d = sub(own(q + 1), own(*q));
                *c = (h - 1 - fy - q, if *v { d } else { d.map(|v| -v) });
            }
            let was: i32 = set[..n].iter().map(|(q, _)| changes(&over, *q, x) as i32).sum();
            let will: i32 = set[..n].iter().map(|(q, _)| 2 - changes(&over, *q, x) as i32).sum();
            let delta = fields.iter().map(|f| f.gain(x - fx, &ch[..n], &see)).sum::<f32>() + k.easy * 0.1 * (will - was) as f32;
            if delta < -1e-7 || (heat > 0.0 && random() < (-delta / heat).exp()) {
                for (q, v) in &set[..n] {
                    over[q * w + x] = *v;
                }
                fields.iter_mut().for_each(|f| f.apply(x - fx, &ch[..n]));
                moved += 1;
            }
        }
        if heat == 0.0 && moved * 2000 < cells.len() {
            break;
        }
    }

    let rows: Vec<Row> = (0..h).map(|r| Row { yarn: ry[r], dc: if r == 0 { vec![false; w] } else { over[(r - 1) * w..r * w].to_vec() } }).collect();
    let pattern = Pattern {
        id: new_id(),
        name: name.into(),
        theme: "My designs".into(),
        kind: Kind::Custom,
        source: Source::Image,
        created: now(),
        width: w,
        rows,
        yarns,
        weight: o.weight,
        gauge: o.gauge,
        reversible: false,
        notes: String::new(),
    };
    // Nothing is ever repaired, so every stitch is as planned.
    Converted { pattern, fidelity: 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::score;
    use image::Rgba;

    /// A pale sun in a fading sky over a dark hill, and a lamp-like small bright spot below.
    fn scene() -> RgbaImage {
        RgbaImage::from_fn(300, 220, |x, y| {
            let (fx, fy) = (x as f32, y as f32);
            let sky = 90.0 + fy * 0.7;
            let c = if (fx - 200.0).hypot(fy - 60.0) < 22.0 {
                [255.0, 250.0, 235.0]
            } else if fy > 150.0 - 40.0 * (fx / 60.0).sin() {
                [30.0, 60.0, 25.0]
            } else {
                [sky + 60.0, sky, sky * 0.7]
            };
            Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255])
        })
    }

    #[test]
    fn every_chart_is_workable_whatever_the_options() {
        let img = scene();
        let k = Look { sweeps: 3, ..Default::default() };
        let many = choose_yarns(&img, &Options::default(), &k, 5);
        assert!(many.len() >= 3);
        for (width, frame) in [(9, 0), (9, 4), (40, 0), (41, 1), (77, 4), (60, 200)] {
            for bands in [false, true] {
                for band_rows in [2, 12, 40] {
                    let o = Options { width, frame, bands, band_rows, yarns: many.clone(), invert: width == 40, ..Default::default() };
                    let p = convert(&img, &o, &k, "t").pattern;
                    assert!(p.problems().is_empty(), "{width} {frame} {bands} {band_rows}");
                    assert_eq!((p.width, p.height()), (width, rows_for(&img, &o)));
                    assert!(p.rows.iter().all(|r| (r.yarn as usize) < p.yarns.len()));
                }
            }
        }
        for (w, h) in [(1, 1), (1, 900), (900, 1), (3, 2)] {
            let flat = RgbaImage::from_pixel(w, h, Rgba([9, 9, 9, 0]));
            assert!(convert(&flat, &Options { width: 21, ..Default::default() }, &k, "t").pattern.problems().is_empty());
            choose_yarns(&flat, &Options { width: 21, ..Default::default() }, &k, 4);
        }
    }

    #[test]
    fn photos_keep_their_shading_and_the_result_is_repeatable() {
        let img = scene();
        let o = Options { width: 101, ..Default::default() };
        let p = convert(&img, &o, &Look::default(), "t").pattern;
        let (iw, ih) = inner_size(&img, &o);
        let s = score(&sample(&img, &o, iw, ih), iw, ih, &p);
        assert!(s.tone > 0.93 && s.edges > 0.6, "{s:?}");
        assert_eq!(p.rows, convert(&img, &o, &Look::default(), "t").pattern.rows);
    }

    #[test]
    fn sliders_start_at_the_default_look_and_do_something() {
        let k = Look::from_options(&Options::default());
        assert_eq!(format!("{k:?}"), format!("{:?}", Look::default()));
        let img = scene();
        let p = |smooth: f32| {
            let o = Options { width: 81, smooth, ..Default::default() };
            let p = convert(&img, &o, &Look::from_options(&o), "t").pattern;
            p.rows.iter().map(|r| r.dc.windows(2).filter(|d| d[0] != d[1]).count()).sum::<usize>()
        };
        assert!(p(1.0) < p(0.0), "a simpler chart has fewer changes along its rows");
    }

    #[test]
    fn swapping_the_yarns_gives_the_negative() {
        let img = scene();
        let mut o = Options { width: 81, frame: 0, ..Default::default() };
        // How light the sun and the hill look, from the share of the lighter yarn.
        let look = |o: &Options, light: usize| {
            let p = convert(&img, o, &Look::default(), "t").pattern;
            assert!(p.problems().is_empty());
            let (w, h) = (p.width as f32, p.height() as f32);
            [(200.0, 60.0), (130.0, 195.0)].map(|(x, y): (f32, f32)| {
                let (cx, cy) = ((x / 300.0 * w) as usize, p.height() - 1 - (y / 220.0 * h) as usize);
                (0..49).filter(|i| p.shown(cy + i / 7 - 3, cx + i % 7 - 3) == light).count()
            })
        };
        let usual = look(&o, 1);
        o.yarns.swap(0, 1);
        let swapped = look(&o, 0);
        assert!(usual[0] > usual[1] + 20 && swapped[1] > swapped[0] + 20, "{usual:?} {swapped:?}");
    }

    /// The running totals must agree with working everything out again.
    #[test]
    fn predicted_gain_matches_the_real_change() {
        let (w, h) = (15, 13);
        let mut diff: Vec<V3> = (0..w * h).map(|i| [((i * 37) % 11) as f32 / 11.0 - 0.5, ((i * 17) % 7) as f32 / 7.0 - 0.4, 0.1]).collect();
        let see = vec![[[1.0, 0.5, 0.2], [0.0, 1.0, -0.3], [0.2, 0.0, 0.4]]; w * h];
        let error = |f: &Field| -> f32 { f.e.iter().zip(&see).map(|(e, m)| m.iter().map(|r| dot(*r, *e).powi(2)).sum::<f32>()).sum::<f32>() * f.weight };
        for (x, y) in [(0, 0), (7, 6), (14, 12)] {
            let mut f = Field::new(&diff, w, h, 1.2, 0.7);
            let mut ch = vec![(y, [0.4, -0.2, 0.3])];
            if y + 1 < h {
                ch.push((y + 1, [-0.4, 0.1, 0.0]));
            }
            let (before, said) = (error(&f), f.gain(x, &ch, &see));
            f.apply(x, &ch);
            assert!((error(&f) - before - said).abs() < 1e-3);
            for (cy, v) in &ch {
                (0..3).for_each(|c| diff[cy * w + x][c] += v[c]);
            }
            let fresh = Field::new(&diff, w, h, 1.2, 0.7);
            assert!((error(&fresh) - error(&f)).abs() < 1e-3);
        }
    }
}
