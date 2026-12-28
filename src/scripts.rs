//! Ready-made scripts, for [`Suite::play_all`](crate::Suite::play_all).

use std::collections::HashSet;

use egui::{
    Event, Key, Modifiers, MouseWheelSource as Source, MouseWheelUnit as Unit, PointerButton, Pos2, TouchPhase, Vec2,
    vec2,
};
use egui_kittest::Harness;

use crate::script::Script;
use crate::seen::{Widget, widgets_but};

/// Ctrl as Windows and Linux have it: the command key too.
pub const CTRL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };

/// Cmd as a Mac has it. Tell the app that it is on one, too, where it asks:
/// `harness().with_os(egui::os::OperatingSystem::Mac)`.
pub const CMD: Modifiers = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };

/// A click on each widget there is at the start that takes one.
///
/// Those in the middle of which is off the screen are left out. One scrolled out of sight within
/// a scroll area is not: the click then goes to whatever is there instead.
///
/// It clicks what opens a file dialog, which stops the test, or writes to the real clipboard, too:
/// see [`every_click_but`].
pub fn every_click<State>(harness: &Harness<'_, State>) -> Vec<(String, Script)> {
    every_click_but(harness, |_| false)
}

/// As [`every_click`], without the widgets to `leave_out`.
pub fn every_click_but<State>(
    harness: &Harness<'_, State>,
    leave_out: impl Fn(&Widget<'_>) -> bool,
) -> Vec<(String, Script)> {
    let screen = harness.ctx.content_rect();
    widgets_but(harness, leave_out)
        .into_iter()
        .filter(|widget| widget.takes_click() && screen.contains(widget.rect.center()))
        .map(|widget| (format!("click {}", widget.key), Script::new().click(widget.rect.center())))
        .collect()
}

/// A click on each widget that `open` brings up in `harness` and that takes one: the items of a
/// menu, say. Each script does `open` first, so it needs a harness as this one is now.
///
/// Those to `leave_out` are not clicked, as in [`every_click_but`]. What `open` leaves as it was is
/// not clicked either.
///
/// # Panics
/// As [`Script::run`] does, or when nothing comes up that takes a click.
pub fn every_click_after<State>(
    mut harness: Harness<'_, State>,
    open: &Script,
    leave_out: impl Fn(&Widget<'_>) -> bool,
) -> Vec<(String, Script)> {
    let before: HashSet<_> = every_click(&harness).into_iter().map(|(name, _)| name).collect();
    open.clone().run(&mut harness);
    let come = |scripts: Vec<(String, Script)>| -> Vec<_> {
        scripts.into_iter().filter(|(name, _)| !before.contains(name)).collect()
    };
    assert!(!come(every_click(&harness)).is_empty(), "nothing has come up that takes a click");
    let clicks = come(every_click_but(&harness, leave_out));
    clicks.into_iter().map(|(name, click)| (name, open.clone().then(click))).collect()
}

/// Each of `keys` with each of `modifiers`, after `begin` (a click that gives the focus, say).
pub fn keys(begin: &Script, modifiers: &[(&str, Modifiers)], keys: &[Key]) -> Vec<(String, Script)> {
    let mut scripts = Vec::new();
    for (held, modifiers) in modifiers {
        for key in keys {
            let name = format!("{held} {key:?}").trim().to_owned();
            scripts.push((name, begin.clone().hold(*modifiers).key(*key).wait(2)));
        }
    }
    scripts
}

/// The wheel and the buttons of a mouse, with and without modifiers, at `at`.
pub fn mouse(at: Pos2) -> Vec<(String, Script)> {
    let mut scripts = Vec::new();
    let mut add = |name: String, script: Script| scripts.push((name, script.wait(20)));
    let begin = Script::new().move_to(at);

    // `Wheel` is what a Mac says of a mouse. Windows and Linux do not say (`Unknown`), and Wayland
    // may give a wheel in points, with a start but no end.
    for source in [Source::Wheel, Source::Unknown] {
        for (held, modifiers) in [("", Modifiers::NONE), ("ctrl ", CTRL), ("shift ", Modifiers::SHIFT)] {
            let notch = |s: Script, y| s.wheel(source, Unit::Line, TouchPhase::Move, vec2(0.0, y));
            let begun = begin.clone().hold(modifiers);
            add(format!("{held}{source:?} one notch up"), notch(begun.clone(), 1.0));
            add(format!("{held}{source:?} one notch down"), notch(begun.clone(), -1.0));
            let quick = [1.0, 1.0, 2.0, 1.0].into_iter().fold(begun, |s, y| notch(s, y).wait(1));
            add(format!("{held}{source:?} quick notches"), notch(quick, -1.0));
        }
        let turned = |unit, by| begin.clone().wheel(source, unit, TouchPhase::Move, by);
        add(format!("{source:?} tilted"), turned(Unit::Line, vec2(1.0, 0.0)));
        add(format!("{source:?} by the page"), turned(Unit::Page, vec2(0.0, 0.2)));
    }
    for phase in [TouchPhase::Start, TouchPhase::Move] {
        let notch = |s: Script| s.wheel(Source::Unknown, Unit::Point, TouchPhase::Move, vec2(0.0, 40.0)).wait(3);
        let first = begin.clone().wheel(Source::Unknown, Unit::Point, phase, Vec2::ZERO);
        add(format!("Unknown notches in points after {phase:?}"), notch(notch(first)));
    }

    let steps = [vec2(3.0, 1.0), vec2(9.0, -4.0), vec2(20.0, 12.0), vec2(-6.0, 15.0)];
    for button in [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle] {
        for (held, modifiers) in
            [("", Modifiers::NONE), ("ctrl ", CTRL), ("shift ", Modifiers::SHIFT), ("alt ", Modifiers::ALT)]
        {
            let begun = begin.clone().hold(modifiers);
            add(format!("{held}{button:?} drag"), begun.clone().drag(button, &steps));
            add(format!("{held}{button:?} click"), begun.click_button(button));
        }
        add(format!("{button:?} shaky click"), begin.clone().drag(button, &[vec2(2.0, 1.0), vec2(-1.0, 1.0)]));
        add(format!("{button:?} double click"), begin.clone().click_button(button).click_button(button));
        add(format!("{button:?} long drag"), begin.clone().drag(button, &[vec2(600.0, 0.0), vec2(-30.0, 10.0)]));
    }
    scripts
}

/// Swipes and pinches on a trackpad, with and without modifiers, at `at`.
pub fn trackpad(at: Pos2) -> Vec<(String, Script)> {
    let mut scripts = Vec::new();
    let mut add = |name: String, script: Script| scripts.push((name, script.wait(20)));
    let begin = Script::new().move_to(at);
    let steps = [vec2(1.0, -2.0), vec2(6.0, -14.0), vec2(15.0, -30.0), vec2(-4.0, 3.0)];
    for (held, modifiers) in [("", Modifiers::NONE), ("ctrl ", CTRL), ("shift ", Modifiers::SHIFT)] {
        let begun = begin.clone().hold(modifiers);
        // A Mac.
        add(format!("{held}swipe"), begun.clone().swipe(Source::Trackpad, &steps));
        let thrown = begun.clone().swipe(Source::Trackpad, &steps[..3]);
        add(format!("{held}swipe with momentum"), thrown.swipe(Source::Momentum, &[steps[2], steps[1], steps[0]]));
        // Windows and X11: a wheel by parts of a notch. Wayland: points, begun and ended.
        let part = |s: Script, step: &Vec2| s.wheel(Source::Unknown, Unit::Line, TouchPhase::Move, *step / 40.0);
        add(format!("{held}swipe as parts of a notch"), steps.iter().fold(begun.clone(), part));
        add(format!("{held}swipe of an unknown source"), begun.clone().swipe(Source::Unknown, &steps));
        add(format!("{held}pinch"), [1.02, 1.1, 0.97].into_iter().fold(begun, Script::zoom));
    }
    let moved = Event::MouseWheel {
        unit: Unit::Point,
        delta: vec2(5.0, 7.0),
        phase: TouchPhase::Move,
        source: Source::Trackpad,
        modifiers: Modifiers::NONE,
    };
    let both = begin
        .wheel(Source::Trackpad, Unit::Point, TouchPhase::Start, Vec2::ZERO)
        .events(vec![Event::Zoom(1.1), moved])
        .wheel(Source::Trackpad, Unit::Point, TouchPhase::End, Vec2::ZERO);
    add("swipe and pinch in one frame".to_owned(), both);
    scripts
}
