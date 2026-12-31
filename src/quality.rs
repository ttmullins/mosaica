//! How closely a finished chart resembles its picture. Used to compare conversions, never to make
//! them: the photographic converter has its own objective, so this stays an outside check.
use crate::convert::blur;
use crate::pattern::Pattern;

/// Linear light, which is what the eye averages when stitches blend at a distance.
pub fn linear(c: [u8; 3]) -> [f32; 3] {
    c.map(|v| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    })
}

/// Oklab from linear light.
pub fn lab_of(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v.max(0.0));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

#[derive(Clone, Debug, Default)]
pub struct Score {
    /// Lightness correlation once about two stitches blend together, -1 to 1.
    pub tone: f32,
    /// The same when about five stitches blend: the big light and dark areas.
    pub broad: f32,
    /// Structural similarity of lightness, both sides stretched to the same range.
    pub ssim: f32,
    /// How well strong edges of the picture line up with edges in the fabric.
    pub edges: f32,
    /// Mean Oklab distance after blending, lightness and colour together.
    pub colour: f32,
    /// Share of double crochet, 0 to 1.
    pub dc: f32,
    /// Changes between sc and dc per row: how much counting a row needs.
    pub changes: f32,
    pub problems: usize,
}

fn correlation(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len() as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma) * (x - ma);
        bb += (y - mb) * (y - mb);
    }
    ab / (aa * bb).sqrt().max(1e-9)
}

fn stretched(v: &[f32]) -> Vec<f32> {
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    let (lo, hi) = (s[s.len() / 100], s[s.len() - 1 - s.len() / 100]);
    v.iter().map(|x| ((x - lo) / (hi - lo).max(1e-4)).clamp(0.0, 1.0)).collect()
}

fn ssim(a: &[f32], b: &[f32], w: usize, h: usize) -> f32 {
    let mul = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(p, q)| p * q).collect::<Vec<_>>();
    let g = |v: &[f32]| blur(v, w, h, 3.0);
    let (ma, mb) = (g(a), g(b));
    let (aa, bb, ab) = (g(&mul(a, a)), g(&mul(b, b)), g(&mul(a, b)));
    (0..a.len())
        .map(|i| {
            let (va, vb, c) = (aa[i] - ma[i] * ma[i], bb[i] - mb[i] * mb[i], ab[i] - ma[i] * mb[i]);
            (2.0 * ma[i] * mb[i] + 1e-4) * (2.0 * c + 9e-4) / ((ma[i] * ma[i] + mb[i] * mb[i] + 1e-4) * (va + vb + 9e-4))
        })
        .sum::<f32>()
        / a.len() as f32
}

fn slopes(v: &[f32], w: usize, h: usize) -> Vec<f32> {
    let at = |x: i32, y: i32| v[y.clamp(0, h as i32 - 1) as usize * w + x.clamp(0, w as i32 - 1) as usize];
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            (at(x + 1, y) - at(x - 1, y)).hypot(at(x, y + 1) - at(x, y - 1))
        })
        .collect()
}

/// `source` is the picture at chart size without the frame, top row first.
pub fn score(source: &[[u8; 3]], iw: usize, ih: usize, p: &Pattern) -> Score {
    let (fx, fy) = ((p.width - iw) / 2, (p.height() - ih) / 2);
    let shown: Vec<[f32; 3]> = (0..iw * ih).map(|i| linear(p.shown_rgb(p.height() - 1 - fy - i / iw, fx + i % iw))).collect();
    let light: Vec<[f32; 3]> = source.iter().map(|c| linear(*c)).collect();
    let blend = |v: &[[f32; 3]], s: f32| -> Vec<[f32; 3]> {
        let c: Vec<Vec<f32>> = (0..3).map(|k| blur(&v.iter().map(|p| p[k]).collect::<Vec<_>>(), iw, ih, s)).collect();
        (0..v.len()).map(|i| lab_of([c[0][i], c[1][i], c[2][i]])).collect()
    };
    let l = |v: &[[f32; 3]]| v.iter().map(|p| p[0]).collect::<Vec<_>>();
    let (a2, b2) = (blend(&light, 2.0), blend(&shown, 2.0));
    let (a5, b5) = (blend(&light, 5.0), blend(&shown, 5.0));
    let (a1, b1) = (stretched(&l(&blend(&light, 1.3))), stretched(&l(&blend(&shown, 1.3))));
    let mut s = Score {
        tone: correlation(&l(&a2), &l(&b2)),
        broad: correlation(&l(&a5), &l(&b5)),
        ssim: ssim(&a1, &b1, iw, ih),
        edges: correlation(&slopes(&a1, iw, ih), &slopes(&b1, iw, ih)),
        colour: a2.iter().zip(&b2).map(|(a, b)| crate::yarn::colour_distance(*a, *b)).sum::<f32>() / a2.len() as f32,
        problems: p.problems().len(),
        ..Default::default()
    };
    let n = (p.width * p.height()) as f32;
    s.dc = p.rows.iter().flat_map(|r| &r.dc).filter(|d| **d).count() as f32 / n;
    s.changes = p.rows.iter().map(|r| r.dc.windows(2).filter(|q| q[0] != q[1]).count()).sum::<usize>() as f32 / p.height() as f32;
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::default_yarns;

    /// Left half shown dark, right half light. Edge stitches and the first rows cannot follow.
    fn split(flip: bool) -> Pattern {
        let mut p = Pattern::blank("t", 40, 41, default_yarns());
        for r in 2..41 {
            for x in 1..39 {
                let light = (x >= 20) != flip;
                if (r % 2 == 1) == light {
                    p.rows[r].dc[x] = true;
                }
            }
        }
        p
    }

    #[test]
    fn a_likeness_scores_above_its_negative() {
        let src: Vec<[u8; 3]> = (0..40 * 41).map(|i| if i % 40 < 20 { [30, 42, 74] } else { [244, 236, 217] }).collect();
        let (good, bad) = (split(false), split(true));
        let (g, b) = (score(&src, 40, 41, &good), score(&src, 40, 41, &bad));
        assert_eq!(g.problems, 0);
        assert!(g.tone > 0.9 && b.tone < -0.9, "{g:?} {b:?}");
        assert!(g.ssim > b.ssim && g.colour < b.colour);
    }
}
