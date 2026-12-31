//! What the importer makes of a PDF: `cargo run --release --example pdftext -- FILE.pdf [OUT.png]`
use mosaica::{pdf, written::*};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read(&a[0]).unwrap();
    let t = std::time::Instant::now();
    let (text, chart) = pdf::import(&bytes, "x", ReadOptions { starts_right: true, terms: Terms::Us });
    println!("{} in {:.2}s", if chart.is_some() { "chart" } else { "written rows" }, t.elapsed().as_secs_f32());
    let r = chart.unwrap_or_else(|| {
        let t = text.unwrap();
        read(&t, "x", ReadOptions { starts_right: true, terms: guess_terms(&t) })
    });
    println!("{} rows, {} issues", r.rows_found, r.issues.len());
    for i in r.issues.iter().take(25) {
        println!("{:?} {:?} {}", i.severity, i.row, i.text);
    }
    if let (Some(p), Some(out)) = (r.pattern, a.get(1)) {
        println!("{} x {}, yarns {:?}", p.width, p.height(), p.yarns);
        pdf::chart_image(&p, 4).save(out).unwrap();
        let rows: String = p.rows.iter().map(|r| r.dc.iter().map(|d| if *d { 'x' } else { '.' }).collect::<String>() + "\n").collect();
        std::fs::write(format!("{out}.txt"), rows).unwrap();
    }
}
