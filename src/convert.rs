//! Turning a picture into a chart that can really be crocheted.
//!
//! Thresholding an image gives a two-colour grid, but most such grids break the "no dc above a
//! dc" rule. Columns are independent under that rule, so for each column we run a small dynamic
//! programme over the choice sc/dc per row. The result is the workable column closest to the image.
use crate::pattern::{Kind, Pattern, Rgb, Row, Source, Yarn, new_id, now};
use crate::yarn::{Gauge, YarnWeight, hue_gap, nearest_name, oklab};
use image::{DynamicImage, RgbaImage, imageops::FilterType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Redrawn from the picture's shapes, for photographs.
    Woodcut,
    /// Blends the yarns stitch by stitch to match the photo itself. See `photo`.
    Photo,
    /// Clean shapes: logos, silhouettes, line art.
    Crisp,
    /// Dithered: photographs with soft shading.
    Shaded,
    /// Outlines only.
    Outline,
}
impl Style {
    pub const ALL: [Style; 5] = [Style::Woodcut, Style::Photo, Style::Crisp, Style::Shaded, Style::Outline];
    pub fn label(self) -> &'static str {
        match self {
            Style::Woodcut => "Illustration",
            Style::Photo => "Photographic",
            Style::Crisp => "Bold shapes",
            Style::Shaded => "Photo shading",
            Style::Outline => "Outlines",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub width: usize,
    pub weight: YarnWeight,
    pub gauge: Gauge,
    pub style: Style,
    /// -1..1, moves the light/dark cut-off.
    pub balance: f32,
    /// 0..1
    pub contrast: f32,
    /// 0..1, blurs away fussy detail.
    pub smooth: f32,
    /// 0..1, boosts local detail.
    pub detail: f32,
    pub invert: bool,
    /// Fractions of the source kept: left, top, right, bottom.
    pub crop: [f32; 4],
    /// Striped frame width in stitches.
    pub frame: usize,
    /// Yarns. The first two are used when `bands` is off: dark parts then light parts.
    pub yarns: Vec<Yarn>,
    /// Change the yarn pair every few rows to follow the picture's colours.
    pub bands: bool,
    pub band_rows: usize,
}
impl Default for Options {
    fn default() -> Self {
        let weight = YarnWeight::Medium;
        Self {
            width: 121,
            weight,
            gauge: weight.gauge(),
            style: Style::Crisp,
            balance: 0.0,
            contrast: 0.4,
            smooth: 0.15,
            detail: 0.3,
            invert: false,
            crop: [0.0, 0.0, 1.0, 1.0],
            frame: 4,
            yarns: crate::pattern::default_yarns(),
            bands: false,
            band_rows: 12,
        }
    }
}

pub const MAX_ROWS: usize = 502;

#[derive(Debug)]
pub struct Converted {
    pub pattern: Pattern,
    /// Share of picture cells that show the wanted colour, 0..1.
    pub fidelity: f32,
}

/// Decode a file, honouring camera rotation and limiting absurd sizes.
pub fn load(path: &std::path::Path) -> Result<RgbaImage, String> {
    use image::ImageDecoder;
    let err = |e: image::ImageError| format!("Could not read that image: {e}");
    let mut decoder = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| format!("Could not open that file: {e}"))?
        .into_decoder()
        .map_err(err)?;
    let turn = decoder.orientation().map_err(err)?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(err)?;
    img.apply_orientation(turn);
    if img.width().max(img.height()) > 1600 {
        img = img.resize(1600, 1600, FilterType::Triangle);
    }
    Ok(img.to_rgba8())
}

/// Rows needed to keep the picture's proportions at this gauge.
pub fn rows_for(img: &RgbaImage, o: &Options) -> usize {
    let (_, _, w, h) = crop_px(img, o.crop);
    let inner = o.width.saturating_sub(2 * o.frame).max(1) as f32;
    let rows = inner * (h as f32 / w as f32) * (o.gauge.rows / o.gauge.stitches);
    // An odd count makes the top and bottom of the frame mirror each other.
    ((rows.round() as usize + 2 * o.frame) | 1).clamp(7, MAX_ROWS - 1)
}

fn crop_px(img: &RgbaImage, c: [f32; 4]) -> (u32, u32, u32, u32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let x = (c[0].clamp(0.0, 0.98) * w) as u32;
    let y = (c[1].clamp(0.0, 0.98) * h) as u32;
    let r = (c[2].clamp(0.02, 1.0) * w) as u32;
    let b = (c[3].clamp(0.02, 1.0) * h) as u32;
    let x = x.min(img.width() - 1);
    let y = y.min(img.height() - 1);
    (x, y, r.saturating_sub(x).max(1).min(img.width() - x), b.saturating_sub(y).max(1).min(img.height() - y))
}

/// Cropped picture, on white.
fn cropped(img: &RgbaImage, o: &Options) -> RgbaImage {
    let (x, y, cw, ch) = crop_px(img, o.crop);
    let mut part = image::imageops::crop_imm(img, x, y, cw, ch).to_image();
    for p in part.pixels_mut() {
        let a = p[3] as u32;
        for i in 0..3 {
            p[i] = ((p[i] as u32 * a + 255 * (255 - a)) / 255) as u8;
        }
        p[3] = 255;
    }
    part
}

/// Cropped picture at chart resolution, on white, top row first.
pub fn sample(img: &RgbaImage, o: &Options, w: usize, h: usize) -> Vec<Rgb> {
    let part = cropped(img, o);
    // Triangle filtering averages over the source area when shrinking.
    let small = image::imageops::resize(&part, w as u32, h as u32, FilterType::Triangle);
    small.pixels().map(|p| [p[0], p[1], p[2]]).collect()
}

pub(crate) fn blur(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    if sigma < 0.05 {
        return v.to_vec();
    }
    let r = (sigma * 3.0).ceil() as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = k.iter().sum();
    let pass = |src: &[f32], dx: i32, dy: i32| -> Vec<f32> {
        let mut out = vec![0.0; src.len()];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let mut acc = 0.0;
                for (i, kv) in k.iter().enumerate() {
                    let d = i as i32 - r;
                    let sx = (x + d * dx).clamp(0, w as i32 - 1);
                    let sy = (y + d * dy).clamp(0, h as i32 - 1);
                    acc += kv * src[(sy * w as i32 + sx) as usize];
                }
                out[(y * w as i32 + x) as usize] = acc / sum;
            }
        }
        out
    };
    pass(&pass(v, 1, 0), 0, 1)
}

fn otsu(v: &[f32]) -> f32 {
    let mut hist = [0f32; 256];
    for &x in v {
        hist[(x.clamp(0.0, 1.0) * 255.0) as usize] += 1.0;
    }
    let total = v.len() as f32;
    let sum: f32 = hist.iter().enumerate().map(|(i, c)| i as f32 * c).sum();
    let (mut wb, mut sb, mut best) = (0.0, 0.0, -1.0);
    let (mut lo, mut hi) = (127usize, 127usize);
    for (i, c) in hist.iter().enumerate() {
        wb += c;
        if wb == 0.0 {
            continue;
        }
        let wf = total - wb;
        if wf <= 0.0 {
            break;
        }
        sb += i as f32 * c;
        let between = wb * wf * (sb / wb - (sum - sb) / wf).powi(2);
        if between > best * 1.000_01 {
            best = between;
            lo = i;
            hi = i;
        } else if between >= best * 0.999_99 {
            hi = i;
        }
    }
    ((lo + hi) as f32 / 2.0 + 0.5) / 255.0
}

/// Wanted lightness per cell: sign says light or dark, magnitude how much it matters.
fn wanted_light(px: &[Rgb], w: usize, h: usize, o: &Options) -> Vec<f32> {
    let mut l: Vec<f32> = px.iter().map(|c| oklab(*c)[0]).collect();
    l = blur(&l, w, h, o.smooth * 2.5);
    if o.detail > 0.0 {
        let soft = blur(&l, w, h, 2.5);
        for (v, s) in l.iter_mut().zip(&soft) {
            *v += (*v - s) * o.detail * 2.0;
        }
    }
    // Stretch to the full range, ignoring outliers.
    let mut sorted = l.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |q: f32| sorted[((sorted.len() - 1) as f32 * q) as usize];
    let (lo, hi) = (at(0.01), at(0.99));
    let span = (hi - lo).max(1e-3);
    for v in &mut l {
        *v = ((*v - lo) / span).clamp(0.0, 1.0);
    }

    let mut out = match o.style {
        Style::Woodcut | Style::Photo => unreachable!("made from the full picture"),
        Style::Crisp => {
            let t = otsu(&l) - o.balance * 0.45;
            l.iter().map(|v| v - t).collect::<Vec<_>>()
        }
        Style::Shaded => {
            // Contrast, then an 8x8 ordered dither, which survives the stitch rules better than
            // error diffusion because its texture is regular.
            const B: [[u8; 8]; 8] = [
                [0, 32, 8, 40, 2, 34, 10, 42],
                [48, 16, 56, 24, 50, 18, 58, 26],
                [12, 44, 4, 36, 14, 46, 6, 38],
                [60, 28, 52, 20, 62, 30, 54, 22],
                [3, 35, 11, 43, 1, 33, 9, 41],
                [51, 19, 59, 27, 49, 17, 57, 25],
                [15, 47, 7, 39, 13, 45, 5, 37],
                [63, 31, 55, 23, 61, 29, 53, 21],
            ];
            let gain = 1.0 + o.contrast * 2.0;
            (0..h * w)
                .map(|i| {
                    let v = (l[i] - 0.5) * gain + 0.5 + o.balance * 0.5;
                    // Halving the vertical frequency keeps the texture workable.
                    v - (B[(i / w / 2) % 8][(i % w) % 8] as f32 + 0.5) / 64.0
                })
                .collect()
        }
        Style::Outline => {
            let g = |x: i32, y: i32| {
                l[(y.clamp(0, h as i32 - 1) * w as i32 + x.clamp(0, w as i32 - 1)) as usize]
            };
            let mut e = vec![0f32; w * h];
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let gx = g(x + 1, y - 1) + 2.0 * g(x + 1, y) + g(x + 1, y + 1)
                        - g(x - 1, y - 1) - 2.0 * g(x - 1, y) - g(x - 1, y + 1);
                    let gy = g(x - 1, y + 1) + 2.0 * g(x, y + 1) + g(x + 1, y + 1)
                        - g(x - 1, y - 1) - 2.0 * g(x, y - 1) - g(x + 1, y - 1);
                    e[(y * w as i32 + x) as usize] = (gx * gx + gy * gy).sqrt();
                }
            }
            let t = 1.4 - o.contrast * 1.0 + o.balance * 0.6;
            e.iter().map(|v| (t.max(0.05) - v).clamp(-1.0, 1.0)).collect()
        }
    };
    if o.invert {
        out.iter_mut().for_each(|v| *v = -*v);
    }
    out
}

/// Best workable dc placement. `cost(r, x, yarn)` is the price of showing that yarn there; rows
/// count from the bottom.
pub fn solve(w: usize, row_yarn: &[u8], cost: impl Fn(usize, usize, usize) -> f32) -> Vec<Row> {
    let h = row_yarn.len();
    let mut rows: Vec<Row> = row_yarn.iter().map(|&y| Row { yarn: y, dc: vec![false; w] }).collect();
    if h < 3 || w < 3 {
        return rows;
    }
    let mut back = vec![[0u8; 2]; h];
    for x in 1..w - 1 {
        // best[s]: cheapest way to fill the cells below row r, given dc(r) == s.
        let mut best = [0.0f32, f32::INFINITY];
        for r in 1..h {
            let own = cost(r - 1, x, row_yarn[r - 1] as usize);
            let covered = cost(r - 1, x, row_yarn[r] as usize);
            // This row plain: the cell below keeps its own colour.
            let (plain, from) = if best[0] <= best[1] { (best[0], 0) } else { (best[1], 1) };
            // This row dc: allowed from row 2 up, and only above a plain stitch. The tiny extra
            // cost avoids pointless dcs where neighbouring rows share a yarn.
            let over = if r >= 2 { best[0] + covered + 1e-4 } else { f32::INFINITY };
            back[r] = [from, 0];
            best = [plain + own, over];
        }
        let top = cost(h - 1, x, row_yarn[h - 1] as usize);
        let mut s = usize::from(best[1] + top < best[0] + top);
        for r in (1..h).rev() {
            rows[r].dc[x] = s == 1;
            s = back[r][s] as usize;
        }
    }
    rows
}

/// Pick up to `n` representative colours from a picture.
pub fn extract_colours(img: &RgbaImage, n: usize) -> Vec<Yarn> {
    let o = Options::default();
    let px = sample(img, &o, 64, 64);
    let labs: Vec<[f32; 3]> = px.iter().map(|c| oklab(*c)).collect();
    // Farthest-point seeding keeps small but distinct colours.
    let mean = (0..3).map(|i| labs.iter().map(|l| l[i]).sum::<f32>() / labs.len() as f32).collect::<Vec<_>>();
    let mean = [mean[0], mean[1], mean[2]];
    let first = labs
        .iter()
        .copied()
        .max_by(|a, b| hue_gap(*a, mean).total_cmp(&hue_gap(*b, mean)))
        .unwrap_or(mean);
    let mut centres = vec![first];
    while centres.len() < 14 {
        let near = |l: &[f32; 3]| centres.iter().map(|c| hue_gap(*c, *l)).fold(f32::MAX, f32::min);
        let next = labs.iter().copied().max_by(|a, b| near(a).total_cmp(&near(b))).unwrap();
        if near(&next) < 0.04 {
            break;
        }
        centres.push(next);
    }
    let mut assign = vec![0usize; labs.len()];
    for _ in 0..12 {
        for (a, l) in assign.iter_mut().zip(&labs) {
            *a = (0..centres.len())
                .min_by(|i, j| hue_gap(centres[*i], *l).total_cmp(&hue_gap(centres[*j], *l)))
                .unwrap();
        }
        for (k, c) in centres.iter_mut().enumerate() {
            let members: Vec<_> = labs.iter().zip(&assign).filter(|(_, a)| **a == k).map(|(l, _)| l).collect();
            if !members.is_empty() {
                for i in 0..3 {
                    c[i] = members.iter().map(|m| m[i]).sum::<f32>() / members.len() as f32;
                }
            }
        }
    }
    // A darkest and a lightest, so there is always contrast, then whatever adds most: large areas,
    // but also small vivid ones such as a flower or a front door.
    let size: Vec<f32> = (0..centres.len()).map(|k| assign.iter().filter(|a| **a == k).count() as f32 / labs.len() as f32).collect();
    let vivid = |c: &[f32; 3]| (c[1] * c[1] + c[2] * c[2]).sqrt();
    let all: Vec<usize> = (0..centres.len()).filter(|k| size[*k] > 0.0).collect();
    let end = |sign: f32| all.iter().copied().max_by(|a, b| {
        let f = |k: usize| sign * centres[k][0] + 0.25 * size[k].min(0.08) / 0.08;
        f(*a).total_cmp(&f(*b))
    });
    let mut chosen: Vec<usize> = end(-1.0).into_iter().chain(end(1.0)).collect();
    chosen.dedup();
    chosen.truncate(n.max(1));
    while chosen.len() < n {
        let worth = |k: usize| {
            // Another shade of a colour already chosen adds less than a new colour.
            let near = |c: [f32; 3], d: [f32; 3]| hue_gap([c[0] * 0.4, c[1], c[2]], [d[0] * 0.4, d[1], d[2]]);
            let apart = chosen.iter().map(|c| near(centres[*c], centres[k])).fold(f32::MAX, f32::min);
            (size[k] + 0.002).powf(0.3) * (0.08 + vivid(&centres[k])) * apart * apart
        };
        let Some(k) = all.iter().copied().filter(|k| !chosen.contains(k)).max_by(|a, b| worth(*a).total_cmp(&worth(*b))) else { break };
        chosen.push(k);
    }
    let mut out: Vec<(f32, Yarn)> = vec![];
    for k in chosen {
        let members: Vec<_> = px.iter().zip(&assign).filter(|(_, a)| **a == k).map(|(c, _)| c).collect();
        if members.is_empty() {
            continue;
        }
        let avg = |i: usize| (members.iter().map(|c| c[i] as u32).sum::<u32>() / members.len() as u32) as u8;
        let rgb = [avg(0), avg(1), avg(2)];
        let base = nearest_name(rgb);
        let same = out.iter().filter(|(_, y)| y.name.starts_with(base)).count();
        let name = if same == 0 { base.to_string() } else { format!("{base} {}", same + 1) };
        out.push((oklab(rgb)[0], Yarn { name, rgb }));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|p| p.1).collect()
}

/// A dark and a light yarn for every band of rows, bottom row first. `share` is how light each cell
/// is drawn, 0 to 1. The two must differ clearly in brightness or the picture would vanish.
fn band_pairs(labs: &[[f32; 3]], share: &[f32], w: usize, h: usize, o: &Options) -> Vec<(u8, u8)> {
    let lab: Vec<_> = o.yarns.iter().map(|y| oklab(y.rgb)).collect();
    let mut pairs = vec![];
    for d in 0..lab.len() {
        for l in 0..lab.len() {
            if lab[l][0] > lab[d][0] || (lab[l][0] == lab[d][0] && l > d) {
                pairs.push((d, l));
            }
        }
    }
    let band = (o.band_rows.max(2) / 2) * 2;
    let bands = h.div_ceil(band);
    let mut total: Vec<f32> = vec![0.0; pairs.len()];
    let mut trace: Vec<Vec<usize>> = vec![];
    for b in 0..bands {
        let rows = b * band..((b + 1) * band).min(h);
        let cells = (rows.len() * w) as f32;
        let price: Vec<f32> = pairs
            .iter()
            .map(|&(d, l)| {
                let (d, l) = (lab[d], lab[l]);
                let mut c = 0.0;
                for r in rows.clone() {
                    for x in 0..w {
                        let i = (h - 1 - r) * w + x;
                        // The light yarn should suit what is drawn light, the dark yarn the rest.
                        // Textures already carry the brightness, so hue counts for most here, and
                        // plain areas count more than textures, where the yarns blend.
                        let s = share[i];
                        let hue = |y: [f32; 3]| hue_gap([labs[i][0] * 0.45, labs[i][1], labs[i][2]], [y[0] * 0.45, y[1], y[2]]);
                        c += s * s * hue(l) + 0.5 * (1.0 - s) * (1.0 - s) * hue(d);
                    }
                }
                let flat = (0.34 - (l[0] - d[0])).max(0.0);
                c / cells + flat * 1.6
            })
            .collect();
        let best_prev = (0..pairs.len()).min_by(|i, j| total[*i].total_cmp(&total[*j])).unwrap();
        let mut from = vec![0; pairs.len()];
        let mut next = vec![0.0; pairs.len()];
        for i in 0..pairs.len() {
            // Each change of yarn costs a little, so bands only change when it is worth it.
            let switch = total[best_prev] + 0.012;
            let (t, f) = if b == 0 || total[i] <= switch { (total[i], i) } else { (switch, best_prev) };
            from[i] = f;
            next[i] = t + price[i];
        }
        trace.push(from);
        total = next;
    }
    let mut cur = (0..pairs.len()).min_by(|i, j| total[*i].total_cmp(&total[*j])).unwrap();
    let mut out = vec![(0u8, 0u8); h];
    for b in (0..bands).rev() {
        out[b * band..((b + 1) * band).min(h)].fill((pairs[cur].0 as u8, pairs[cur].1 as u8));
        cur = trace[b][cur];
    }
    out
}

/// Up to `n` yarns that suit the picture in this style.
pub fn match_yarns(img: &RgbaImage, o: &Options, n: usize) -> Vec<Yarn> {
    if o.style == Style::Photo { crate::photo::choose_yarns(img, o, &crate::photo::Look::from_options(o), n) } else { extract_colours(img, n) }
}

/// Photographs suit the illustration style; logos and drawings are already flat shapes.
pub fn suggest_style(img: &RgbaImage) -> Style {
    let small = image::imageops::thumbnail(img, img.width().min(160), img.height().min(160));
    let mut count: std::collections::HashMap<[u8; 3], u32> = Default::default();
    for p in small.pixels() {
        let a = p[3] as u32;
        *count.entry([0, 1, 2].map(|i| ((p[i] as u32 * a + 255 * (255 - a)) / 255 / 24) as u8)).or_default() += 1;
    }
    let mut n: Vec<u32> = count.into_values().collect();
    n.sort_unstable_by(|a, b| b.cmp(a));
    let top: u32 = n.iter().take(8).sum();
    if top * 100 >= small.width() * small.height() * 82 { Style::Crisp } else { Style::Woodcut }
}

pub fn convert(img: &RgbaImage, o: &Options, name: &str) -> Converted {
    if o.style == Style::Photo {
        return crate::photo::convert(img, o, &crate::photo::Look::from_options(o), name);
    }
    let w = o.width.clamp(9, 400);
    let frame = o.frame.min((w - 5) / 2);
    let h = rows_for(img, o);
    let frame_v = frame.min((h - 3) / 2);
    let (iw, ih) = (w - 2 * frame, h - 2 * frame_v);
    let px = sample(img, o, iw, ih);
    let labs: Vec<[f32; 3]> = px.iter().map(|c| oklab(*c)).collect();

    // Position inside the picture for a chart cell (rows from the bottom), or None on the frame.
    let inner = |r: usize, x: usize| {
        let y = h - 1 - r;
        (x >= frame && x < w - frame && y >= frame_v && y < h - frame_v)
            .then(|| (y - frame_v) * iw + (x - frame))
    };
    // Concentric frame: alternate lines, ending in a clear line next to the picture.
    let ring = |r: usize, x: usize| {
        let d = x.min(w - 1 - x).min(r).min(h - 1 - r);
        d % 2
    };

    // What each cell should be: a drawing with textures, or plain light and dark.
    let drawing = (o.style == Style::Woodcut).then(|| {
        let part = DynamicImage::ImageRgba8(cropped(img, o)).to_rgb8();
        let look = crate::woodcut::Look { detail: o.detail, smooth: o.smooth, balance: o.balance, pull: 0.3, round: 0.8, gap: true, shade: 0.4 };
        let mut d = crate::woodcut::draw(&part, iw, ih, &look);
        if o.invert {
            d.flip();
        }
        d
    });
    let plain = if drawing.is_none() { wanted_light(&px, iw, ih, o) } else { vec![] };
    // `start` says whether chart row 0 is worked in the dark (0) or the light (1) yarn.
    let light_row = |start: usize, r: usize| (r + start) % 2 == 1;
    let want_for = |start: usize| match &drawing {
        Some(d) => d.want(|y| light_row(start, h - 1 - frame_v - y)),
        None => plain.clone(),
    };

    let many = o.bands && o.yarns.len() > 2;
    let pairs: Vec<(u8, u8)> = if many {
        let share: Vec<f32> = match &drawing {
            Some(d) => (0..iw * ih).map(|i| d.share(i)).collect(),
            None => plain.iter().map(|v| f32::from(u8::from(*v > 0.0))).collect(),
        };
        let inside = band_pairs(&labs, &share, iw, ih, o);
        (0..h).map(|r| inside[r.saturating_sub(frame_v).min(ih - 1)]).collect()
    } else {
        vec![(0, 1); h]
    };

    // Try both ways of alternating the two yarns and keep whichever fits the picture better.
    let attempt = |start: usize| {
        let want = want_for(start);
        let ry: Vec<u8> = (0..h).map(|r| if light_row(start, r) { pairs[r].1 } else { pairs[r].0 }).collect();
        let rows = solve(w, &ry, |r, x, y| {
            let light = (y == ry[r] as usize) == light_row(start, r);
            match inner(r, x) {
                Some(i) if (want[i] > 0.0) == light => 0.0,
                Some(i) => 0.12 + want[i].abs(),
                // Frame lines take whichever yarn their own rows use, so they are always crisp.
                None => 0.3 * f32::from(light != light_row(start, ring(r, x))),
            }
        });
        let (mut miss, mut hit) = (0.0, 0usize);
        for r in 0..h {
            for x in 0..w {
                if let Some(i) = inner(r, x) {
                    let light = light_row(start, r) != (r + 1 < h && rows[r + 1].dc[x]);
                    if (want[i] > 0.0) == light {
                        hit += 1;
                    } else {
                        miss += 0.12 + want[i].abs();
                    }
                }
            }
        }
        (miss, hit, rows)
    };
    let (a, b) = (attempt(0), attempt(1));
    let (_, hit, rows) = if a.0 <= b.0 { a } else { b };

    let mut yarns = o.yarns.clone();
    if !many {
        yarns.truncate(2);
    }
    while yarns.len() < 2 {
        yarns.push(Yarn::new("Cream", [244, 236, 217]));
    }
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
    Converted { pattern, fidelity: hit as f32 / (iw * ih).max(1) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn circle() -> RgbaImage {
        RgbaImage::from_fn(200, 200, |x, y| {
            let d = ((x as f32 - 100.0).powi(2) + (y as f32 - 100.0).powi(2)).sqrt();
            if d < 60.0 { Rgba([20, 20, 60, 255]) } else { Rgba([250, 245, 230, 255]) }
        })
    }

    /// A teal disc on a green field of the same brightness, with noise like grass, under a pale sky.
    fn scene() -> RgbaImage {
        RgbaImage::from_fn(300, 240, |x, y| {
            let n = ((x * 7919 + y * 104_729) % 23) as i32 - 11;
            let c = if y < 60 {
                [200, 220, 240]
            } else if (x as f32 - 150.0).hypot(y as f32 - 150.0) < 50.0 {
                [0, 125, 150]
            } else {
                [70 + n, 125 + n, 30 + n]
            };
            image::Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255])
        })
    }

    #[test]
    fn photo_shapes_survive_even_at_equal_brightness() {
        let img = scene();
        assert_eq!(suggest_style(&img), Style::Crisp, "three flat colours are a drawing");
        let photo = RgbaImage::from_fn(200, 200, |x, y| image::Rgba([(x + y / 3) as u8, y as u8, (x * y / 200) as u8, 255]));
        assert_eq!(suggest_style(&photo), Style::Woodcut);
        let o = Options { width: 101, frame: 0, style: Style::Woodcut, ..Default::default() };
        let c = convert(&img, &o, "t");
        assert!(c.pattern.problems().is_empty() && c.fidelity > 0.985, "{}", c.fidelity);
        // Share of light cells in a patch, given as fractions of the picture from its top left.
        let light = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let p = &c.pattern;
            let (w, h) = (p.width as f32, p.height() as f32);
            let (mut n, mut on) = (0.0f32, 0.0f32);
            for y in (y0 * h) as usize..(y1 * h) as usize {
                for x in (x0 * w) as usize..(x1 * w) as usize {
                    n += 1.0;
                    on += p.shown(p.height() - 1 - y, x) as f32;
                }
            }
            on / n
        };
        let (disc, field) = (light(0.42, 0.55, 0.58, 0.72), light(0.04, 0.4, 0.2, 0.9));
        assert!((disc - field).abs() > 0.2, "disc {disc} field {field}");
        // The same picture always gives the same pattern.
        assert_eq!(c.pattern.rows, convert(&img, &o, "t").pattern.rows);
    }

    #[test]
    fn many_yarns_keep_contrast_and_small_vivid_colours() {
        let img = scene();
        let yarns = extract_colours(&img, 5);
        let teal = oklab([0, 125, 150]);
        assert!(yarns.iter().any(|y| hue_gap(oklab(y.rgb), teal) < 0.08), "{yarns:?}");
        for style in Style::ALL {
            let c = convert(&img, &Options { width: 101, style, bands: true, yarns: yarns.clone(), ..Default::default() }, "t");
            let p = &c.pattern;
            assert!(p.problems().is_empty());
            for r in 10..p.height() - 10 {
                let gap = (oklab(p.row_yarn(r).rgb)[0] - oklab(p.row_yarn(r + 1).rgb)[0]).abs();
                assert!(gap > 0.1, "{style:?} row {r}: {gap}");
            }
        }
    }

    #[test]
    fn simple_shapes_convert_faithfully_and_are_workable() {
        let c = convert(&circle(), &Options::default(), "circle");
        assert!(c.pattern.problems().is_empty());
        assert!(c.fidelity > 0.97, "fidelity {}", c.fidelity);
        let (h, w) = (c.pattern.height(), c.pattern.width);
        assert_eq!(h, w);
        assert_eq!(c.pattern.shown(h / 2, w / 2), 0, "dark centre uses the first yarn");
    }

    /// The solver must match an exhaustive search, not merely produce something legal.
    #[test]
    fn solver_is_optimal() {
        let mut seed = 7u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32
        };
        for _ in 0..200 {
            let h = 9;
            let ry: Vec<u8> = (0..h).map(|_| (rnd() * 3.0) as u8).collect();
            let price: Vec<f32> = (0..h * 3).map(|_| rnd()).collect();
            let cost = |r: usize, _: usize, y: usize| price[r * 3 + y];
            let total = |mask: u32| -> f32 {
                (0..h)
                    .map(|r| {
                        let over = r + 1 < h && mask >> (r + 1) & 1 == 1;
                        cost(r, 1, ry[if over { r + 1 } else { r }] as usize)
                    })
                    .sum()
            };
            let best = (0..1u32 << h)
                .filter(|m| m & 3 == 0 && m & (m << 1) == 0)
                .map(total)
                .fold(f32::MAX, f32::min);
            let rows = solve(3, &ry, cost);
            let mask = (0..h).fold(0u32, |m, r| m | (rows[r].dc[1] as u32) << r);
            assert!(mask & 3 == 0 && mask & (mask << 1) == 0);
            assert!(total(mask) <= best + 2e-3, "{} vs {best}", total(mask));
        }
    }

    #[test]
    fn every_option_mix_stays_workable() {
        let img = RgbaImage::from_fn(90, 140, |x, y| Rgba([(x * 3) as u8, (y * 2) as u8, ((x * y) % 255) as u8, 255]));
        let many = extract_colours(&img, 5);
        assert!(many.len() >= 3);
        for style in Style::ALL {
            for frame in [0, 1, 4, 200] {
                for width in [9, 40, 77] {
                    for bands in [false, true] {
                        let o = Options { style, frame, width, bands, yarns: many.clone(), ..Default::default() };
                        let c = convert(&img, &o, "x");
                        assert!(c.pattern.problems().is_empty());
                        assert_eq!(c.pattern.width, width);
                        assert!(c.pattern.rows.iter().all(|r| (r.yarn as usize) < c.pattern.yarns.len()));
                    }
                }
            }
        }
    }

    #[test]
    fn extreme_shapes_do_not_panic() {
        for (w, h) in [(1, 1), (1, 900), (900, 1), (3, 2)] {
            let img = RgbaImage::from_pixel(w, h, Rgba([9, 9, 9, 0]));
            let c = convert(&img, &Options::default(), "x");
            assert!(c.pattern.height() <= MAX_ROWS);
            extract_colours(&img, 4);
        }
    }
}
