//! The effort of scripts whose numbers can be worked out by hand, and what scripts expect.

use egui::{Key, Modifiers, PointerButton, Rect, pos2, vec2};
use eguitest::{At, Effort, Harness, Pace, Script, Suite, harness, scripts::CTRL};

/// A button of 40 x 20 with its middle at 100, 50, and one of 10 x 10 at 100, 150; below, a canvas.
/// The pointer begins in the middle, at 200, 150.
fn start() -> Harness<'static> {
    small(10.0)
}

fn small(side: f32) -> Harness<'static> {
    harness().with_size([400.0, 300.0]).build_ui(move |ui| {
        // Bare areas: a `Button` would see to its size itself.
        let button = |ui: &mut egui::Ui, at, size, name: &str| {
            let area = Rect::from_center_size(at, size);
            ui.interact(area, ui.scope_id().with(name), egui::Sense::click()).accessible_name(name)
        };
        let canvas = Rect::from_min_max(pos2(0.0, 200.0), pos2(400.0, 300.0));
        ui.interact(canvas, ui.scope_id().with("canvas"), egui::Sense::click_and_drag());
        button(ui, pos2(100.0, 50.0), vec2(40.0, 20.0), "Large");
        if button(ui, pos2(100.0, 150.0), vec2(side, side), "Small").clicked() {
            save("a b", 2);
            ui.ctx().request_repaint();
        }
    })
}

#[tracing::instrument]
fn save(path: &str, times: u32) {
    write(times);
}

#[tracing::instrument(skip_all)]
fn write(_: u32) {}

fn effort(script: Script) -> Effort {
    let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), "never-written.txt");
    suite.play("it", start(), script);
    let effort = suite.effort("it").clone();
    std::mem::forget(suite);
    effort
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-3, "{a} is not {b}");
}

#[test]
fn a_click_is_as_hard_as_far_and_small() {
    let e = effort(Script::new().click("Small").wait(20).click("Large"));
    near(e.travel.into(), 200.0);
    assert_eq!((e.clicks, e.drags, e.keys, e.switches), (2, 0, 0, 0));
    assert_eq!(e.aims.iter().map(|aim| aim.width().unwrap()).collect::<Vec<_>>(), [10.0, 20.0]);
    // log2(100 / 10 + 1) + log2(100 / 20 + 1)
    near(e.bits(), 11f64.log2() + 6f64.log2());
    near(e.seconds(&Pace::default()), e.bits() / 4.3 + 4.0 * 0.1);
}

#[test]
fn a_double_click_is_two_clicks_and_one_way() {
    let e = effort(Script::new().click("Small").click_button(PointerButton::Primary));
    assert_eq!((e.clicks, e.travel), (2, 100.0));
    near(e.bits(), 11f64.log2());
}

#[test]
fn a_way_round_is_longer_but_the_aim_is_not() {
    let e = effort(Script::new().move_to(pos2(200.0, 50.0)).click("Small"));
    near(e.travel.into(), 100.0 + 100f64.hypot(100.0));
    near(e.aims[0].distance.into(), 100.0);
}

#[test]
fn what_a_canvas_draws_is_as_large_as_the_script_says() {
    let at = || At::from(pos2(200.0, 250.0));
    let whole = effort(Script::new().click(at()));
    assert_eq!(whole.smallest(), Some(100.0), "the canvas itself");
    assert_eq!(effort(Script::new().click(at().within([12.0, 8.0]))).smallest(), Some(8.0));
}

#[test]
fn a_drag_is_told_from_a_shaky_click() {
    let from = || Script::new().move_to(pos2(100.0, 250.0));
    let shaky = effort(from().drag(PointerButton::Primary, &[vec2(3.0, 0.0), vec2(-3.0, 0.0)]));
    assert_eq!((shaky.clicks, shaky.drags, shaky.dragged), (1, 0, 6.0));
    let drag = effort(from().drag(PointerButton::Primary, &[vec2(30.0, 0.0), vec2(-30.0, 0.0)]));
    assert_eq!((drag.clicks, drag.drags, drag.dragged, drag.unknown_aims()), (0, 1, 60.0, 1));
    let to = At::from(pos2(170.0, 250.0)).within([10.0, 10.0]);
    let known = effort(Script::new().drag_to(pos2(100.0, 250.0), to, 7));
    assert_eq!((known.drags, known.unknown_aims()), (1, 0));
    near(known.aims[1].bits().unwrap(), 3.0);
}

#[test]
fn keys_are_counted_as_pressed() {
    let e = effort(Script::new().hold(CTRL | Modifiers::SHIFT).key(Key::S).key(Key::S));
    assert_eq!((e.keys, e.chords, e.keys_at_once), (4, 2, 3), "Ctrl and Shift once, S twice");
    let mac = effort(Script::new().hold(Modifiers::MAC_CMD | Modifiers::COMMAND).key(Key::S));
    assert_eq!((mac.keys, mac.keys_at_once), (2, 2));
    let typed = effort(Script::new().type_text("aBc"));
    assert_eq!((typed.keys, typed.chords, typed.keys_at_once), (4, 1, 2));
    near(typed.seconds(&Pace::default()), 4.0 * 0.28);
}

#[test]
fn the_hand_goes_between_mouse_and_keyboard() {
    let e = effort(Script::new().click("Large").type_text("ab").click("Large").hold(CTRL).click("Large"));
    assert_eq!(e.switches, 2, "to the keyboard and back; Ctrl is for the other hand");
}

#[test]
fn a_smaller_button_fails_the_test_when_effort_is_recorded() {
    let dir = env!("CARGO_TARGET_TMPDIR");
    let play = |side, update| {
        let mut suite = Suite::new(dir, "effort.txt").record_effort(true);
        suite.play("save", small(side), Script::new().click("Small"));
        suite.try_check(update)
    };
    play(10.0, true).unwrap();
    play(10.0, false).unwrap();
    let wrong = play(8.0, false).unwrap_err();
    assert!(wrong.contains("- effort smallest target = 10.0000\n  + effort smallest target = 8.0000"), "{wrong}");
}

#[test]
fn calls_and_causes_of_repaints_are_in_the_trace() {
    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("calls.txt");
    let mut suite = Suite::new("", file.to_str().unwrap()).calls("effort").repaints(true);
    let script = Script::new().click("Small").expect_call("save").expect_call("write").expect_no_call("save");
    suite.play("save", start(), script.wait(1));
    suite.try_check(true).unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains("+ call 1 = save(path=\"a b\", times=2)\n+ call 2 = save > write()\n"), "{text}");
    assert!(text.contains("tests/effort.rs:") && !text.contains(env!("CARGO_MANIFEST_DIR")), "{text}");
}

fn expecting(script: Script) {
    let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), "never-written.txt").calls("effort").settle(3);
    suite.play("it", start(), script);
}

#[test]
#[should_panic(expected = "expected write to be called, but after 3 more frames")]
fn a_call_that_does_not_come_panics() {
    expecting(Script::new().click("Large").expect_call("write"));
}

#[test]
#[should_panic(expected = "expected save to be called")]
fn calls_in_another_order_panic() {
    expecting(Script::new().click("Small").expect_call("write").expect_call("save"));
}

#[test]
#[should_panic(expected = "expected write not to be called")]
fn a_call_that_must_not_be_panics() {
    expecting(Script::new().click("Small").expect_no_call("write"));
}

#[test]
#[should_panic(expected = "expected \"Large\" to be gone")]
fn a_widget_that_stays_panics() {
    expecting(Script::new().expect_gone("Large"));
}
