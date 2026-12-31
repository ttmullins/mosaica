//! Reading text out of pattern PDFs, and writing printable ones.
use crate::pattern::{Pattern, Rgb};
use crate::written::{Terms, full_text};
use std::fmt::Write;

/// Text of a PDF. Scanned or picture-only files have none, which gets its own message.
pub fn text_of(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not open that file: {e}"))?;
    text_of_bytes(&bytes)
}

pub fn text_of_bytes(bytes: &[u8]) -> Result<String, String> {
    // The extractor can panic on malformed files, and those come from anywhere.
    let got = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes));
    let text = match got {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => return Err(format!("Could not read that PDF: {e}")),
        Err(_) => return Err("That PDF is damaged or uses a format Mosaica cannot read.".into()),
    };
    if text.chars().filter(|c| c.is_alphanumeric()).count() < 40 {
        return Err("This PDF contains pictures instead of text, so its rows cannot be read. If it shows a chart, take a screenshot of the chart and use Create from image, or paste the written rows here.".into());
    }
    Ok(text)
}

/// The text of a PDF, and the chart it draws when it has no written rows that make sense.
pub fn import(bytes: &[u8], name: &str, o: crate::written::ReadOptions) -> (Result<String, String>, Option<crate::written::Import>) {
    use crate::written::{Severity, read};
    let text = text_of_bytes(bytes);
    let t = text.as_deref().unwrap_or("");
    let written = read(t, name, o);
    let bad = written.issues.iter().filter(|i| i.severity == Severity::Error).count();
    // Row numbers beside a chart can look like written rows, but they never add up.
    let chart = if written.pattern.is_some() && bad * 2 < written.rows_found { None } else { crate::chartpdf::read(bytes, t, name) };
    (text, chart)
}

const W: f32 = 612.0;
const H: f32 = 792.0;
const M: f32 = 48.0;

/// Helvetica advance widths for ASCII 32..=126, in thousandths of an em.
const ADV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278,
    278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
    667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556,
    556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn text_width(s: &str, size: f32) -> f32 {
    s.chars().map(|c| ADV.get((c as usize).wrapping_sub(32)).copied().unwrap_or(556) as f32).sum::<f32>() * size / 1000.0
}

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            // Latin-1 range is shared with WinAnsi.
            '\u{a1}'..='\u{ff}' => {
                let _ = write!(out, "\\{:03o}", c as u32);
            }
            _ => out.push('?'),
        }
    }
    out
}

struct Doc {
    pages: Vec<String>,
}
impl Doc {
    fn page(&mut self) -> &mut String {
        self.pages.push(String::new());
        self.pages.last_mut().unwrap()
    }
    fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, s: &str) {
        let f = if bold { "F2" } else { "F1" };
        let _ = writeln!(self.pages.last_mut().unwrap(), "BT /{f} {size} Tf 0.12 0.14 0.16 rg {x:.1} {y:.1} Td ({}) Tj ET", escape(s));
    }
    fn finish(self) -> Vec<u8> {
        let n = self.pages.len();
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            format!(
                "<< /Type /Pages /Count {n} /Kids [{}] >>",
                (0..n).map(|i| format!("{} 0 R", 5 + i * 2)).collect::<Vec<_>>().join(" ")
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into(),
        ];
        for (i, body) in self.pages.iter().enumerate() {
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                6 + i * 2
            ));
            objs.push(format!("<< /Length {} >>\nstream\n{body}endstream", body.len()));
        }
        let mut out = String::from("%PDF-1.4\n");
        let mut at = vec![];
        for (i, o) in objs.iter().enumerate() {
            at.push(out.len());
            let _ = write!(out, "{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let xref = out.len();
        let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
        for a in at {
            let _ = write!(out, "{a:010} 00000 n \n");
        }
        let _ = write!(out, "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
        out.into_bytes()
    }
}

fn fill(c: Rgb) -> String {
    format!("{:.3} {:.3} {:.3} rg", c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0)
}

/// Colour that stays visible on top of a yarn colour.
pub fn ink_on(c: Rgb) -> Rgb {
    if crate::yarn::oklab(c)[0] > 0.62 { [30, 34, 40] } else { [250, 250, 247] }
}

/// Printable pattern: cover, chart pages, then written rows.
pub fn export(p: &Pattern, left_handed: bool, terms: Terms) -> Vec<u8> {
    let mut d = Doc { pages: vec![] };

    // Cover with a picture of the finished piece.
    d.page();
    d.text(M, H - 70.0, 24.0, true, &p.name);
    let (w_in, h_in) = p.size_in();
    let stretch = (h_in / p.height() as f32) / (w_in / p.width as f32);
    let cell = ((W - 2.0 * M) / p.width as f32).min(520.0 / (p.height() as f32 * stretch));
    let left = (W - cell * p.width as f32) / 2.0;
    cells(&mut d, p, 0..p.width, 0..p.height(), left, 130.0, cell, cell * stretch);
    d.text(M, 96.0, 10.0, false, &format!("{} stitches x {} rows, about {w_in:.0} x {h_in:.0} in", p.width, p.height()));
    d.text(M, 80.0, 10.0, false, "Overlay mosaic crochet pattern made with Mosaica");

    // Chart tiles, reading bottom to top.
    let (cols, rows) = (50usize, 62usize);
    let size = 10.0;
    for r0 in (0..p.height()).step_by(rows) {
        // Tiles follow working order: the first page holds the stitches worked first.
        for part in 0..p.width.div_ceil(cols) {
            let (c0, c1) = if left_handed {
                (part * cols, ((part + 1) * cols).min(p.width))
            } else {
                (p.width.saturating_sub((part + 1) * cols), p.width - part * cols)
            };
            let r1 = (r0 + rows).min(p.height());
            d.page();
            let nth = |c: usize| p.column(c, left_handed) + 1;
            let (s0, s1) = (nth(c0).min(nth(c1 - 1)), nth(c0).max(nth(c1 - 1)));
            d.text(M, H - 40.0, 11.0, true, &format!("Chart: rows {}-{r1}, stitches {s0}-{s1}", r0 + 1));
            d.text(M, H - 54.0, 8.0, false, &format!(
                "X = {} in the front loop two rows below. Plain = {} in the back loop. Start each row at the {} edge.",
                terms.short(crate::pattern::Stitch::Dc), terms.short(crate::pattern::Stitch::Sc), if left_handed { "left" } else { "right" }
            ));
            let (x0, y0) = (M + 8.0, 60.0);
            cells(&mut d, p, c0..c1, r0..r1, x0, y0, size, size);
            let (gw, gh) = ((c1 - c0) as f32 * size, (r1 - r0) as f32 * size);
            let page = d.pages.last_mut().unwrap();
            for r in r0..r1 {
                for c in c0..c1 {
                    if p.dc(r, c) {
                        let i = ink_on(p.shown_rgb(r, c));
                        let (x, y) = (x0 + (c - c0) as f32 * size, y0 + (r - r0) as f32 * size);
                        let _ = writeln!(
                            page,
                            "{} 0.9 w {:.1} {:.1} m {:.1} {:.1} l {:.1} {:.1} m {:.1} {:.1} l S",
                            fill(i).replace("rg", "RG"), x + 2.5, y + 2.5, x + 7.5, y + 7.5, x + 2.5, y + 7.5, x + 7.5, y + 2.5
                        );
                    }
                }
            }
            page.push_str("0.55 0.58 0.6 RG 0.25 w\n");
            for c in 0..=(c1 - c0) {
                let heavy = p.column((c0 + c).min(p.width - 1), left_handed) % 10 == if left_handed { 0 } else { 9 };
                let x = x0 + c as f32 * size;
                let _ = writeln!(page, "{} w {x:.1} {y0:.1} m {x:.1} {:.1} l S", if heavy { 0.9 } else { 0.25 }, y0 + gh);
            }
            for r in 0..=(r1 - r0) {
                let y = y0 + r as f32 * size;
                let _ = writeln!(page, "{} w {x0:.1} {y:.1} m {:.1} {y:.1} l S", if (r0 + r).is_multiple_of(10) { 0.9 } else { 0.25 }, x0 + gw);
            }
            for r in r0..r1 {
                let label = (r + 1).to_string();
                let y = y0 + (r - r0) as f32 * size + 2.8;
                d.text(x0 - 3.0 - text_width(&label, 6.0), y, 6.0, false, &label);
            }
            for c in c0..c1 {
                let n = nth(c);
                if n.is_multiple_of(10) || n == 1 {
                    d.text(x0 + (c - c0) as f32 * size + 1.0, y0 - 8.0, 6.0, false, &n.to_string());
                }
            }
        }
    }

    // Written rows.
    let mut y = 0.0;
    for line in full_text(p, left_handed, terms).lines().skip(1) {
        let heading = matches!(line, "Yarn (estimate)" | "How to work");
        let size = if heading { 12.0 } else { 9.5 };
        for piece in wrap(line, size, W - 2.0 * M) {
            if y < 60.0 {
                d.page();
                y = H - 60.0;
            }
            if !piece.is_empty() {
                d.text(M, y, size, heading, &piece);
            }
            y -= size * 1.45;
        }
    }
    d.finish()
}

#[allow(clippy::too_many_arguments)]
fn cells(d: &mut Doc, p: &Pattern, cs: std::ops::Range<usize>, rs: std::ops::Range<usize>, x0: f32, y0: f32, cw: f32, ch: f32) {
    let page = d.pages.last_mut().unwrap();
    for r in rs.clone() {
        let mut c = cs.start;
        while c < cs.end {
            let i = p.shown(r, c);
            let start = c;
            while c < cs.end && p.shown(r, c) == i {
                c += 1;
            }
            let _ = writeln!(
                page,
                "{} {:.2} {:.2} {:.2} {:.2} re f",
                fill(p.yarns[i].rgb),
                x0 + (start - cs.start) as f32 * cw,
                y0 + (r - rs.start) as f32 * ch,
                (c - start) as f32 * cw + 0.1,
                ch + 0.1
            );
        }
    }
}

fn wrap(s: &str, size: f32, width: f32) -> Vec<String> {
    if text_width(s, size) <= width {
        return vec![s.to_string()];
    }
    // Break after commas inside rows so each piece reads cleanly; elsewhere break at spaces.
    let sep = if s.starts_with("Row ") { ", " } else { " " };
    let keep = sep.trim_end();
    let mut out = vec![];
    let mut cur = String::new();
    let parts: Vec<&str> = s.split(sep).collect();
    for (i, part) in parts.iter().enumerate() {
        let piece = if i + 1 < parts.len() { format!("{part}{keep}") } else { part.to_string() };
        let next = if cur.is_empty() { piece.clone() } else { format!("{cur} {piece}") };
        if !cur.is_empty() && text_width(&next, size) > width {
            out.push(std::mem::replace(&mut cur, format!("    {piece}")));
        } else {
            cur = next;
        }
    }
    out.push(cur);
    out
}

/// Plain chart picture, `scale` pixels per stitch, with gridlines when large enough.
pub fn chart_image(p: &Pattern, scale: u32) -> image::RgbImage {
    let (w, h) = (p.width as u32, p.height() as u32);
    image::RgbImage::from_fn(w * scale, h * scale, |px, py| {
        let (x, r) = ((px / scale) as usize, (h - 1 - py / scale) as usize);
        let c = p.shown_rgb(r, x);
        let (fx, fy) = ((px % scale) as i32, (py % scale) as i32);
        let s = scale as i32;
        if s >= 8 {
            if fx == 0 || fy == 0 {
                let k = |v: u8| ((v as u32 * 3 + 128) / 4) as u8;
                return image::Rgb([k(c[0]), k(c[1]), k(c[2])]);
            }
            let inside = fx > s / 4 && fx < s - s / 4 && fy > s / 4 && fy < s - s / 4;
            if p.dc(r, x) && inside && ((fx - fy).abs() <= s / 14 || (fx + fy - s).abs() <= s / 14) {
                return image::Rgb(ink_on(c));
            }
        }
        image::Rgb(c)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Kind;
    use crate::written::{ReadOptions, read};

    #[test]
    fn exported_pdf_reads_back_to_the_same_pattern() {
        for (design, kind, left) in [("chevron", Kind::Square, true), ("fox", Kind::Throw, false)] {
            let mut p = crate::library::design(design).pattern(kind);
            p.name = "Test (one) \\ caf\u{e9}".into();
            let text = text_of_bytes(&export(&p, left, Terms::Us)).unwrap();
            let imp = read(&text, "x", ReadOptions { starts_right: !left, terms: Terms::Us });
            assert_eq!(imp.issues, vec![]);
            let q = imp.pattern.unwrap();
            assert_eq!(q.height(), p.height());
            for r in 0..p.height() {
                assert_eq!((q.row_yarn(r), &q.rows[r].dc), (p.row_yarn(r), &p.rows[r].dc), "row {r}");
            }
        }
    }

    #[test]
    fn bad_pdfs_give_messages_not_crashes() {
        assert!(text_of_bytes(b"not a pdf").is_err());
        assert!(text_of_bytes(b"").is_err());
        let mut broken = export(&crate::library::design("chevron").pattern(Kind::Square), true, Terms::Us);
        broken.truncate(broken.len() / 2);
        let _ = text_of_bytes(&broken);
        let mut d = Doc { pages: vec![] };
        d.page();
        assert!(text_of_bytes(&d.finish()).unwrap_err().contains("pictures"));
    }
}
