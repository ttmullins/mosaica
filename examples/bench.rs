//! Scores and pictures for each conversion style on the same photos at the same size:
//! `cargo run --release --example bench -- OUT_DIR NAME=PICTURE...`
use image::{Rgb, RgbImage, imageops::{FilterType, overlay, resize}};
use mosaica::{convert::{self, Options, Style, extract_colours, load}, pattern::{Pattern, Yarn}, pdf::chart_image, photo, quality::{self, Score}};
use std::time::Instant;

fn var(name: &str, or: f32) -> f32 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = photo::Look::default();
    let look = photo::Look {
        calm: var("CALM", d.calm as f32) as usize,
        local: var("LOCAL", d.local),
        even: var("EVEN", d.even),
        clean: var("CLEAN", d.clean),
        crisp: var("CRISP", d.crisp),
        spread: var("SPREAD", d.spread),
        hue: var("HUE", d.hue),
        edge: var("EDGE", d.edge),
        fine: var("FINE", d.fine),
        easy: var("EASY", d.easy),
        sweeps: var("SWEEPS", d.sweeps as f32) as usize,
    };
    let width = var("WIDTH", 175.0) as usize;
    let quick = std::env::var("QUICK").is_ok();
    let two = vec![Yarn::new("Midnight", [30, 42, 74]), Yarn::new("Cream", [244, 236, 217])];
    println!("{:<10} {:<13} {:>6} {:>6} {:>6} {:>6} {:>6} {:>5} {:>7} {:>5} {:>6}", "photo", "style", "tone", "broad", "ssim", "edges", "colour", "dc", "changes", "bad", "secs");
    let runs: Vec<_> = a[1..].iter().map(|f| {
        let (f, two, out) = (f.clone(), two.clone(), a[0].clone());
        std::thread::spawn(move || {
            let (name, path) = f.split_once('=').unwrap();
            let img = load(std::path::Path::new(path)).unwrap();
            let base = Options { width, yarns: two, ..Default::default() };
            let mut done: Vec<(&str, Pattern, f32)> = vec![];
            let mut add = |label, f: &dyn Fn() -> Pattern| {
                let t = Instant::now();
                let p = f();
                done.push((label, p, t.elapsed().as_secs_f32()));
            };
            let old = |style, bands| {
                let yarns = if bands { extract_colours(&img, 5) } else { base.yarns.clone() };
                convert::convert(&img, &Options { style, bands, yarns, ..base.clone() }, "x").pattern
            };
            if !quick {
                add("illustration", &|| old(Style::Woodcut, false));
                add("dither", &|| old(Style::Shaded, false));
            }
            add("photo", &|| photo::convert(&img, &base, &look, "x").pattern);
            if !quick {
                add("illus-many", &|| old(Style::Woodcut, true));
            }
            add("photo-many", &|| {
                let yarns = photo::choose_yarns(&img, &base, &look, 5);
                photo::convert(&img, &Options { bands: true, yarns, ..base.clone() }, &look, "x").pattern
            });
            let (iw, ih) = (width - 2 * base.frame, done[0].1.height() - 2 * base.frame);
            let px = convert::sample(&img, &base, iw, ih);
            let scores: Vec<(String, Score)> = done.iter().map(|(l, p, _)| (l.to_string(), quality::score(&px, iw, ih, p))).collect();
            let mut text = String::new();
            for ((l, s), (_, p, t)) in scores.iter().zip(&done) {
                text += &format!("{name:<10} {l:<13} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>4.0}% {:>7.1} {:>5} {t:>6.2}\n", s.tone, s.broad, s.ssim, s.edges, s.colour, s.dc * 100.0, s.changes, s.problems);
                chart_image(p, 4).save(format!("{out}/{name}-{l}.png")).unwrap();
                if l.ends_with("photo-many") {
                    text += &format!("           {:?}\n", p.yarns.iter().map(|y| y.name.as_str()).collect::<Vec<_>>());
                }
            }
            // One sheet: the photo, then every style.
            let (cw, chh) = (width as u32 * 4, done[0].1.height() as u32 * 4);
            let cols = 3;
            let n = done.len() as u32 + 1;
            let mut sheet = RgbImage::from_pixel(cols * (cw + 16), n.div_ceil(cols) * (chh + 16), Rgb([255; 3]));
            let photo = resize(&image::DynamicImage::ImageRgba8(img).to_rgb8(), cw, chh, FilterType::Triangle);
            overlay(&mut sheet, &photo, 0, 0);
            for (i, (_, p, _)) in done.iter().enumerate() {
                let i = i as u32 + 1;
                overlay(&mut sheet, &chart_image(p, 4), ((i % cols) * (cw + 16)) as i64, ((i / cols) * (chh + 16)) as i64);
            }
            sheet.save(format!("{out}/{name}-sheet.png")).unwrap();
            (text, scores)
        })
    }).collect();
    let mut all: Vec<(String, Score)> = vec![];
    for r in runs {
        let (t, s) = r.join().unwrap();
        print!("{t}");
        all.extend(s);
    }
    let mut labels: Vec<String> = vec![];
    all.iter().for_each(|(l, _)| if !labels.contains(l) { labels.push(l.clone()) });
    for l in labels {
        let m: Vec<&Score> = all.iter().filter(|q| q.0 == l).map(|q| &q.1).collect();
        let avg = |f: fn(&Score) -> f32| m.iter().map(|s| f(s)).sum::<f32>() / m.len() as f32;
        println!("{:<10} {l:<13} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>4.0}% {:>7.1}", "MEAN", avg(|s| s.tone), avg(|s| s.broad), avg(|s| s.ssim), avg(|s| s.edges), avg(|s| s.colour), avg(|s| s.dc) * 100.0, avg(|s| s.changes));
    }
}
