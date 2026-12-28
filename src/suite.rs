//! Scripts played and compared with a file.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::ViewportId;
use egui_kittest::Harness;

use crate::calls::{Call, Calls};
use crate::effort::{Effort, Pace, table};
use crate::replay::Replay;
use crate::script::{Limits, Script};
use crate::seen::{Seen, Widget, repaint_causes, see_calls, see_output, see_widgets};
use crate::trace::{Frame, Trace, compare, read, report, write};

/// Set to `1` or `all`, the tests record what differs instead of failing.
///
/// Set to the name of a trace file (`ui` for `tests/traces/ui.txt`), or to several with commas
/// between them, only those are recorded, whatever other tests run too: these compare as ever.
pub const UPDATE_ENV_VAR: &str = "EGUITEST_UPDATE";

/// Set to anything but `0`, another name of a widget that has an id is no failure: for CI, say.
pub const IGNORE_NAMES_ENV_VAR: &str = "EGUITEST_IGNORE_NAMES";

fn set(variable: &str) -> bool {
    std::env::var_os(variable).is_some_and(|v| !v.is_empty() && v != "0")
}

/// Whether `asked`, the value of [`UPDATE_ENV_VAR`], is for the trace file at `path`.
fn updates(asked: &str, path: &Path) -> bool {
    match asked.trim() {
        "" | "0" => false,
        "1" | "all" | "true" | "yes" => true,
        names => path.file_stem().is_some_and(|stem| names.split(',').any(|name| stem == name.trim())),
    }
}

type Observer<State> = Box<dyn Fn(&State, &mut Seen)>;
type LeaveOut = Box<dyn Fn(&Widget<'_>) -> bool>;

/// The scripts of one trace file.
///
/// [`Suite::check`] must be called at the end; a suite dropped without it panics, since it would
/// have tested nothing.
#[must_use]
pub struct Suite<State = ()> {
    path: PathBuf,
    traces: Vec<Trace>,
    observer: Option<Observer<State>>,
    widgets: bool,
    end_only: bool,
    left_out: Vec<LeaveOut>,
    layout: bool,
    tolerance: f64,
    limits: Limits,
    ignore_names: bool,
    calls: Vec<String>,
    repaints: bool,
    record_effort: bool,
    efforts: Vec<(String, Effort)>,
    /// Which crate and file it is of.
    name: String,
    replay: Option<Replay>,
    checked: bool,
}

impl<State> Suite<State> {
    /// The suite recorded in `file` of the crate at `root` (its `env!("CARGO_MANIFEST_DIR")`).
    pub fn new(root: &str, file: &str) -> Self {
        let root = std::path::Path::new(root);
        let name = std::path::Path::new(root.file_name().unwrap_or_default()).join(file).display().to_string();
        Self {
            path: root.join(file),
            traces: Vec::new(),
            observer: None,
            widgets: true,
            end_only: false,
            left_out: Vec::new(),
            layout: false,
            tolerance: 2e-3,
            limits: Limits::default(),
            ignore_names: set(IGNORE_NAMES_ENV_VAR),
            calls: Vec::new(),
            repaints: false,
            record_effort: false,
            efforts: Vec::new(),
            replay: Replay::from_env(&name),
            name,
            checked: false,
        }
    }

    /// Note this of the app's state after each frame too: what a canvas shows, say, which is no
    /// widget and so not seen otherwise.
    pub fn observe(mut self, observer: impl Fn(&State, &mut Seen) + 'static) -> Self {
        self.observer = Some(Box::new(observer));
        self
    }

    /// Draw the scripts with `named` in their name (`"all"` for all) to a page to look at, as
    /// [`REPLAY_ENV_VAR`](crate::REPLAY_ENV_VAR) does without a change to the test. Nothing is
    /// compared or recorded then, and [`Suite::check`] panics to say so, and where the page is.
    pub fn replay(mut self, named: impl Into<String>) -> Self {
        self.replay = Some(Replay::new(named.into(), &self.name));
        self
    }

    /// Whether to note the widgets (yes by default).
    pub fn widgets(mut self, widgets: bool) -> Self {
        self.widgets = widgets;
        self
    }

    /// Whether to record and compare only how each script ends, not the way there (no by default):
    /// for what a thread brings in at some frame that is another each time.
    ///
    /// End such a script with [`Script::wait_for`] what comes last. What is asked of the system and
    /// which functions are called is noted for each frame, so of these only the last ones are left.
    pub fn end_only(mut self, end_only: bool) -> Self {
        self.end_only = end_only;
        self
    }

    /// Leave these widgets out of the record: what a thread of its own shows whenever it is done,
    /// say. Not what is in them. May be given several times. Scripts still find them.
    ///
    /// Nothing tells any more when they change, so name as few as will do.
    pub fn leave_out(mut self, which: impl Fn(&Widget<'_>) -> bool + 'static) -> Self {
        self.left_out.push(Box::new(which));
        self
    }

    /// Whether to note where the widgets are, and how large (no by default).
    pub fn layout(mut self, layout: bool) -> Self {
        self.layout = layout;
        self
    }

    /// How much numbers may differ (0.002 by default): the recorded ones are rounded, and `exp`
    /// is not the same to the last bit on every OS.
    pub fn tolerance(mut self, tolerance: f64) -> Self {
        self.tolerance = tolerance;
        self
    }

    /// Whether another name of a widget that has an id ([`TestId`](crate::TestId)) is no failure (as
    /// [`IGNORE_NAMES_ENV_VAR`] has it by default). It is printed then, which `cargo test` shows
    /// with `--nocapture`, and an update still records it.
    ///
    /// Widgets without an id are told apart by their names, so theirs always count.
    pub fn ignore_names(mut self, ignore: bool) -> Self {
        self.ignore_names = ignore;
        self
    }

    /// After a script, go on for as long as the UI wants to repaint at once, but at most for this
    /// many frames (60 by default).
    pub fn settle(mut self, frames: usize) -> Self {
        self.limits.frames = frames;
        self
    }

    /// How long [`Script::wait_for`] and [`Script::wait_until_gone`] wait at most (30 seconds by
    /// default), by the clock on the wall.
    pub fn patience(mut self, limit: Duration) -> Self {
        self.limits.wait = limit;
        self
    }

    /// Note the calls of the functions marked `#[tracing::instrument]` in this crate or module
    /// (`"my_app"`, `"my_app::file"`; `""` for all there are), with their arguments and what they
    /// were called from. May be given several times.
    ///
    /// Only what is called while a script plays, and in the thread of the test.
    pub fn calls(mut self, of: impl Into<String>) -> Self {
        self.calls.push(of.into());
        self
    }

    /// Whether to write to each frame of the trace which code had asked for it by
    /// `request_repaint` (no by default). It is there to be read, not compared: a line number
    /// changes with any edit.
    pub fn repaints(mut self, repaints: bool) -> Self {
        self.repaints = repaints;
        self
    }

    /// Whether to record the [`Effort`] of each script too, in its last frame (no by default):
    /// the test then fails when a button gets smaller or farther away.
    pub fn record_effort(mut self, record: bool) -> Self {
        self.record_effort = record;
        self
    }

    /// The effort of a script that has been played.
    ///
    /// # Panics
    /// When there is none of this name.
    pub fn effort(&self, name: &str) -> &Effort {
        let found = self.efforts.iter().find(|(played, _)| played == name);
        &found.unwrap_or_else(|| panic!("no script {name:?} has been played")).1
    }

    /// The efforts of all scripts played, as a table in Markdown.
    pub fn effort_table(&self, pace: &Pace) -> String {
        table(self.efforts.iter().map(|(name, effort)| (name.as_str(), effort)), pace)
    }

    /// Play `script` and note what it does. The harness comes back, for further checks.
    ///
    /// # Panics
    /// When there is a script of this name already, a widget the script names is not there, or
    /// something it expects does not come.
    pub fn play<'a>(
        &mut self,
        name: impl Into<String>,
        mut harness: Harness<'a, State>,
        script: Script,
    ) -> Harness<'a, State> {
        let name = name.into();
        assert!(!name.contains(['\n', '\r']), "the name of a script is one line: {name:?}");
        assert!(self.traces.iter().all(|trace| trace.name != name), "two scripts are named {name:?}");
        let calls = Calls::new(self.calls.clone());
        let mut frames = vec![self.frame(String::new(), &[], &harness)];
        // Out of the suite, which the frames are noted by.
        let mut replay = self.replay.take();
        let mut film = replay.as_mut().and_then(|replay| replay.begin(&name).then_some(replay));
        if let Some(film) = &mut film {
            film.frame("", 0, None, &frames[0].seen, &mut harness);
        }
        let mut skipped = 0;
        let mut step = |note: Option<String>, harness: &mut Harness<'a, State>| {
            // An app that has a subscriber of its own keeps it, if nothing is to be noted.
            if self.calls.is_empty() {
                harness.step()
            } else {
                calls.during(|| harness.step())
            }
            let called = calls.take();
            let Some(mut note) = note else {
                skipped += 1;
                return called;
            };
            if self.repaints {
                let causes = repaint_causes(harness);
                if !causes.is_empty() {
                    note = format!("{note} [repaint: {causes}]").trim_start().to_owned();
                }
            }
            let frame = self.frame(note, &called, harness);
            if let Some(film) = &mut film {
                let before = frames.last().map(|frame: &Frame| &frame.seen);
                film.frame(&frame.note, std::mem::take(&mut skipped), before, &frame.seen, harness);
            }
            frames.push(frame);
            called
        };
        let effort = script.play(self.limits, &mut harness, &mut step);
        for _ in 0..self.limits.frames {
            let root = harness.output().viewport_output.get(&ViewportId::ROOT);
            if root.is_none_or(|root| root.repaint_delay > Duration::ZERO) {
                break;
            }
            step(Some(String::new()), &mut harness);
        }
        self.replay = replay;
        if self.record_effort
            && let Some(last) = frames.last_mut()
        {
            for (what, number) in effort.numbers() {
                last.seen.num(&format!("effort {what}"), [number]);
            }
        }
        if self.end_only {
            frames.drain(..frames.len() - 1);
        }
        self.efforts.push((name.clone(), effort));
        self.traces.push(Trace { name, frames });
        harness
    }

    /// Play each of `scripts` to a harness of its own.
    ///
    /// # Panics
    /// As [`Suite::play`].
    pub fn play_all<'a>(
        &mut self,
        scripts: impl IntoIterator<Item = (String, Script)>,
        mut harness: impl FnMut() -> Harness<'a, State>,
    ) {
        for (name, script) in scripts {
            self.play(name, harness(), script);
        }
    }

    fn frame(&self, note: String, calls: &[Call], harness: &Harness<'_, State>) -> Frame {
        let mut seen = Seen::default();
        if let Some(observer) = &self.observer {
            observer(harness.state(), &mut seen);
        }
        if self.widgets {
            see_widgets(harness, self.layout, |widget| self.left_out.iter().any(|which| which(widget)), &mut seen);
        }
        see_output(harness, &mut seen);
        see_calls(calls, &mut seen);
        Frame { note, seen }
    }

    /// Compare what was played with the file.
    ///
    /// # Panics
    /// When they differ, or when there was no such file: it is recorded then, to be looked at.
    /// With [`UPDATE_ENV_VAR`] set, the file is brought up to date instead.
    #[track_caller]
    pub fn check(self) {
        let asked = std::env::var(UPDATE_ENV_VAR).unwrap_or_default();
        let update = updates(&asked, &self.path);
        if let Err(wrong) = self.try_check(update) {
            panic!("{wrong}");
        }
    }

    /// As [`Suite::check`], with the difference as an error and `update` in place of the variable.
    ///
    /// # Errors
    /// Where [`Suite::check`] panics.
    pub fn try_check(mut self, update: bool) -> Result<(), String> {
        self.checked = true;
        if let Some(replay) = self.replay.take() {
            return Err(replay.finish());
        }
        let path = self.path.display();
        let recorded = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.save(&self.traces)?;
                return if update {
                    Ok(())
                } else {
                    Err(format!("{path} did not exist and has been recorded: look at it, then run the test again"))
                };
            }
            Err(e) => return Err(format!("{path}: {e}")),
        };
        let text = recorded.replace("\r\n", "\n");
        let recorded = match read(&text) {
            Ok(recorded) => recorded,
            Err(_) if update => Vec::new(),
            Err(e) => return Err(format!("{path}: {e}")),
        };

        let mut wrong = String::new();
        let (mut differ, mut renamed) = (Vec::new(), Vec::new());
        let mut updated = Vec::new();
        for now in &self.traces {
            let Some(before) = recorded.iter().find(|trace| trace.name == now.name) else {
                let _ = writeln!(wrong, "## {}\nnot recorded yet\n", now.name);
                updated.push(now.clone());
                continue;
            };
            if let Some(how) = compare(before, now, self.tolerance, update || !self.ignore_names) {
                differ.push(how);
                updated.push(now.clone());
            } else {
                if self.ignore_names {
                    renamed.extend(compare(before, now, self.tolerance, true));
                }
                // As it was: numbers within the tolerance are no change to look at.
                updated.push(before.clone());
            }
        }
        for gone in recorded.iter().filter(|trace| self.traces.iter().all(|now| now.name != trace.name)) {
            let _ = writeln!(wrong, "## {}\nrecorded, but no longer played\n", gone.name);
        }
        wrong.insert_str(0, &report(&differ, &self.traces));
        if !renamed.is_empty() {
            println!("not a failure, since names are ignored:\n{}", report(&renamed, &self.traces));
        }
        if update {
            // Also when it only is written in another way.
            if write(&updated) == text { Ok(()) } else { self.save(&updated) }
        } else if wrong.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "the UI no longer behaves as recorded in {path}:\n\n{wrong}\
                 If it is meant to, run the tests with {UPDATE_ENV_VAR}={} and look at the diff.",
                self.path.file_stem().unwrap_or_default().display()
            ))
        }
    }

    fn save(&self, traces: &[Trace]) -> Result<(), String> {
        let told = |e: std::io::Error| format!("{}: {e}", self.path.display());
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(told)?;
        }
        std::fs::write(&self.path, write(traces)).map_err(told)
    }
}

impl<State> Drop for Suite<State> {
    fn drop(&mut self) {
        if !self.checked && !std::thread::panicking() {
            panic!("the suite of {} was not checked: call `check`", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_is_of_all_files_or_of_those_named() {
        let path = Path::new("/app/tests/traces/canvas.txt");
        for all in ["1", "all", "true", "yes", "canvas", "ui,canvas", "ui, canvas "] {
            assert!(updates(all, path), "{all:?}");
        }
        // Part of a name is not enough: `canvas` is not to record `canvas_mouse` too.
        for not in ["", "0", "ui", "can", "canvas_mouse", "ui,", "canvas.txt.bak"] {
            assert!(!updates(not, path), "{not:?}");
        }
    }
}
