//! Lessons with animated diagrams and a stitch-by-stitch simulator.
use super::theme::{heading_family, pal};
use super::widgets::*;
use super::App;
use crate::library::design;
use crate::pattern::{Kind, Pattern, Stitch, default_yarns};
use crate::written::{row_text, where_to};
use eframe::egui::{self, RichText, Ui};

#[derive(Clone, Copy)]
enum Show {
    Nothing,
    Low,
    Tall,
    Build,
}

struct Lesson {
    title: &'static str,
    show: Show,
    steps: &'static [&'static str],
    search: &'static str,
}

const LESSONS: &[Lesson] = &[
    Lesson {
        title: "How overlay mosaic works",
        show: Show::Build,
        steps: &[
            "Each row uses one yarn. The next row uses the other. On its own that makes plain stripes.",
            "The picture appears when a tall stitch hangs down over the row before it and hides that row's color.",
            "You only need two stitches: single crochet and double crochet.",
            "You always work from the same side. Cut the yarn at the end of each row, then start the next row back at the same edge.",
            "Press Play to watch a small square grow. Notice how the color of each row changes only where a tall stitch lands.",
        ],
        search: "overlay mosaic crochet for beginners",
    },
    Lesson {
        title: "Chain and first two rows",
        show: Show::Nothing,
        steps: &[
            "Chain one more than the number of stitches in the pattern. Mosaica shows this number as Start chain.",
            "Row 1: with the first yarn, single crochet in the second chain from the hook and in every chain across. Cut the yarn, leaving a tail of about 6 in (15 cm).",
            "Do not turn. Go back to the edge where row 1 began.",
            "Row 2: join the second yarn there with a single crochet. Work single crochet in the back loop of every stitch, except the first and last.",
            "Work the first and last stitch of every row through both loops. They hold the tails and keep the edge firm.",
        ],
        search: "mosaic crochet foundation row and joining yarn",
    },
    Lesson {
        title: "Single crochet in the back loop",
        show: Show::Low,
        steps: &[
            "Look at the top of the row below. Each stitch has two strands: the front loop near you and the back loop behind it.",
            "Put the hook under the back loop only.",
            "Yarn over, pull up a loop, yarn over, and pull through both loops on the hook.",
            "The front loop stays free. A mosaic stitch will use it two rows later, so never work through both loops in the middle of a row.",
        ],
        search: "single crochet back loop only",
    },
    Lesson {
        title: "Mosaic double crochet",
        show: Show::Tall,
        steps: &[
            "An X on the chart means a mosaic double crochet.",
            "Yarn over first. Then find the free front loop directly below, two rows down. It is the same color as the yarn in your hand.",
            "Put the hook up through that front loop, yarn over, and pull up a long loop level with your row.",
            "Yarn over and pull through two loops, twice.",
            "Skip the stitch behind it in the row below. The double crochet has taken its place.",
            "If the fabric puckers, pull that first loop up taller.",
        ],
        search: "overlay mosaic double crochet front loop two rows below",
    },
    Lesson {
        title: "Reading the chart",
        show: Show::Nothing,
        steps: &[
            "Start at the bottom row and work up. The color chips beside the chart show which yarn each row uses.",
            "Right-handers read each row from right to left. Left-handers read from left to right. Choose your hand in Settings and everything follows it.",
            "A plain square is a single crochet in the back loop. An X is a mosaic double crochet.",
            "An X never sits directly above another X. The lower one would be covering the loop you need. Mosaica keeps every chart workable for you.",
            "The chart shows how the finished fabric looks, so compare your work with it as you go.",
        ],
        search: "how to read a mosaic crochet chart",
    },
    Lesson {
        title: "Changing colors",
        show: Show::Nothing,
        steps: &[
            "Color changes happen only at the edge, when a new row starts.",
            "To join, put a slip knot on the hook and work a single crochet into the first stitch.",
            "Many patterns alternate two yarns throughout. Others switch to a new pair part-way up. The row list always names the yarn.",
            "In Chart mode, right-click any stitch to leave a reminder there, such as where to add an extra color.",
        ],
        search: "mosaic crochet joining new color standing single crochet",
    },
    Lesson {
        title: "Finishing and borders",
        show: Show::Nothing,
        steps: &[
            "Every row leaves a tail at each edge. Knot neighboring tails in pairs so nothing can slip.",
            "The easy finish is an envelope border: work one border on the front and one on the back, tuck the tails between them, and crochet the two together.",
            "Another choice is to trim the tails evenly and keep them as a fringe.",
            "Wash and block the piece following the yarn label. Mosaic stitches settle and the picture sharpens.",
        ],
        search: "double envelope border mosaic crochet",
    },
    Lesson {
        title: "Reversible version",
        show: Show::Nothing,
        steps: &[
            "Regular overlay mosaic has a striped back. The reversible version shows the design there too, and uses more yarn.",
            "Wherever a single crochet sits on top of a mosaic double crochet, work an anchored double crochet instead.",
            "Anchored double crochet: go into the back loop of the stitch, then the back loop two rows below, pull up a loop, and finish like a double crochet. From the front it looks like a single crochet.",
            "Two closing rows finish the back. The last one is all anchored single crochet.",
            "Tick Reversible version on any pattern. The written rows, chart rows and yarn estimate all update.",
        ],
        search: "reversible overlay mosaic crochet anchored double crochet",
    },
];

pub struct State {
    pub lesson: usize,
    playing: bool,
    /// Stitches worked in the simulator.
    made: f32,
    sample: Pattern,
}
impl Default for State {
    fn default() -> Self {
        let mut sample = design("diamonds").pattern(Kind::Square);
        // A small corner is enough to see the technique.
        sample.width = 19;
        sample.rows.truncate(20);
        for r in &mut sample.rows {
            *r = crate::pattern::Row { yarn: r.yarn, dc: r.dc[11..30].to_vec() };
        }
        sample.repair();
        sample.yarns = default_yarns();
        Self { lesson: 0, playing: false, made: 0.0, sample }
    }
}
impl State {
    pub fn lessons() -> usize {
        LESSONS.len()
    }
    pub fn show_built(&mut self, part: f32) {
        self.made = (self.sample.width * self.sample.height()) as f32 * part;
    }
}

impl App {
    pub fn learn_page(&mut self, ui: &mut Ui) {
        ui.heading("Learn overlay mosaic");
        ui.add_space(4.0);
        let c = pal(ui);
        side_panel(ui, "lessons", false, 262.0, |ui| {
            for (i, l) in LESSONS.iter().enumerate() {
                let b = egui::Button::selectable(self.learn.lesson == i, l.title).min_size(egui::vec2(ui.available_width(), 34.0));
                if ui.add(b).clicked() {
                    self.learn.lesson = i;
                }
            }
            let b = egui::Button::selectable(self.learn.lesson == LESSONS.len(), "Stitch names").min_size(egui::vec2(ui.available_width(), 34.0));
            if ui.add(b).clicked() {
                self.learn.lesson = LESSONS.len();
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(640.0));
                let Some(l) = LESSONS.get(self.learn.lesson) else {
                    self.stitch_names(ui);
                    return;
                };
                ui.label(RichText::new(l.title).size(21.0).family(heading_family()));
                ui.add_space(4.0);
                match l.show {
                    Show::Nothing => {}
                    Show::Low | Show::Tall => {
                        let t = (ui.input(|i| i.time) / 5.0).fract() as f32;
                        let y = default_yarns();
                        stitch_diagram(ui, matches!(l.show, Show::Tall), t, [214, 104, 40], y[1].rgb);
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                    }
                    Show::Build => self.simulator(ui),
                }
                ui.add_space(8.0);
                for (n, s) in l.steps.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.add_sized([26.0, 22.0], egui::Label::new(RichText::new(format!("{}", n + 1)).color(c.accent).size(17.0).family(heading_family())));
                        ui.add(egui::Label::new(*s).wrap());
                    });
                }
                ui.add_space(10.0);
                let q = l.search.replace(' ', "+");
                ui.hyperlink_to("Find a video of this on YouTube", format!("https://www.youtube.com/results?search_query={q}"));
            });
        });
    }

    fn simulator(&mut self, ui: &mut Ui) {
        let left = self.settings.left_handed;
        let terms = self.settings.terms;
        let s = &mut self.learn;
        let total = s.sample.width * s.sample.height();
        if s.playing {
            s.made += ui.input(|i| i.stable_dt).min(0.1) * 24.0;
            if s.made as usize >= total {
                s.made = total as f32;
                s.playing = false;
            }
            ui.ctx().request_repaint();
        }
        let n = s.made as usize;
        let (row, st) = if n >= total { (s.sample.height() - 1, s.sample.width) } else { (n / s.sample.width, n % s.sample.width) };
        fabric_so_far(ui, &s.sample, row, st, left, 330.0);
        ui.horizontal(|ui| {
            if primary(ui, if s.playing { "Pause" } else { "Play" }).clicked() {
                if !s.playing && n >= total {
                    s.made = 0.0;
                }
                s.playing = !s.playing;
            }
            if ui.button("One stitch").clicked() {
                s.playing = false;
                s.made = (n + 1).min(total) as f32;
            }
            if ui.button("One row").clicked() {
                s.playing = false;
                s.made = ((n / s.sample.width + 1) * s.sample.width).min(total) as f32;
            }
            if ui.button("Start over").clicked() {
                s.playing = false;
                s.made = 0.0;
            }
        });
        ui.label(RichText::new(format!("Row {} ({}): {}", row + 1, s.sample.row_yarn(row).name, row_text(&s.sample, row, left, terms))).weak());
    }

    fn stitch_names(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Stitch names").size(21.0).family(heading_family()));
        ui.label(RichText::new("US and UK patterns use the same words for different stitches. Choose yours in Settings.").weak());
        ui.add_space(6.0);
        use crate::written::Terms::{Uk, Us};
        egui::Grid::new("names").num_columns(3).striped(true).spacing([22.0, 10.0]).show(ui, |ui| {
            for h in ["US", "UK", "Where the hook goes"] {
                ui.label(title(h));
            }
            ui.end_row();
            for s in [Stitch::Sc, Stitch::Dc, Stitch::AnchDc, Stitch::AnchSc] {
                ui.label(format!("{}: {}", Us.short(s), Us.long(s)));
                ui.label(format!("{}: {}", Uk.short(s), Uk.long(s)));
                ui.add(egui::Label::new(where_to(s)).wrap());
                ui.end_row();
            }
        });
        ui.add_space(10.0);
        for (a, b) in [
            ("BLO", "back loop only"),
            ("FLO", "front loop only"),
            ("ch", "chain"),
            ("st, sts", "stitch, stitches"),
            ("yo", "yarn over"),
            ("RS", "right side, the side facing you throughout"),
            ("[ ] x 4", "work the stitches in the brackets 4 times"),
        ] {
            ui.horizontal(|ui| {
                ui.add_sized([80.0, 20.0], egui::Label::new(RichText::new(a).family(heading_family())));
                ui.label(b);
            });
        }
    }
}
