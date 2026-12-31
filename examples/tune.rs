//! Try conversion settings side by side: `cargo run --release --example tune -- OUT.png WIDTH PICTURE...`
use image::{Rgb, RgbImage, imageops::{FilterType, overlay, resize}};
use mosaica::{convert::load, woodcut::*};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w: usize = a[1].parse().unwrap();
    let looks: Vec<Look> = [(0.3, 0.3), (0.3, 0.5), (0.3, 0.8), (0.4, 0.5)]
        .map(|(detail, pull)| Look { detail, smooth: 0.15, balance: 0.0, pull, round: 0.8, gap: true, shade: 0.4 })
        .into();
    let z = 3;
    let mut rows = vec![];
    for f in &a[2..] {
        let img = image::DynamicImage::ImageRgba8(load(std::path::Path::new(f)).unwrap()).to_rgb8();
        let h = w * img.height() as usize / img.width() as usize;
        let mut row = vec![resize(&img, (w * z) as u32, (h * z) as u32, FilterType::Triangle)];
        for l in &looks {
            let v = draw(&img, w, h, l).want(|y| y % 2 == 0);
            row.push(RgbImage::from_fn((w * z) as u32, (h * z) as u32, |x, y| if v[y as usize / z * w + x as usize / z] > 0.0 { Rgb([244, 236, 217]) } else { Rgb([30, 42, 74]) }));
        }
        rows.push(row);
    }
    let cw = (w * z + 8) as u32;
    let mut out = RgbImage::from_pixel(cw * rows[0].len() as u32, rows.iter().map(|r| r[0].height() + 8).sum(), Rgb([128, 40, 40]));
    let mut y = 0;
    for r in rows {
        for (i, m) in r.iter().enumerate() {
            overlay(&mut out, m, (i as u32 * cw) as i64, y);
        }
        y += r[0].height() as i64 + 8;
    }
    out.save(&a[0]).unwrap();
}
