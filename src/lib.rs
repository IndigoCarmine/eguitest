#![doc = include_str!("../README.md")]

mod calls;
mod effort;
mod replay;
mod script;
pub mod scripts;
mod seen;
mod suite;
mod trace;

pub use effort::{Aim, Effort, Pace};
pub use egui_kittest::{self, Harness, HarnessBuilder};
pub use eguitest_id::TestId;
pub use replay::REPLAY_ENV_VAR;
pub use script::{At, Script};
pub use seen::{Seen, Widget};
pub use suite::{IGNORE_NAMES_ENV_VAR, Suite, UPDATE_ENV_VAR};

/// Frames a second that [`harness`] plays at.
pub const FPS: f32 = 60.0;

/// A harness builder playing 60 frames a second.
///
/// The one of `egui_kittest` plays 4, at which wheel smoothing and momentum are over in a frame
/// and no longer show in a trace. It also panics at a widget without a name and at a character
/// that no font has (Japanese, with the fonts of egui alone); here neither does, so that an app
/// can be recorded as it is.
pub fn harness<State>() -> HarnessBuilder<State> {
    Harness::<State>::builder().with_step_dt(1.0 / FPS).with_accessibility_check(false).allow_missing_glyphs()
}
