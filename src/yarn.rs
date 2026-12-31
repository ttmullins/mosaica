//! Yarn weights, gauge and the colour shelf.
use crate::pattern::{Rgb, Yarn};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gauge {
    /// Stitches per 4 inches.
    pub stitches: f32,
    /// Rows per 4 inches.
    pub rows: f32,
    /// Inches of yarn in one sc, if the maker measured it on a swatch.
    #[serde(default)]
    pub sc_length: Option<f32>,
}

/// Typical yarn in one single crochet: about 7.5 times the stitch width. An approximation, which
/// is why the app lets people replace it with their own swatch measurement.
pub fn sc_length_in(stitches_per_4in: f32) -> f32 {
    7.5 * 4.0 / stitches_per_4in.max(1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum YarnWeight {
    SuperFine,
    Fine,
    Light,
    Medium,
    Bulky,
    SuperBulky,
}
impl YarnWeight {
    pub const ALL: [YarnWeight; 6] = [
        YarnWeight::SuperFine,
        YarnWeight::Fine,
        YarnWeight::Light,
        YarnWeight::Medium,
        YarnWeight::Bulky,
        YarnWeight::SuperBulky,
    ];
    fn data(self) -> (&'static str, &'static str, f32, f32) {
        // label, suggested hook, stitches per 4 in, yards in a common ball
        match self {
            YarnWeight::SuperFine => ("1 Super fine (fingering)", "2.75 to 3.5 mm", 24.0, 400.0),
            YarnWeight::Fine => ("2 Fine (sport)", "3.5 to 4.5 mm", 18.0, 330.0),
            YarnWeight::Light => ("3 Light (DK)", "4.5 to 5.5 mm", 16.0, 250.0),
            YarnWeight::Medium => ("4 Medium (worsted)", "5.5 to 6.5 mm", 14.0, 200.0),
            YarnWeight::Bulky => ("5 Bulky (chunky)", "6.5 to 9 mm", 10.0, 120.0),
            YarnWeight::SuperBulky => ("6 Super bulky", "9 to 15 mm", 7.0, 90.0),
        }
    }
    pub fn label(self) -> &'static str {
        self.data().0
    }
    pub fn hook(self) -> &'static str {
        self.data().1
    }
    pub fn gauge(self) -> Gauge {
        let s = self.data().2;
        Gauge { stitches: s, rows: s, sc_length: None }
    }
    pub fn ball_yards(self) -> f32 {
        self.data().3
    }
}

const SHELF: &[(&str, Rgb)] = &[
    ("Snow", [250, 250, 247]),
    ("Cream", [244, 236, 217]),
    ("Oat", [214, 196, 166]),
    ("Camel", [184, 142, 96]),
    ("Chestnut", [112, 66, 44]),
    ("Espresso", [58, 38, 32]),
    ("Butter", [247, 220, 131]),
    ("Marigold", [232, 161, 43]),
    ("Pumpkin", [214, 104, 40]),
    ("Coral", [236, 124, 107]),
    ("Cherry", [184, 32, 46]),
    ("Burgundy", [104, 24, 44]),
    ("Blush", [240, 199, 200]),
    ("Rose", [208, 108, 136]),
    ("Magenta", [170, 40, 110]),
    ("Lilac", [190, 170, 214]),
    ("Plum", [92, 50, 104]),
    ("Sky", [164, 204, 226]),
    ("Denim", [78, 114, 156]),
    ("Royal", [36, 68, 156]),
    ("Midnight", [30, 42, 74]),
    ("Mint", [176, 220, 200]),
    ("Seafoam", [96, 172, 160]),
    ("Teal", [18, 104, 108]),
    ("Sage", [148, 166, 130]),
    ("Moss", [94, 112, 54]),
    ("Forest", [30, 74, 52]),
    ("Silver", [196, 200, 204]),
    ("Slate", [108, 118, 128]),
    ("Charcoal", [52, 56, 62]),
    ("Black", [22, 22, 24]),
];

/// Colour for a shelf name or an everyday colour word; the last word wins, as in "pale blue".
pub fn named(name: &str) -> Option<Rgb> {
    const WORDS: &[(&str, &str)] = &[
        ("white", "Snow"), ("ivory", "Cream"), ("beige", "Oat"), ("tan", "Camel"), ("brown", "Chestnut"), ("yellow", "Butter"),
        ("gold", "Marigold"), ("orange", "Pumpkin"), ("red", "Cherry"), ("maroon", "Burgundy"), ("pink", "Rose"), ("purple", "Plum"),
        ("lavender", "Lilac"), ("blue", "Denim"), ("navy", "Midnight"), ("green", "Forest"), ("grey", "Slate"), ("gray", "Slate"),
        ("turquoise", "Seafoam"),
    ];
    let on_shelf = |n: &str| SHELF.iter().find(|s| s.0.eq_ignore_ascii_case(n)).map(|s| s.1);
    on_shelf(name).or_else(|| {
        let last = name.split_whitespace().last()?.to_lowercase();
        on_shelf(&last).or_else(|| WORDS.iter().find(|w| w.0 == last).and_then(|w| on_shelf(w.1)))
    })
}

pub fn shelf() -> impl Iterator<Item = Yarn> {
    SHELF.iter().map(|(n, c)| Yarn::new(n, *c))
}

/// sRGB to Oklab, where distances follow perceived colour difference.
pub fn oklab(c: Rgb) -> [f32; 3] {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (f(c[0]), f(c[1]), f(c[2]));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn colour_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Colour difference that cares more about hue than brightness: an orange pumpkin should pick up the
/// orange yarn even when a brown one is equally bright.
pub fn hue_gap(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + 4.0 * ((a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2))).sqrt()
}

/// Closest named yarn, used to give extracted colours a friendly name.
pub fn nearest_name(c: Rgb) -> &'static str {
    let lab = oklab(c);
    SHELF
        .iter()
        .min_by(|a, b| hue_gap(oklab(a.1), lab).total_cmp(&hue_gap(oklab(b.1), lab)))
        .map_or("Yarn", |s| s.0)
}
