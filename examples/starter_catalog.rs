//! Designs that are not part of the app, published as a catalog.
//! `cargo run --release --example starter_catalog -- catalog` writes them into a folder.
//! `cargo run --release --example starter_catalog -- check ADDRESS` tries a catalog address.
use mosaica::art::{Canvas, D, L, P, Rnd, polar};
use mosaica::{catalog, library::illustrate, pattern::{Kind, now}};
use std::path::Path;

/// Knitted-sweater bands: reindeer, stars, trees and small borders.
fn nordic(c: &mut Canvas) {
    let zig = |c: &mut Canvas, y: f32| {
        for k in 0..18 {
            let x = 8.0 + k as f32 * 11.0;
            c.poly(&[(x - 5.5, y + 5.0), (x, y - 5.0), (x + 5.5, y + 5.0), (x + 2.2, y + 5.0), (x, y + 0.6), (x - 2.2, y + 5.0)], L);
        }
    };
    let dots = |c: &mut Canvas, y: f32| {
        c.rect(4.0, y - 5.0, 192.0, 10.0, L);
        for k in 0..23 {
            let x = 12.0 + k as f32 * 8.0;
            c.poly(&[(x, y - 3.2), (x + 3.0, y), (x, y + 3.2), (x - 3.0, y)], D);
        }
    };
    let star = |c: &mut Canvas, x: f32, y: f32, r: f32| {
        for k in 0..8 {
            c.put(x, y, k as f32 * 45.0, 1.0, |c| {
                c.poly(&[(r * 0.1, 0.0), (r * 0.48, r * 0.2), (r, 0.0), (r * 0.48, -r * 0.2)], L);
                c.stroke(&[(r * 0.18, 0.0), (r * 0.7, 0.0)], 1.5, 1.5, D);
            });
        }
    };
    let deer = |c: &mut Canvas, x: f32, y: f32, f: f32| {
        let p = |a: f32, b: f32| (x + a * f, y + b);
        c.poly(&[p(-15.0, -4.0), p(9.0, -4.0), p(13.0, -15.0), p(18.0, -18.0), p(25.0, -14.0), p(24.0, -11.0), p(19.0, -10.0), p(16.0, 4.0), p(12.0, 8.0), p(-15.0, 8.0)], L);
        for (a, d) in [(-13.0, -2.0), (-7.0, 1.0), (8.0, -1.0), (13.0, 3.0)] {
            c.stroke(&[p(a, 6.0), p(a + d, 16.0), p(a, 25.0)], 3.4, 2.4, L);
        }
        c.stroke(&[p(-15.0, -3.0), p(-19.0, -8.0)], 3.0, 2.0, L);
        c.line(&[p(15.0, -17.0), p(11.0, -26.0), p(14.0, -36.0)], 2.2, L);
        c.line(&[p(18.0, -18.0), p(22.0, -27.0), p(20.0, -36.0)], 2.2, L);
        for (a, b, m, n) in [(11.5, -25.0, 5.0, -30.0), (13.0, -31.0, 8.0, -36.0), (21.5, -26.0, 27.0, -31.0), (21.0, -31.0, 26.0, -37.0)] {
            c.stroke(&[p(a, b), p(m, n)], 2.0, 1.7, L);
        }
        for a in [-9.0, -1.0, 7.0] {
            let q = p(a, 2.0);
            c.poly(&[(q.0, q.1 - 3.0), (q.0 + 2.6, q.1), (q.0, q.1 + 3.0), (q.0 - 2.6, q.1)], D);
        }
    };
    dots(c, 14.0);
    zig(c, 27.0);
    for k in 0..5 {
        star(c, 24.0 + k as f32 * 38.0, 53.0, 18.0);
        if k < 4 { c.star(43.0 + k as f32 * 38.0, 53.0, 7.0, L) }
    }
    c.mirror_y(76.0, 1.0, |c| zig(c, 76.0));
    dots(c, 88.0);
    for (x, f) in [(31.0, 1.0), (90.0, 1.0), (149.0, 1.0)] {
        deer(c, x, 136.0, f);
    }
    for x in [64.0, 123.0, 184.0] {
        c.fir(x, 163.0, 28.0, L);
    }
    dots(c, 173.0);
    zig(c, 186.0);
    for k in 0..7 {
        c.fir(16.0 + k as f32 * 28.0, 222.0, 32.0, L);
        if k < 6 { c.star(30.0 + k as f32 * 28.0, 204.0, 8.0, L) }
    }
    dots(c, 234.0);
}

/// Overlapping fans with a sunburst, 1920s style.
fn deco_fans(c: &mut Canvas) {
    let r = 32.0;
    for row in 0..18 {
        let y = 4.0 + row as f32 * 16.0;
        for k in -1..5 {
            let x = k as f32 * 66.0 + if row % 2 == 0 { 34.0 } else { 1.0 };
            c.disc(x, y, r + 1.6, D);
            c.disc(x, y, r, L);
            c.disc(x, y, r - 2.6, D);
            for j in 0..9 {
                let a = 180.0 + j as f32 * 22.5;
                c.poly(&[polar((x, y), 11.0, a - 3.0), polar((x, y), r - 5.0, a - 7.6), polar((x, y), r - 3.6, a), polar((x, y), r - 5.0, a + 7.6), polar((x, y), 11.0, a + 3.0)], L);
            }
            c.disc(x, y, 9.6, L);
            c.disc(x, y, 6.6, D);
            c.disc(x, y, 4.0, L);
        }
    }
}

fn octopus(c: &mut Canvas) {
    for (x, y, r) in [(26.0, 40.0, 5.0), (38.0, 26.0, 3.0), (20.0, 22.0, 2.4), (172.0, 52.0, 5.0), (182.0, 36.0, 3.2), (166.0, 32.0, 2.2), (150.0, 20.0, 2.6), (56.0, 18.0, 2.2)] {
        c.ring(x, y, r, 1.6, L);
    }
    // Arms, back to front, each with a row of suckers.
    let arms: [&[P]; 4] = [
        &[(112.0, 116.0), (142.0, 118.0), (164.0, 98.0), (178.0, 76.0), (170.0, 64.0), (160.0, 72.0), (166.0, 80.0)],
        &[(112.0, 124.0), (146.0, 140.0), (176.0, 128.0), (188.0, 142.0), (178.0, 158.0), (166.0, 150.0), (174.0, 144.0)],
        &[(108.0, 128.0), (134.0, 160.0), (160.0, 176.0), (182.0, 184.0), (180.0, 204.0), (164.0, 202.0), (168.0, 192.0)],
        &[(104.0, 128.0), (114.0, 168.0), (134.0, 196.0), (142.0, 220.0), (126.0, 230.0), (116.0, 218.0), (126.0, 212.0)],
    ];
    for a in arms {
        c.both(100.0, |c| {
            c.halo(D, 2.2, |c| c.taper(a, 17.0, 3.0, L));
            let q = mosaica::art::curve(a, false);
            for (i, w) in q.windows(2).enumerate().skip(q.len() / 6).step_by(3) {
                let t = i as f32 / q.len() as f32;
                let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
                let n = dx.hypot(dy).max(0.01);
                let off = 8.5 * (1.0 - t) * 0.5;
                if t < 0.72 {
                    c.disc(w[0].0 - dy / n * off, w[0].1 + dx / n * off, 1.9 - t, D);
                }
            }
        });
    }
    // Head.
    c.halo(D, 2.8, |c| c.blob(&[(100.0, 28.0), (128.0, 36.0), (142.0, 62.0), (134.0, 88.0), (124.0, 104.0), (126.0, 124.0), (112.0, 136.0), (100.0, 132.0), (88.0, 136.0), (74.0, 124.0), (76.0, 104.0), (66.0, 88.0), (58.0, 62.0), (72.0, 36.0)], L));
    c.both(100.0, |c| {
        c.disc(116.0, 100.0, 8.0, D);
        c.disc(116.0, 100.0, 5.4, L);
        c.oval(116.0, 100.0, 4.4, 2.2, D);
        c.arc(116.0, 99.0, 11.0, 200.0, 330.0, 1.7, D);
        for (x, y, r) in [(108.0, 44.0, 3.4), (122.0, 52.0, 4.2), (128.0, 68.0, 3.0), (112.0, 64.0, 3.8), (118.0, 80.0, 2.6), (106.0, 80.0, 2.0)] {
            c.ring(x, y, r, 1.6, D);
        }
    });
    c.star(100.0, 52.0, 10.0, D);
    // Sea floor.
    c.halo(D, 1.6, |c| c.poly(&[(0.0, 250.0), (0.0, 234.0), (50.0, 238.0), (100.0, 234.0), (150.0, 238.0), (200.0, 234.0), (200.0, 250.0)], L));
    c.both(100.0, |c| {
        c.halo(D, 1.6, |c| c.branches(&mut Rnd::new(6), (186.0, 238.0), -96.0, 11.0, 4.6, 3, L, &mut vec![]));
        c.halo(D, 1.4, |c| {
            for k in 0..3 {
                c.taper(&[(154.0 + k as f32 * 5.0, 240.0), (152.0 + k as f32 * 6.0, 228.0), (156.0 + k as f32 * 6.0, 216.0)], 4.4, 1.6, L);
            }
        });
    });
}

fn hummingbird(c: &mut Canvas) {
    // Climbing vine with trumpet flowers.
    for v in [&[(-4.0, 236.0), (30.0, 206.0), (26.0, 160.0), (44.0, 120.0), (30.0, 74.0), (46.0, 30.0), (30.0, 2.0)][..], &[(204.0, 240.0), (166.0, 222.0), (120.0, 230.0), (76.0, 218.0), (30.0, 226.0)]] {
        c.line(v, 3.0, L);
        let q = mosaica::art::curve(v, false);
        for (i, w) in q.windows(2).enumerate().skip(3).step_by(7) {
            let a = (w[1].1 - w[0].1).atan2(w[1].0 - w[0].0).to_degrees();
            let s = if i % 2 == 0 { 55.0 } else { -55.0 };
            c.halo(D, 1.8, |c| c.leaf(w[0].0, w[0].1, a + s, 22.0, 11.0, L));
            let e = polar(w[0], 17.0, a + s);
            c.stroke(&[w[0], e], 1.4, 1.4, D);
        }
    }
    for (x, y, a, s) in [(52.0, 112.0, -8.0, 1.15), (54.0, 40.0, 18.0, 0.95), (48.0, 176.0, 20.0, 1.0), (128.0, 214.0, -50.0, 0.95), (176.0, 212.0, -110.0, 0.9)] {
        c.put(x, y, a, s, |c| {
            c.halo(D, 2.2, |c| {
                c.poly(&mosaica::art::curve(&[(-12.0, -2.6), (4.0, -4.6), (16.0, -9.0), (26.0, -16.0), (26.0, -7.0), (31.0, 0.0), (26.0, 7.0), (26.0, 16.0), (16.0, 9.0), (4.0, 4.6), (-12.0, 2.6)], true), L);
            });
            for b in [-1.0, 0.0, 1.0] {
                c.line(&[(0.0, b * 1.2), (12.0, b * 3.0), (22.0, b * 8.0)], 1.5, D);
            }
            c.stroke(&[(28.0, 0.0), (38.0, -3.0)], 1.5, 1.5, L);
            c.disc(39.0, -3.0, 1.6, L);
        });
    }
    // Bird, hovering, bill to the flower.
    c.halo(D, 2.4, |c| {
        for (k, a) in [-20.0f32, -34.0, -48.0, -62.0, -76.0, -90.0].into_iter().enumerate() {
            c.halo(D, 1.6, |c| c.leaf(138.0, 116.0, a - 6.0, 60.0 + k as f32 * 4.0, 13.0, L));
        }
    });
    c.halo(D, 2.2, |c| {
        for a in [62.0, 76.0, 90.0] {
            c.halo(D, 1.4, |c| c.leaf(146.0, 150.0, a, 48.0, 9.0, L));
        }
    });
    c.halo(D, 2.6, |c| {
        c.inside(|c| c.blob(&[(118.0, 92.0), (130.0, 96.0), (142.0, 112.0), (156.0, 134.0), (156.0, 154.0), (146.0, 164.0), (134.0, 154.0), (122.0, 134.0), (112.0, 118.0), (106.0, 104.0)], L), |c| {
            for row in 0..11 {
                for k in 0..9 {
                    c.arc(102.0 + (k as f32 + (row % 2) as f32 * 0.5) * 7.6, 108.0 + row as f32 * 5.6, 3.7, 0.0, 180.0, 1.5, D);
                }
            }
        });
        c.halo(D, 1.6, |c| c.oval(115.0, 98.0, 13.0, 11.0, L));
    });
    c.halo(D, 1.8, |c| c.taper(&[(104.0, 99.0), (90.0, 103.0), (76.0, 107.0)], 3.4, 1.8, L));
    c.disc(113.0, 96.0, 2.8, D);
    c.disc(112.2, 95.2, 0.9, L);
    c.line(&[(107.0, 105.0), (116.0, 109.0), (126.0, 106.0)], 1.7, D);
    // Shoulder feathers over the wing root.
    for (a, l) in [(-14.0, 30.0), (-34.0, 32.0), (-56.0, 32.0), (-78.0, 28.0)] {
        c.halo(D, 1.6, |c| c.leaf(134.0, 120.0, a, l, 10.0, L));
    }
    for (x, y) in [(90.0, 24.0), (118.0, 40.0), (184.0, 24.0), (92.0, 62.0), (86.0, 150.0), (100.0, 184.0), (184.0, 150.0), (180.0, 178.0)] {
        c.star(x, y, 6.0, L);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() == 2 && a[0] == "check" {
        let dir = std::env::temp_dir().join(format!("mosaica-check-{}", std::process::id()));
        println!("{:#?}", catalog::sync(&a[1], &dir));
        let _ = std::fs::remove_dir_all(dir);
        return;
    }
    let dir = Path::new(a.first().expect("folder to write to"));
    std::fs::create_dir_all(dir).unwrap();
    type Draw = fn(&mut Canvas);
    let all: [(&str, &str, &str, [&str; 2], &str, Draw); 4] = [
        ("nordic", "Nordic Sampler", "Holidays", ["Cherry", "Snow"], "Sweater bands of reindeer, stars and firs.", nordic),
        ("deco-fans", "Gatsby Fans", "Geometric", ["Black", "Marigold"], "Overlapping sunburst fans.", deco_fans),
        ("octopus", "Curious Octopus", "Sea", ["Teal", "Cream"], "Eight curling arms and a knowing look.", octopus),
        ("hummingbird", "Hummingbird Vine", "Nature", ["Plum", "Cream"], "A hummingbird at a trumpet flower.", hummingbird),
    ];
    let mut imgs = vec![];
    for (key, name, theme, yarns, blurb, draw) in all {
        let mut p = illustrate(key, name, theme, yarns, blurb, Kind::Throw, draw);
        p.created = now();
        assert!(p.problems().is_empty());
        catalog::publish(dir, &p).unwrap();
        imgs.push(mosaica::pdf::chart_image(&p, 3));
    }
    if let Some(sheet) = a.get(1) {
        let (w, h) = (imgs[0].width() + 8, imgs[0].height());
        let mut out = image::RgbImage::new(w * imgs.len() as u32, h);
        for (i, m) in imgs.iter().enumerate() {
            image::imageops::overlay(&mut out, m, i as i64 * w as i64, 0);
        }
        out.save(sheet).unwrap();
    }
}
