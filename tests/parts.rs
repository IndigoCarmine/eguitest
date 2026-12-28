//! Scripts put together from others.

use egui::{Key, Modifiers, PointerButton, pos2};
use eguitest::{Harness, Script, Suite, harness, scripts::CTRL};

/// Notes the keys and clicks it is given, with what is held.
fn start() -> Harness<'static, Vec<String>> {
    harness().build_ui_state(
        |ui, log: &mut Vec<String>| {
            ui.input(|i| {
                for event in &i.events {
                    match event {
                        egui::Event::Key { key, pressed: true, modifiers, .. } => {
                            log.push(format!("{}{key:?}", if modifiers.ctrl { "ctrl " } else { "" }));
                        }
                        egui::Event::PointerButton { pressed: true, modifiers, .. } => {
                            log.push(format!("{}click", if modifiers.ctrl { "ctrl " } else { "" }));
                        }
                        egui::Event::MouseWheel { modifiers, .. } => {
                            log.push(format!("{}wheel", if modifiers.ctrl { "ctrl " } else { "" }));
                        }
                        _ => {}
                    }
                }
            });
        },
        Vec::new(),
    )
}

fn played(script: Script) -> Vec<String> {
    let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), "never-written.txt");
    let after = suite.play("it", start(), script);
    std::mem::forget(suite);
    after.into_state()
}

fn key(key: Key) -> Script {
    Script::new().key(key)
}

#[test]
fn scripts_follow_each_other() {
    assert_eq!(played(key(Key::A).then(key(Key::B)).then(Script::new()).key(Key::C)), ["A", "B", "C"]);
}

#[test]
fn what_is_held_goes_on_into_the_next_and_out_of_it() {
    let click = Script::new().move_to(pos2(9.0, 9.0)).click_button(PointerButton::Primary);
    let wheel = click.wheel(
        egui::MouseWheelSource::Wheel,
        egui::MouseWheelUnit::Line,
        egui::TouchPhase::Move,
        egui::vec2(0.0, 1.0),
    );
    assert_eq!(played(Script::new().hold(CTRL).then(key(Key::A)).then(wheel)), ["ctrl A", "ctrl click", "ctrl wheel"]);
    let holds = Script::new().hold(CTRL).key(Key::A);
    assert_eq!(played(holds.clone().then(key(Key::B))), ["ctrl A", "ctrl B"]);
    assert_eq!(played(Script::new().part("p", holds.hold(Modifiers::NONE)).key(Key::B)), ["ctrl A", "B"]);
}

#[test]
fn a_part_is_changed_wherever_it_is() {
    let inner = Script::new().part("x", key(Key::X)).key(Key::I);
    let script = Script::new().part("x", key(Key::X)).part("inner", inner).key(Key::E);
    assert_eq!(played(script.clone()), ["X", "X", "I", "E"]);
    let two = key(Key::Y).key(Key::Z);
    assert_eq!(played(script.clone().with("x", two)), ["Y", "Z", "Y", "Z", "I", "E"]);
    assert_eq!(played(script.clone().with("x", Script::new())), ["I", "E"]);
    assert_eq!(played(script.clone().with("x", key(Key::A)).with("x", key(Key::B))), ["B", "B", "I", "E"]);
    assert_eq!(played(script), ["X", "X", "I", "E"], "the first is as it was");
}

#[test]
fn a_part_may_hold_one_of_its_own_name() {
    let around = Script::new().part("x", Script::new().key(Key::A).part("x", key(Key::B)));
    assert_eq!(played(Script::new().part("x", Script::new()).with("x", around)), ["A", "B"]);
}

#[test]
fn variants_do_one_part_in_each_way() {
    let script = key(Key::A).part("x", Script::new());
    let all = script.variants("x", [("one", key(Key::B)), ("two", key(Key::C))]);
    let all: Vec<_> = all.into_iter().map(|(name, script)| (name, played(script).join(" "))).collect();
    assert_eq!(all, [("x: one".to_owned(), "A B".to_owned()), ("x: two".to_owned(), "A C".to_owned())]);
}

#[test]
fn parts_are_named_in_the_trace_but_not_compared() {
    let file = "parts.txt";
    let check = |script, update| {
        let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), file)
            .observe(|log: &Vec<String>, seen| seen.set("log", log.join(" ")));
        suite.play("it", start(), script);
        suite.try_check(update)
    };
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(file);
    let _ = std::fs::remove_file(&path);
    check(Script::new().part("outer", key(Key::A).part("inner", key(Key::B))), true).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("@1 outer: key A down, key A up\n"), "{text}");
    assert!(text.contains("@2 outer / inner: key B down, key B up\n"), "{text}");
    check(key(Key::A).key(Key::B), false).unwrap();
}

#[test]
#[should_panic(expected = "the script has no part \"z\", only [\"x\", \"y\"]")]
fn a_part_that_is_not_there_panics() {
    let _ = Script::new().part("x", Script::new().part("y", Script::new())).with("z", Script::new());
}

#[test]
#[should_panic(expected = "log in: expected \"Welcome\" to be there")]
fn a_failure_names_the_part() {
    played(Script::new().part("log in", Script::new().expect("Welcome")));
}
