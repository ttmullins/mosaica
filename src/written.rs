//! Written instructions: producing them, and reading other designers' text back into a chart.
use crate::pattern::{Kind, Pattern, Row, Source, Stitch, Yarn, default_yarns, new_id, now};
use crate::yarn::YarnWeight;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Terms {
    #[default]
    Us,
    Uk,
}
impl Terms {
    pub fn short(self, s: Stitch) -> &'static str {
        match (self, s) {
            (Terms::Us, Stitch::Sc) => "sc",
            (Terms::Us, Stitch::Dc) => "dc",
            (Terms::Us, Stitch::AnchDc) => "anch-dc",
            (Terms::Us, Stitch::AnchSc) => "anch-sc",
            (Terms::Uk, Stitch::Sc) => "dc",
            (Terms::Uk, Stitch::Dc) => "tr",
            (Terms::Uk, Stitch::AnchDc) => "anch-tr",
            (Terms::Uk, Stitch::AnchSc) => "anch-dc",
        }
    }
    pub fn long(self, s: Stitch) -> &'static str {
        match (self, s) {
            (Terms::Us, Stitch::Sc) => "single crochet",
            (Terms::Us, Stitch::Dc) => "mosaic double crochet",
            (Terms::Us, Stitch::AnchDc) => "anchored double crochet",
            (Terms::Us, Stitch::AnchSc) => "anchored single crochet",
            (Terms::Uk, Stitch::Sc) => "double crochet",
            (Terms::Uk, Stitch::Dc) => "mosaic treble",
            (Terms::Uk, Stitch::AnchDc) => "anchored treble",
            (Terms::Uk, Stitch::AnchSc) => "anchored double crochet",
        }
    }
}

pub fn where_to(s: Stitch) -> &'static str {
    match s {
        Stitch::Sc => "back loop of the row below",
        Stitch::Dc => "front loop, two rows below",
        Stitch::AnchDc => "back loop of this stitch, then back loop two rows below",
        Stitch::AnchSc => "front loop two rows below, then the stitch behind it",
    }
}

type Run = (Stitch, usize);

/// Row text such as `sc 3, [dc 1, sc 1] x 12, sc 2`.
pub fn row_text(p: &Pattern, r: usize, left_handed: bool, terms: Terms) -> String {
    let runs: Vec<Run> = p.groups(r, left_handed).iter().map(|g| (g.stitch, g.count)).collect();
    let one = |r: &Run| format!("{} {}", terms.short(r.0), r.1);
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < runs.len() {
        // Choose the repeat that swallows the most runs.
        let mut best = (0, 0);
        for len in 2..=12.min((runs.len() - i) / 2) {
            let mut times = 1;
            while i + (times + 1) * len <= runs.len()
                && runs[i..i + len] == runs[i + times * len..i + (times + 1) * len]
            {
                times += 1;
            }
            if times > 1 && len * times > best.0 * best.1 {
                best = (len, times);
            }
        }
        let (len, times) = best;
        if times > 1 && len * times >= 4 {
            let body: Vec<_> = runs[i..i + len].iter().map(one).collect();
            out.push(format!("[{}] x {times}", body.join(", ")));
            i += len * times;
        } else {
            out.push(one(&runs[i]));
            i += 1;
        }
    }
    out.join(", ")
}

pub fn full_text(p: &Pattern, left_handed: bool, terms: Terms) -> String {
    let (w, h) = p.size_in();
    let mut s = format!("{}\n\n", p.name);
    s += &format!("Finished size: about {w:.0} x {h:.0} in ({:.0} x {:.0} cm)\n", w * 2.54, h * 2.54);
    s += &format!("Yarn weight: {}   Hook: {}\n", p.weight.label(), p.weight.hook());
    s += &format!("Gauge: {} stitches and {} rows = 4 in\n\n", p.gauge.stitches, p.gauge.rows);
    s += "Yarn (estimate)\n";
    for (y, yards) in p.yarns.iter().zip(p.yards()) {
        s += &format!("- {}: {:.0} yd ({:.0} m)\n", y.name, yards, yards * 0.9144);
    }
    s += &format!(
        "\nHow to work\nWork every row from the same side, starting each row at the {} edge. Cut the yarn at the end of each row.\n",
        if left_handed { "left" } else { "right" }
    );
    s += &format!("{} = {}, in the {}.\n", terms.short(Stitch::Sc), terms.long(Stitch::Sc), where_to(Stitch::Sc));
    s += &format!("{} = {}, in the {}.\n", terms.short(Stitch::Dc), terms.long(Stitch::Dc), where_to(Stitch::Dc));
    if p.reversible {
        for st in [Stitch::AnchDc, Stitch::AnchSc] {
            s += &format!("{} = {}: {}.\n", terms.short(st), terms.long(st), where_to(st));
        }
    }
    s += &format!("\nFoundation: with {}, chain {}. Row 1 starts in the 2nd chain from the hook.\n\n", p.row_yarn(0).name, p.width + 1);
    for r in 0..p.work_rows() {
        s += &format!("Row {} ({}): {}. ({} sts)\n", r + 1, p.work_yarn(r).name, row_text(p, r, left_handed, terms), p.width);
    }
    s
}

// ---- reading ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub severity: Severity,
    pub row: Option<usize>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOptions {
    /// First written stitch sits at the right edge (right-handed patterns).
    pub starts_right: bool,
    pub terms: Terms,
}

#[derive(Clone)]
pub struct Import {
    pub pattern: Option<Pattern>,
    pub issues: Vec<Issue>,
    pub rows_found: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Run(bool, usize),
    /// Stitch worked to the end of the row.
    Fill(bool),
    Many(Vec<Item>, usize),
    ManyFill(Vec<Item>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Word(String),
    Num(usize),
    Open,
    Close,
    Star,
    Sep,
}

fn tokens(s: &str) -> Vec<Tok> {
    let mut out = vec![];
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_ascii_digit() {
            let mut n = 0usize;
            while i < cs.len() && cs[i].is_ascii_digit() {
                n = n.saturating_mul(10).saturating_add(cs[i] as usize - '0' as usize);
                i += 1;
            }
            // Ordinals such as "2nd" are words, not counts.
            let rest: String = cs[i..].iter().take(2).collect::<String>().to_lowercase();
            if matches!(rest.as_str(), "st" | "nd" | "rd" | "th") && !cs.get(i + 2).is_some_and(|c| c.is_alphanumeric()) && rest != "st" {
                i += 2;
                out.push(Tok::Word("ordinal".into()));
            } else {
                out.push(Tok::Num(n));
            }
        } else if c.is_alphabetic() {
            let mut w = String::new();
            while i < cs.len() && (cs[i].is_alphabetic() || (cs[i] == '-' && cs.get(i + 1).is_some_and(|c| c.is_alphabetic()))) {
                w.extend(cs[i].to_lowercase());
                i += 1;
            }
            out.push(Tok::Word(w));
        } else {
            match c {
                '(' | '[' | '{' => out.push(Tok::Open),
                ')' | ']' | '}' => out.push(Tok::Close),
                '*' => out.push(Tok::Star),
                '×' => out.push(Tok::Word("x".into())),
                ',' | ';' | '.' | ':' | '+' => out.push(Tok::Sep),
                _ => {}
            }
            i += 1;
        }
    }
    out
}

/// Is this word a stitch? `Some(true)` for the tall mosaic stitch.
fn stitch_word(w: &str, terms: Terms) -> Option<bool> {
    let tall_us = matches!(w, "dc" | "dcs" | "mdc" | "dcfl" | "dc-fl" | "fldc" | "fl-dc" | "dcflo" | "ddc" | "mosaic-dc" | "tr" | "mtr");
    match terms {
        Terms::Us => match w {
            "sc" | "scs" | "scbl" | "sc-bl" | "blsc" | "bl-sc" | "scblo" | "bsc" | "anch-dc" | "adc" | "anch-sc" | "asc" => Some(false),
            _ if tall_us => Some(true),
            _ => None,
        },
        Terms::Uk => match w {
            "dc" | "dcs" | "dcbl" | "dcblo" | "bldc" | "anch-tr" | "atr" | "anch-dc" | "adc" => Some(false),
            "tr" | "trs" | "mtr" | "trfl" | "fltr" => Some(true),
            _ => None,
        },
    }
}

/// Short names a designer defines for themselves, as in `F = FLODC2D`. True for the tall stitch.
type Key = std::collections::HashMap<String, bool>;

/// Find lines such as `F = FLO DC two rows down` or `B: back loop single crochet`.
fn legend(text: &str, terms: Terms) -> Key {
    let mut key = Key::new();
    for line in text.lines() {
        let l = line.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        let Some((short, long)) = l.split_once(['=', ':', '–', '-']) else { continue };
        let (short, long) = (short.trim(), long.trim_start_matches(['=', ':', '–', '-', ' ']));
        if short.is_empty() || short.len() > 8 || !short.chars().all(|c| c.is_alphabetic()) || long.len() > 90 || stitch_word(short, terms).is_some() {
            continue;
        }
        // The definition has to name a stitch early on, or it is an ordinary sentence.
        let start: String = long.chars().take(48).collect();
        let has = |w: &[&str]| w.iter().filter_map(|w| start.find(w)).min();
        let treble = has(&["treble", "tr "]).or(long.ends_with("tr").then_some(0));
        let double = has(&["double crochet", "dc"]);
        let single = has(&["single crochet", "sc"]);
        let tall = match (treble, double, single) {
            (Some(_), _, _) => true,
            (None, Some(d), Some(s)) => (d < s) == (terms == Terms::Us),
            (None, Some(_), None) => terms == Terms::Us,
            (None, None, Some(_)) => false,
            _ => continue,
        };
        key.entry(short.into()).or_insert(tall);
    }
    key
}

struct Reader<'a> {
    key: &'a Key,
    t: &'a [Tok],
    i: usize,
    terms: Terms,
    unknown: Vec<String>,
}

impl Reader<'_> {
    fn stitch(&self, w: &str) -> Option<bool> {
        stitch_word(w, self.terms).or_else(|| self.key.get(w).copied())
    }
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn word(&self, k: usize) -> Option<&str> {
        match self.t.get(self.i + k) {
            Some(Tok::Word(w)) => Some(w),
            _ => None,
        }
    }
    fn num(&self, k: usize) -> Option<usize> {
        match self.t.get(self.i + k) {
            Some(Tok::Num(n)) => Some(*n),
            _ => None,
        }
    }

    /// `x 12`, `12 times`, `repeat 12 times`, `repeat to end`, `rep from * 5 more times`.
    fn times(&mut self) -> Option<Option<usize>> {
        let start = self.i;
        while matches!(self.peek(), Some(Tok::Sep)) {
            self.i += 1;
        }
        let mut said = false;
        while let Some(w) = self.word(0) {
            match w {
                "x" | "rep" | "repeat" | "repeated" => said = true,
                "from" | "between" | "work" => {}
                "across" | "until" | "to" if said => {
                    self.skip_phrase();
                    return Some(None);
                }
                _ => break,
            }
            self.i += 1;
            while matches!(self.peek(), Some(Tok::Star)) {
                self.i += 1;
            }
        }
        if let Some(n) = self.num(0) {
            let next = self.word(1);
            let more = next == Some("more");
            let named = more || matches!(next, Some("times" | "time" | "x"));
            if said || named {
                self.i += 1;
                while matches!(self.word(0), Some("times" | "time" | "more" | "x")) {
                    self.i += 1;
                }
                return Some(Some(n + usize::from(more)));
            }
        }
        self.i = start;
        None
    }

    /// Skip words up to the next separator.
    fn skip_phrase(&mut self) {
        while let Some(t) = self.peek() {
            if matches!(t, Tok::Sep | Tok::Open | Tok::Close | Tok::Star) {
                break;
            }
            self.i += 1;
        }
    }

    fn list(&mut self, end: Option<Tok>) -> Vec<Item> {
        let mut out = vec![];
        while let Some(t) = self.peek().cloned() {
            if Some(&t) == end.as_ref() {
                self.i += 1;
                break;
            }
            match t {
                Tok::Open | Tok::Star => {
                    self.i += 1;
                    let close = if t == Tok::Open { Tok::Close } else { Tok::Star };
                    let before = self.i;
                    let mut body = self.list(Some(close.clone()));
                    let closed = self.i > before && self.t.get(self.i - 1) == Some(&close);
                    let mut times = self.times();
                    // "*sc 1, dc 1; repeat from * to end": the second star is inside the phrase.
                    if times.is_none() && t == Tok::Star && closed {
                        let is_phrase = self.t[before..self.i - 1].iter().rev().take(3)
                            .any(|t| matches!(t, Tok::Word(w) if w.starts_with("rep")));
                        if is_phrase {
                            times = Some(match self.num(0) {
                                Some(n) => {
                                    self.i += 1;
                                    let more = self.word(0) == Some("more");
                                    self.skip_phrase();
                                    Some(n + usize::from(more))
                                }
                                None => {
                                    self.skip_phrase();
                                    None
                                }
                            });
                        }
                    }
                    if body.is_empty() {
                        continue; // "(101 sts)" and other remarks
                    }
                    match times {
                        Some(Some(n)) => out.push(Item::Many(body, n)),
                        Some(None) => out.push(Item::ManyFill(body)),
                        None => out.append(&mut body),
                    }
                }
                Tok::Num(n) => {
                    // "3 sc", "3sc"; a bare number is a remark.
                    if let Some(tall) = self.word(1).and_then(|w| self.stitch(w)) {
                        self.i += 2;
                        self.after_stitch();
                        out.push(Item::Run(tall, n));
                    } else {
                        self.i += 1;
                    }
                }
                Tok::Word(w) => {
                    self.i += 1;
                    if let Some(tall) = self.stitch(&w) {
                        out.push(self.counted(tall));
                    } else if !KNOWN.contains(&w.as_str()) && !self.unknown.contains(&w) {
                        self.unknown.push(w);
                    }
                }
                Tok::Close | Tok::Sep => self.i += 1,
            }
        }
        out
    }

    /// After a stitch name: `sc 3`, `sc x 3`, `sc in next 3 sts`, `sc in each st across`, `sc`.
    fn counted(&mut self, tall: bool) -> Item {
        let mut k = 0;
        let mut each = false;
        while let Some(w) = self.word(k) {
            match w {
                "each" | "all" | "every" => each = true,
                "across" | "end" | "remaining" => {
                    self.i += k + 1;
                    self.after_stitch();
                    return Item::Fill(tall);
                }
                "in" | "into" | "the" | "next" | "x" | "blo" | "flo" | "bl" | "fl" | "of" | "st" | "sts" | "stitch" | "stitches" | "ch"
                | "chain" | "to" | "back" | "front" | "loop" | "loops" | "only" => {}
                _ => break,
            }
            k += 1;
        }
        if let Some(n) = self.num(k) {
            // "sc, 3 dc" is separated by punctuation so never reaches here; "sc 3 dc" is ambiguous
            // and reads as sc 3.
            self.i += k + 1;
            self.after_stitch();
            return Item::Run(tall, n);
        }
        self.i += k;
        if each { Item::Fill(tall) } else { Item::Run(tall, 1) }
    }

    /// Drop location words such as "in next 3 sts" following a counted stitch.
    fn after_stitch(&mut self) {
        while matches!(
            self.word(0),
            Some("in" | "into" | "the" | "next" | "blo" | "flo" | "bl" | "fl" | "of" | "st" | "sts" | "stitch" | "stitches" | "back" | "front" | "loop" | "loops" | "only" | "each")
        ) {
            self.i += 1;
            if self.num(0).is_some() && matches!(self.word(1), Some("st" | "sts" | "stitch" | "stitches")) {
                self.i += 1;
            }
        }
    }
}

/// Words that may appear in a row without meaning anything for the chart.
const KNOWN: &[&str] = &[
    "x", "st", "sts", "stitch", "stitches", "in", "the", "next", "each", "across", "to", "end", "and", "then", "with", "color", "colour",
    "yarn", "a", "b", "c", "mc", "cc", "fasten", "off", "cut", "join", "ch", "chain", "turn", "do", "not", "repeat", "rep", "rs", "ws", "work",
    "row", "of", "last", "first", "from", "hook", "ordinal", "total", "blo", "flo", "bl", "fl", "loop", "loops", "back", "front", "only",
    "all", "right", "left", "side", "start", "new", "change", "tail", "leave", "times", "time",
];

fn flatten(items: &[Item], width: Option<usize>, out: &mut Vec<bool>, tail: usize) -> bool {
    let mut ok = true;
    for (i, it) in items.iter().enumerate() {
        if out.len() > 2000 {
            return false;
        }
        match it {
            Item::Run(t, n) => out.extend(std::iter::repeat_n(*t, (*n).min(2000))),
            Item::Many(body, n) => {
                for _ in 0..(*n).min(1000) {
                    ok &= flatten(body, None, out, 0);
                }
            }
            Item::Fill(_) | Item::ManyFill(_) => {
                // Leave room for whatever comes after the fill.
                let mut rest = vec![];
                ok &= flatten(&items[i + 1..], None, &mut rest, 0);
                let Some(end) = width.map(|w| w.saturating_sub(rest.len() + tail)) else { return false };
                match it {
                    Item::Fill(t) => out.resize(end.max(out.len()), *t),
                    Item::ManyFill(body) => {
                        let mut unit = vec![];
                        ok &= flatten(body, None, &mut unit, 0);
                        while !unit.is_empty() && out.len() + unit.len() <= end {
                            out.extend(&unit);
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
    ok
}

struct Head {
    from: usize,
    to: usize,
    colour: Option<String>,
    body: String,
}

/// Recognise `Row 5 (Cream):`, `R5:`, `Rows 3-4 [A] -`, `Rnd 7 with MC.`
fn header(line: &str) -> Option<Head> {
    let l = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    let lower = l.to_lowercase();
    // Lowercasing can change byte lengths outside ASCII, so only accept ASCII prefixes.
    let word = ["rows", "row", "rounds", "round", "rnds", "rnd", "r"].into_iter().find(|w| lower.starts_with(w))?;
    let rest = l[word.len()..].trim_start_matches([' ', '.', '\u{a0}', '#']);
    let digits = |s: &str| s.chars().take_while(|c| c.is_ascii_digit()).count();
    let n = digits(rest);
    if n == 0 || n > 4 {
        return None;
    }
    let from: usize = rest[..n].parse().ok()?;
    let mut rest = &rest[n..];
    let mut to = from;
    let after = rest.trim_start();
    if let Some(sep) = ["-", "–", "to ", "& ", "and "].iter().find(|s| after.starts_with(**s)) {
        let tail = after[sep.len()..].trim_start().trim_start_matches(['R', 'r']);
        let m = digits(tail);
        if m > 0 && m <= 4 && !tail[m..].trim_start().to_lowercase().starts_with(['s', 'd', 'm', 't']) {
            to = tail[..m].parse().ok()?;
            rest = &tail[m..];
        }
    }
    // Everything before the first ':' (if near) is the colour note.
    let mut colour = None;
    let mut body = rest;
    if let Some(p) = rest.char_indices().take(48).find(|(_, c)| *c == ':').map(|(i, _)| i) {
        colour = clean_colour(&rest[..p]);
        body = &rest[p + 1..];
    } else {
        let t = rest.trim_start();
        if let Some(close) = t.starts_with(['(', '[']).then(|| t.find([')', ']'])).flatten() {
            let inside = &t[1..close];
            if !inside.chars().any(|c| c.is_ascii_digit()) && !["sc", "dc"].contains(&inside.trim().to_lowercase().as_str()) {
                colour = clean_colour(inside);
                body = &t[close + 1..];
            }
        }
    }
    (to >= from && from > 0).then(|| Head { from, to, colour, body: body.to_string() })
}

fn clean_colour(s: &str) -> Option<String> {
    let words: Vec<&str> = s
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .filter(|w| !matches!(w.to_lowercase().as_str(), "rs" | "ws" | "with" | "color" | "colour" | "yarn" | "in" | "right" | "wrong" | "side" | "sts" | "st"))
        .collect();
    let out = words.join(" ");
    (!out.is_empty() && out.len() < 30 && !out.chars().all(|c| c.is_ascii_digit())).then_some(out)
}

/// UK patterns use `tr` for the tall stitch and never mention `sc`.
pub fn guess_terms(text: &str) -> Terms {
    let (mut sc, mut tr) = (0, 0);
    for t in tokens(text) {
        if let Tok::Word(w) = t {
            sc += usize::from(w.starts_with("sc") || w == "blsc");
            tr += usize::from(matches!(w.as_str(), "tr" | "mtr" | "trs"));
        }
    }
    if tr > 3 && sc == 0 { Terms::Uk } else { Terms::Us }
}

/// Rows that carry only a number, such as `12  A  21B, 1F, 17B`. The next number has to follow on,
/// which keeps page numbers and wrapped lines out.
fn bare_header(line: &str, last: Option<usize>) -> Option<Head> {
    let t = line.trim();
    let n = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 || n > 4 {
        return None;
    }
    let row: usize = t[..n].parse().ok()?;
    let rest = &t[n..];
    if !rest.starts_with([' ', '\u{a0}', '\t', '.', ':', ')', '|']) {
        return None;
    }
    let fits = match last {
        None => (1..=6).contains(&row),
        Some(l) => row > l && row <= l + 3,
    };
    if !fits {
        return None;
    }
    let rest = rest.trim_start_matches([' ', '\u{a0}', '\t', '.', ':', ')', '|']);
    let counts = |s: &str| s.starts_with(['(', '[', '{', '*']) || s.starts_with(|c: char| c.is_ascii_digit());
    if counts(rest) {
        return Some(Head { from: row, to: row, colour: None, body: rest.into() });
    }
    // One or two words of colour, then the first count.
    let at = rest.find(|c: char| c.is_ascii_digit() || "([{*".contains(c))?;
    let colour = rest[..at].trim().trim_end_matches([':', '-', '–', '|']).trim();
    let plain = !colour.is_empty() && colour.len() <= 24 && colour.split_whitespace().count() <= 2 && colour.chars().all(|c| c.is_alphabetic() || c == ' ');
    plain.then(|| Head { from: row, to: row, colour: clean_colour(colour), body: rest[at..].into() })
}

/// Yarn colours the text spells out, such as `Color A is gray; Color B is white.`
fn stated_colours(text: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for part in text.split(['\n', ';', ',', '.']) {
        let l = part.trim().to_lowercase();
        let Some(rest) = ["color ", "colour ", "yarn "].iter().find_map(|p| l.strip_prefix(p)) else { continue };
        let Some((short, name)) = [" is ", " = ", ": ", " - ", " – "].iter().find_map(|s| rest.split_once(s)) else { continue };
        let (short, name) = (short.trim(), name.trim());
        if short.len() <= 3 && !name.is_empty() && name.split_whitespace().count() <= 3 && crate::yarn::named(name).is_some() {
            out.entry(short.to_string()).or_insert(name.to_string());
        }
    }
    out
}

fn find_rows(text: &str, o: ReadOptions, key: &Key, bare: bool) -> Vec<Head> {
    let mut heads: Vec<Head> = vec![];
    let stitch = |w: &str| stitch_word(w, o.terms).or_else(|| key.get(w).copied()).is_some();
    for line in text.lines() {
        let t = line.trim();
        // Page footers can fall in the middle of a row.
        if t.is_empty() || t.starts_with(['\u{a9}', '\u{ae}']) || t.to_lowercase().starts_with("copyright") {
            continue;
        }
        let found = if bare {
            bare_header(t, heads.last().map(|h| h.from)).filter(|h| tokens(&h.body).iter().any(|k| matches!(k, Tok::Word(w) if stitch(w))))
        } else {
            header(t)
        };
        if let Some(h) = found {
            heads.push(h);
        } else if !heads.is_empty() {
            let toks = tokens(t);
            let has_stitch = toks.iter().any(|k| matches!(k, Tok::Word(w) if stitch(w)));
            let body = heads.last().unwrap().body.trim_end();
            let unfinished = body.ends_with([',', '[', '(', '*', 'x']) || body.is_empty();
            let prev = tokens(body).pop();
            let split_pair = match (&prev, toks.first()) {
                (Some(Tok::Word(w)), Some(Tok::Num(_))) => stitch(w),
                (Some(Tok::Num(_)), Some(Tok::Word(w))) => stitch(w),
                _ => false,
            };
            // Wrapped lines belong to the row above; page numbers and footers do not. A bare row
            // that ended in a full stop is complete, whatever the next page says.
            let done = bare && body.ends_with('.');
            if !done && ((has_stitch && toks.len() > 1) || (unfinished && toks.len() < 6) || split_pair) {
                let h = heads.last_mut().unwrap();
                h.body.push(' ');
                h.body.push_str(t);
            }
        }
    }
    heads
}

type Rows = std::collections::BTreeMap<usize, (Vec<Item>, Option<String>)>;

fn understand(heads: &[Head], o: ReadOptions, key: &Key, issues: &mut Vec<Issue>, unknown: &mut Vec<(usize, String)>) -> Rows {
    let mut rows = Rows::new();
    for h in heads {
        let toks = tokens(&h.body);
        let mut rd = Reader { key, t: &toks, i: 0, terms: o.terms, unknown: vec![] };
        let items = rd.list(None);
        if items.is_empty() {
            continue; // prose that merely starts with "Row 3"
        }
        unknown.extend(rd.unknown.into_iter().map(|w| (h.from, w)));
        for n in h.from..=h.to.min(h.from + 400) {
            if rows.contains_key(&n) {
                issues.push(Issue { severity: Severity::Warning, row: Some(n), text: "This row appears twice. The first version was kept.".into() });
            } else {
                rows.insert(n, (items.clone(), h.colour.clone()));
            }
        }
    }
    rows
}

/// Stitch totals the text mentions: "234 stitches", or one less than a starting chain.
pub(crate) fn stated_widths(text: &str) -> Vec<usize> {
    let toks = tokens(text);
    let mut out = vec![];
    for w in toks.windows(2) {
        match w {
            [Tok::Num(n), Tok::Word(s)] if matches!(s.as_str(), "stitches" | "sts" | "st") => out.push(*n),
            [Tok::Word(s), Tok::Num(n)] if matches!(s.as_str(), "chain" | "ch") => out.push(n.saturating_sub(1)),
            _ => {}
        }
    }
    out
}

pub fn read(text: &str, name: &str, o: ReadOptions) -> Import {
    let key = legend(text, o.terms);
    let mut issues = vec![];
    let mut unknown: Vec<(usize, String)> = vec![];
    let mut rows = understand(&find_rows(text, o, &key, false), o, &key, &mut issues, &mut unknown);
    let (mut other, mut other_unknown) = (vec![], vec![]);
    let numbered = understand(&find_rows(text, o, &key, true), o, &key, &mut other, &mut other_unknown);
    if numbered.len() > rows.len().max(2) {
        (rows, issues, unknown) = (numbered, other, other_unknown);
    }
    let rows_found = rows.len();
    if rows.is_empty() {
        issues.push(Issue {
            severity: Severity::Error,
            row: None,
            text: "No written rows found. Each row should start like \"Row 5:\" followed by stitches such as \"3 sc, 1 dc\".".into(),
        });
        return Import { pattern: None, issues, rows_found };
    }

    // The most common stitch count is the true width.
    let mut tally: std::collections::HashMap<usize, usize> = Default::default();
    for (items, _) in rows.values() {
        let mut v = vec![];
        if flatten(items, None, &mut v, 0) && !v.is_empty() {
            *tally.entry(v.len()).or_default() += 1;
        }
    }
    let Some(width) = tally.iter().max_by_key(|(w, n)| (**n, **w)).map(|(w, _)| *w).filter(|w| (3..=600).contains(w)) else {
        issues.push(Issue { severity: Severity::Error, row: None, text: "Could not work out how many stitches each row has.".into() });
        return Import { pattern: None, issues, rows_found };
    };

    // Many designers leave out the plain stitches at both edges and say so once at the top. A tall
    // stitch at the very edge of several rows gives that away, since none can be worked there.
    let at_edge = rows
        .values()
        .filter(|(items, _)| {
            let mut v = vec![];
            flatten(items, Some(width), &mut v, 0);
            v.len() == width && (v[0] || v[width - 1])
        })
        .count();
    let mut edge = 0;
    if at_edge > 2 && at_edge * 20 > rows.len() {
        let stated = stated_widths(text).into_iter().filter(|w| *w > width && *w <= width + 12 && (*w - width) % 2 == 0).min();
        edge = stated.map_or(1, |w| (w - width) / 2);
        issues.push(Issue {
            severity: Severity::Warning,
            row: None,
            text: format!("The rows leave out the edge stitches, so {edge} plain sc {} added at each side. That makes {} stitches.", if edge == 1 { "was" } else { "were" }, width + 2 * edge),
        });
    }
    let (first, last) = (*rows.keys().next().unwrap(), *rows.keys().last().unwrap());
    if last > 1000 {
        issues.push(Issue { severity: Severity::Error, row: Some(last), text: "Row numbers go past 1000, which looks like a misread.".into() });
        return Import { pattern: None, issues, rows_found };
    }
    let mut names: Vec<String> = vec![];
    let mut out: Vec<Row> = vec![];
    for n in 1..=last {
        let mut dc = vec![];
        let mut colour = None;
        match rows.get(&n) {
            Some((items, c)) => {
                flatten(items, Some(width), &mut dc, 0);
                colour = c.clone();
                if dc.len() != width {
                    issues.push(Issue {
                        severity: Severity::Error,
                        row: Some(n),
                        text: format!("Adds up to {} stitches, but most rows have {width}.", dc.len()),
                    });
                    dc.resize(width, false);
                }
            }
            None => {
                dc = vec![false; width];
                if n >= first {
                    issues.push(Issue { severity: Severity::Error, row: Some(n), text: "Missing from the text.".into() });
                }
            }
        }
        if edge > 0 {
            let plain = vec![false; edge];
            dc = [&plain[..], &dc, &plain].concat();
        }
        if o.starts_right {
            dc.reverse();
        }
        let yarn = match colour {
            Some(c) => names.iter().position(|x| x.eq_ignore_ascii_case(&c)).unwrap_or_else(|| {
                names.push(c);
                names.len() - 1
            }),
            None => usize::MAX,
        };
        out.push(Row { yarn: yarn.min(255) as u8, dc });
    }
    if first > 1 {
        issues.push(Issue {
            severity: Severity::Warning,
            row: None,
            text: format!("The text starts at row {first}. Rows 1 to {} were filled with plain sc.", first - 1),
        });
    }

    let mut yarns = default_yarns();
    let said = stated_colours(text);
    if names.len() >= 2 && names.len() <= 24 {
        yarns = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let spare = crate::yarn::shelf().nth([20, 1, 7, 23, 10, 17, 25, 13][i % 8]).unwrap().rgb;
                match said.get(&n.to_lowercase()) {
                    Some(c) => Yarn::new(&format!("{n} ({c})"), crate::yarn::named(c).unwrap_or(spare)),
                    None => Yarn::new(n, crate::yarn::named(n).unwrap_or(spare)),
                }
            })
            .collect();
        for r in 0..out.len() {
            if out[r].yarn == 255 {
                out[r].yarn = if r >= 2 { out[r - 2].yarn } else { (r % 2) as u8 };
            }
        }
    } else {
        out.iter_mut().enumerate().for_each(|(r, row)| row.yarn = (r % 2) as u8);
    }

    let weight = YarnWeight::Medium;
    let mut pattern = Pattern {
        id: new_id(),
        name: name.into(),
        theme: "Imported".into(),
        kind: Kind::Custom,
        source: Source::Imported,
        created: now(),
        width: width + 2 * edge,
        rows: out,
        yarns,
        weight,
        gauge: weight.gauge(),
        reversible: false,
        notes: String::new(),
    };
    let mut by_row: std::collections::BTreeMap<usize, usize> = Default::default();
    for (r, _, _) in pattern.problems() {
        *by_row.entry(r + 1).or_default() += 1;
    }
    for (r, n) in by_row {
        issues.push(Issue {
            severity: Severity::Error,
            row: Some(r),
            text: format!("{n} dc cannot be worked here (above another dc, in the first two rows, or in an edge stitch)."),
        });
    }
    let mut seen = std::collections::HashSet::new();
    for (row, w) in unknown {
        if seen.insert(w.clone()) && seen.len() <= 8 {
            issues.push(Issue { severity: Severity::Warning, row: Some(row), text: format!("Ignored the word \"{w}\".") });
        }
    }
    issues.sort_by_key(|i| (i.severity != Severity::Error, i.row));
    pattern.repair();
    Import { pattern: Some(pattern), issues, rows_found }
}

#[cfg(test)]
mod tests {
    use super::*;
    const US: ReadOptions = ReadOptions { starts_right: false, terms: Terms::Us };

    /// What a maker would notice: each row's yarn and stitches. Yarn numbering may differ.
    fn worked(p: &Pattern, rows: usize) -> Vec<(Yarn, Vec<bool>)> {
        (0..rows).map(|r| (p.row_yarn(r).clone(), p.rows[r].dc.clone())).collect()
    }

    fn row(text: &str) -> Vec<bool> {
        // Pad with rows so the width is known and the row under test is number 3.
        let imp = read(&format!("Row 1: sc 12\nRow 2: sc 12\nRow 3: {text}\nRow 4: sc 12"), "t", US);
        assert!(!imp.issues.iter().any(|i| i.severity == Severity::Error), "{text}: {:?}", imp.issues);
        imp.pattern.unwrap().rows[2].dc.clone()
    }

    #[test]
    fn numbered_rows_with_a_key_and_no_edge_stitches() {
        // Invented rows in a style several designers use.
        let text = "4  Extras\nWith color B chain 15, turn. Color A is gray; Color B is white.\nYou should have 14 stitches total.\nF = FLODC2D\nB = BLOSC\n\
            THE PATTERN\n3  B  2F, 1B, (1F, 1B) x 2, 3F.\n4  A  4B, 1F, \n5B.\n\u{a9} Someone\n5\n5  B  2F, 3B, 5F.\n6  A  2B, 1F, 7B.\n7  B  2F, 1B,\n7F.\n";
        let imp = read(text, "t", ReadOptions { starts_right: true, terms: Terms::Us });
        assert!(!imp.issues.iter().any(|i| i.severity == Severity::Error), "{:?}", imp.issues);
        let p = imp.pattern.unwrap();
        assert_eq!((imp.rows_found, p.width, p.height()), (5, 14, 7));
        let row = |r: usize| p.rows[r].dc.iter().rev().map(|d| if *d { 'x' } else { '.' }).collect::<String>();
        assert_eq!(row(2), "..xx.x.x.xxx..");
        assert_eq!(row(3), "......x.......");
        assert_ne!(p.row_yarn(2).name, p.row_yarn(3).name);
        assert_eq!(p.row_yarn(2).name, "B (white)");
        assert!(p.row_yarn(2).rgb[0] > p.row_yarn(3).rgb[0]);
    }

    #[test]
    fn keys_are_found_but_sentences_are_not() {
        let k = legend("\u{2022} F = FLODC2D\nB: back loop only single crochet\nX - mosaic dc\nHook: 5 mm\nNote: sc is the only stitch here", Terms::Us);
        assert_eq!((k.get("f"), k.get("b"), k.get("x"), k.get("hook")), (Some(&true), Some(&false), Some(&true), None));
    }

    #[test]
    fn reads_many_house_styles() {
        let want: Vec<bool> = "...x.x.x.x..".chars().map(|c| c == 'x').collect();
        for t in [
            "sc 3, dc 1, sc 1, dc 1, sc 1, dc 1, sc 1, dc 1, sc 2",
            "3 sc, 1 dc, 1 sc, 1 dc, 1 sc, 1 dc, 1 sc, 1 dc, 2 sc. (12 sts)",
            "3sc, [dc, sc] x 4, sc",
            "(sc) x 3, (mdc) x 1, (sc) x 1, (mdc) x 1, (sc) x 1, (mdc) x 1, (sc) x 1, (mdc) x 1, (sc) x 2",
            "sc in next 3 sts, *dc 1, sc 1* repeat 4 times, sc 1",
            "3 sc, *1 dc, 1 sc; rep from * 3 more times, 1 sc",
            "sc 3, (1 dc in flo, 1 sc in blo) 4 times, sc 1 [12]",
            "sc 3, *dc 1, sc 1; repeat from * to last st, sc 1",
            "SC 3, DC, SC, DC, SC, DC, SC, DC, SC in each st across",
        ] {
            assert_eq!(row(t), want, "{t}");
        }
    }

    #[test]
    fn round_trips_every_style_of_output() {
        let d = crate::library::design("diamonds");
        let p = d.pattern(Kind::Pillow);
        for left in [false, true] {
            for terms in [Terms::Us, Terms::Uk] {
                let text = full_text(&p, left, terms);
                assert_eq!(guess_terms(&text), terms);
                let imp = read(&text, "back", ReadOptions { starts_right: !left, terms });
                assert_eq!(imp.issues, vec![], "left {left} {terms:?}");
                let q = imp.pattern.unwrap();
                assert_eq!(worked(&q, p.height()), worked(&p, p.height()));
            }
        }
    }

    #[test]
    fn reversible_text_reads_back_to_the_same_chart() {
        let mut p = crate::library::design("chevron").pattern(Kind::Square);
        p.reversible = true;
        let imp = read(&full_text(&p, true, Terms::Us), "back", US);
        let q = imp.pattern.unwrap();
        assert_eq!(worked(&q, p.height()), worked(&p, p.height()));
    }

    #[test]
    fn joins_wrapped_lines_and_ignores_footers() {
        let imp = read(
            "My Blanket\nRow 1 (Navy): sc 8\nRow 2 (White): sc 8\nRow 3 (Navy): sc 3, dc 1,\nsc 4\nPage 2 of 9\nwww.example.com\nRow 4 (White): 2 sc, 1 dc, 5 sc",
            "t",
            US,
        );
        let p = imp.pattern.unwrap();
        assert!(imp.issues.iter().all(|i| i.severity != Severity::Error), "{:?}", imp.issues);
        assert_eq!(p.width, 8);
        assert!(p.dc(2, 3) && p.dc(3, 2));
        assert_eq!(p.yarns[0].name, "Navy");
        assert_eq!(p.rows[3].yarn, 1);
    }

    #[test]
    fn reports_bad_rows_by_number() {
        let imp = read("Row 1: sc 8\nRow 2: sc 8\nRow 3: sc 7\nRow 5: sc 4, dc 1, sc 3\nRow 6: sc 4, dc 1, sc 3", "t", US);
        let at: Vec<_> = imp.issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.row).collect();
        assert_eq!(at, [Some(3), Some(4), Some(6)]);
        assert!(imp.pattern.unwrap().problems().is_empty());
    }

    #[test]
    fn row_ranges_and_junk() {
        let imp = read("R1-2: sc in each st across (9)\nR3: 4 sc, dc, 4 sc", "t", US);
        assert_eq!(imp.pattern.unwrap().height(), 3);
        for junk in ["", "hello", "Row", "Row 5:", "Row 99999: sc", "Row 1: sc 999999999999999999999999", "Row 1: ((((((", "Row 3: *", "R1: x x x é–×"] {
            read(junk, "t", US);
        }
    }
}
