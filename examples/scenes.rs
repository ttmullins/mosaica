//! Contact sheet of scenes: `cargo run --release --example scenes -- OUT.png CELLS_WIDE [KEY...]`
use mosaica::{library::DESIGNS, pattern::Kind, pdf::chart_image};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let kind = if a[1] == "baby" { Kind::Baby } else { Kind::Throw };
    let imgs: Vec<_> = DESIGNS.iter().filter(|d| d.kinds.contains(&kind)).filter(|d| a.len() < 3 || a[2..].iter().any(|k| k == d.key)).map(|d| {
        let t = std::time::Instant::now();
        let p = d.pattern(kind);
        println!("{} {:?} problems {}", d.name, t.elapsed(), p.problems().len());
        chart_image(&p, 3)
    }).collect();
    let (w, h, n) = (imgs[0].width() + 8, imgs[0].height() + 8, 4.min(imgs.len() as u32));
    let mut out = image::RgbImage::from_pixel(w * n, h * (imgs.len() as u32).div_ceil(n), image::Rgb([120, 120, 120]));
    for (i, m) in imgs.iter().enumerate() {
        image::imageops::overlay(&mut out, m, (i as u32 % n * w) as i64, (i as u32 / n * h) as i64);
    }
    out.save(&a[0]).unwrap();
}
