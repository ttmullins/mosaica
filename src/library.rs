//! Built-in designs. All artwork is original and drawn mathematically, then passed through the
//! same solver as image conversion, so every size of every design obeys the stitch rules.
use crate::art::Canvas;
use crate::convert::solve;
use crate::pattern::{Kind, Pattern, Source, Yarn, now};
use crate::yarn::{YarnWeight, shelf};

/// Cell coordinates handed to a design: `u`/`v` count from the centre (v grows downwards).
#[derive(Clone, Copy)]
struct At {
    x: i32,
    y: i32,
    u: i32,
    v: i32,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy)]
enum Draw {
    /// Repeating design, asked stitch by stitch: is this the first yarn?
    Repeat(fn(At) -> bool),
    /// Full-blanket illustration, light on dark.
    Scene(fn(&mut Canvas)),
}

pub struct Design {
    pub key: &'static str,
    pub name: &'static str,
    pub theme: &'static str,
    pub blurb: &'static str,
    pub yarns: [&'static str; 2],
    pub kinds: &'static [Kind],
    draw: Draw,
}

use Kind::{Baby, Pillow, Square, Throw};
/// The first size is the one shown in the library.
const ALL: &[Kind] = &[Throw, Baby, Pillow, Square];
const SCENE: &[Kind] = &[Throw, Baby];
/// Too finely drawn for the smaller blanket.
const LARGE: &[Kind] = &[Throw];

pub const THEMES: [&str; 6] = ["Animals", "Sea", "Nature", "Fantasy", "Holidays", "Geometric"];

macro_rules! library {
    (scenes { $($sk:ident, $sn:literal, $st:literal, $sa:literal + $sb:literal, $sz:expr, $sd:literal;)* }
     repeats { $($rk:ident, $rn:literal, $rt:literal, $ra:literal + $rb:literal, $rz:expr, $rd:literal;)* }) => {
        pub const DESIGNS: &[Design] = &[
            $(Design { key: stringify!($sk), name: $sn, theme: $st, blurb: $sd, yarns: [$sa, $sb], kinds: $sz, draw: Draw::Scene(crate::scenes::$sk) },)*
            $(Design { key: stringify!($rk), name: $rn, theme: $rt, blurb: $rd, yarns: [$ra, $rb], kinds: $rz, draw: Draw::Repeat($rk) },)*
        ];
    };
}

library! {
scenes {
    stag, "Forest King", "Animals", "Forest" + "Cream", SCENE, "A crowned stag, garlanded with roses.";
    owl, "Night Watch", "Animals", "Midnight" + "Cream", SCENE, "An owl on a branch before a full moon.";
    moth, "Moon Moth", "Animals", "Plum" + "Cream", SCENE, "A patterned moth beneath the phases of the moon.";
    lighthouse, "Safe Harbor", "Sea", "Midnight" + "Snow", SCENE, "A lighthouse sweeping its beam over breaking waves.";
    balloons, "Up and Away", "Fantasy", "Teal" + "Cream", SCENE, "Hot air balloons over patchwork fields.";
    whale, "Moonlit Whale", "Sea", "Royal" + "Snow", SCENE, "A star-marked whale under a paper boat.";
    toadstools, "Toadstool Hollow", "Fantasy", "Burgundy" + "Cream", SCENE, "A toadstool house, a snail and fireflies.";
    tree_of_life, "Tree of Life", "Nature", "Forest" + "Butter", SCENE, "Crown and roots in one circle, with roses in the corners.";
    castle, "Castle Road", "Fantasy", "Royal" + "Cream", SCENE, "Pointed towers above a winding road.";
    haunted, "House on the Hill", "Holidays", "Black" + "Marigold", SCENE, "A crooked house, bats and carved pumpkins.";
    village, "Christmas Village", "Holidays", "Cherry" + "Snow", SCENE, "Snowy roofs, a church and a snowman.";
    fox, "Birchwood Fox", "Animals", "Chestnut" + "Cream", SCENE, "A fox waiting among the birches.";
    window_cat, "Window Cat", "Animals", "Plum" + "Butter", SCENE, "A cat watching the rooftops by moonlight.";
    koi_pond, "Koi Pond", "Sea", "Teal" + "Snow", LARGE, "Two koi circling between lotus flowers.";
    bookshop, "The Reading Room", "Fantasy", "Burgundy" + "Oat", SCENE, "Crowded shelves, a sleeping cat and a rolling ladder.";
    lake, "Cabin by the Lake", "Nature", "Forest" + "Snow", SCENE, "Mountains and pines mirrored in still water.";
    mandala, "Petal Mandala", "Geometric", "Plum" + "Blush", LARGE, "Rings of petals opening from the center.";
    rocket, "Rocket to the Moon", "Fantasy", "Midnight" + "Butter", SCENE, "A rocket, ringed planets and a cratered moon.";
    christmas_tree, "Oh Christmas Tree", "Holidays", "Forest" + "Snow", SCENE, "A trimmed tree with parcels underneath.";
    turtle, "Sea Turtle", "Sea", "Teal" + "Cream", SCENE, "A patterned turtle gliding over coral.";
    bunny, "Goodnight Bunny", "Animals", "Denim" + "Snow", SCENE, "A bunny asleep on the moon, stars on strings.";
    sunflowers_vase, "Sunflower Vase", "Nature", "Espresso" + "Marigold", LARGE, "Sunflowers in a painted jug.";
    bear, "Mountain Bear", "Animals", "Chestnut" + "Cream", SCENE, "A bear with a whole forest inside.";
    elephant, "Little Elephant", "Animals", "Denim" + "Cream", SCENE, "A baby elephant with a bunch of balloons.";
    snow_globe, "Snow Globe", "Holidays", "Royal" + "Snow", SCENE, "A snowy cottage under glass.";
    peacock, "Peacock", "Animals", "Teal" + "Butter", SCENE, "A full fan of eyed feathers.";
    phoenix, "Phoenix Rising", "Fantasy", "Burgundy" + "Marigold", LARGE, "Wings spread over curling flames.";
    campfire, "Campfire Night", "Nature", "Midnight" + "Cream", SCENE, "A camper van, a tent and a fire under the stars.";
    tall_ship, "Tall Ship", "Sea", "Royal" + "Cream", LARGE, "Full sails beneath a compass rose.";
}
repeats {
    chevron, "Ridge Line", "Geometric", "Teal" + "Cream", ALL, "Stacked chevrons with a fine echo line. The best first project: the repeat is easy to read.";
    diamonds, "Nested Diamonds", "Geometric", "Plum" + "Blush", ALL, "Diamonds inside diamonds, mirrored from the center.";
    greek_key, "Meander", "Geometric", "Royal" + "Snow", ALL, "A classic running key in even bands.";
    scales, "Fish Scales", "Geometric", "Seafoam" + "Midnight", ALL, "Overlapping rounded scales with an inner arc.";
    basket, "Woven Basket", "Geometric", "Chestnut" + "Oat", ALL, "Over-and-under strips that look woven.";
    honeycomb, "Honeycomb", "Geometric", "Marigold" + "Espresso", ALL, "Outlined hexagons.";
    argyle, "Argyle Club", "Geometric", "Forest" + "Butter", ALL, "Solid diamonds crossed with a fine lattice.";
    quilt_star, "Barn Star", "Geometric", "Cherry" + "Snow", ALL, "Eight-point quilt stars in square blocks.";
    geese, "Flying Geese", "Geometric", "Denim" + "Snow", ALL, "Columns of triangles, all heading the same way.";
    log_cabin, "Log Cabin", "Geometric", "Burgundy" + "Oat", ALL, "Nested square rings in a patchwork.";
    trellis, "Garden Trellis", "Geometric", "Moss" + "Cream", ALL, "A diagonal lattice with a bud in each window.";
    ripples, "Ripple Pool", "Geometric", "Midnight" + "Sky", ALL, "Rings spreading from the center.";
}
}

/// A built-in design by its key.
pub fn design(key: &str) -> &'static Design {
    DESIGNS.iter().find(|d| d.key == key).expect("known design")
}

pub fn dimensions(kind: Kind) -> (usize, usize) {
    match kind {
        Square => (41, 41),
        Pillow => (71, 71),
        Baby => (125, 155),
        Throw => (201, 249),
        Kind::Custom => (99, 99),
    }
}

fn yarn(name: &str) -> Yarn {
    shelf().find(|y| y.name == name).unwrap_or_else(|| Yarn::new(name, [120, 120, 120]))
}

/// Chart from an "is this cell inked" picture. Picks the better of the two row phases. The frame
/// follows the phase, so its lines always fall on rows of their own yarn.
fn from_ink(w: usize, h: usize, frame: usize, ink: impl Fn(usize, usize) -> bool) -> Vec<crate::pattern::Row> {
    let picture: Vec<bool> = (0..h * w).map(|i| ink(i % w, h - 1 - i / w)).collect();
    let attempt = |start: usize| {
        let ry: Vec<u8> = (0..h).map(|r| ((r + start) % 2) as u8).collect();
        let mut want = picture.clone();
        for (i, v) in want.iter_mut().enumerate() {
            let (x, r) = (i % w, i / w);
            let d = x.min(w - 1 - x).min(r).min(h - 1 - r);
            if d < frame {
                *v = (d + start) % 2 == 0;
            }
        }
        let rows = solve(w, &ry, |r, x, y| f32::from(want[r * w + x] != (y == 0)));
        let mut miss = 0;
        for r in 0..h {
            for x in 0..w {
                let y = if r + 1 < h && rows[r + 1].dc[x] { ry[r + 1] } else { ry[r] };
                miss += usize::from(want[r * w + x] != (y == 0));
            }
        }
        (miss, rows)
    };
    let (a, b) = (attempt(0), attempt(1));
    if a.0 <= b.0 { a.1 } else { b.1 }
}

fn finish(id: String, name: String, theme: &str, kind: Kind, source: Source, yarns: Vec<Yarn>, notes: &str, created: i64, ink: impl Fn(At) -> bool) -> Pattern {
    let (w, h) = dimensions(kind);
    let frame = match kind {
        Square => 2,
        Pillow => 3,
        _ => 5,
    };
    let (iw, ih) = (w - 2 * frame, h - 2 * frame);
    let rows = from_ink(w, h, frame, |x, y| {
        let d = x.min(w - 1 - x).min(y).min(h - 1 - y);
        if d < frame {
            return false;
        }
        let (x, y) = ((x - frame) as i32, (y - frame) as i32);
        let (iw, ih) = (iw as i32, ih as i32);
        ink(At { x, y, u: x - iw / 2, v: y - ih / 2, w: iw, h: ih })
    });
    let weight = YarnWeight::Medium;
    Pattern {
        id,
        name,
        theme: theme.into(),
        kind,
        source,
        created,
        width: w,
        rows,
        yarns,
        weight,
        gauge: weight.gauge(),
        reversible: false,
        notes: notes.into(),
    }
}

/// Pattern for a drawing of the whole fabric, light on dark.
pub fn illustrate(key: &str, name: &str, theme: &str, yarns: [&str; 2], notes: &str, kind: Kind, draw: fn(&mut Canvas)) -> Pattern {
    let (w, h) = dimensions(kind);
    let yarns = yarns.iter().map(|n| yarn(n)).collect();
    let mut p = finish(format!("{key}-{kind:?}"), name.into(), theme, kind, Source::BuiltIn, yarns, notes, 0, |_| false);
    p.rows = from_scene(w, h, 5, draw);
    p
}

/// Chart from a drawing of the whole fabric. Stitches that only just catch a shape give way first
/// where the stitch rules force a compromise.
fn from_scene(w: usize, h: usize, frame: usize, draw: fn(&mut Canvas)) -> Vec<crate::pattern::Row> {
    let mut c = Canvas::new(w, h);
    draw(&mut c);
    let light = c.cells();
    let mut best: Option<(f32, Vec<crate::pattern::Row>)> = None;
    for start in 0..2 {
        let ry: Vec<u8> = (0..h).map(|r| ((r + start) % 2) as u8).collect();
        let total = std::cell::Cell::new(0.0f32);
        let cost = |r: usize, x: usize, y: usize| {
            let d = x.min(w - 1 - x).min(r).min(h - 1 - r);
            if d < frame {
                return f32::from(y != (d + start) % 2);
            }
            let v = light[(h - 1 - r) * w + x] * 2.0 - 1.0;
            if (v > 0.0) == (y == 1) { 0.0 } else { v.abs() + 0.05 }
        };
        let rows = solve(w, &ry, cost);
        for r in 0..h {
            for x in 0..w {
                let y = if r + 1 < h && rows[r + 1].dc[x] { ry[r + 1] } else { ry[r] };
                total.set(total.get() + cost(r, x, y as usize));
            }
        }
        if best.as_ref().is_none_or(|b| total.get() < b.0) {
            best = Some((total.get(), rows));
        }
    }
    best.unwrap().1
}

impl Design {
    pub fn pattern(&self, kind: Kind) -> Pattern {
        let id = format!("builtin-{}", self.key);
        match self.draw {
            Draw::Scene(f) => illustrate(&id, self.name, self.theme, self.yarns, self.blurb, kind, f),
            Draw::Repeat(f) => finish(format!("{id}-{kind:?}"), self.name.into(), self.theme, kind, Source::BuiltIn, self.yarns.iter().map(|n| yarn(n)).collect(), self.blurb, 0, f),
        }
    }
}

/// A new symmetrical design from a seed: endless variety, always workable.
pub fn generate(seed: u64, kind: Kind) -> Pattern {
    let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut rnd = |n: i32| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        ((s >> 20) % n as u64) as i32
    };
    let p = 7 + rnd(8);
    let q = 7 + rnd(8);
    let family = rnd(5);
    let bands = 2 + rnd(3);
    let slope = 1 + rnd(2);
    let cut = 2 + rnd(3);
    let twist = rnd(3);
    let ink = move |a: At| {
        let (tu, tv) = (tri(a.u, p), tri(a.v, q));
        let d = match family {
            0 => tu * slope + tv,
            1 => tu.max(tv) * 2 + tu.min(tv) * twist,
            2 => (tu * tu + tv * tv) / 5,
            3 => (tu - tv).abs() * 2 + tri(a.u + a.v, p),
            _ => tu + tv + tri(a.v, p + 2) * twist,
        };
        let base = (d / bands) % 2 == 0;
        let accent = (tu + tv * slope) % (cut * 4) < cut;
        base ^ (twist == 1 && accent)
    };
    let shelf: Vec<Yarn> = shelf().collect();
    let a = rnd(shelf.len() as i32) as usize;
    let light = |y: &Yarn| crate::yarn::oklab(y.rgb)[0];
    let choices: Vec<&Yarn> = shelf.iter().filter(|y| (light(y) - light(&shelf[a])).abs() > 0.35).collect();
    let b = choices[rnd(choices.len() as i32) as usize].clone();
    const FIRST: [&str; 12] = ["Amber", "Quiet", "Winding", "Northern", "Velvet", "Lantern", "Copper", "Wild", "Hidden", "Silver", "Morning", "Drifting"];
    const LAST: [&str; 12] = ["Tiles", "Harbor", "Mosaic", "Orchard", "Lattice", "Garden", "Path", "Windows", "Echo", "Prism", "Meadow", "Quilt"];
    let name = format!("{} {}", FIRST[rnd(12) as usize], LAST[rnd(12) as usize]);
    finish(crate::pattern::new_id(), name, "Geometric", kind, Source::Generated, vec![shelf[a].clone(), b], "A one-of-a-kind generated design.", now(), ink)
}

// ---- drawing helpers -------------------------------------------------------------------------

/// Triangle wave: distance to the nearest multiple of `2p`, 0..=p.
fn tri(t: i32, p: i32) -> i32 {
    let m = t.rem_euclid(2 * p);
    m.min(2 * p - m)
}

/// Split the fabric into centred blocks. Returns coordinates in -1..1 and the block index.
/// Leftover space is left blank, so motifs are never cut in half.
fn block(a: At, size: i32) -> Option<(f32, f32, i32, i32)> {
    // Fit a whole number of blocks and let them grow or shrink slightly to fill the fabric.
    let fit = |len: i32| ((len as f32 / size as f32).round() as i32).max(1);
    let (nx, ny) = (fit(a.w), fit(a.h));
    // Whole-stitch pitch, even vertically, so every repeat meets the row colours the same way.
    let (sx, sy) = (a.w / nx, a.h / ny / 2 * 2);
    let (px, py) = (a.x - (a.w - nx * sx) / 2, a.y - (a.h - ny * sy) / 2);
    let (i, j) = (px.div_euclid(sx), py.div_euclid(sy));
    if i < 0 || j < 0 || i >= nx || j >= ny {
        return None;
    }
    let half = sx.min(sy) as f32 / 2.0;
    let x = (px.rem_euclid(sx) as f32 + 0.5 - sx as f32 / 2.0) / half;
    let y = (py.rem_euclid(sy) as f32 + 0.5 - sy as f32 / 2.0) / half;
    (x.abs() <= 1.0 && y.abs() <= 1.0).then_some((x, y, i, j))
}

fn motif(a: At, size: i32, f: impl Fn(f32, f32, i32, i32) -> bool) -> bool {
    block(a, size).is_some_and(|(x, y, i, j)| f(x, y, i, j))
}


// ---- geometric -------------------------------------------------------------------------------

fn chevron(a: At) -> bool {
    let t = (a.v + tri(a.u, 10)).rem_euclid(16);
    t < 6 || t == 9 || t == 10
}
fn diamonds(a: At) -> bool {
    let p = if a.w < 50 { 9 } else { 14 };
    (tri(a.u, p) + tri(a.v, p)) % 8 < 4
}
fn greek_key(a: At) -> bool {
    // Every horizontal line sits on an even row: single-row lines only survive on one parity.
    const K: [&str; 11] = [
        "##########", "..........", "#########.", "#.......#.", "#.#####.#.", "#.#...#.#.", "#.#.###.#.", "#.#.....#.", "#.#######.",
        "#.........", "##########",
    ];
    let y = (a.v + 5).rem_euclid(14) as usize;
    y < 11 && K[y].as_bytes()[a.u.rem_euclid(10) as usize] == b'#'
}
fn scales(a: At) -> bool {
    let (p, r) = (16, 9.0);
    // Topmost scale wins, checking the nearer rows first.
    for k in 0..3 {
        let row = a.v.div_euclid(8) + 2 - k;
        let off = if row.rem_euclid(2) == 0 { 0 } else { p / 2 };
        let cx = (a.u - off + p / 2).rem_euclid(p) - p / 2;
        let cy = a.v - row * 8;
        let d = (cx as f32).hypot(cy as f32);
        if d <= r && cy <= 0 {
            return d > 7.2 || (d > 2.6 && d < 4.8);
        }
    }
    false
}
fn basket(a: At) -> bool {
    let (c, r) = (a.u.div_euclid(12), a.v.div_euclid(12));
    let (x, y) = (a.u.rem_euclid(12), a.v.rem_euclid(12));
    let along = if (c + r) % 2 == 0 { x } else { y };
    let edge = if (c + r) % 2 == 0 { y } else { x };
    along % 4 < 2 && edge > 0 && edge < 11
}
fn honeycomb(a: At) -> bool {
    let s = 11.0;
    let (x, y) = (a.u as f32, a.v as f32);
    let (rx, ry) = (s * 1.732, s * 3.0);
    let near = |ox: f32, oy: f32| {
        let (px, py) = ((x - ox + rx / 2.0).rem_euclid(rx) - rx / 2.0, (y - oy + ry / 2.0).rem_euclid(ry) - ry / 2.0);
        let (px, py) = (px.abs(), py.abs());
        px.max(px * 0.5 + py * 0.866)
    };
    let d = near(0.0, 0.0).min(near(rx / 2.0, ry / 2.0));
    d > s * 0.866 - 1.4 || (d > 3.4 && d < 5.4)
}
fn argyle(a: At) -> bool {
    let (x, y) = (tri(a.u, 10), tri(a.v, 14));
    let solid = x * 14 + y * 10 < 126;
    let (x2, y2) = (tri(a.u + 10, 10), tri(a.v, 14));
    let line = (x2 * 14 - y2 * 10).abs() < 14;
    solid ^ line
}
fn quilt_star(a: At) -> bool {
    motif(a, 33, |x, y, _, _| {
        let (x, y) = (x.abs() * 1.08, y.abs() * 1.08);
        let (m, n) = (x.max(y), x.min(y));
        let core = m <= 0.5 && !(0.26..0.4).contains(&(x + y));
        let points = m > 0.5 && m <= 1.0 && n <= 0.5 && m - 0.5 <= n;
        let corner = n > 0.66 && m <= 1.0;
        core || points || corner
    })
}
fn geese(a: At) -> bool {
    let (x, y) = (tri(a.u, 11), a.v.rem_euclid(11));
    x <= y && x < 10 || a.u.rem_euclid(22) == 11
}
fn log_cabin(a: At) -> bool {
    let (x, y) = (tri(a.u, 12), tri(a.v, 12));
    let d = 12 - x.max(y);
    d != 0 && (d - 1) % 5 < 3
}
fn trellis(a: At) -> bool {
    let d = (tri(a.u, 11) - tri(a.v, 11)).abs();
    let e = (tri(a.u, 11) + tri(a.v, 11) - 11).abs();
    let bud = |x: i32, y: i32| x + y <= 4 && x + y >= 2;
    e < 2 || d == 0 && e < 2 || bud(tri(a.u, 11), tri(a.v, 11)) || bud(11 - tri(a.u, 11), 11 - tri(a.v, 11))
}
fn ripples(a: At) -> bool {
    let d = (a.u as f32).hypot(a.v as f32);
    let period = 5.0 + d * 0.03;
    ((d / period) as i32) % 2 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_design_and_size_is_workable() {
        let mut keys = std::collections::HashSet::new();
        for d in DESIGNS {
            assert!(keys.insert(d.key));
            assert!(THEMES.contains(&d.theme), "{}", d.theme);
            for &k in d.kinds {
                let p = d.pattern(k);
                assert!(p.problems().is_empty(), "{} {k:?}", d.name);
                assert_eq!((p.width, p.height()), dimensions(k));
                let dcs: usize = p.rows.iter().map(|r| r.dc.iter().filter(|d| **d).count()).sum();
                assert!(dcs * 20 > p.width * p.height(), "{} is nearly empty", d.name);
                assert_ne!(p.yarns[0].name, p.yarns[1].name);
            }
        }
    }

    #[test]
    fn generator_is_repeatable_and_workable() {
        for seed in 0..60 {
            let p = generate(seed, Kind::Square);
            assert!(p.problems().is_empty());
            assert_eq!(p.rows, generate(seed, Kind::Square).rows);
        }
    }
}
