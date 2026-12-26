//! Drives the whole window against the simulated keyboard.
use crate::app::{App, NAV, Page};
use crate::macros::Library;
use eframe::egui::{self, Vec2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use rk_protocol::{Adv, Os, State, TouchMode, slot};
use std::time::{Duration, Instant};

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

type H = Harness<'static, App>;

fn start(demo: bool) -> H {
    let mut h = Harness::builder()
        .with_size(Vec2::new(1440.0, 900.0))
        .with_theme(egui::Theme::Light)
        .with_max_steps(12)
        .build_eframe(move |cc| App::new(&cc.egui_ctx, demo, Library::load(None), Default::default()));
    if demo {
        until(&mut h, "connection", |a| a.state.is_some());
    }
    h
}

/// Runs frames until the background thread has delivered what is expected.
fn until(h: &mut H, what: &str, f: impl Fn(&App) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f(h.state()) {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        h.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    h.run_steps(3);
}

fn state(h: &H) -> &State {
    h.state().state.as_ref().unwrap()
}

fn open(h: &mut H, p: Page) {
    let title = NAV.iter().find(|n| n.0 == p).unwrap().1;
    click(h, title);
    assert_eq!(h.state().page, p);
}

fn click(h: &mut H, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(3);
}

fn board(h: &mut H, key: &str) {
    click(h, &format!("Key {key}"));
}

/// Saves a picture when RK_SHOTS names a folder.
fn shot(h: &mut H, name: &str) {
    if let Some(dir) = std::env::var_os("RK_SHOTS") {
        // Test renderers crash in the graphics driver when several start at once.
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        h.run_steps(4);
        h.render().unwrap().save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

/// Perceived contrast of two opaque colours, as WCAG defines it.
fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
    let l = |c: egui::Color32| {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    (l(a) / l(b)).max(l(b) / l(a))
}

#[test]
fn dark_mode_can_be_chosen_and_stays_readable() {
    use crate::{prefs::Look, theme};
    let mut h = start(true);
    open(&mut h, Page::Settings);
    let light = theme::page();
    for (name, look, night) in [("Dark", Look::Dark, true), ("Light", Look::Light, false), ("Dark", Look::Dark, true)] {
        h.get_by_role_and_label(Role::RadioButton, name).click();
        h.run_steps(4);
        assert_eq!((h.state().prefs.look, theme::night()), (look, night));
        assert_eq!(theme::page() == light, !night);
        assert_eq!(h.ctx.global_style().visuals.panel_fill, theme::page());
    }
    for back in [theme::header(), theme::page(), theme::surface(), theme::list(), theme::panel(), theme::lavender()] {
        for ink in [theme::body(), theme::ink(), theme::link()] {
            assert!(contrast(ink, back) > 4.5, "{ink:?} on {back:?}: {}", contrast(ink, back));
        }
    }
    for (ink, back) in [(theme::link(), theme::active()), (egui::Color32::WHITE, theme::primary())] {
        assert!(contrast(ink, back) > 4.5, "{ink:?} on {back:?}: {}", contrast(ink, back));
    }
    for (p, _) in &NAV {
        open(&mut h, *p);
        shot(&mut h, &format!("dark-{p:?}"));
    }
    open(&mut h, Page::Advanced);
    board(&mut h, "G");
    shot(&mut h, "dark-choose");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("DKS:"))).click();
    h.run_steps(3);
    shot(&mut h, "dark-dks");
}

#[test]
fn snap_tap_works_without_a_supported_keyboard() {
    let mut h = start(false);
    h.run_steps(3);
    click(&mut h, "WASD snap tap for any keyboard");
    assert!(h.state().page == Page::SnapTap && !h.state().snap_on);
    for on in [true, false, true] {
        h.get_by_label("Snap tap for every keyboard").click();
        h.run_steps(3);
        assert_eq!(h.state().prefs.snap_tap, on);
        until(&mut h, "snap tap", |a| a.snap_on == on);
    }
    shot(&mut h, "snap");
    open(&mut h, Page::Settings);
    assert!(h.state().snap_on, "stays on when leaving the page");
}

#[test]
fn staying_in_the_tray_can_be_chosen() {
    let mut h = start(true);
    open(&mut h, Page::Settings);
    h.get_by_role_and_label(Role::CheckBox, "Keep snap tap running in the system tray").click();
    h.run_steps(3);
    assert!(h.state().prefs.tray && !h.state().prefs.keeps_running());
    h.get_by_label_contains("Snap tap is off everywhere");
    h.state_mut().prefs.snap_tap = true;
    h.run_steps(3);
    assert!(h.state().prefs.keeps_running());
    h.get_by_label_contains("Only snap tap stays on");
    shot(&mut h, "settings-tray");
    open(&mut h, Page::SnapTap);
    h.get_by_label_contains("in the system tray");
}

#[test]
fn first_keyboard_opens_by_itself_and_can_be_switched() {
    use crate::link::Source;
    use rk_protocol::transport::Found;
    // Made up, so opening them fails; what matters is which one is tried.
    let fake = |n: u8| Found {
        vid: rk_protocol::models::VID,
        pid: 5638,
        product: "RK C84".into(),
        path: std::ffi::CString::new(format!("no such keyboard {n}")).unwrap(),
    };
    let tried = |h: &H| match &h.state().source {
        Some(Source::Usb(f)) => Some(f.path.to_string_lossy().chars().last().unwrap()),
        _ => None,
    };
    let mut h = start(true);
    h.state_mut().noticed(vec![]);
    h.state_mut().auto_select = true;
    h.state_mut().noticed(vec![fake(1), fake(2)]);
    assert_eq!(h.state().source, Some(Source::Demo), "an open keyboard is not replaced");
    open(&mut h, Page::Performance);
    click(&mut h, "Switch keyboard");
    shot(&mut h, "switcher");
    click(&mut h, "RK-C84 (2)");
    until(&mut h, "attempt", |a| a.state.is_none());
    assert_eq!(h.state().page, Page::Home);

    let mut h = start(false);
    h.state_mut().noticed(vec![]);
    h.state_mut().noticed(vec![fake(1)]);
    assert_eq!(tried(&h), None, "only when wanted");
    h.state_mut().auto_select = true;
    h.state_mut().noticed(vec![fake(1)]);
    assert_eq!(tried(&h), None, "not again after the user let go of it");
    h.state_mut().noticed(vec![fake(3), fake(1), fake(2)]);
    assert_eq!(tried(&h), Some('3'), "the first new one");
}

#[test]
fn starting_with_windows_can_be_chosen() {
    let mut h = start(true);
    let key = format!(r"Software\RKDriverTest-ui-{}", std::process::id());
    h.state_mut().startup = Some(rk_install::Startup { windows: key.clone(), exe: "C:\\a b\\rk-driver.exe".into() });
    open(&mut h, Page::Settings);
    let flip = |h: &mut H, name: &str| {
        h.get_by_role_and_label(Role::CheckBox, name).click();
        h.run_steps(3);
    };
    let state = |h: &H| h.state().startup.as_ref().unwrap().state();
    flip(&mut h, "Start minimized");
    assert!(!h.state().prefs.start_minimized, "needs the first switch");
    flip(&mut h, "Start RK Driver with Windows");
    assert_eq!(state(&h), rk_install::Starts::On);
    h.get_by_label_contains("The window opens after");
    flip(&mut h, "Start minimized");
    assert!(h.state().prefs.start_minimized);
    h.get_by_label_contains("To start as an icon");
    flip(&mut h, "Keep snap tap running in the system tray");
    h.get_by_label_contains("because snap tap is off everywhere");
    h.state_mut().prefs.snap_tap = true;
    h.run_steps(3);
    h.get_by_label_contains("Only snap tap starts");
    shot(&mut h, "settings-startup");
    flip(&mut h, "Start RK Driver with Windows");
    assert_eq!(state(&h), rk_install::Starts::Off);
    let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
    assert_eq!(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) }, 0);
}

#[test]
fn snap_tap_is_remembered_for_one_keyboard() {
    let mut h = start(true);
    open(&mut h, Page::Performance);
    click(&mut h, "Advanced Settings");
    h.get_by_label("Snap tap for this keyboard").click();
    until(&mut h, "snap tap", |a| a.snap_on);
    assert!(!h.state().prefs.snap_tap && h.state().prefs.snap_keyboards.len() == 1);
    shot(&mut h, "snap-keyboard");
    open(&mut h, Page::SnapTap);
    h.get_by_label("On, because of a keyboard that is plugged in");
    // Settings made around the switch still arrive.
    open(&mut h, Page::Performance);
    click(&mut h, "Normal Mode");
    click(&mut h, "Increase Global actuation");
    until(&mut h, "travel", |a| a.state.as_ref().unwrap().global.actuation == 2010);
    open(&mut h, Page::Home);
    click(&mut h, "Select other device");
    until(&mut h, "keyboard gone", |a| a.state.is_none() && !a.snap_on);
    click(&mut h, "Try it without a keyboard");
    until(&mut h, "snap tap by itself", |a| a.state.is_some() && a.snap_on);
    open(&mut h, Page::Performance);
    click(&mut h, "Advanced Settings");
    h.get_by_label("Snap tap for this keyboard").click();
    until(&mut h, "snap tap off", |a| !a.snap_on);
    assert!(h.state().prefs.snap_keyboards.is_empty());
}

/// Every page has to work in the smallest window too.
#[test]
fn smallest_window() {
    let mut h = start(true);
    h.set_size(Vec2::new(1120.0, 700.0));
    for (p, _) in &NAV[1..] {
        open(&mut h, *p);
        shot(&mut h, &format!("small-{p:?}"));
    }
    open(&mut h, Page::Advanced);
    board(&mut h, "G");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("DKS:"))).click();
    h.run_steps(3);
    shot(&mut h, "small-dks");
    for l in ["Save", "Cancel", "Function 4: empty"] {
        let r = h.get_by_label(l).rect();
        assert!(r.max.x <= 1120.0 && r.max.y <= 700.0, "{l} is cut off: {r:?}");
    }
}

#[test]
fn every_model_can_be_drawn() {
    let m: std::collections::BTreeMap<u16, Vec<Vec<u8>>> =
        serde_json::from_str(include_str!("../tests/data/matrices.json")).unwrap();
    let mut boards: Vec<(String, Vec<rk_protocol::Key>)> = vec![];
    for (pid, rows) in m {
        let cells = rows.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().map(move |(c, k)| (r, c, *k)));
        let keys = cells.filter(|k| k.2 != 0).map(|(r, c, k)| rk_protocol::Key::new(k, r as u8, c as u8)).collect();
        let name = rk_protocol::models::by_id(rk_protocol::models::VID, pid).unwrap().name;
        boards.push((name.to_string(), keys));
    }
    for (n, part) in boards.chunks(9).enumerate() {
        let part = part.to_vec();
        let mut h = Harness::builder()
            .with_size(Vec2::new(1500.0, 760.0))
            .with_theme(egui::Theme::Light)
            .with_context_setup(crate::theme::install)
            .build_ui(move |ui| {
                egui::Grid::new("models").show(ui, |ui| {
                    for (i, (name, keys)) in part.iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.label(name);
                            let l = crate::layout::build(keys);
                            crate::board::show(ui, &l, keys, 480.0, false, |k| crate::board::Cap {
                                text: crate::app::factory_name(k),
                                ..Default::default()
                            });
                        });
                        if i % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
            });
        h.run_steps(3);
        if let Some(dir) = std::env::var_os("RK_SHOTS") {
            let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            h.render().unwrap().save(std::path::Path::new(&dir).join(format!("models-{n}.png"))).unwrap();
        }
    }
}

#[test]
fn landing_shows_credit_and_opens_the_demo() {
    let mut h = start(false);
    h.run_steps(3);
    assert!(h.query_all_by_label_contains("drive.rkgaming.com").count() >= 1);
    shot(&mut h, "landing");
    click(&mut h, "Try it without a keyboard");
    until(&mut h, "demo", |a| a.state.is_some());
    h.get_by_label("RK-C84");
    shot(&mut h, "home");
    click(&mut h, "Select other device");
    until(&mut h, "disconnect", |a| a.state.is_none());
}

#[test]
fn remapping_restoring_layers_and_profiles() {
    let mut h = start(true);
    open(&mut h, Page::Keys);
    shot(&mut h, "keys");
    board(&mut h, "A");
    click(&mut h, "B");
    until(&mut h, "key change", |a| a.state.as_ref().unwrap().key(4).unwrap().layer(0) == 5);
    // The other way round, on another layer.
    h.get_by_label("FN2").click();
    h.run_steps(3);
    click(&mut h, "Mouse");
    click(&mut h, "Wheel+");
    shot(&mut h, "keys-picked");
    board(&mut h, "Q");
    until(&mut h, "FN2 change", |a| a.state.as_ref().unwrap().key(20).unwrap().layer(2) == 29448);
    h.get_by_role_and_label(Role::Button, "Key Q").click_secondary();
    until(&mut h, "right-click restore", |a| a.state.as_ref().unwrap().key(20).unwrap().layer(2) == 1);
    click(&mut h, "One click restore default");
    shot(&mut h, "confirm");
    click(&mut h, "Restore");
    until(&mut h, "restore", |a| a.state.as_ref().unwrap().key(4).unwrap().layer(0) == 4);
    h.get_by_label("Profile 3").click();
    until(&mut h, "profile", |a| a.state.as_ref().unwrap().profile == 2);
    click(&mut h, "Mac");
    until(&mut h, "Mac layout", |a| a.state.as_ref().unwrap().os == Some(Os::Mac));
}

#[test]
fn performance_settings_reach_the_keyboard() {
    let mut h = start(true);
    open(&mut h, Page::Performance);
    let before = state(&h).global.actuation;
    click(&mut h, "Increase Global actuation");
    until(&mut h, "global", |a| a.state.as_ref().unwrap().global.actuation > before);
    click(&mut h, "WASD");
    assert_eq!(h.state().perf.selected.len(), 4);
    let old = state(&h).key(26).unwrap().get(slot::ACTUATION);
    click(&mut h, "Decrease Single key actuation");
    until(&mut h, "single", |a| a.state.as_ref().unwrap().key(26).unwrap().get(slot::ACTUATION) < old);
    assert_eq!(state(&h).key(26).unwrap().touch_mode(), TouchMode::Single);
    assert_ne!(state(&h).key(5).unwrap().touch_mode(), TouchMode::Single);
    shot(&mut h, "perf-normal");
    click(&mut h, "RT Mode");
    h.get_by_label("Rapid trigger for the selected keys").click();
    until(&mut h, "rapid", |a| a.state.as_ref().unwrap().key(4).unwrap().touch_mode() == TouchMode::Rapid);
    shot(&mut h, "perf-rt");
    click(&mut h, "Advanced Settings");
    click(&mut h, "Increase Press dead zone");
    h.run_steps(5);
    shot(&mut h, "perf-advanced");
    h.get_by_label("Travel test").click();
    until(&mut h, "live travel", |a| a.live.as_ref().is_some_and(|l| l.travel.iter().flatten().any(|t| *t > 1000)));
    click(&mut h, "Keyboard Calibration");
    click(&mut h, "Start Calibration");
    until(&mut h, "calibration", |a| a.live.is_some());
    for _ in 0..20 {
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    shot(&mut h, "perf-calibration");
    click(&mut h, "Save Calibration");
    assert!(!h.state().perf.calibrating);
    click(&mut h, "Normal Mode");
    click(&mut h, "Reset Travel");
    until(&mut h, "reset", |a| a.state.as_ref().unwrap().key(4).unwrap().touch_mode() == TouchMode::Global);
}

#[test]
fn dragging_a_box_selects_keys() {
    let mut h = start(true);
    open(&mut h, Page::Performance);
    let a = h.get_by_role_and_label(Role::Button, "Key Q").rect();
    let b = h.get_by_role_and_label(Role::Button, "Key E").rect();
    // From the gap above Q to the middle of E.
    let from = a.left_top() + egui::vec2(3.0, -1.0);
    h.drag_at(from);
    h.step();
    h.hover_at(from + egui::vec2(20.0, 10.0));
    h.step();
    h.hover_at(b.center());
    h.step();
    h.drop_at(b.center());
    h.run_steps(3);
    let got: Vec<u8> = h.state().perf.selected.iter().copied().collect();
    for k in [20, 26, 8] {
        assert!(got.contains(&k), "{got:?}");
    }
    assert!(got.len() < 12, "{got:?}");
}

#[test]
fn advanced_keys_can_be_added_edited_and_removed() {
    let mut h = start(true);
    open(&mut h, Page::Advanced);
    shot(&mut h, "adv-empty");
    board(&mut h, "G");
    shot(&mut h, "adv-choose");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("DKS:"))).click();
    h.run_steps(3);
    h.get_by_label("Function 1 at press").click();
    h.run_steps(3);
    h.get_by_label("Function 2: empty").click();
    h.run_steps(3);
    click(&mut h, "B");
    h.get_by_label("Function 2 at release").click();
    h.run_steps(3);
    shot(&mut h, "adv-dks");
    click(&mut h, "Save");
    until(&mut h, "DKS", |a| matches!(a.state.as_ref().unwrap().adv(10), Some(Adv::Dks { .. })));
    let Some(Adv::Dks { keys, marks, .. }) = state(&h).adv(10) else { unreachable!() };
    assert_eq!((keys, marks), ([10, 5, 0, 0], [1, 128, 0, 0]));

    for (kind, key) in [("MPT", "H"), ("MT", "J"), ("TGL", "K"), ("END", "L"), ("SOCD", "A"), ("MACRO", "P")] {
        board(&mut h, key);
        h.get_by(|n| n.label().is_some_and(|l| l.starts_with(&format!("{kind}:")))).click();
        h.run_steps(3);
        if kind != "MACRO" {
            click(&mut h, "D");
        }
        shot(&mut h, &format!("adv-{}", kind.to_lowercase()));
        // The default macro is empty, so that one cannot be saved.
        if kind == "MACRO" {
            click(&mut h, "Cancel");
        } else {
            click(&mut h, "Save");
        }
        assert!(h.state().adv.editor.is_none());
    }
    until(&mut h, "SOCD", |a| matches!(a.state.as_ref().unwrap().adv(7), Some(Adv::Socd { .. })));
    shot(&mut h, "adv-list");
    assert_eq!(h.query_all_by_label("Remove").count(), 6);
    h.get_by_role_and_label(Role::Button, "Key A").click_secondary();
    until(&mut h, "removal", |a| [4, 7].iter().all(|k| a.state.as_ref().unwrap().adv(*k).is_none()));
}

#[test]
fn macros_are_written_and_assigned() {
    let mut h = start(true);
    open(&mut h, Page::Macros);
    click(&mut h, "Add");
    assert_eq!(h.state().library.list.len(), 2);
    click(&mut h, "Insert");
    click(&mut h, "Text");
    h.get_by_role(Role::MultilineTextInput).type_text("Hi");
    h.run_steps(3);
    shot(&mut h, "macro-text");
    h.get_all_by_role_and_label(Role::Button, "Insert").last().unwrap().click();
    h.run_steps(3);
    shot(&mut h, "macros");
    click(&mut h, "Save");
    // A down/up, Shift down, H, Shift up, i.
    assert_eq!(h.state().library.list[1].steps().len(), 8);
    open(&mut h, Page::Advanced);
    board(&mut h, "P");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("MACRO:"))).click();
    h.run_steps(3);
    h.get_by_role(Role::ComboBox).click();
    h.run_steps(3);
    click(&mut h, "New Macro (8 events)");
    click(&mut h, "Save");
    until(&mut h, "macro", |a| matches!(a.state.as_ref().unwrap().adv(19), Some(Adv::Macro { index: 1, .. })));
}

#[test]
fn lighting_and_settings() {
    let mut h = start(true);
    open(&mut h, Page::Lighting);
    shot(&mut h, "light");
    let list = |h: &mut H, name: &str| {
        let n = h.get_by_label(name);
        n.scroll_to_me();
        h.run_steps(4);
        h.get_by_label(name).click();
        h.run_steps(3);
    };
    list(&mut h, "Static");
    until(&mut h, "static", |a| a.state.as_ref().unwrap().light.mode == 0);
    click(&mut h, "Preset color 5");
    until(&mut h, "colour", |a| {
        let l = &a.state.as_ref().unwrap().light;
        l.colors[l.static_index as usize] == [0, 0, 255]
    });
    shot(&mut h, "light-static");
    list(&mut h, "SelfDefine");
    until(&mut h, "per-key mode", |a| a.state.as_ref().unwrap().light.mode == 21);
    click(&mut h, "Preset color 4");
    board(&mut h, "W");
    until(&mut h, "painted key", |a| a.state.as_ref().unwrap().key(26).unwrap().rgb == [0, 255, 0]);
    shot(&mut h, "light-custom");
    open(&mut h, Page::Settings);
    h.get_by_label_contains("web driver at drive.rkgaming.com");
    shot(&mut h, "settings");
}

/// Run by hand with a keyboard attached. Edits only the Pause key and undoes it.
#[test]
#[ignore = "needs a real keyboard"]
fn real_keyboard() {
    let api = &mut rk_protocol::HidApi::new().unwrap();
    let found = rk_protocol::transport::list(api).unwrap().into_iter().next().expect("no keyboard");
    let mut h = start(false);
    h.state_mut().connect(crate::link::Source::Usb(found));
    until(&mut h, "keyboard", |a| a.state.is_some());
    let before = state(&h).clone();
    println!("{} {} profile {}", before.info.name, before.info.firmware, before.profile + 1);
    let pause = before.key(72).unwrap().clone();
    assert_eq!(pause.adv_type(), 0);
    shot(&mut h, "real-home");
    for (p, _) in &NAV[1..6] {
        open(&mut h, *p);
        shot(&mut h, &format!("real-{p:?}"));
    }

    let edited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        open(&mut h, Page::Keys);
        h.get_by_label("FN3").click();
        h.run_steps(3);
        board(&mut h, "Pause");
        click(&mut h, "Z");
        until(&mut h, "key map", |a| a.state.as_ref().unwrap().key(72).unwrap().layer(3) == 29);
        open(&mut h, Page::Performance);
        board(&mut h, "Pause");
        click(&mut h, "Increase Single key actuation");
        until(&mut h, "travel", |a| {
            a.state.as_ref().unwrap().key(72).unwrap().get(slot::ACTUATION) != pause.get(slot::ACTUATION)
        });
        h.get_by_label("Travel test").click();
        until(&mut h, "live travel", |a| a.live.is_some());
        h.get_by_label("Travel test").click();
        h.run_steps(3);
        open(&mut h, Page::Advanced);
        board(&mut h, "Pause");
        h.get_by(|n| n.label().is_some_and(|l| l.starts_with("MT:"))).click();
        h.run_steps(3);
        click(&mut h, "Z");
        click(&mut h, "Save");
        until(&mut h, "MT", |a| matches!(a.state.as_ref().unwrap().adv(72), Some(Adv::Mt { hold: 29, tap: 72, .. })));
        h.get_by_role_and_label(Role::Button, "Key Pause").click_secondary();
        until(&mut h, "removal", |a| a.state.as_ref().unwrap().adv(72).is_none());
    }));
    // Put every value back, whatever happened above.
    let old = pause.clone();
    h.state_mut().change(move |k, s| {
        k.clear_adv(s, 72)?;
        let now = s.key(72).unwrap().clone();
        let changed = (0..rk_protocol::SLOTS as u8).filter(|i| old.get(*i) != now.get(*i));
        let back: Vec<_> =
            changed.filter(|i| old.get(*i) != rk_protocol::UNSET).map(|i| rk_protocol::kv(72, i, old.get(i))).collect();
        k.write_values(s, &back)?;
        *s = k.read_state(s.pid)?;
        k.save()
    });
    until(&mut h, "restore", |a| a.state.as_ref().is_some_and(|s| s.key(72) == Some(&pause)));
    assert_eq!(state(&h), &before, "the keyboard is not as it was");
    edited.unwrap();
}
