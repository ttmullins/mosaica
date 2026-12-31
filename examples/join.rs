//! Puts pictures side by side: `cargo run --example join -- OUT.png COLUMNS SCALE PICTURE...`
use image::{Rgb, RgbImage, imageops::{FilterType, overlay, resize}};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (cols, k): (u32, f32) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let v: Vec<RgbImage> = a[3..].iter().map(|p| {
        let i = image::open(p).unwrap().to_rgb8();
        resize(&i, (i.width() as f32 * k) as u32, (i.height() as f32 * k) as u32, FilterType::Triangle)
    }).collect();
    let (w, h) = (v.iter().map(|i| i.width()).max().unwrap() + 10, v.iter().map(|i| i.height()).max().unwrap() + 10);
    let mut out = RgbImage::from_pixel(cols * w, (v.len() as u32).div_ceil(cols) * h, Rgb([255; 3]));
    for (i, p) in v.iter().enumerate() {
        let i = i as u32;
        overlay(&mut out, p, (i % cols * w) as i64, (i / cols * h) as i64);
    }
    out.save(&a[0]).unwrap();
}
