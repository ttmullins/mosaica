//! Pictures of every conversion step: `cargo run --release --example report -- OUT_DIR NAME=PICTURE...`
use image::{Rgb, RgbImage, imageops::{FilterType, resize}};
use mosaica::{convert::{Converted, Options, Style, extract_colours, load}, pattern::Yarn, pdf::chart_image, woodcut};

const OLD_LOOK: (f32, f32) = (0.3, 0.15);

fn convert(img: &image::RgbaImage, o: &Options, name: &str) -> Converted {
    let c = mosaica::convert::convert(img, o, name);
    assert!(c.pattern.problems().is_empty(), "a chart breaks the stitch rules");
    c
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let save = |i: &RgbImage, name: String| {
        // Exact pixels for charts, so stitches stay crisp.
        let ext = if name.contains("photo") || name.contains("smooth") { "jpg" } else { "png" };
        i.save(format!("{}/{name}.{ext}", a[0])).unwrap();
    };
    let two = vec![Yarn::new("Midnight", [30, 42, 74]), Yarn::new("Cream", [244, 236, 217])];
    for f in &a[1..] {
        let (name, path) = f.split_once('=').unwrap();
        let img = load(std::path::Path::new(path)).unwrap();
        let base = Options { width: 175, style: Style::Woodcut, yarns: two.clone(), ..Default::default() };
        let c = convert(&img, &base, "x");
        let (iw, ih) = (c.pattern.width - 2 * base.frame, c.pattern.height() - 2 * base.frame);
        let part = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        save(&resize(&part, iw as u32 * 4, ih as u32 * 4, FilterType::Triangle), format!("{name}-1-photo"));

        let look = woodcut::Look { detail: OLD_LOOK.0, smooth: OLD_LOOK.1, balance: 0.0, pull: 0.3, round: 0.8, gap: true, shade: 0.4 };
        let (d, of, pw, ph) = woodcut::stages(&part, iw, ih, &look);
        let k = pw / iw;
        let big = resize(&part, pw as u32, ph as u32, FilterType::Triangle);
        let mut soft: Vec<[f32; 3]> = big.pixels().map(|p| p.0.map(|v| v as f32 / 255.0)).collect();
        for _ in 0..4 {
            soft = woodcut::calm_picture(&soft, pw, ph, (k as f32 * (1.3 + look.smooth * 2.4)).round() as usize);
        }
        let to = |v: &[[f32; 3]]| RgbImage::from_fn(pw as u32, ph as u32, |x, y| Rgb(v[y as usize * pw + x as usize].map(|c| (c * 255.0) as u8)));
        save(&to(&soft), format!("{name}-2-smooth"));
        let n = *of.iter().max().unwrap() as usize + 1;
        let mut sum = vec![[0f32; 4]; n];
        for (p, s) in big.pixels().zip(&of) {
            for c in 0..3 {
                sum[*s as usize][c] += p[c] as f32 / 255.0;
            }
            sum[*s as usize][3] += 1.0;
        }
        let flat: Vec<[f32; 3]> = of.iter().map(|s| { let q = sum[*s as usize]; [q[0] / q[3], q[1] / q[3], q[2] / q[3]] }).collect();
        save(&to(&flat), format!("{name}-3-shapes"));
        println!("{name}: {} shapes, {} x {} stitches, {:.1}% as drawn, {} rule problems", n, c.pattern.width, c.pattern.height(), c.fidelity * 100.0, c.pattern.problems().len());
        let tone = RgbImage::from_fn(iw as u32 * 4, ih as u32 * 4, |x, y| {
            let i = y as usize / 4 * iw + x as usize / 4;
            match d.line_at(i) {
                Some(true) => Rgb([255, 120, 60]),
                Some(false) => Rgb([200, 30, 60]),
                None => Rgb([(40.0 + 200.0 * d.share(i)) as u8; 3]),
            }
        });
        save(&tone, format!("{name}-4-tones"));
        save(&chart_image(&c.pattern, 4), format!("{name}-5-two"));
        save(&chart_image(&convert(&img, &Options { style: Style::Crisp, ..base.clone() }, "x").pattern, 4), format!("{name}-0-old"));
        let many = Options { bands: true, yarns: extract_colours(&img, 5), ..base.clone() };
        let m = convert(&img, &many, "x");
        println!("   yarns {:?}", m.pattern.yarns.iter().map(|y| (&y.name, y.rgb)).collect::<Vec<_>>());
        save(&chart_image(&m.pattern, 4), format!("{name}-6-many"));
        for detail in [0.0, 0.6, 1.0] {
            let c = convert(&img, &Options { detail, ..base.clone() }, "x");
            save(&chart_image(&c.pattern, 4), format!("{name}-detail-{}", (detail * 100.0) as u32));
        }
        for width in [101, 251, 299] {
            let c = convert(&img, &Options { width, ..base.clone() }, "x");
            println!("   width {width}: {} rows", c.pattern.height());
            save(&chart_image(&c.pattern, 4), format!("{name}-width-{width}"));
        }
    }
}
