//! How to test an app with eguitest.
//!
//! The traces are in `traces/`. After a change that is meant: `EGUITEST_UPDATE=1 cargo test -p memo`,
//! and look at the diff.

use eframe::egui::Key;
use eguitest::{Harness, Pace, Script, Suite, harness, scripts};
use memo::{App, Screen};

fn start() -> Harness<'static, App> {
    harness().with_size([400.0, 300.0]).build_eframe(|_| App::default())
}

fn suite(file: &str) -> Suite<App> {
    Suite::new(env!("CARGO_MANIFEST_DIR"), file)
        // Which functions are called, and which code asks for a repaint.
        .calls("memo")
        .repaints(true)
        .observe(|app: &App, seen| seen.set("screen", format!("{:?}", app.screen)))
}

#[test]
fn the_screens_follow_each_other_and_the_functions_are_called() {
    let mut suite = suite("tests/traces/screens.txt");

    let edit = Script::new()
        .click("Buy milk")
        .expect("Save")
        .expect_gone("New")
        .expect_call("open(memo=0)")
        .type_text(" and eggs")
        .expect_no_call("save")
        .click("Save")
        .expect_call("save")
        .expect("New")
        .expect_gone("Save");
    let after = suite.play("edit a memo", start(), edit);
    assert_eq!(after.state().memos, ["Buy milk and eggs", "Call Bob"]);

    // The app goes on from where the last script left it.
    let ask = Script::new().click("Delete Call Bob").expect("Delete Call Bob?").expect_no_call("delete");
    let asked = suite.play("ask before deleting", after, ask);
    assert_eq!(asked.state().screen, Screen::AskDelete { memo: 1 });
    let yes = Script::new().click("Yes").expect_call("delete(memo=1)").expect_gone("Call Bob");
    suite.play("delete", asked, yes);

    let back = Script::new().click("New").expect("Back").type_text("no").click("Back").expect_no_call("save");
    let after = suite.play("go back without saving", start(), back);
    assert_eq!(after.state().memos.len(), 2, "no empty memo is left");

    suite.check();
}

#[test]
fn every_button_of_the_list_does_as_recorded() {
    let mut suite = suite("tests/traces/buttons.txt");
    suite.play_all(scripts::every_click(&start()), start);
    suite.check();
}

/// The same memo written in two ways, and what each asks of the hand.
/// `cargo test -p memo effort -- --nocapture` shows the table.
#[test]
fn the_effort_is_as_recorded() {
    let mut suite = suite("tests/traces/effort.txt").record_effort(true);
    let mouse = Script::new().click("New").expect("Save").type_text("tea").click("Save").expect_call("save");
    let after = suite.play("new memo by mouse", start(), mouse);
    assert_eq!(after.state().memos.last().unwrap(), "tea");

    let keys = Script::new().hold(scripts::CTRL).key(Key::N).hold(Default::default()).expect("Save");
    let keys = keys.type_text("tea").hold(scripts::CTRL).key(Key::S).expect_call("save");
    let after = suite.play("new memo by keyboard", start(), keys);
    assert_eq!(after.state().memos.last().unwrap(), "tea");

    suite.play("delete a memo", start(), Script::new().click("Delete Buy milk").expect("Yes").click("Yes"));

    println!("{}", suite.effort_table(&Pace::default()));
    let (mouse, keys) = (suite.effort("new memo by mouse"), suite.effort("new memo by keyboard"));
    assert!(mouse.clicks <= 2, "a memo takes no more than two clicks");
    assert_eq!(keys.travel, 0.0);
    assert!(keys.seconds(&Pace::default()) < mouse.seconds(&Pace::default()), "the shortcuts are worth it");
    suite.check();
}
