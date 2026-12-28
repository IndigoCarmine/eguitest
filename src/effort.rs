//! How much work a script is for the hand.
//!
//! The counts and distances are exact: they follow from the input and from where the widgets are.
//! [`Effort::bits`] and [`Effort::seconds`] are models of a person, for comparing one way of doing
//! a thing with another; they are not a measurement of anyone.

use std::fmt::Write as _;

use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;

/// One aimed movement: to where a button is pressed, or let go after a drag.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Aim {
    /// Straight from where the pointer was at the last press, release, key or scroll.
    pub distance: f32,
    /// The part of the widget that takes the press, as far as it is in sight; for a place given
    /// with [`At::within`](crate::At::within), that. `None` where nothing tells how exact it has
    /// to be.
    pub target: Option<Vec2>,
    /// Whether a button is held on the way.
    pub drag: bool,
}

impl Aim {
    /// The smaller side of the target, which decides how exact one has to be.
    pub fn width(&self) -> Option<f32> {
        self.target.map(Vec2::min_elem)
    }

    /// Fitts' index of difficulty, `log2(distance / width + 1)`: 0 for what is under the pointer
    /// already, one more for about twice as far or half as large.
    pub fn bits(&self) -> Option<f64> {
        let width = self.width().filter(|width| *width > 0.0)?;
        Some((f64::from(self.distance) / f64::from(width) + 1.0).log2())
    }
}

/// What a script asks of the hand.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Effort {
    /// How far the pointer goes, in points, along the way it takes.
    pub travel: f32,
    /// The part of `travel` with a button held.
    pub dragged: f32,
    /// Buttons pressed and let go about where they were pressed. A double click is two.
    pub clicks: usize,
    /// Buttons pressed and let go somewhere else.
    pub drags: usize,
    pub aims: Vec<Aim>,
    /// Keys pressed, the modifiers among them, and one for each character typed.
    pub keys: usize,
    /// Keys pressed while a modifier or another key is held: `Ctrl+S` is one.
    pub chords: usize,
    /// The most keys held at once: 3 for `Ctrl+Shift+S`.
    pub keys_at_once: usize,
    /// How often the hand goes from the mouse to the keyboard or back. A modifier alone does not
    /// count, nor does what the first one is.
    pub switches: usize,
    /// Notches of the wheel.
    pub notches: f32,
    /// How far is scrolled by finger, in points.
    pub swiped: f32,
    /// Steps of a pinch.
    pub pinches: usize,
}

/// How fast a person is, for [`Effort::seconds`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// Seconds for a key.
    pub key: f64,
    /// Seconds to press a mouse button, or to let it go.
    pub button: f64,
    /// Seconds from the mouse to the keyboard, or back.
    pub switch: f64,
    /// Bits a second when aiming (the throughput of Fitts' law).
    pub throughput: f64,
}

impl Default for Pace {
    /// The Keystroke-Level Model (Card, Moran and Newell) for the hand: 0.28 s for a key is what
    /// Kieras recommends for most users, and 0.4 s between mouse and keyboard. 0.1 s for a button
    /// is the value commonly given with it. The throughput is the 4.3 bits a second of MacKenzie
    /// and Soukoreff's analysis of the mouse data of Card, English and Burr. People and devices
    /// differ a lot: measure your own where the seconds themselves matter.
    fn default() -> Self {
        Self { key: 0.28, button: 0.1, switch: 0.4, throughput: 4.3 }
    }
}

impl Effort {
    /// The difficulty of all aims together, in bits. Those of unknown exactness count nothing: see
    /// [`Effort::unknown_aims`].
    pub fn bits(&self) -> f64 {
        // The sum of nothing is -0.0.
        self.aims.iter().filter_map(Aim::bits).sum::<f64>() + 0.0
    }

    /// The smallest target there is to hit, by its smaller side.
    pub fn smallest(&self) -> Option<f32> {
        self.aims.iter().filter_map(Aim::width).min_by(f32::total_cmp)
    }

    /// Aims of which it is not known how exact they have to be. [`Effort::bits`] and
    /// [`Effort::seconds`] are too low by them.
    pub fn unknown_aims(&self) -> usize {
        self.aims.iter().filter(|aim| aim.bits().is_none()).count()
    }

    /// About how long it takes who knows what to do. Without thinking, looking for things, waiting
    /// for the app, and scrolling or pinching, for which there is no such simple model.
    pub fn seconds(&self, pace: &Pace) -> f64 {
        self.bits() / pace.throughput
            + self.keys as f64 * pace.key
            + (self.clicks + self.drags) as f64 * 2.0 * pace.button
            + self.switches as f64 * pace.switch
    }

    /// The numbers with a name each, as they are written to a trace.
    pub(crate) fn numbers(&self) -> Vec<(&'static str, f64)> {
        let mut numbers = vec![
            ("travel", self.travel.into()),
            ("dragged", self.dragged.into()),
            ("clicks", self.clicks as f64),
            ("drags", self.drags as f64),
            ("bits", self.bits()),
            ("unknown aims", self.unknown_aims() as f64),
            ("keys", self.keys as f64),
            ("chords", self.chords as f64),
            ("keys at once", self.keys_at_once as f64),
            ("switches", self.switches as f64),
            ("notches", self.notches.into()),
            ("swiped", self.swiped.into()),
            ("pinches", self.pinches as f64),
        ];
        numbers.extend(self.smallest().map(|width| ("smallest target", width.into())));
        numbers
    }
}

/// A table of `efforts` in Markdown, in the order given.
pub(crate) fn table<'a>(efforts: impl Iterator<Item = (&'a str, &'a Effort)>, pace: &Pace) -> String {
    let mut out = String::from(
        "| script | travel | clicks | drags | smallest target | bits | keys | chords | at once | switches | seconds |\n\
         | --- | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: |\n",
    );
    for (name, e) in efforts {
        let smallest = e.smallest().map_or("-".to_owned(), |width| format!("{width:.1}"));
        // A sum that leaves something out is a lower bound.
        let least =
            if e.unknown_aims() > 0 || e.notches > 0.0 || e.swiped > 0.0 || e.pinches > 0 { "≥ " } else { "" };
        let _ = writeln!(
            out,
            "| {} | {:.0} | {} | {} | {smallest} | {}{:.2} | {} | {} | {} | {} | {least}{:.2} |",
            name.replace('|', "\\|"),
            e.travel,
            e.clicks,
            e.drags,
            if e.unknown_aims() > 0 { "≥ " } else { "" },
            e.bits(),
            e.keys,
            e.chords,
            e.keys_at_once,
            e.switches,
            e.seconds(pace),
        );
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Device {
    Mouse,
    Keyboard,
}

/// Follows the input of a script.
pub(crate) struct Meter {
    effort: Effort,
    pointer: Pos2,
    /// Where the aim under way began.
    from: Pos2,
    /// The size the script gives the place it is moving to.
    within: Option<Vec2>,
    pressed: Vec<(PointerButton, f32)>,
    modifiers: Modifiers,
    keys: Vec<Key>,
    device: Option<Device>,
    max_click_dist: f32,
}

impl Meter {
    pub fn new<State>(harness: &Harness<'_, State>, pointer: Pos2) -> Self {
        Self {
            effort: Effort::default(),
            pointer,
            from: pointer,
            within: None,
            pressed: Vec::new(),
            modifiers: harness.ctx.input(|i| i.modifiers),
            keys: Vec::new(),
            device: None,
            max_click_dist: harness.ctx.options(|o| o.input_options.max_click_dist),
        }
    }

    pub fn finish(self) -> Effort {
        self.effort
    }

    /// How exact the place has to be hit that the pointer goes to next.
    pub fn aim_within(&mut self, size: Option<Vec2>) {
        self.within = size;
    }

    /// Take the input of a frame, once the frame has run (egui knows then what it hit).
    pub fn frame<State>(&mut self, events: &[Event], harness: &Harness<'_, State>) {
        for (n, event) in events.iter().enumerate() {
            match event {
                Event::PointerMoved(pos) => self.go(*pos),
                Event::PointerButton { pos, button, pressed, modifiers } => {
                    self.go(*pos);
                    self.hold(*modifiers);
                    self.use_device(Device::Mouse);
                    if *pressed { self.press(*button, hit(harness)) } else { self.release(*button) }
                }
                Event::ModifiersChanged(modifiers) => self.hold(*modifiers),
                Event::Key { key, pressed: true, repeat: false, modifiers, .. } => {
                    self.hold(*modifiers);
                    if !self.keys.contains(key) {
                        self.keys.push(*key);
                        self.key();
                    }
                }
                Event::Key { key, pressed: false, .. } => self.keys.retain(|held| held != key),
                // The key it comes from may be there too, and is counted then.
                Event::Text(text) if !events[..n].iter().any(|e| matches!(e, Event::Key { pressed: true, .. })) => {
                    self.typed(text);
                }
                Event::Copy | Event::Cut | Event::Paste(_) => {
                    // How egui is given Ctrl+C and the like.
                    self.hold(Modifiers::COMMAND);
                    self.key();
                    self.hold(Modifiers::NONE);
                }
                Event::MouseWheel { unit, delta, modifiers, .. } => {
                    self.hold(*modifiers);
                    self.use_device(Device::Mouse);
                    match unit {
                        MouseWheelUnit::Line => self.effort.notches += delta.length(),
                        MouseWheelUnit::Point => self.effort.swiped += delta.length(),
                        MouseWheelUnit::Page => {
                            self.effort.swiped += delta.length() * harness.ctx.content_rect().height();
                        }
                    }
                    self.rest();
                }
                Event::Zoom(_) => {
                    self.use_device(Device::Mouse);
                    self.effort.pinches += 1;
                    self.rest();
                }
                _ => {}
            }
        }
    }

    fn go(&mut self, to: Pos2) {
        let by = self.pointer.distance(to);
        self.effort.travel += by;
        if !self.pressed.is_empty() {
            self.effort.dragged += by;
        }
        // As egui has it: gone too far once, it is no click any more.
        self.pointer = to;
        let far = self.from.distance(to);
        for (_, farthest) in &mut self.pressed {
            *farthest = farthest.max(far);
        }
    }

    /// Something else was done: the next aim begins here. A drag goes on.
    fn rest(&mut self) {
        if self.pressed.is_empty() {
            self.from = self.pointer;
        }
    }

    fn aim(&mut self, target: Option<Vec2>, drag: bool) {
        let target = self.within.take().or(target);
        self.effort.aims.push(Aim { distance: self.from.distance(self.pointer), target, drag });
        self.from = self.pointer;
    }

    fn press(&mut self, button: PointerButton, hit: Option<Vec2>) {
        self.aim(hit, false);
        self.pressed.push((button, 0.0));
    }

    fn release(&mut self, button: PointerButton) {
        let Some(at) = self.pressed.iter().position(|(held, _)| *held == button) else {
            return;
        };
        let (_, farthest) = self.pressed.remove(at);
        if farthest > self.max_click_dist {
            self.effort.drags += 1;
            self.aim(None, true);
        } else {
            self.effort.clicks += 1;
            self.from = self.pointer;
            self.within = None;
        }
    }

    /// The modifier keys go down that are new.
    fn hold(&mut self, modifiers: Modifiers) {
        let (was, is) = (modifier_keys(self.modifiers), modifier_keys(modifiers));
        let new = was.iter().zip(is).filter(|(was, is)| *is && !**was).count();
        self.modifiers = modifiers;
        self.effort.keys += new;
        self.at_once();
    }

    fn key(&mut self) {
        self.use_device(Device::Keyboard);
        self.rest();
        self.effort.keys += 1;
        if self.keys.len() > 1 || modifier_keys(self.modifiers).contains(&true) {
            self.effort.chords += 1;
        }
        self.at_once();
    }

    fn typed(&mut self, text: &str) {
        for c in text.chars() {
            // Which other characters want Shift is up to the keyboard.
            let shift = c.is_uppercase() && !self.modifiers.shift;
            if shift {
                self.effort.keys += 1;
                self.effort.chords += 1;
                self.effort.keys_at_once = self.effort.keys_at_once.max(2);
            }
            self.use_device(Device::Keyboard);
            self.rest();
            self.effort.keys += 1;
            self.effort.keys_at_once = self.effort.keys_at_once.max(1);
        }
    }

    fn at_once(&mut self) {
        let held = self.keys.len() + modifier_keys(self.modifiers).iter().filter(|held| **held).count();
        self.effort.keys_at_once = self.effort.keys_at_once.max(held);
    }

    fn use_device(&mut self, device: Device) {
        if self.device.is_some_and(|before| before != device) {
            self.effort.switches += 1;
        }
        self.device = Some(device);
    }
}

/// Alt, Shift, Ctrl and the Mac's command key. `command` is one of the last two, not a key.
fn modifier_keys(m: Modifiers) -> [bool; 4] {
    [m.alt, m.shift, m.ctrl || (m.command && !m.mac_cmd), m.mac_cmd]
}

/// The size of what egui takes a press now to be for.
fn hit<State>(harness: &Harness<'_, State>) -> Option<Vec2> {
    let widget = harness.ctx.viewport(|viewport| viewport.hits.click.or(viewport.hits.drag))?;
    let scale = harness.ctx.layer_transform_to_global(widget.layer_id).map_or(1.0, |to_global| to_global.scaling);
    Some(widget.interact_rect.size() * scale)
}
