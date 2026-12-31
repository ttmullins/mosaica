//! A pattern being crocheted: position, time and mementos.
use crate::pattern::{Group, Pattern, new_id, now};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub row: usize,
    pub col: usize,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// A private copy, so later edits to the library never disturb work in progress.
    pub pattern: Pattern,
    /// Rows ticked off, one flag per worked row.
    pub done: Vec<bool>,
    pub row: usize,
    /// Stitches completed in the current row.
    pub stitch: usize,
    pub seconds: f64,
    pub created: i64,
    pub updated: i64,
    pub finished: Option<i64>,
    #[serde(default)]
    pub photos: Vec<String>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub notes: String,
}

impl Project {
    pub fn new(pattern: Pattern) -> Self {
        let t = now();
        Self {
            id: new_id(),
            name: pattern.name.clone(),
            done: vec![false; pattern.work_rows()],
            pattern,
            row: 0,
            stitch: 0,
            seconds: 0.0,
            created: t,
            updated: t,
            finished: None,
            photos: vec![],
            marks: vec![],
            notes: String::new(),
        }
    }

    /// Bring loaded data back into range.
    pub fn normalise(&mut self) {
        self.pattern.repair();
        self.done.resize(self.pattern.work_rows(), false);
        self.row = self.row.min(self.rows().saturating_sub(1));
        self.stitch = self.stitch.min(self.pattern.width);
        if !self.seconds.is_finite() || self.seconds < 0.0 {
            self.seconds = 0.0;
        }
    }

    pub fn rows(&self) -> usize {
        self.done.len()
    }
    pub fn rows_done(&self) -> usize {
        self.done.iter().filter(|d| **d).count()
    }
    pub fn progress(&self) -> f32 {
        self.rows_done() as f32 / self.rows().max(1) as f32
    }
    pub fn complete(&self) -> bool {
        self.done.iter().all(|d| *d)
    }

    pub fn go_to(&mut self, row: usize) {
        let row = row.min(self.rows().saturating_sub(1));
        if row != self.row {
            self.row = row;
            self.stitch = if self.done[row] { self.pattern.width } else { 0 };
        }
    }

    /// Move the stitch counter. Stops at the ends of the row.
    pub fn count(&mut self, by: i64) {
        self.stitch = (self.stitch as i64 + by).clamp(0, self.pattern.width as i64) as usize;
        if self.stitch < self.pattern.width {
            self.done[self.row] = false;
        }
    }

    pub fn finish_row(&mut self) {
        self.done[self.row] = true;
        if self.row + 1 < self.rows() {
            self.row += 1;
            self.stitch = if self.done[self.row] { self.pattern.width } else { 0 };
        } else {
            self.stitch = self.pattern.width;
        }
    }

    pub fn toggle_row(&mut self, r: usize) {
        self.done[r] = !self.done[r];
        if r == self.row {
            if self.done[r] {
                self.finish_row();
            } else {
                self.stitch = 0;
            }
        }
    }

    /// Tick everything below a row, for picking up a blanket already under way.
    pub fn mark_through(&mut self, r: usize) {
        for (i, d) in self.done.iter_mut().enumerate() {
            *d = i <= r;
        }
        self.row = (r + 1).min(self.rows() - 1);
        self.stitch = if self.done[self.row] { self.pattern.width } else { 0 };
    }

    /// The group being worked and how many of its stitches are done.
    pub fn current_group(&self, left_handed: bool) -> (Vec<Group>, usize, usize) {
        let groups = self.pattern.groups(self.row, left_handed);
        let i = groups.iter().position(|g| self.stitch < g.start + g.count).unwrap_or(groups.len());
        let within = groups.get(i).map_or(0, |g| self.stitch.saturating_sub(g.start));
        (groups, i, within)
    }

    /// Finish the current group, or the row when no groups are left.
    pub fn next_group(&mut self, left_handed: bool) {
        let (groups, i, _) = self.current_group(left_handed);
        match groups.get(i) {
            Some(g) => self.stitch = g.start + g.count,
            None => self.finish_row(),
        }
    }

    pub fn previous_group(&mut self, left_handed: bool) {
        if self.stitch == 0 {
            if self.row > 0 {
                self.row -= 1;
                self.done[self.row] = false;
                self.stitch = self.pattern.width;
            }
            return;
        }
        self.done[self.row] = false;
        let groups = self.pattern.groups(self.row, left_handed);
        self.stitch = groups.iter().rev().map(|g| g.start).find(|s| *s < self.stitch).unwrap_or(0);
    }

    pub fn mark_at(&self, row: usize, col: usize) -> Option<usize> {
        self.marks.iter().position(|m| m.row == row && m.col == col)
    }

    /// Seconds left at the pace so far.
    pub fn remaining(&self) -> Option<f64> {
        let done = self.rows_done();
        (done >= 3 && done < self.rows() && self.seconds > 60.0).then(|| self.seconds / done as f64 * (self.rows() - done) as f64)
    }
}

pub fn clock(seconds: f64) -> String {
    let m = (seconds / 60.0) as u64;
    if m < 60 { format!("{m} min") } else { format!("{} h {:02} min", m / 60, m % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::{Kind, default_yarns};

    #[test]
    fn stepping_by_group_reaches_the_end_and_back() {
        let p = crate::library::design("greek_key").pattern(Kind::Square);
        let mut j = Project::new(p);
        let mut steps = 0;
        while !j.complete() {
            j.next_group(false);
            steps += 1;
            assert!(steps < 5000);
        }
        assert_eq!(j.progress(), 1.0);
        while j.row > 0 || j.stitch > 0 {
            j.previous_group(false);
            steps += 1;
            assert!(steps < 10_000);
        }
        assert_eq!(j.rows_done(), 0);
    }

    #[test]
    fn counter_and_groups_share_one_position() {
        let mut p = Pattern::blank("t", 10, 5, default_yarns());
        p.set_dc(2, 4, true);
        let mut j = Project::new(p);
        j.go_to(2);
        j.count(3);
        let (g, i, within) = j.current_group(true);
        assert_eq!((g.len(), i, within), (3, 0, 3));
        j.next_group(true);
        assert_eq!(j.stitch, 4);
        j.count(100);
        assert_eq!(j.stitch, 10);
        assert!(!j.done[2]);
        j.next_group(true);
        assert!(j.done[2]);
        assert_eq!((j.row, j.stitch), (3, 0));
    }

    #[test]
    fn damaged_files_are_brought_into_range() {
        let mut j = Project::new(Pattern::blank("t", 10, 5, default_yarns()));
        j.row = 99;
        j.stitch = 99;
        j.done.clear();
        j.seconds = f64::NAN;
        j.pattern.rows[3].dc = vec![true; 2];
        j.pattern.rows[1].yarn = 40;
        j.normalise();
        assert_eq!((j.row, j.stitch, j.done.len()), (4, 10, 5));
        assert!(j.pattern.problems().is_empty());
        j.finish_row();
    }
}
