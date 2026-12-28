//! Widgets with an id may be called something else.

use egui::accesskit::Role;
use egui::pos2;
use eguitest::{At, Harness, Script, Suite, TestId as _, harness, scripts};

#[derive(Clone, Copy)]
struct Names {
    save: &'static str,
    window: &'static str,
    plain: &'static str,
}

const BEFORE: Names = Names { save: "Save", window: "File", plain: "Plain" };
const AFTER: Names = Names { save: "Save file", window: "Document", plain: "Plain" };

fn start(names: Names, step: i32) -> Harness<'static, i32> {
    let ui = move |ui: &mut egui::Ui, saved: &mut i32| {
        egui::Window::new(names.window).fixed_pos(pos2(20.0, 20.0)).show(ui.ctx(), |ui| {
            if ui.button(names.save).test_id("save").clicked() {
                *saved += step;
            }
            let _ = ui.label(format!("Saved {saved} times")).test_id("times");
        });
        let _ = ui.button(names.plain);
        let canvas = ui.interact(
            egui::Rect::from_min_max(pos2(200.0, 200.0), pos2(300.0, 300.0)),
            ui.scope_id().with("canvas"),
            egui::Sense::click(),
        );
        if canvas.test_id("canvas").clicked() {
            *saved = 0;
        }
    };
    harness().with_size([400.0, 400.0]).build_ui_state(ui, 0)
}

fn suite(file: &str, names: Names, step: i32) -> Suite<i32> {
    let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), file).ignore_names(false);
    let script = Script::new().click(At::id("save")).wait(20).click(At::id("canvas"));
    let after = suite.play("save and clear", start(names, step), script);
    assert_eq!(*after.state(), 0);
    let saves: Vec<_> = scripts::every_click(&start(names, step));
    suite.play_all(saves.into_iter().filter(|(name, _)| name.contains(" id ")), || start(names, step));
    suite
}

fn text(file: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(file)).unwrap()
}

#[test]
fn another_name_is_one_difference_and_can_be_ignored() {
    let file = "ids-window.txt";
    let named = |save| Names { save, ..BEFORE };
    suite(file, BEFORE, 1).try_check(true).unwrap();
    let recorded = text(file);
    assert!(recorded.contains("## click Button id \"save\"\n"), "{recorded}");
    assert!(recorded.contains("~ Label id \"times\" = \"Saved 1 times\""), "{recorded}");

    let wrong = suite(file, named("Save file"), 1).try_check(false).unwrap_err();
    let told = "frame 0 of save and clear: - recorded, + now\n  - Button id \"save\" name = \"Save\"\n  + Button id \"save\" name = \"Save file\"\nit";
    assert!(wrong.contains(told), "{wrong}");
    assert!(!wrong.contains("not recorded yet"), "{wrong}");

    suite(file, named("Save file"), 1).ignore_names(true).try_check(false).unwrap();
    assert_eq!(text(file), recorded);
    suite(file, named("Save file"), 1).ignore_names(true).try_check(true).unwrap();
    assert!(text(file).contains("name = \"Save file\""), "an update records it all the same");
}

#[test]
fn what_it_does_and_what_a_label_says_are_never_ignored() {
    let file = "ids-behaviour.txt";
    suite(file, BEFORE, 1).try_check(true).unwrap();
    let renamed = Names { save: "Save file", ..BEFORE };
    let wrong = suite(file, renamed, 2).ignore_names(true).try_check(false).unwrap_err();
    assert!(wrong.contains("+ Label id \"times\" = \"Saved 2 times\"") && !wrong.contains("Save file"), "{wrong}");
}

#[test]
fn names_without_an_id_always_count() {
    let file = "ids-plain.txt";
    suite(file, BEFORE, 1).try_check(true).unwrap();
    let renamed = Names { plain: "Other", ..BEFORE };
    let wrong = suite(file, renamed, 1).ignore_names(true).try_check(false).unwrap_err();
    assert!(wrong.contains("- Button \"Plain\"\n  + Button \"Other\""), "{wrong}");
}

#[test]
fn an_id_does_not_hang_on_the_window_it_is_in() {
    let file = "ids-title.txt";
    suite(file, BEFORE, 1).try_check(true).unwrap();
    let wrong = suite(file, AFTER, 1).ignore_names(true).try_check(false).unwrap_err();
    assert!(
        wrong.contains("\"Document\"") && !wrong.contains("- Button id") && !wrong.contains("- Label id"),
        "only the window: {wrong}"
    );
}

#[test]
fn a_widget_with_an_id_is_still_found_by_its_name() {
    let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), "ids-name.txt");
    let after = suite.play("save", start(BEFORE, 1), Script::new().click(At::role(Role::Button, "Save")));
    assert_eq!(*after.state(), 1);
    suite.try_check(true).unwrap();
}

#[test]
#[should_panic(expected = "0 widgets are id \"gone\", not one. There are:")]
fn an_id_that_is_not_there_panics() {
    let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), "never-written.txt");
    suite.play("x", start(BEFORE, 1), Script::new().click(At::id("gone")));
}

#[test]
fn a_window_may_have_one_too() {
    let play = |title: &'static str, update| {
        let mut suite = Suite::new(env!("CARGO_TARGET_TMPDIR"), "ids-own-window.txt").ignore_names(true);
        let ui = move |ui: &mut egui::Ui| {
            let window = egui::Window::new(title).show(ui.ctx(), |ui| ui.label("inside"));
            let _ = window.unwrap().response.test_id("file");
        };
        suite.play("rest", harness().build_ui(ui), Script::new().expect(At::id("file")));
        suite.try_check(update)
    };
    play("File", true).unwrap();
    assert!(text("ids-own-window.txt").contains("+ Window id \"file\" / Label \"inside\""));
    play("Document", false).unwrap();
}
