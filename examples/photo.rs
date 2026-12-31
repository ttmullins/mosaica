//! Compare conversions: `cargo run --release --example photo -- OUT.png WIDTH PICTURE...`
//! One line per picture: the picture, the two main styles in two yarns, then many yarns.
use mosaica::{convert::*, pdf::chart_image, pattern::Yarn};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let width: usize = a[1].parse().unwrap();
    let mut lines = vec![];
    for f in &a[2..] {
        let img = load(std::path::Path::new(f)).unwrap();
        let mut line = vec![];
        let two = vec![Yarn::new("Midnight", [30, 42, 74]), Yarn::new("Cream", [244, 236, 217])];
        for style in [Style::Woodcut, Style::Crisp] {
            let t = std::time::Instant::now();
            let c = convert(&img, &Options { width, style, yarns: two.clone(), ..Default::default() }, "x");
            println!("{f} {style:?} {:?} match {:.2} problems {}", t.elapsed(), c.fidelity, c.pattern.problems().len());
            line.push(chart_image(&c.pattern, 4));
        }
        println!("suggested {:?}", suggest_style(&img));
        let c = convert(&img, &Options { width, style: Style::Woodcut, bands: true, yarns: extract_colours(&img, 5), ..Default::default() }, "x");
        println!("{f} bands match {:.2} {:?}", c.fidelity, c.pattern.yarns.iter().map(|y| &y.name).collect::<Vec<_>>());
        line.push(chart_image(&c.pattern, 4));
        let (w, h) = line[0].dimensions();
        let src = image::DynamicImage::ImageRgba8(img).resize_exact(w, h, image::imageops::FilterType::Triangle).to_rgb8();
        line.insert(0, src);
        lines.push(line);
    }
    let w = lines.iter().map(|l| l.iter().map(|i| i.width() + 8).sum::<u32>()).max().unwrap();
    let h = lines.iter().map(|l| l[0].height() + 8).sum();
    let mut out = image::RgbImage::from_pixel(w, h, image::Rgb([128, 128, 128]));
    let mut y = 0;
    for l in &lines {
        let mut x = 0;
        for i in l {
            image::imageops::overlay(&mut out, i, x as i64, y as i64);
            x += i.width() + 8;
        }
        y += l[0].height() + 8;
    }
    let s = (2400.0 / out.width() as f32).min(1.0);
    let out = image::imageops::resize(&out, (out.width() as f32 * s) as u32, (out.height() as f32 * s) as u32, image::imageops::FilterType::Triangle);
    out.save(&a[0]).unwrap();
}
