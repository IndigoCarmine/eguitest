//! What a large app needs: work in threads, clicks that may not be made, and a start that many
//! scripts have in common.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use egui::accesskit::Role;
use eguitest::{Harness, Script, Suite, Widget, harness, scripts};

/// What is another in the app, or in how fast its thread is.
#[derive(Clone, Copy)]
struct Change {
    millis: u64,
    result: &'static str,
    help: &'static str,
    step: i32,
}

const NONE: Change = Change { millis: 0, result: "42", help: "Help", step: 1 };

struct App {
    change: Change,
    count: i32,
    work: Option<Receiver<&'static str>>,
    result: Option<&'static str>,
}

impl App {
    fn ui(&mut self, ui: &mut egui::Ui) {
        let _ = ui.button(self.change.help);
        ui.menu_button("File", |ui| {
            if ui.button("Open…").clicked() {
                panic!("a file dialog");
            }
            if ui.button("New").clicked() {
                self.count = 0;
            }
        });
        if ui.button("+").clicked() {
            self.count += self.change.step;
        }
        ui.label(format!("Count: {}", self.count));
        if ui.button("Compute").clicked() {
            let (done, work) = channel();
            let Change { millis, result, .. } = self.change;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(millis));
                let _ = done.send(result);
            });
            self.work = Some(work);
            self.result = None;
        }
        if let Some(result) = self.work.as_ref().and_then(|work| work.try_recv().ok()) {
            self.result = Some(result);
            self.work = None;
        }
        if self.work.is_some() {
            ui.label("Computing…");
            ui.request_repaint();
        }
        if let Some(result) = self.result {
            ui.label(result);
        }
    }
}

fn start(change: Change) -> Harness<'static, App> {
    harness().build_ui_state(|ui, app: &mut App| app.ui(ui), App { change, count: 0, work: None, result: None })
}

fn suite(file: &str) -> Suite<App> {
    Suite::new(env!("CARGO_TARGET_TMPDIR"), file)
}

fn compute(file: &str, change: Change, wait: Script, update: bool) -> Result<(), String> {
    // The first frame after the click is recorded, and the thread may be done by then or not.
    let mut suite = suite(file).leave_out(|w: &Widget<'_>| w.role() == Role::Label && w.name() == "Computing…");
    suite.play("compute", start(change), Script::new().click("Compute").then(wait).click("+"));
    suite.try_check(update)
}

#[test]
fn how_long_a_thread_takes_is_not_compared_but_what_it_gives_is() {
    let file = "large-thread.txt";
    let wait = || Script::new().wait_for("42").wait_until_gone("Computing…");
    let slow = |millis| Change { millis, ..NONE };
    compute(file, slow(40), wait(), true).unwrap();
    for millis in [30, 80, 150] {
        compute(file, slow(millis), wait(), false).unwrap();
    }
    let other = Change { result: "41", ..slow(40) };
    let wrong = compute(file, other, Script::new().wait_for("41").wait_until_gone("Computing…"), false).unwrap_err();
    assert!(wrong.contains("- Label \"42\"\n  + Label \"41\""), "{wrong}");
    let faster = Change { step: 2, ..slow(40) };
    let wrong = compute(file, faster, wait(), false).unwrap_err();
    assert!(wrong.contains("+ Label \"Count: 2\"") && !wrong.contains("settled"), "{wrong}");
}

#[test]
fn a_wait_for_what_is_there_already_counts_the_same() {
    let file = "large-there.txt";
    let play = |script: Script, update| {
        let mut suite = suite(file);
        suite.play("it", start(NONE), script);
        suite.try_check(update)
    };
    play(Script::new().wait_for("+").click("+"), true).unwrap();
    play(Script::new().wait(1).click("+"), false).unwrap();
}

/// The result comes into the frames after the click, or only after them.
#[test]
fn only_the_end_is_compared_when_asked_for() {
    let file = "large-end.txt";
    let play = |change: Change, early, end_only, update| {
        let mut suite = suite(file).end_only(end_only);
        let (come, frames) = (Script::new().wait_for(change.result), Script::new().wait(6));
        let way = if early { come.then(frames) } else { frames.then(come) };
        suite.play("compute", start(change), Script::new().click("Compute").then(way).click("+"));
        suite.try_check(update)
    };
    let slow = Change { millis: 100, ..NONE };
    play(slow, true, false, true).unwrap();
    assert!(play(slow, false, false, false).unwrap_err().contains("only the way there differs"));

    play(slow, true, true, true).unwrap();
    play(slow, true, true, false).unwrap();
    play(slow, false, true, false).unwrap();
    let wrong = play(Change { result: "41", ..slow }, false, true, false).unwrap_err();
    assert!(wrong.contains("- Label \"42\"") && wrong.contains("+ Label \"41\""), "{wrong}");
    let wrong = play(Change { step: 2, ..slow }, false, true, false).unwrap_err();
    assert!(wrong.contains("+ Label \"Count: 2\""), "{wrong}");
}

#[test]
#[should_panic(expected = "s and ")]
fn a_wait_in_vain_ends_and_tells_what_there_is() {
    let mut suite = suite("never-written.txt").patience(Duration::from_millis(50));
    suite.play("it", start(NONE), Script::new().part("p", Script::new().wait_for("Nothing")));
}

#[test]
fn what_is_left_out_is_not_compared_and_the_rest_is() {
    let file = "large-left-out.txt";
    let play = |change, update| {
        let mut suite = suite(file).leave_out(|w| w.name().starts_with("Help"));
        suite.play("it", start(change), Script::new().click("+"));
        suite.try_check(update)
    };
    play(NONE, true).unwrap();
    let renamed = Change { help: "Help me", ..NONE };
    play(renamed, false).unwrap();
    assert!(play(Change { step: 2, ..renamed }, false).unwrap_err().contains("+ Label \"Count: 2\""));
    assert!(play(Change { help: "Other", ..NONE }, false).unwrap_err().contains("+ Button \"Other\""));
}

#[test]
fn a_name_that_all_have_is_told_once_and_does_not_hide_what_one_does() {
    let file = "large-common.txt";
    let play = |change, update| {
        let mut suite = suite(file);
        for name in ["one", "two", "three"] {
            suite.play(name, start(change), Script::new().wait(2));
        }
        suite.play("count", start(change), Script::new().click("+"));
        suite.try_check(update)
    };
    play(NONE, true).unwrap();
    let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(file)).unwrap();
    assert_eq!(text.matches("Button \"Help\"").count(), 1, "{text}");
    assert_eq!(text.matches("@0 as one\n").count(), 3, "{text}");
    play(NONE, false).unwrap();

    let wrong = play(Change { help: "About", step: 2, ..NONE }, false).unwrap_err();
    assert_eq!(wrong.matches("+ Button \"About\"").count(), 1, "{wrong}");
    assert!(wrong.contains("## 4 of 4 scripts alike") && wrong.contains("in all of them"), "{wrong}");
    let own = "## count\nfirst differs in frame 4 (release Primary): - recorded, + now\n  \
               - Label \"Count: 1\"\n  + Label \"Count: 2\"\nit ends differently too\n";
    assert!(wrong.contains(own), "{wrong}");
}

#[test]
fn widgets_can_be_left_out_of_the_clicks() {
    let names = |scripts: Vec<(String, Script)>| scripts.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    let but = names(scripts::every_click_but(&start(NONE), |w| w.name() == "Compute"));
    assert_eq!(but, ["click Button \"Help\"", "click Button \"File\"", "click Button \"+\""]);

    let open = Script::new().click("File").wait(3);
    let all = names(scripts::every_click_after(start(NONE), &open, |_| false));
    assert!(all.len() == 2 && all.iter().any(|name| name.contains("Open…")), "{all:?}");
    let items = scripts::every_click_after(start(NONE), &open, |w| w.name() == "Open…");
    let mut suite = suite("large-items.txt");
    let _ = std::fs::remove_file(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("large-items.txt"));
    let mut counted = start(NONE);
    Script::new().click("+").run(&mut counted);
    assert_eq!(counted.state().count, 1);
    let [(name, new)] = <[_; 1]>::try_from(items).unwrap_or_else(|items| panic!("{items:?}"));
    assert_eq!(suite.play(name, counted, new).state().count, 0);
    suite.try_check(true).unwrap();
}

#[test]
#[should_panic(expected = "nothing has come up")]
fn a_menu_that_does_not_open_panics() {
    scripts::every_click_after(start(NONE), &Script::new().wait(1), |_| false);
}

/// Without a GPU too: no script is so named, so nothing is drawn.
#[test]
fn a_replay_compares_and_records_nothing_and_does_not_pass() {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("large-replay.txt");
    let _ = std::fs::remove_file(&path);
    let mut suite = suite("large-replay.txt").replay("nowhere");
    suite.play("it", start(NONE), Script::new().click("+"));
    let told = suite.try_check(true).unwrap_err();
    assert!(told.contains("EGUITEST_REPLAY"), "{told}");
    assert!(!path.exists());
}
