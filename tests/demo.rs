//! A small app recorded in `traces/`, and the same app with its behaviour changed in one way each,
//! which the traces must tell.

use egui::accesskit::Role;
use egui::{Key, Modifiers, pos2, vec2};
use eguitest::{At, Harness, Script, Seen, Suite, harness, scripts};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// What is changed in the app.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Change {
    #[default]
    None,
    CountsByTwo,
    ZoomsFaster,
    /// The same zoom in the end, at once.
    ZoomsUnsmoothed,
    NoCopy,
    MenuItemGone,
    NoShortcut,
    /// Looks only.
    Colour,
}

struct Demo {
    change: Change,
    count: i32,
    name: String,
    on: bool,
    size: f32,
    zoom: f32,
    pan: egui::Vec2,
}

impl Demo {
    fn new(change: Change) -> Self {
        Self { change, count: 0, name: String::new(), on: false, size: 5.0, zoom: 1.0, pan: egui::Vec2::ZERO }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        if self.change == Change::Colour {
            ui.visuals_mut().override_text_color = Some(egui::Color32::RED);
        }
        let step = if self.change == Change::CountsByTwo { 2 } else { 1 };
        ui.horizontal(|ui| {
            if ui.button("+1").clicked() {
                self.count += step;
            }
            if ui.button("Copy").clicked() && self.change != Change::NoCopy {
                ui.copy_text(self.count.to_string());
            }
            ui.menu_button("Edit", |ui| {
                if ui.button("Reset").clicked() {
                    self.count = 0;
                }
                if self.change != Change::MenuItemGone {
                    let _ = ui.button("Undo");
                }
            });
        });
        ui.label(format!("Count: {}", self.count));
        ui.checkbox(&mut self.on, "On");
        ui.add_enabled(self.on, egui::Slider::new(&mut self.size, 0.0..=10.0).text("Size"));
        let label = ui.label("Name");
        ui.text_edit_singleline(&mut self.name).labelled_by(label.id);
        if self.change != Change::NoShortcut && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::R)) {
            self.count = 0;
        }

        let (_, canvas) = ui.allocate_exact_size(ui.available_size(), egui::Sense::drag());
        if canvas.dragged() {
            self.pan += canvas.drag_delta();
        }
        if canvas.contains_pointer() {
            let by = match self.change {
                Change::ZoomsUnsmoothed => ui.input(|i| {
                    let lines = |e: &egui::Event| match e {
                        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y,
                        _ => 0.0,
                    };
                    i.events.iter().map(lines).sum::<f32>() * 40.0
                }),
                _ => ui.input(|i| i.smooth_scroll_delta().y),
            };
            let speed = if self.change == Change::ZoomsFaster { 0.003 } else { 0.002 };
            self.zoom *= (by * speed).exp();
        }
    }
}

fn start(change: Change) -> Harness<'static, Demo> {
    harness().with_size([400.0, 400.0]).build_ui_state(|ui, demo: &mut Demo| demo.ui(ui), Demo::new(change))
}

fn observe(demo: &Demo, seen: &mut Seen) {
    seen.num("zoom", [demo.zoom]);
    seen.num("pan", [demo.pan.x, demo.pan.y]);
}

const CANVAS: egui::Pos2 = pos2(200.0, 300.0);

fn widgets(change: Change) -> Suite<Demo> {
    let mut suite = Suite::new(ROOT, "tests/traces/widgets.txt").observe(observe);
    suite.play_all(scripts::every_click(&start(change)), || start(change));
    let counted = Script::new().click("+1").wait(20).click("+1").wait(20);
    suite.play("count and reset from the menu", start(change), counted.clone().click("Edit").wait(2).click("Reset"));
    suite.play("count and reset by key", start(change), counted.hold(scripts::CTRL).key(Key::R));
    let typed = Script::new().click(At::role(Role::TextInput, "Name")).type_text("a\"b あ").key(Key::Backspace);
    suite.play("type a name", start(change), typed);
    let slider = At::role(Role::Slider, "Size");
    let slid = Script::new().click("On").drag_to(slider.clone(), slider.offset(vec2(30.0, 0.0)), 3);
    let after = suite.play("switch on and slide", start(change), slid);
    assert!(after.state().on && after.state().size > 5.0, "{}", after.state().size);
    suite
}

fn canvas(change: Change) -> Suite<Demo> {
    let mut suite = Suite::new(ROOT, "tests/traces/canvas.txt").widgets(false).observe(observe);
    suite.play_all(scripts::mouse(CANVAS), || start(change));
    suite.play_all(scripts::trackpad(CANVAS), || start(change));
    suite
}

#[test]
fn the_widgets_behave_as_recorded() {
    widgets(Change::None).check();
}

#[test]
fn the_canvas_behaves_as_recorded() {
    canvas(Change::None).check();
}

#[test]
fn a_change_of_looks_is_none_of_behaviour() {
    widgets(Change::Colour).try_check(false).unwrap();
    canvas(Change::Colour).try_check(false).unwrap();
}

fn told(suite: Suite<Demo>, of: &[&str]) {
    let wrong = suite.try_check(false).expect_err("it behaves differently");
    for part in of {
        assert!(wrong.contains(part), "no {part:?} in:\n{wrong}");
    }
}

#[test]
fn a_change_of_behaviour_is_told() {
    told(widgets(Change::CountsByTwo), &["- Label \"Count: 1\"", "+ Label \"Count: 2\"", "release Primary"]);
    told(widgets(Change::NoCopy), &["- asked 1 = copy \"0\""]);
    told(widgets(Change::MenuItemGone), &["Button \"Undo\""]);
    told(widgets(Change::NoShortcut), &["## count and reset by key", "it ends differently too"]);
    told(canvas(Change::ZoomsFaster), &["in:\n  Wheel one notch up\n", "it ends differently too"]);
    told(canvas(Change::ZoomsUnsmoothed), &["in:\n  Wheel one notch up\n", "only the way there differs"]);
}

fn file(name: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_file(&path);
    path
}

fn one(path: &std::path::Path, change: Change, names: &[&str]) -> Suite<Demo> {
    let mut suite = Suite::new("", path.to_str().unwrap());
    for name in names {
        suite.play(*name, start(change), Script::new().click("+1"));
    }
    suite
}

#[test]
fn a_file_is_recorded_kept_and_updated() {
    let path = file("recorded.txt");
    assert!(one(&path, Change::None, &["a", "b"]).try_check(false).unwrap_err().contains("has been recorded"));
    let recorded = std::fs::read_to_string(&path).unwrap();
    one(&path, Change::None, &["a", "b"]).try_check(false).unwrap();

    assert!(one(&path, Change::CountsByTwo, &["a", "b"]).try_check(false).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), recorded, "a test that fails does not write");

    let other = one(&path, Change::None, &["a", "c"]).try_check(false).unwrap_err();
    assert!(other.contains("## c\nnot recorded yet") && other.contains("## b\nrecorded, but no longer"), "{other}");

    one(&path, Change::CountsByTwo, &["a", "c"]).try_check(true).unwrap();
    one(&path, Change::CountsByTwo, &["a", "c"]).try_check(false).unwrap();
}

#[test]
fn an_update_leaves_what_is_within_the_tolerance() {
    let path = file("kept.txt");
    let suite = |zoom: f64, names: &[&str]| {
        let mut suite = Suite::new("", path.to_str().unwrap()).observe(move |_, seen| seen.num("zoom", [zoom]));
        for name in names {
            suite.play(*name, start(Change::None), Script::new().wait(1));
        }
        suite
    };
    suite(1.0, &["a"]).try_check(true).unwrap();
    suite(1.001, &["a", "b"]).try_check(true).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("zoom = 1.0000") && text.contains("zoom = 1.0010"), "{text}");
}

#[test]
#[should_panic(expected = "was not checked")]
fn a_suite_that_is_not_checked_panics() {
    let _ = Suite::<()>::new(ROOT, "none.txt");
}

#[test]
#[should_panic(expected = "0 widgets are \"Nowhere\"")]
fn a_widget_that_is_not_there_panics() {
    one(&file("nowhere.txt"), Change::None, &[]).play("x", start(Change::None), Script::new().click("Nowhere"));
}

#[test]
fn layout_is_told_when_asked_for() {
    let path = file("layout.txt");
    let suite = |indent: f32| {
        let mut suite = Suite::new("", path.to_str().unwrap()).layout(true);
        let ui = move |ui: &mut egui::Ui| {
            ui.add_space(indent);
            let _ = ui.button("Here");
        };
        suite.play("rest", harness().build_ui(ui), Script::new());
        suite
    };
    suite(0.0).try_check(true).unwrap();
    suite(0.0).try_check(false).unwrap();
    assert!(suite(5.0).try_check(false).unwrap_err().contains("Button \"Here\" = at"));
}

/// Two menus and a button of one name, not in the order in which they are on the screen.
fn alike() -> Harness<'static, Vec<&'static str>> {
    let ui = |ui: &mut egui::Ui, clicked: &mut Vec<&'static str>| {
        for (what, x, y, height) in
            [("low", 10.0, 200.0, 20.0), ("right", 200.0, 20.0, 20.0), ("left", 10.0, 10.0, 40.0)]
        {
            let rect = egui::Rect::from_min_size(pos2(x, y), vec2(80.0, height));
            if ui.put(rect, egui::Button::new("3D")).clicked() {
                clicked.push(what);
            }
        }
    };
    harness().with_size([400.0, 400.0]).build_ui_state(ui, Vec::new())
}

#[test]
fn one_of_several_alike_is_told_by_its_place() {
    let mut app = alike();
    let click = |n| Script::new().click(At::from("3D").nth(n)).wait(20);
    let all = click(2).then(click(0)).then(click(1));
    all.expect(At::from("3D").nth(2)).expect_gone(At::from("3D").nth(3)).run(&mut app);
    assert_eq!(*app.state(), ["low", "left", "right"]);
}

#[test]
#[should_panic(expected = "3 widgets are \"3D\", not one. Tell which by `At::role`, `At::nth` or an id.")]
fn several_alike_panic() {
    Script::new().click("3D").run(&mut alike());
}

#[test]
#[should_panic(expected = "0 widgets are \"3D\" nth 3")]
fn one_more_than_there_are_panics() {
    Script::new().click(At::from("3D").nth(3)).run(&mut alike());
}

/// Cmd is the command key on a Mac, and Ctrl is not.
#[test]
fn an_app_can_be_told_that_it_is_on_a_mac() {
    let ui = |ui: &mut egui::Ui, heard: &mut Vec<String>| {
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::R)) {
            heard.push(format!("{:?} {}", ui.ctx().os(), ui.input(|i| i.modifiers.mac_cmd)));
        }
    };
    let mut app = harness().with_os(egui::os::OperatingSystem::Mac).build_ui_state(ui, Vec::new());
    Script::new().hold(scripts::CMD).key(Key::R).hold(Modifiers::NONE).run(&mut app);
    assert_eq!(*app.state(), ["Mac true"]);
}
