//! Input, frame by frame.

use egui::accesskit::Role;
use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, Vec2};
use egui_kittest::Harness;

use crate::seen::widgets;

/// A place on the screen: a position, or the middle of a widget by its name.
///
/// A widget is looked up when the script gets there, so it may be one that an earlier step
/// opened.
#[derive(Clone, Debug)]
pub struct At {
    place: Place,
    offset: Vec2,
}

#[derive(Clone, Debug)]
enum Place {
    Pos(Pos2),
    Widget { role: Option<Role>, name: String },
}

impl At {
    /// The widget of this role and name, where the name alone is not enough.
    pub fn role(role: Role, name: impl Into<String>) -> Self {
        Self { place: Place::Widget { role: Some(role), name: name.into() }, offset: Vec2::ZERO }
    }

    /// This far from there.
    pub fn offset(mut self, by: Vec2) -> Self {
        self.offset += by;
        self
    }

    fn find<State>(&self, harness: &Harness<'_, State>) -> Pos2 {
        let (role, name) = match &self.place {
            Place::Pos(pos) => return *pos + self.offset,
            Place::Widget { role, name } => (*role, name),
        };
        let all = widgets(harness);
        let mut found: Vec<_> =
            all.iter().filter(|w| w.name == *name && role.is_none_or(|role| w.role == role)).collect();
        // A text next to a widget it names is not what is meant.
        if found.len() > 1 && found.iter().filter(|w| w.role != Role::Label).count() == 1 {
            found.retain(|w| w.role != Role::Label);
        }
        match found[..] {
            [widget] => widget.rect.center() + self.offset,
            _ => {
                let there: Vec<_> = all.iter().map(|w| format!("  {}", w.key)).collect();
                panic!("{} widgets are {self}, not one. There are:\n{}", found.len(), there.join("\n"))
            }
        }
    }
}

impl std::fmt::Display for At {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.place {
            Place::Pos(pos) => write!(f, "{} {}", pos.x, pos.y)?,
            Place::Widget { role: None, name } => write!(f, "{name:?}")?,
            Place::Widget { role: Some(role), name } => write!(f, "{role:?} {name:?}")?,
        }
        if self.offset != Vec2::ZERO {
            write!(f, " offset {} {}", self.offset.x, self.offset.y)?;
        }
        Ok(())
    }
}

impl From<Pos2> for At {
    fn from(pos: Pos2) -> Self {
        Self { place: Place::Pos(pos), offset: Vec2::ZERO }
    }
}

impl From<&str> for At {
    fn from(name: &str) -> Self {
        Self { place: Place::Widget { role: None, name: name.to_owned() }, offset: Vec2::ZERO }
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
        modifiers: Modifiers,
    },
}

impl std::fmt::Display for Input {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MoveTo(at) => write!(f, "pointer to {at}"),
            Self::MoveBy(by) => write!(f, "pointer by {} {}", by.x, by.y),
            Self::Toward { at, left } => write!(f, "pointer toward {at}, {left} to go"),
            Self::Button { button, pressed, .. } => {
                write!(f, "{} {button:?}", if *pressed { "press" } else { "release" })
            }
            Self::Event(Event::Key { key, pressed, .. }) => {
                write!(f, "key {key:?} {}", if *pressed { "down" } else { "up" })
            }
            Self::Event(Event::MouseWheel { unit, delta, phase, source, .. }) => {
                write!(f, "wheel {} {} {unit:?} {phase:?} {source:?}", delta.x, delta.y)
            }
            Self::Event(event) => write!(f, "{event:?}"),
        }
    }
}

/// A script of input: what happens in each frame.
///
/// Every method adds at least one frame; what must happen in one and the same frame goes into
/// [`Script::events`]. Two clicks one right after the other are a double click: [`Script::wait`]
/// 20 frames between them for two single ones.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Script {
    frames: Vec<Vec<Input>>,
    held: Modifiers,
}

impl Script {
    pub fn new() -> Self {
        Self::default()
    }

    fn frame(mut self, input: Input) -> Self {
        self.frames.push(vec![input]);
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
        let modifiers = self.held;
        self.frame(Input::Button { button, pressed: true, modifiers })
    }

    /// `button` let go where the pointer is.
    pub fn release(self, button: PointerButton) -> Self {
        let modifiers = self.held;
        self.frame(Input::Button { button, pressed: false, modifiers })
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
    pub fn hold(mut self, modifiers: Modifiers) -> Self {
        self.held = modifiers;
        self.frame(Input::Event(Event::ModifiersChanged(modifiers)))
    }

    /// `key` pressed and let go.
    pub fn key(self, key: egui::Key) -> Self {
        let modifiers = self.held;
        let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.events(vec![event(true), event(false)])
    }

    /// `text` typed, one character a frame, into whatever has the focus.
    pub fn type_text(self, text: &str) -> Self {
        text.chars().fold(self, |s, c| s.frame(Input::Event(Event::Text(c.to_string()))))
    }

    /// One scroll event.
    pub fn wheel(self, source: MouseWheelSource, unit: MouseWheelUnit, phase: TouchPhase, delta: Vec2) -> Self {
        let modifiers = self.held;
        self.frame(Input::Event(Event::MouseWheel { unit, delta, phase, source, modifiers }))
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
        self.frames.push(events.into_iter().map(Input::Event).collect());
        self
    }

    /// `frames` frames without input.
    pub fn wait(mut self, frames: usize) -> Self {
        self.frames.extend(std::iter::repeat_n(Vec::new(), frames));
        self
    }

    /// Play it, and call `after` with what each frame was given once it has run.
    pub(crate) fn play<State>(
        self,
        harness: &mut Harness<'_, State>,
        mut after: impl FnMut(String, &Harness<'_, State>),
    ) {
        let mut pointer = Pos2::ZERO;
        for frame in self.frames {
            let note = frame.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
            for input in frame {
                let event = match input {
                    Input::Event(event) => {
                        if let Event::PointerMoved(pos) = event {
                            pointer = pos;
                        }
                        event
                    }
                    Input::MoveTo(at) => {
                        pointer = at.find(harness);
                        Event::PointerMoved(pointer)
                    }
                    Input::MoveBy(by) => {
                        pointer += by;
                        Event::PointerMoved(pointer)
                    }
                    Input::Toward { at, left } => {
                        pointer += (at.find(harness) - pointer) / left as f32;
                        Event::PointerMoved(pointer)
                    }
                    Input::Button { button, pressed, modifiers } => {
                        Event::PointerButton { pos: pointer, button, pressed, modifiers }
                    }
                };
                // Not `Harness::event`: that gives each event a frame of its own.
                harness.input_mut().events.push(event);
            }
            harness.step();
            after(note, harness);
        }
    }
}
