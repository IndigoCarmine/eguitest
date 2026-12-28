//! Input, frame by frame.

use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, Vec2};
use egui_kittest::Harness;

use crate::calls::Call;
use crate::effort::{Effort, Meter};
use crate::seen::{Widget, widgets};

/// A place on the screen: a position, or the middle of a widget by its name or id.
///
/// A widget is looked up when the script gets there, so it may be one that an earlier step
/// opened.
#[derive(Clone, Debug)]
pub struct At {
    place: Place,
    offset: Vec2,
    within: Option<Vec2>,
    /// Which of those alike.
    nth: Option<usize>,
}

#[derive(Clone, Debug)]
enum Place {
    Pos(Pos2),
    Widget { role: Option<Role>, name: String },
    Id(String),
}

impl At {
    /// The widget with this id for tests (see [`TestId`](crate::TestId)), whatever it is called.
    pub fn id(id: impl Into<String>) -> Self {
        Self { place: Place::Id(id.into()), offset: Vec2::ZERO, within: None, nth: None }
    }

    /// The widget of this role and name, where the name alone is not enough.
    pub fn role(role: Role, name: impl Into<String>) -> Self {
        Self {
            place: Place::Widget { role: Some(role), name: name.into() },
            offset: Vec2::ZERO,
            within: None,
            nth: None,
        }
    }

    /// This far from there.
    pub fn offset(mut self, by: Vec2) -> Self {
        self.offset += by;
        self
    }

    /// Of several widgets it may be, the one with `n` before it, from the top down and from left to
    /// right on a line: a menu and a button of one name, say.
    ///
    /// Which one that is changes with the layout. An id ([`TestId`](crate::TestId)) does not.
    pub fn nth(mut self, n: usize) -> Self {
        self.nth = Some(n);
        self
    }

    /// How large the thing there is, for the [`Effort`]: what a canvas draws is no widget, so only
    /// the script knows. For the end of a drag, how exactly it has to be hit.
    pub fn within(mut self, size: impl Into<Vec2>) -> Self {
        self.within = Some(size.into());
        self
    }

    fn matching<'w, 'a>(&self, all: &'w [Widget<'a>]) -> Vec<&'w Widget<'a>> {
        let mut alike = self.alike(all);
        if let Some(n) = self.nth {
            // By the middle, to the point: those on a line may differ in height.
            let place = |w: &Widget<'_>| (w.rect.center().y.round(), w.rect.center().x);
            alike.sort_by(|a, b| {
                let ((a_y, a_x), (b_y, b_x)) = (place(a), place(b));
                a_y.total_cmp(&b_y).then(a_x.total_cmp(&b_x))
            });
            alike = alike.into_iter().skip(n).take(1).collect();
        }
        alike
    }

    fn alike<'w, 'a>(&self, all: &'w [Widget<'a>]) -> Vec<&'w Widget<'a>> {
        match &self.place {
            Place::Pos(_) => Vec::new(),
            Place::Id(id) => all.iter().filter(|w| w.id.as_ref() == Some(id)).collect(),
            Place::Widget { role, name } => {
                all.iter().filter(|w| w.name == *name && role.is_none_or(|role| w.role == role)).collect()
            }
        }
    }

    /// Where it is, and its size where that is known.
    fn find<State>(&self, harness: &Harness<'_, State>) -> (Pos2, Option<Vec2>) {
        if let Place::Pos(pos) = self.place {
            return (pos + self.offset, self.within);
        }
        let all = widgets(harness);
        let mut found = self.matching(&all);
        // A text next to a widget it names is not what is meant.
        if found.len() > 1 && found.iter().filter(|w| w.role != Role::Label).count() == 1 {
            found.retain(|w| w.role != Role::Label);
        }
        match found[..] {
            [widget] => {
                let size = (self.offset == Vec2::ZERO).then(|| widget.rect.size());
                (widget.rect.center() + self.offset, self.within.or(size))
            }
            _ => {
                let hint = if found.len() > 1 { " Tell which by `At::role`, `At::nth` or an id." } else { "" };
                panic!("{} widgets are {self}, not one.{hint} There are:\n{}", found.len(), listed(&all))
            }
        }
    }
}

fn listed(widgets: &[Widget<'_>]) -> String {
    widgets
        .iter()
        .map(|w| if w.id.is_some() { format!("  {} ({:?})", w.key, w.name) } else { format!("  {}", w.key) })
        .collect::<Vec<_>>()
        .join("\n")
}

impl std::fmt::Display for At {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.place {
            Place::Pos(pos) => write!(f, "{} {}", pos.x, pos.y)?,
            Place::Id(id) => write!(f, "id {id:?}")?,
            Place::Widget { role: None, name } => write!(f, "{name:?}")?,
            Place::Widget { role: Some(role), name } => write!(f, "{role:?} {name:?}")?,
        }
        if let Some(n) = self.nth {
            write!(f, " nth {n}")?;
        }
        if self.offset != Vec2::ZERO {
            write!(f, " offset {} {}", self.offset.x, self.offset.y)?;
        }
        Ok(())
    }
}

impl From<Pos2> for At {
    fn from(pos: Pos2) -> Self {
        Self { place: Place::Pos(pos), offset: Vec2::ZERO, within: None, nth: None }
    }
}

impl From<&str> for At {
    fn from(name: &str) -> Self {
        Self { place: Place::Widget { role: None, name: name.to_owned() }, offset: Vec2::ZERO, within: None, nth: None }
    }
}

#[derive(Clone, Debug)]
enum Input {
    Event(Event),
    MoveTo(At),
    MoveBy(Vec2),
    /// Cover one of the `left` equal steps still to go to a place.
    Toward {
        at: At,
        left: usize,
    },
    Button {
        button: PointerButton,
        pressed: bool,
    },
    Key {
        key: egui::Key,
        pressed: bool,
    },
    Wheel {
        source: MouseWheelSource,
        unit: MouseWheelUnit,
        phase: TouchPhase,
        delta: Vec2,
    },
    /// Held from here on. What is held is known only when it is played: a part may be put where
    /// something is.
    Hold(Modifiers),
}

impl std::fmt::Display for Input {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MoveTo(at) => write!(f, "pointer to {at}"),
            Self::MoveBy(by) => write!(f, "pointer by {} {}", by.x, by.y),
            Self::Toward { at, left } => write!(f, "pointer toward {at}, {left} to go"),
            Self::Button { button, pressed } => {
                write!(f, "{} {button:?}", if *pressed { "press" } else { "release" })
            }
            Self::Key { key, pressed } => {
                write!(f, "key {key:?} {}", if *pressed { "down" } else { "up" })
            }
            Self::Wheel { source, unit, phase, delta } => {
                write!(f, "wheel {} {} {unit:?} {phase:?} {source:?}", delta.x, delta.y)
            }
            Self::Hold(modifiers) => write!(f, "hold {modifiers:?}"),
            Self::Event(event) => write!(f, "{event:?}"),
        }
    }
}

#[derive(Clone, Debug)]
enum Expect {
    There(At),
    Gone(At),
    Call(String),
    NoCall(String),
}

impl Expect {
    fn met<State>(&self, harness: &Harness<'_, State>, calls: &mut Vec<Call>) -> bool {
        match self {
            Self::There(at) => !at.matching(&widgets(harness)).is_empty(),
            Self::Gone(at) => at.matching(&widgets(harness)).is_empty(),
            Self::Call(name) => {
                let found = calls.iter().position(|call| call.is(name));
                // What comes next has to be called after it.
                found.map(|at| calls.drain(..=at)).is_some()
            }
            Self::NoCall(name) => !calls.iter().any(|call| call.is(name)),
        }
    }
}

impl std::fmt::Display for Expect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::There(at) => write!(f, "{at} to be there"),
            Self::Gone(at) => write!(f, "{at} to be gone"),
            Self::Call(name) => write!(f, "{name} to be called"),
            Self::NoCall(name) => write!(f, "{name} not to be called"),
        }
    }
}

#[derive(Clone, Debug)]
enum Step {
    Frame(Vec<Input>),
    Expect(Expect),
    /// Until it is so, however many frames that takes.
    Wait(Expect),
    Part(String, Vec<Step>),
}

/// How long a script waits for things.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Frames, for what the UI does by itself.
    pub frames: usize,
    /// Time, for what a thread does.
    pub wait: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self { frames: 60, wait: Duration::from_secs(30) }
    }
}

/// The steps one after another, each with the parts it is in: `log in / password`.
fn flat(steps: Vec<Step>, within: &str, out: &mut Vec<(String, Step)>) {
    for step in steps {
        match step {
            Step::Part(name, steps) if within.is_empty() => flat(steps, &name, out),
            Step::Part(name, steps) => flat(steps, &format!("{within} / {name}"), out),
            step => out.push((within.to_owned(), step)),
        }
    }
}

/// Put `by` in place of every part `name`; how many there were.
fn replace(steps: &mut [Step], name: &str, by: &[Step]) -> usize {
    let mut found = 0;
    for step in steps {
        if let Step::Part(part, inner) = step {
            if part == name {
                *inner = by.to_vec();
                found += 1;
            } else {
                found += replace(inner, name, by);
            }
        }
    }
    found
}

fn part_names(steps: &[Step], out: &mut Vec<String>) {
    for step in steps {
        if let Step::Part(name, inner) = step {
            if !out.contains(name) {
                out.push(name.clone());
            }
            part_names(inner, out);
        }
    }
}

/// A script of input: what happens in each frame, and what is to come of it.
///
/// Every method but the `expect` ones adds at least one frame; what must happen in one and the same frame goes into
/// [`Script::events`]. Two clicks one right after the other are a double click: [`Script::wait`]
/// 20 frames between them for two single ones.
///
/// A script is a value: keep a long one in a variable, or have a function make it from what
/// differs, and put scripts together with [`Script::then`]. A step that is to be done in another
/// way at times is a [`Script::part`], and [`Script::with`] changes it.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Script {
    steps: Vec<Step>,
}

impl Script {
    pub fn new() -> Self {
        Self::default()
    }

    fn frame(mut self, input: Input) -> Self {
        self.steps.push(Step::Frame(vec![input]));
        self
    }

    /// The pointer resting at `at`.
    pub fn move_to(self, at: impl Into<At>) -> Self {
        // Two frames: egui hit-tests against the widgets of the frame before.
        self.frame(Input::MoveTo(at.into())).wait(1)
    }

    /// The pointer moved by `by`.
    pub fn move_by(self, by: Vec2) -> Self {
        self.frame(Input::MoveBy(by))
    }

    /// `button` pressed where the pointer is.
    pub fn press(self, button: PointerButton) -> Self {
        self.frame(Input::Button { button, pressed: true })
    }

    /// `button` let go where the pointer is.
    pub fn release(self, button: PointerButton) -> Self {
        self.frame(Input::Button { button, pressed: false })
    }

    /// `button` pressed and let go where the pointer is.
    pub fn click_button(self, button: PointerButton) -> Self {
        self.press(button).release(button)
    }

    /// The pointer moved to `at`, and a click there.
    pub fn click(self, at: impl Into<At>) -> Self {
        self.move_to(at).click_button(PointerButton::Primary)
    }

    /// Press `button` where the pointer is, move by each of `steps`, and let go.
    pub fn drag(self, button: PointerButton, steps: &[Vec2]) -> Self {
        steps.iter().fold(self.press(button), |s, &step| s.move_by(step)).release(button)
    }

    /// Drag `from` one place `to` another with the primary button, in `frames` even steps.
    pub fn drag_to(self, from: impl Into<At>, to: impl Into<At>, frames: usize) -> Self {
        let at = to.into();
        let pressed = self.move_to(from).press(PointerButton::Primary);
        (1..=frames.max(1))
            .rev()
            .fold(pressed, |s, left| s.frame(Input::Toward { at: at.clone(), left }))
            .release(PointerButton::Primary)
    }

    /// `modifiers` held from here on, until the next `hold`.
    pub fn hold(self, modifiers: Modifiers) -> Self {
        self.frame(Input::Hold(modifiers))
    }

    /// `key` pressed and let go.
    pub fn key(mut self, key: egui::Key) -> Self {
        self.steps.push(Step::Frame([true, false].map(|pressed| Input::Key { key, pressed }).to_vec()));
        self
    }

    /// `text` typed, one character a frame, into whatever has the focus.
    pub fn type_text(self, text: &str) -> Self {
        text.chars().fold(self, |s, c| s.frame(Input::Event(Event::Text(c.to_string()))))
    }

    /// One scroll event.
    pub fn wheel(self, source: MouseWheelSource, unit: MouseWheelUnit, phase: TouchPhase, delta: Vec2) -> Self {
        self.frame(Input::Wheel { source, unit, phase, delta })
    }

    /// Fingers put down, moved by each of `steps`, and lifted.
    pub fn swipe(self, source: MouseWheelSource, steps: &[Vec2]) -> Self {
        use MouseWheelUnit::Point;
        let begun = self.wheel(source, Point, TouchPhase::Start, Vec2::ZERO);
        let moved = steps.iter().fold(begun, |s, &step| s.wheel(source, Point, TouchPhase::Move, step));
        moved.wheel(source, Point, TouchPhase::End, Vec2::ZERO)
    }

    /// A pinch by this factor.
    pub fn zoom(self, by: f32) -> Self {
        self.frame(Input::Event(Event::Zoom(by)))
    }

    /// One frame with all of `events`.
    pub fn events(mut self, events: Vec<Event>) -> Self {
        self.steps.push(Step::Frame(events.into_iter().map(Input::Event).collect()));
        self
    }

    /// `frames` frames without input.
    pub fn wait(mut self, frames: usize) -> Self {
        self.steps.extend(std::iter::repeat_n(Step::Frame(Vec::new()), frames));
        self
    }

    /// What `script` does, after this. Modifiers held stay so, from one into the other.
    pub fn then(mut self, script: Self) -> Self {
        self.steps.extend(script.steps);
        self
    }

    /// As [`Script::then`], as a part of this name, which [`Script::with`] can change. The trace
    /// and what is said of a failure name the part too. Parts may have parts.
    ///
    /// An empty script holds a place that is filled in later, or not.
    pub fn part(mut self, name: impl Into<String>, script: Self) -> Self {
        self.steps.push(Step::Part(name.into(), script.steps));
        self
    }

    /// This script with `script` in place of its part `name`, everywhere that it is.
    ///
    /// # Panics
    /// When there is no such part.
    pub fn with(mut self, name: &str, script: Self) -> Self {
        if replace(&mut self.steps, name, &script.steps) == 0 {
            let mut names = Vec::new();
            part_names(&self.steps, &mut names);
            panic!("the script has no part {name:?}, only {names:?}");
        }
        self
    }

    /// This script once with each of `ways` to do its part `name`, for
    /// [`Suite::play_all`](crate::Suite::play_all): they are named `name: way`.
    ///
    /// # Panics
    /// When there is no such part.
    pub fn variants<'w>(&self, name: &str, ways: impl IntoIterator<Item = (&'w str, Self)>) -> Vec<(String, Self)> {
        ways.into_iter().map(|(way, script)| (format!("{name}: {way}"), self.clone().with(name, script))).collect()
    }

    fn expected(mut self, expect: Expect) -> Self {
        self.steps.push(Step::Expect(expect));
        self
    }

    /// The widget must be there now, or come within the frames that the suite gives the UI to
    /// [settle](crate::Suite::settle); the script goes on as soon as it is.
    pub fn expect(self, widget: impl Into<At>) -> Self {
        self.expected(Expect::There(named(widget)))
    }

    /// The widget must be gone, or go as soon.
    pub fn expect_gone(self, widget: impl Into<At>) -> Self {
        self.expected(Expect::Gone(named(widget)))
    }

    /// The function must have been called since the last call that was expected, or be called as
    /// soon: several of these in a row are the order of the calls. By its name (`save`) or with
    /// the arguments as the trace has them (`save(path="a")`). See [`Suite::calls`](crate::Suite::calls).
    pub fn expect_call(self, function: &str) -> Self {
        self.expected(Expect::Call(function.to_owned()))
    }

    /// The function must not have been called since the last call that was expected.
    pub fn expect_no_call(self, function: &str) -> Self {
        self.expected(Expect::NoCall(function.to_owned()))
    }

    /// Wait until the widget is there, for as long as it takes: for a thread that computes
    /// something, which is done after another number of frames every time.
    ///
    /// The frames until then are played, but neither recorded nor compared, nor is what is asked of
    /// the system or called in them ([`Script::expect_call`] knows of the calls). One frame with
    /// the widget is recorded, always the same number then. Where the UI itself is to take a
    /// certain number of frames, use [`Script::expect`].
    ///
    /// Put it right after what begins the work: what the thread changes in a recorded frame before
    /// is compared. The test fails after a time by the clock:
    /// [`Suite::patience`](crate::Suite::patience).
    pub fn wait_for(mut self, widget: impl Into<At>) -> Self {
        self.steps.push(Step::Wait(Expect::There(named(widget))));
        self
    }

    /// As [`Script::wait_for`], until the widget is gone. If it may not have come yet, wait for
    /// what comes in its place instead.
    pub fn wait_until_gone(mut self, widget: impl Into<At>) -> Self {
        self.steps.push(Step::Wait(Expect::Gone(named(widget))));
        self
    }

    /// Play it without a [`Suite`](crate::Suite), recording and comparing nothing: to bring the
    /// harness to where other scripts start. It ends with the last step, without settling, and
    /// the functions called are not known.
    ///
    /// # Panics
    /// When a widget it names is not there, or something it expects does not come.
    pub fn run<State>(self, harness: &mut Harness<'_, State>) -> Effort {
        self.play(Limits::default(), harness, |_, harness| {
            harness.step();
            Vec::new()
        })
    }

    /// Play it. `step` runs a frame that is given this input, and tells what was called in it.
    /// Without a note, the frame is not to be recorded.
    pub(crate) fn play<'a, State>(
        self,
        limits: Limits,
        harness: &mut Harness<'a, State>,
        mut step: impl FnMut(Option<String>, &mut Harness<'a, State>) -> Vec<Call>,
    ) -> Effort {
        // Before anything else, a hand rests on the mouse with the pointer in the middle.
        let mut pointer =
            harness.ctx.input(|i| i.pointer.latest_pos()).unwrap_or_else(|| harness.ctx.content_rect().center());
        let mut meter = Meter::new(harness, pointer);
        let mut held = harness.ctx.input(|i| i.modifiers);
        let mut calls = Vec::new();
        let mut steps = Vec::new();
        flat(self.steps, "", &mut steps);
        for (part, next) in steps {
            let part = if part.is_empty() { part } else { format!("{part}: ") };
            let frame = match next {
                Step::Frame(frame) => frame,
                Step::Part(..) => unreachable!("the parts have been laid flat"),
                Step::Expect(expect) => {
                    let mut waited = 0;
                    while !expect.met(harness, &mut calls) {
                        assert!(
                            waited < limits.frames && !matches!(expect, Expect::NoCall(_)),
                            "{part}expected {expect}, but after {waited} more frames there are:\n{}",
                            there_is(harness, &calls),
                        );
                        waited += 1;
                        calls.extend(step(Some(format!("{part}wait for {expect}")), harness));
                    }
                    continue;
                }
                Step::Wait(expect) => {
                    let since = Instant::now();
                    let mut frames = 0;
                    while !expect.met(harness, &mut calls) {
                        assert!(
                            since.elapsed() < limits.wait,
                            "{part}waited for {expect}, but after {:.1} s and {frames} frames there are:\n{}",
                            since.elapsed().as_secs_f32(),
                            there_is(harness, &calls),
                        );
                        std::thread::sleep(Duration::from_millis(2));
                        frames += 1;
                        calls.extend(step(None, harness));
                    }
                    // Even if there was nothing to wait for: the frames after it count on.
                    calls.extend(step(Some(format!("{part}waited for {expect}")), harness));
                    continue;
                }
            };
            let note = frame.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
            let note = format!("{part}{note}").trim_end().to_owned();
            let mut events = Vec::new();
            for input in frame {
                events.push(match input {
                    Input::Event(event) => {
                        match event {
                            Event::PointerMoved(pos) => {
                                pointer = pos;
                                meter.aim_within(None);
                            }
                            Event::ModifiersChanged(modifiers) => held = modifiers,
                            _ => {}
                        }
                        event
                    }
                    Input::MoveTo(at) => {
                        let (to, _) = at.find(harness);
                        pointer = to;
                        // Of a widget, egui tells better what can be hit.
                        meter.aim_within(at.within);
                        Event::PointerMoved(pointer)
                    }
                    Input::MoveBy(by) => {
                        pointer += by;
                        meter.aim_within(None);
                        Event::PointerMoved(pointer)
                    }
                    Input::Toward { at, left } => {
                        let (to, size) = at.find(harness);
                        pointer += (to - pointer) / left as f32;
                        meter.aim_within(size);
                        Event::PointerMoved(pointer)
                    }
                    Input::Button { button, pressed } => {
                        Event::PointerButton { pos: pointer, button, pressed, modifiers: held }
                    }
                    Input::Key { key, pressed } => {
                        Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: held }
                    }
                    Input::Wheel { source, unit, phase, delta } => {
                        Event::MouseWheel { unit, delta, phase, source, modifiers: held }
                    }
                    Input::Hold(modifiers) => {
                        held = modifiers;
                        Event::ModifiersChanged(modifiers)
                    }
                });
            }
            // Not `Harness::event`: that gives each event a frame of its own.
            harness.input_mut().events.extend(events.iter().cloned());
            calls.extend(step(Some(note), harness));
            meter.frame(&events, harness);
        }
        meter.finish()
    }
}

fn there_is<State>(harness: &Harness<'_, State>, calls: &[Call]) -> String {
    let calls: Vec<_> = calls.iter().map(|call| format!("  {}", call.text)).collect();
    format!("{}\nand since the last expected call were called:\n{}", listed(&widgets(harness)), calls.join("\n"))
}

fn named(widget: impl Into<At>) -> At {
    let at = widget.into();
    assert!(!matches!(at.place, Place::Pos(_)), "a widget is expected by its name or id, not at {at}");
    at
}
