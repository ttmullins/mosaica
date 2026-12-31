//! The pattern model and the physical rules of overlay mosaic crochet.
//!
//! Every row is worked from the same side in ONE colour. A stitch is either
//!  * `sc` in the back loop of the row below, or
//!  * a mosaic `dc` in the free front loop of the stitch two rows below, which hangs down over
//!    the previous row and hides that row's colour in that column.
//!
//! So a chart cell shows its own row's colour, unless the NEXT row has a dc there, in which case
//! it shows the next row's colour. Three rules make a chart workable:
//!  1. no dc in the first two rows (there is nothing two rows below to anchor to),
//!  2. no dc in the first or last stitch (edge stitches hold the yarn tails),
//!  3. no dc directly above another dc (the lower one covers the anchor loop).
use crate::yarn::{Gauge, YarnWeight, sc_length_in};
use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Yarn {
    pub name: String,
    pub rgb: Rgb,
}
impl Yarn {
    pub fn new(name: &str, rgb: Rgb) -> Self {
        Self { name: name.into(), rgb }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Square,
    Pillow,
    Baby,
    Throw,
    Custom,
}
impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Square, Kind::Pillow, Kind::Baby, Kind::Throw, Kind::Custom];
    pub fn label(self) -> &'static str {
        match self {
            Kind::Square => "Small square",
            Kind::Pillow => "Pillow",
            Kind::Baby => "Baby blanket",
            Kind::Throw => "Throw",
            Kind::Custom => "Custom size",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    BuiltIn,
    Generated,
    Image,
    Imported,
    Catalog,
}
impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::BuiltIn => "Mosaica library",
            Source::Generated => "Generated design",
            Source::Image => "Made from an image",
            Source::Imported => "Imported pattern",
            Source::Catalog => "From a pattern catalog",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stitch {
    Sc,
    Dc,
    /// Reversible version only: replaces an sc that sits on top of a mosaic dc.
    AnchDc,
    /// Reversible version only: closing row.
    AnchSc,
}

/// A run of identical stitches; `start` is the position in working order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub stitch: Stitch,
    pub count: usize,
    pub start: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub id: String,
    pub name: String,
    pub theme: String,
    pub kind: Kind,
    pub source: Source,
    /// Unix seconds.
    pub created: i64,
    pub width: usize,
    /// One string per row, bottom row first; `x` is a mosaic dc, `.` an sc. Left to right as seen.
    pub rows: Vec<Row>,
    pub yarns: Vec<Yarn>,
    pub weight: YarnWeight,
    pub gauge: Gauge,
    #[serde(default)]
    pub reversible: bool,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub yarn: u8,
    #[serde(with = "dc_text")]
    pub dc: Vec<bool>,
}

mod dc_text {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[bool], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.iter().map(|&d| if d { 'x' } else { '.' }).collect::<String>())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<bool>, D::Error> {
        Ok(String::deserialize(d)?.chars().map(|c| c == 'x').collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    TooEarly,
    Edge,
    Stacked,
}

impl Pattern {
    pub fn blank(name: &str, width: usize, height: usize, yarns: Vec<Yarn>) -> Self {
        let weight = YarnWeight::Medium;
        Self {
            id: new_id(),
            name: name.into(),
            theme: "My designs".into(),
            kind: Kind::Custom,
            source: Source::Image,
            created: now(),
            width,
            rows: (0..height).map(|r| Row { yarn: (r % 2) as u8, dc: vec![false; width] }).collect(),
            yarns,
            weight,
            gauge: weight.gauge(),
            reversible: false,
            notes: String::new(),
        }
    }

    pub fn height(&self) -> usize {
        self.rows.len()
    }

    pub fn dc(&self, r: usize, x: usize) -> bool {
        self.rows.get(r).is_some_and(|row| row.dc.get(x).copied().unwrap_or(false))
    }

    /// Index of the yarn visible at a cell of the finished fabric.
    pub fn shown(&self, r: usize, x: usize) -> usize {
        let row = if self.dc(r + 1, x) { r + 1 } else { r };
        (self.rows[row].yarn as usize).min(self.yarns.len().saturating_sub(1))
    }

    pub fn shown_rgb(&self, r: usize, x: usize) -> Rgb {
        self.yarns.get(self.shown(r, x)).map_or([128; 3], |y| y.rgb)
    }

    pub fn row_yarn(&self, r: usize) -> &Yarn {
        let i = (self.rows[r].yarn as usize).min(self.yarns.len() - 1);
        &self.yarns[i]
    }

    /// Why a dc cannot be worked at this cell, ignoring whether one is there now.
    pub fn problem(&self, r: usize, x: usize) -> Option<Problem> {
        if r < 2 {
            Some(Problem::TooEarly)
        } else if x == 0 || x + 1 >= self.width {
            Some(Problem::Edge)
        } else if self.dc(r - 1, x) {
            Some(Problem::Stacked)
        } else {
            None
        }
    }

    pub fn problems(&self) -> Vec<(usize, usize, Problem)> {
        let mut out = vec![];
        for r in 0..self.height() {
            for x in 0..self.width {
                if self.dc(r, x)
                    && let Some(p) = self.problem(r, x)
                {
                    out.push((r, x, p));
                }
            }
        }
        out
    }

    /// Place or remove a dc, clearing any neighbour it would conflict with. False if impossible.
    pub fn set_dc(&mut self, r: usize, x: usize, on: bool) -> bool {
        if r >= self.height() || x >= self.width {
            return false;
        }
        if on {
            if r < 2 || x == 0 || x + 1 == self.width {
                return false;
            }
            self.rows[r - 1].dc[x] = false;
            if r + 1 < self.height() {
                self.rows[r + 1].dc[x] = false;
            }
        }
        self.rows[r].dc[x] = on;
        true
    }

    /// Make a cell show `yarn` if the rules allow it. Only the row's own colour or the next row's
    /// colour can ever appear in a cell.
    pub fn paint(&mut self, r: usize, x: usize, yarn: usize) -> bool {
        if r >= self.height() || x >= self.width {
            return false;
        }
        if self.shown(r, x) == yarn {
            return true;
        }
        if self.rows[r].yarn as usize == yarn {
            self.set_dc(r + 1, x, false)
        } else if r + 1 < self.height() && self.rows[r + 1].yarn as usize == yarn {
            self.set_dc(r + 1, x, true)
        } else {
            false
        }
    }

    /// The stitch actually worked, taking the reversible technique into account.
    pub fn stitch(&self, r: usize, x: usize) -> Stitch {
        if self.dc(r, x) {
            Stitch::Dc
        } else if self.reversible && r > 0 && self.dc(r - 1, x) {
            Stitch::AnchDc
        } else {
            Stitch::Sc
        }
    }

    /// Rows to crochet: the chart, plus two closing rows for the reversible version.
    pub fn work_rows(&self) -> usize {
        self.height() + if self.reversible { 2 } else { 0 }
    }

    /// Yarn for a worked row, including closing rows.
    pub fn work_yarn(&self, r: usize) -> &Yarn {
        let h = self.height();
        if r < h { self.row_yarn(r) } else { self.row_yarn(h.saturating_sub(2 - (r - h).min(1))) }
    }

    /// Column of the n-th stitch worked. Right-handers start at the right edge.
    pub fn column(&self, n: usize, left_handed: bool) -> usize {
        if left_handed { n } else { self.width - 1 - n }
    }

    pub fn groups(&self, r: usize, left_handed: bool) -> Vec<Group> {
        let mut out: Vec<Group> = vec![];
        for n in 0..self.width {
            let x = self.column(n, left_handed);
            let stitch = if r > self.height() { Stitch::AnchSc } else { self.stitch(r, x) };
            match out.last_mut() {
                Some(g) if g.stitch == stitch => g.count += 1,
                _ => out.push(Group { stitch, count: 1, start: n }),
            }
        }
        out
    }

    /// Finished size in inches (width, height).
    pub fn size_in(&self) -> (f32, f32) {
        (
            self.width as f32 * 4.0 / self.gauge.stitches,
            self.work_rows() as f32 * 4.0 / self.gauge.rows,
        )
    }

    /// Estimated yards per yarn, including tails and a 10% margin.
    pub fn yards(&self) -> Vec<f32> {
        let mut inches = vec![0f32; self.yarns.len()];
        let sc = self.gauge.sc_length.unwrap_or_else(|| sc_length_in(self.gauge.stitches));
        for r in 0..self.work_rows() {
            let yarn = if r < self.height() {
                self.rows[r].yarn as usize
            } else {
                let name = self.work_yarn(r);
                self.yarns.iter().position(|y| y == name).unwrap_or(0)
            };
            let mut len = 12.0;
            for g in self.groups(r, true) {
                len += g.count as f32
                    * sc
                    * match g.stitch {
                        Stitch::Sc => 1.0,
                        Stitch::Dc => 1.55,
                        Stitch::AnchDc | Stitch::AnchSc => 1.8,
                    };
            }
            if let Some(slot) = inches.get_mut(yarn) {
                *slot += len;
            }
        }
        inches.iter().map(|i| i / 36.0 * 1.10).collect()
    }

    /// Use yarns `a` and `b` alternately over an inclusive range of rows.
    pub fn recolour_rows(&mut self, from: usize, to: usize, a: u8, b: u8) {
        let end = (to + 1).min(self.height());
        for r in from.min(end)..end {
            self.rows[r].yarn = if r % 2 == 0 { a } else { b };
        }
    }

    /// Written rows identify yarns by name, so two yarns must never share one.
    pub fn unique_names(&mut self) {
        for i in 0..self.yarns.len() {
            if self.yarns[i].name.trim().is_empty() {
                self.yarns[i].name = format!("Yarn {}", i + 1);
            }
            let base = self.yarns[i].name.clone();
            let mut n = 2;
            while self.yarns[..i].iter().any(|y| y.name.eq_ignore_ascii_case(&self.yarns[i].name)) {
                self.yarns[i].name = format!("{base} {n}");
                n += 1;
            }
        }
    }

    /// Sizes and gauge the app can handle. Files from elsewhere are checked before use.
    pub fn sane(&self) -> bool {
        (3..=2000).contains(&self.width) && (1..=5000).contains(&self.rows.len()) && (1..=64).contains(&self.yarns.len()) && self.gauge.stitches > 0.1 && self.gauge.rows > 0.1
    }

    /// Repair anything unworkable (hand-edited files, imports). Returns how many stitches changed.
    pub fn repair(&mut self) -> usize {
        let mut changed = 0;
        if self.yarns.is_empty() {
            self.yarns = default_yarns();
        }
        let max = self.yarns.len() as u8 - 1;
        for row in &mut self.rows {
            row.dc.resize(self.width, false);
            row.yarn = row.yarn.min(max);
        }
        for r in 0..self.height() {
            for x in 0..self.width {
                if self.dc(r, x) && self.problem(r, x).is_some() {
                    self.rows[r].dc[x] = false;
                    changed += 1;
                }
            }
        }
        changed
    }
}

pub fn default_yarns() -> Vec<Yarn> {
    vec![Yarn::new("Midnight", [30, 42, 74]), Yarn::new("Cream", [244, 236, 217])]
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{:x}-{:x}-{:x}", t, std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_covers_the_row_below() {
        let mut p = Pattern::blank("t", 5, 5, default_yarns());
        assert_eq!(p.shown(1, 2), 1);
        assert!(p.set_dc(2, 2, true));
        assert_eq!(p.shown(1, 2), 0, "row 2's dc hides row 1's colour");
        assert_eq!(p.shown(2, 2), 0);
    }

    #[test]
    fn rules_are_enforced() {
        let mut p = Pattern::blank("t", 5, 8, default_yarns());
        assert!(!p.set_dc(1, 2, true));
        assert!(!p.set_dc(4, 0, true));
        assert!(!p.set_dc(4, 4, true));
        assert!(p.set_dc(4, 2, true));
        assert!(p.set_dc(5, 2, true));
        assert!(!p.dc(4, 2), "conflicting neighbour is cleared");
        assert!(p.problems().is_empty());
    }

    #[test]
    fn handedness_reverses_working_order() {
        let mut p = Pattern::blank("t", 6, 4, default_yarns());
        p.set_dc(2, 1, true);
        let left: Vec<_> = p.groups(2, true).iter().map(|g| g.count).collect();
        let right: Vec<_> = p.groups(2, false).iter().map(|g| g.count).collect();
        assert_eq!(left, [1, 1, 4]);
        assert_eq!(right, [4, 1, 1]);
    }

    #[test]
    fn reversible_swaps_sc_above_dc_and_adds_closing_rows() {
        let mut p = Pattern::blank("t", 5, 4, default_yarns());
        p.set_dc(3, 2, true);
        p.set_dc(2, 1, true);
        p.reversible = true;
        assert_eq!(p.stitch(3, 1), Stitch::AnchDc);
        assert_eq!(p.stitch(3, 2), Stitch::Dc);
        assert_eq!(p.work_rows(), 6);
        assert_eq!(p.groups(4, true)[1].stitch, Stitch::AnchDc);
        assert_eq!(p.groups(5, true), vec![Group { stitch: Stitch::AnchSc, count: 5, start: 0 }]);
        // Closing rows continue the colour alternation.
        assert_eq!(p.work_yarn(4), p.row_yarn(2));
        assert_eq!(p.work_yarn(5), p.row_yarn(3));
    }

    #[test]
    fn json_round_trip() {
        let mut p = Pattern::blank("t", 7, 6, default_yarns());
        p.set_dc(3, 3, true);
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains("...x..."));
        assert_eq!(serde_json::from_str::<Pattern>(&s).unwrap(), p);
    }
}
