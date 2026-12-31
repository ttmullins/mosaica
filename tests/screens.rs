//! Drives the real interface without a window. Set MOSAICA_SHOTS to a folder to keep pictures.
use eframe::egui::{Role, Event, Key, Modifiers, MouseWheelUnit, TouchPhase, vec2};
use egui_kittest::{Harness, kittest::{NodeT, Queryable}};
use mosaica::app::{App, Page};
use mosaica::pattern::Kind;
use mosaica::store::{Look, Store};
use std::path::PathBuf;

fn shot(h: &mut Harness<'_, App>, name: &str) {
    h.run_steps(3);
    if let Some(dir) = std::env::var_os("MOSAICA_SHOTS") {
        h.render().unwrap().save(PathBuf::from(dir).join(format!("ui-{name}.png"))).unwrap();
    }
}

fn click(h: &mut Harness<'_, App>, label: &str) {
    // Several things can share a word ("Chart" is a tab and a fact), so prefer what can be pressed.
    let pressable = |r: Role| matches!(r, Role::Button | Role::RadioButton | Role::Tab | Role::CheckBox | Role::DisclosureTriangle);
    let node = h.get_all_by_label(label).find(|n| pressable(n.accesskit_node().role())).unwrap_or_else(|| panic!("nothing to press called {label}"));
    node.click();
    h.run_steps(3);
}

fn wait_for_chart(h: &mut Harness<'_, App>) {
    // Unoptimized builds can need a good while for the photographic style.
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 90 {
        h.run_steps(1);
        if h.state().create.result.is_some() && !h.state().create.busy() {
            h.run_steps(2);
            if !h.state().create.busy() {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("conversion never finished");
}

fn picture(dir: &std::path::Path) -> PathBuf {
    let p = dir.join("sunset fox.png");
    image::RgbImage::from_fn(400, 440, |x, y| {
        let (u, v) = (x as f32 - 200.0, y as f32 - 230.0);
        let face = v > -60.0 && u.abs() < 130.0 - (v + 60.0) * 0.62 && v < 140.0;
        let ears = v <= -60.0 && v > -150.0 && (u.abs() - 95.0).abs() < (v + 150.0) * 0.42;
        let eyes = (u.abs() - 45.0).hypot(v) < 13.0;
        let cheek = v > 10.0 && u.abs() > 28.0 && face;
        let sun = (u).hypot(v + 20.0) < 190.0;
        image::Rgb(if eyes { [30, 24, 30] } else if cheek { [250, 244, 232] } else if face || ears { [196, 84, 30] } else if sun { [247, 208, 120] } else { [60, 80, 120] })
    })
    .save(&p)
    .unwrap();
    p
}

/// One long session, because every step depends on the last, as it does for a real person.
#[test]
fn a_whole_session() {
    let root = std::env::temp_dir().join(format!("mosaica-ui-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    // Safe: this is the only test in this binary, and it is set before any thread starts.
    unsafe { std::env::set_var("MOSAICA_DIR", &root) };
    let mut h = Harness::builder().with_size(vec2(1320.0, 860.0)).with_max_steps(20).wgpu().build_eframe(|cc| App::new(&cc.egui_ctx));
    h.state_mut().settings.look = Look::Light;
    let ctx = h.ctx.clone();
    h.state().apply_look(&ctx);
    h.run_steps(30);
    shot(&mut h, "library");

    // Search and filter.
    h.state_mut().library.search = "moon".into();
    shot(&mut h, "library-search");
    assert!(h.query_all_by_label("Moon Moth").count() > 0);
    assert!(h.query_all_by_label("Ridge Line").count() == 0);
    h.state_mut().library.search.clear();
    h.run_steps(2);

    // A catalog brings a pattern in while the app is running.
    let shelf = root.join("shared");
    let mut extra = mosaica::library::generate(12, Kind::Pillow);
    extra.name = "From a friend".into();
    mosaica::catalog::publish(&shelf, &extra).unwrap();
    click(&mut h, "Get more patterns");
    shot(&mut h, "catalog-empty");
    h.state_mut().catalog.address = shelf.display().to_string();
    h.run_steps(2);
    click(&mut h, "Add");
    for _ in 0..200 {
        h.run_steps(1);
        if !h.state().catalog.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    shot(&mut h, "catalog");
    assert_eq!(h.state().store.catalog.len(), 1);
    click(&mut h, "Pattern library");
    h.run_steps(20);
    shot(&mut h, "library-catalog");
    click(&mut h, "From a friend");
    shot(&mut h, "detail-catalog");
    click(&mut h, "Get more patterns");
    click(&mut h, "Remove");
    assert!(h.state().store.catalog.is_empty());
    assert!(shelf.join("index.json").exists(), "the shared folder itself is never touched");
    click(&mut h, "Pattern library");

    // Ravelry, played by a pretend server.
    let (base, log) = mosaica::ravelry::pretend::serve();
    let settle = |h: &mut Harness<'_, App>| {
        for _ in 0..400 {
            h.run_steps(2);
            if !h.state().ravelry.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(3);
    };
    h.state_mut().ravelry.site = mosaica::ravelry_account::Site { api: base.clone(), auth: base };
    let downloads = root.join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::write(downloads.join("old.pdf"), "not this one").unwrap();
    h.state_mut().ravelry.downloads = Some(downloads.clone());
    click(&mut h, "Browse Ravelry");
    shot(&mut h, "ravelry-connect");
    h.state_mut().ravelry.user = mosaica::ravelry::pretend::USER.into();
    h.state_mut().ravelry.password = "wrong".into();
    h.run_steps(2);
    click(&mut h, "Connect");
    settle(&mut h);
    assert!(!h.state().ravelry.connected() && !root.join("ravelry-key.json").exists(), "a refused key is not kept");
    shot(&mut h, "ravelry-refused");
    h.state_mut().ravelry.password = mosaica::ravelry::pretend::PASSWORD.into();
    h.run_steps(2);
    click(&mut h, "Connect");
    settle(&mut h);
    settle(&mut h);
    assert!(h.state().ravelry.connected() && h.state().ravelry.password.is_empty());
    shot(&mut h, "ravelry-results");
    assert_eq!(h.state().ravelry.results.as_ref().unwrap().patterns.len(), 12);
    click(&mut h, "Next page");
    settle(&mut h);
    assert_eq!(h.state().ravelry.results.as_ref().unwrap().page, 2);
    let asked = || log.lock().unwrap().iter().rfind(|l| l.contains("search")).unwrap().clone();
    assert!(asked().contains("pa=mosaic&pc=blanket&sort=popularity"), "mosaic blankets come first");
    click(&mut h, "Christmas");
    settle(&mut h);
    click(&mut h, "Free only");
    settle(&mut h);
    assert!(asked().contains("query=Christmas&pa=mosaic&pc=blanket&availability=free&"));
    shot(&mut h, "ravelry-filtered");
    click(&mut h, "Christmas");
    settle(&mut h);
    assert!(!asked().contains("query="));
    click(&mut h, "Test Blanket 2");
    settle(&mut h);
    settle(&mut h);
    shot(&mut h, "ravelry-details");
    click(&mut h, "Next photo");
    settle(&mut h);
    std::thread::sleep(std::time::Duration::from_millis(2100));
    let before = h.state().store.patterns.len();
    click(&mut h, "Get the pattern");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    h.run_steps(3);
    assert_eq!(h.state().page, Page::Ravelry, "older downloads are left alone");
    shot(&mut h, "ravelry-waiting");
    // Something else that lands there is not a pattern, and the wait goes on.
    std::fs::write(downloads.join("letter.pdf"), "%PDF-1.4 nothing").unwrap();
    let wait = |h: &mut Harness<'_, App>| {
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(1100));
            h.run_steps(2);
        }
        settle(h);
    };
    wait(&mut h);
    assert_eq!(h.state().store.patterns.len(), before);
    shot(&mut h, "ravelry-unclear");
    // The person has moved on to another page, and is not pulled away from it.
    click(&mut h, "My projects");
    std::fs::write(downloads.join("fresh.pdf"), mosaica::pdf::export(&mosaica::library::design("trellis").pattern(Kind::Square), false, Default::default())).unwrap();
    wait(&mut h);
    assert_eq!(h.state().page, Page::Projects);
    let got = h.state().store.patterns.last().unwrap().clone();
    assert_eq!((h.state().store.patterns.len(), got.name.as_str()), (before + 1, "Test Blanket 2"));
    assert!(got.notes.contains("Designer 2") && got.notes.contains("test-blanket-2"));
    let first = got.id;

    // Signed in, the PDF comes without a browser.
    click(&mut h, "Browse Ravelry");
    click(&mut h, "Back to results");
    click(&mut h, "Turn on direct downloads");
    h.state_mut().ravelry.client_id = mosaica::ravelry::pretend::CLIENT.into();
    h.state_mut().ravelry.client_secret = mosaica::ravelry::pretend::SECRET.into();
    shot(&mut h, "ravelry-direct");
    click(&mut h, "Sign in with Ravelry");
    let visit = h.state().ravelry.visit.clone().unwrap();
    ureq::get(visit).call().unwrap();
    for _ in 0..200 {
        h.run_steps(1);
        if h.state().ravelry.direct() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(h.state().ravelry.direct() && root.join("ravelry-account.json").exists());
    click(&mut h, "Test Blanket 6");
    settle(&mut h);
    click(&mut h, "Get the pattern");
    settle(&mut h);
    shot(&mut h, "ravelry-choose");
    click(&mut h, "Blanket: 6.pdf");
    settle(&mut h);
    h.run_steps(3);
    assert!(downloads.join("Blanket_ 6.pdf").exists());
    assert_eq!((h.state().page, h.state().store.patterns.len()), (Page::Detail, before + 1), "the same pattern is opened, not saved twice");
    let r = h.state_mut().store.delete_pattern(&first);
    r.unwrap();
    click(&mut h, "Browse Ravelry");
    click(&mut h, "Get the pattern");
    settle(&mut h);
    click(&mut h, "Blanket: 6.pdf");
    settle(&mut h);
    shot(&mut h, "ravelry-imported");
    let got = h.state().store.patterns.last().unwrap().clone();
    assert_eq!((h.state().page, got.name.as_str()), (Page::Detail, "Test Blanket 6"));
    h.state_mut().store.delete_pattern(&got.id).unwrap();
    click(&mut h, "Browse Ravelry");
    click(&mut h, "Back to results");
    click(&mut h, "Disconnect");
    assert!(!h.state().ravelry.connected() && !root.join("ravelry-key.json").exists() && !root.join("ravelry-account.json").exists());
    click(&mut h, "Pattern library");
    click(&mut h, "Blankets");
    shot(&mut h, "library-blankets");
    click(&mut h, "Blankets");

    // Messages from the last few seconds would cover the buttons below.
    while h.query_all_by_label("Close").count() > 0 {
        h.query_all_by_label("Close").next().unwrap().click();
        h.run_steps(3);
    }

    // Every size of an illustration can be opened.
    click(&mut h, "Forest King");
    shot(&mut h, "detail-scene");
    click(&mut h, "Back to library");
    h.state_mut().library.theme = Some("Geometric".into());
    h.run_steps(20);

    // Open a design, recolor, save.
    click(&mut h, "Nested Diamonds");
    assert_eq!(h.state().page, Page::Detail);
    shot(&mut h, "detail-fabric");
    h.state_mut().detail.as_mut().unwrap().p.yarns[0].rgb = [18, 104, 108];
    click(&mut h, "Swap first two");
    assert_eq!(h.state().detail.as_ref().unwrap().p.yarns[1].rgb, [18, 104, 108]);
    click(&mut h, "Change yarns part-way up");
    click(&mut h, "I measured my yarn use");
    h.run_steps(30);
    shot(&mut h, "detail-open");
    click(&mut h, "Chart");
    shot(&mut h, "detail-chart");
    click(&mut h, "Written");
    shot(&mut h, "detail-written");
    click(&mut h, "Save to my patterns");
    h.state_mut().library.theme = None;
    assert_eq!(h.state().store.patterns.len(), 1);
    assert_eq!(Store::open(root.clone()).patterns.len(), 1);

    // Picture to pattern.
    let pic = picture(&root);
    h.state_mut().drop_file(&pic);
    wait_for_chart(&mut h);
    shot(&mut h, "create-fabric");
    assert!(h.state().create.result.as_ref().unwrap().fidelity > 0.95);
    click(&mut h, "Many yarns");
    wait_for_chart(&mut h);
    shot(&mut h, "create-many");
    assert!(h.state().create.result.as_ref().unwrap().pattern.yarns.len() > 2);
    // Set directly, because the style buttons are scrolled out of reach here.
    h.state_mut().create.o.style = mosaica::convert::Style::Photo;
    wait_for_chart(&mut h);
    shot(&mut h, "create-photographic-many");
    assert!(h.state().create.result.as_ref().unwrap().pattern.problems().is_empty());
    assert_eq!(h.state().create.o.yarns, h.state().create.result.as_ref().unwrap().pattern.yarns);
    h.state_mut().create.o.yarns[0].rgb = [1, 2, 3];
    wait_for_chart(&mut h);
    h.state_mut().create.o.style = mosaica::convert::Style::Woodcut;
    wait_for_chart(&mut h);
    assert_eq!(h.state().create.o.yarns[0].rgb, [1, 2, 3], "yarns changed by hand are left alone");
    click(&mut h, "Match picture");
    wait_for_chart(&mut h);
    assert_ne!(h.state().create.o.yarns[0].rgb, [1, 2, 3]);
    click(&mut h, "Two yarns");
    click(&mut h, "Photographic");
    wait_for_chart(&mut h);
    assert_eq!(h.state().create.o.style, mosaica::convert::Style::Photo);
    shot(&mut h, "create-photographic");
    // Real pictures, for looking at: `MOSAICA_PHOTO` names one.
    if let Some(p) = std::env::var_os("MOSAICA_PHOTO") {
        h.state_mut().load_image(std::path::Path::new(&p));
        h.state_mut().create.o.style = mosaica::convert::Style::Photo;
        h.state_mut().create.o.width = 175;
        wait_for_chart(&mut h);
        shot(&mut h, "create-real-two");
        click(&mut h, "Many yarns");
        wait_for_chart(&mut h);
        shot(&mut h, "create-real-many");
        click(&mut h, "Two yarns");
        h.state_mut().load_image(&pic);
        h.state_mut().create.o.width = 121;
    }
    h.state_mut().create.o.style = mosaica::convert::Style::Woodcut;
    click(&mut h, "Many yarns");
    wait_for_chart(&mut h);
    click(&mut h, "Picture and crop");
    shot(&mut h, "create-crop");
    click(&mut h, "Chart");
    shot(&mut h, "create-chart");
    click(&mut h, "Two yarns");
    h.state_mut().create.o.width = 61;
    wait_for_chart(&mut h);
    click(&mut h, "Use this pattern");
    assert_eq!(h.state().page, Page::Detail);
    assert_eq!(h.state().detail.as_ref().unwrap().p.width, 61);
    assert!(h.state().detail.as_ref().unwrap().is_custom());
    assert!(h.state().detail.as_ref().unwrap().p.problems().is_empty());

    // Start and follow it.
    click(&mut h, "Start this project");
    assert_eq!(h.state().page, Page::Follow);
    let id = h.state().follow.as_ref().unwrap().id.clone();
    let at = |h: &Harness<'_, App>| {
        let p = h.state().store.projects.iter().find(|p| p.id == id).unwrap();
        (p.row, p.stitch)
    };
    click(&mut h, "+10");
    click(&mut h, "+1");
    assert_eq!(at(&h), (0, 11));
    click(&mut h, "Row done");
    assert_eq!(at(&h), (1, 0));
    h.key_press(Key::Space);
    h.run_steps(2);
    assert_eq!(at(&h), (1, 61), "space finishes the only group of a plain row");
    h.key_press(Key::Space);
    h.run_steps(2);
    assert_eq!(at(&h), (2, 0));
    h.key_press(Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(at(&h), (1, 61));

    // A scrolling ring only steers when switched on.
    let flick = |h: &mut Harness<'_, App>, y: f32| {
        std::thread::sleep(std::time::Duration::from_millis(150));
        h.event(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, y), phase: TouchPhase::Move, source: eframe::egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
        h.run_steps(2);
    };
    flick(&mut h, -1.0);
    assert_eq!(at(&h), (1, 61));
    h.state_mut().settings.ring = true;
    flick(&mut h, -1.0);
    assert_eq!(at(&h), (2, 0));
    flick(&mut h, 1.0);
    assert_eq!(at(&h), (1, 61));

    // Jump into the picture for a more interesting row.
    let busy = {
        let p = &mut h.state_mut().store.projects[0];
        let r = (20..p.pattern.height()).max_by_key(|r| p.pattern.groups(*r, false).len()).unwrap();
        p.mark_through(r - 1);
        p.count(17);
        p.marks.push(mosaica::project::Mark { row: r, col: 30, note: "Switch to orange".into() });
        p.seconds = 7500.0;
        r
    };
    shot(&mut h, "follow-focus");
    assert_eq!(at(&h).0, busy);
    click(&mut h, "Chart");
    h.run_steps(10);
    shot(&mut h, "follow-chart");
    click(&mut h, "Row list");
    shot(&mut h, "follow-rows");
    click(&mut h, "Focus");
    for section in ["Yarn colors", "Notes and photos"] {
        click(&mut h, section);
    }
    h.run_steps(30);
    shot(&mut h, "follow-open");
    click(&mut h, "Back to projects");
    shot(&mut h, "projects");
    let kept = Store::open(root.clone());
    assert_eq!((kept.projects[0].row, kept.projects[0].stitch), at(&h), "progress reaches the disk");

    // Finish it.
    {
        let p = &mut h.state_mut().store.projects[0];
        let last = p.rows() - 1;
        p.mark_through(last);
    }
    click(&mut h, "Continue");
    shot(&mut h, "follow-complete");
    click(&mut h, "Mark as finished");
    shot(&mut h, "projects-finished");
    assert!(Store::open(root.clone()).projects[0].finished.is_some());

    // Import.
    click(&mut h, "Import a pattern");
    click(&mut h, "Show an example");
    shot(&mut h, "import");
    h.state_mut().import.text = h.state().import.text.replace("Row 6 (Cream): 11 sc", "Row 6 (Cream): 9 sc");
    shot(&mut h, "import-problem");
    let pdf = root.join("bought.pdf");
    std::fs::write(&pdf, mosaica::pdf::export(&mosaica::library::design("trellis").pattern(Kind::Square), false, Default::default())).unwrap();
    h.state_mut().drop_file(&pdf);
    h.run_steps(3);
    click(&mut h, "Use this pattern");
    assert_eq!(h.state().detail.as_ref().unwrap().p.name, "bought");

    // A PDF whose chart is drawn, for looking at: `MOSAICA_CHART` names one.
    if let Some(p) = std::env::var_os("MOSAICA_CHART") {
        h.state_mut().drop_file(std::path::Path::new(&p));
        shot(&mut h, "import-chart");
        click(&mut h, "Use this pattern");
        shot(&mut h, "import-chart-opened");
    }

    // Lessons and settings.
    click(&mut h, "Learn");
    h.state_mut().learn.show_built(0.55);
    shot(&mut h, "learn-build");
    for i in 0..=mosaica::app::Page::lessons() {
        h.state_mut().learn.lesson = i;
        h.run_steps(2);
    }
    shot(&mut h, "learn-names");
    h.state_mut().learn.lesson = 3;
    h.run_steps(12);
    shot(&mut h, "learn-dc");
    click(&mut h, "Settings");
    click(&mut h, "Dark");
    shot(&mut h, "settings-dark");
    click(&mut h, "Pattern library");
    shot(&mut h, "library-dark");
    click(&mut h, "Surprise me");
    shot(&mut h, "surprise-dark");

    // Smallest allowed window.
    h.set_size(vec2(960.0, 620.0));
    shot(&mut h, "small-detail");
    h.state_mut().page = Page::Create;
    shot(&mut h, "small-create");
    for (page, name) in [(Page::Import, "small-import"), (Page::Catalog, "small-catalog"), (Page::Ravelry, "small-ravelry"), (Page::Learn, "small-learn"), (Page::Settings, "small-settings"), (Page::Projects, "small-projects"), (Page::Library, "small-library")] {
        h.state_mut().page = page;
        shot(&mut h, name);
    }
    h.state_mut().page = Page::Projects;
    h.run_steps(2);
    click(&mut h, "Move back to in progress");
    click(&mut h, "In progress (1)");
    click(&mut h, "Continue");
    shot(&mut h, "small-follow");
    drop(h);
    std::fs::remove_dir_all(root).unwrap();
}
