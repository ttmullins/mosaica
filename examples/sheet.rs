//! Contact sheets for checking artwork: `cargo run --example sheet -- OUT_DIR [IMAGE...]`
use image::{Rgb, RgbImage, imageops::overlay};
use mosaica::{convert, library, pattern::Kind, pdf::chart_image};

fn sheet(items: Vec<RgbImage>, cols: u32, gap: u32) -> RgbImage {
    let (w, h) = items.iter().fold((0, 0), |a, i| (a.0.max(i.width()), a.1.max(i.height())));
    let rows = (items.len() as u32).div_ceil(cols);
    let mut out = RgbImage::from_pixel(cols * (w + gap), rows * (h + gap), Rgb([90, 90, 90]));
    for (n, i) in items.iter().enumerate() {
        overlay(&mut out, i, ((n as u32 % cols) * (w + gap)) as i64, ((n as u32 / cols) * (h + gap)) as i64);
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("output folder");
    let all = |k: Kind, s: u32| library::DESIGNS.iter().filter(|d| d.kinds.contains(&k)).map(|d| chart_image(&d.pattern(k), s)).collect::<Vec<_>>();
    sheet(all(Kind::Pillow, 3), 8, 6).save(format!("{dir}/pillow.png")).unwrap();
    sheet(all(Kind::Baby, 2), 8, 6).save(format!("{dir}/baby.png")).unwrap();
    sheet((0..24).map(|s| chart_image(&library::generate(s * 977, Kind::Pillow), 3)).collect(), 8, 6).save(format!("{dir}/generated.png")).unwrap();
    for (n, path) in args.enumerate() {
        let img = convert::load(path.as_ref()).unwrap();
        let mut v = vec![];
        for style in convert::Style::ALL {
            let o = convert::Options { style, ..Default::default() };
            let t = std::time::Instant::now();
            let c = convert::convert(&img, &o, "x");
            println!("{path} {style:?}: {}x{} fidelity {:.3} in {:?}", c.pattern.width, c.pattern.height(), c.fidelity, t.elapsed());
            v.push(chart_image(&c.pattern, 4));
        }
        let yarns = convert::extract_colours(&img, 5);
        println!("{:?}", yarns.iter().map(|y| &y.name).collect::<Vec<_>>());
        let c = convert::convert(&img, &convert::Options { yarns, bands: true, ..Default::default() }, "x");
        v.push(chart_image(&c.pattern, 4));
        sheet(v, 4, 8).save(format!("{dir}/convert{n}.png")).unwrap();
    }
}
