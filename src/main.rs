#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;

fn icon() -> egui::IconData {
    const N: usize = 64;
    let mut rgba = Vec::with_capacity(N * N * 4);
    const M: [u8; 16] = [1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 1, 0, 1, 1, 0, 1];
    for y in 0..N {
        for x in 0..N {
            let on = M[(y / 16) * 4 + x / 16] == 1;
            let gap = x % 16 == 15 || y % 16 == 15;
            rgba.extend(match (gap, on) {
                (true, _) => [0, 0, 0, 0],
                (_, true) => [13, 98, 95, 255],
                _ => [232, 161, 43, 255],
            });
        }
    }
    egui::IconData { rgba, width: N as u32, height: N as u32 }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Mosaica")
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([960.0, 620.0])
            .with_drag_and_drop(true)
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_native("Mosaica", options, Box::new(|cc| Ok(Box::new(mosaica::app::App::new(&cc.egui_ctx)))))
}
