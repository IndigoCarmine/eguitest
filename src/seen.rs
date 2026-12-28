//! What a frame shows: the widgets, what egui asks of the system, and what the app tells.

use std::collections::BTreeMap;
use std::fmt::{Display, Write as _};

use egui::accesskit::{Action, Role, Toggled};
use egui::{OutputCommand, Rect, ViewportCommand, ViewportId};
use egui_kittest::{Harness, Node, kittest::NodeT as _};

use crate::calls::Call;

/// What is seen after a frame: named values, as they are compared and written to the trace.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen(pub(crate) BTreeMap<String, String>);

impl Seen {
    /// A value of any kind. For a number, prefer [`Seen::num`].
    ///
    /// # Panics
    /// When `name` has been given before in this frame.
    pub fn set(&mut self, name: &str, value: impl Display) {
        let value = value.to_string();
        // The file has a line for each: keep it one, and keep the name apart from the value.
        let value = if value.contains(['\n', '\r', '"']) { format!("{value:?}") } else { value };
        let odd = name.contains(['\n', '\r', '"', '=']) || name.trim() != name || name.is_empty();
        self.insert(if odd { format!("{name:?}") } else { name.to_owned() }, value);
    }

    /// A number, or several (`[pan.x, pan.y]`), to four decimals.
    ///
    /// # Panics
    /// When `name` has been given before in this frame.
    pub fn num<T: Into<f64>>(&mut self, name: &str, numbers: impl IntoIterator<Item = T>) {
        let numbers: Vec<_> = numbers.into_iter().map(|n| number(n.into())).collect();
        self.set(name, numbers.join(" "));
    }

    fn insert(&mut self, key: String, value: String) {
        let before = self.0.insert(key.clone(), value.trim().to_owned());
        assert!(before.is_none(), "{key} is given twice in a frame");
    }
}

fn number(n: f64) -> String {
    let text = format!("{n:.4}");
    if text == "-0.0000" { "0.0000".to_owned() } else { text }
}

/// Ends the key under which the name of a widget with an id is noted.
const NAME: &str = " name";

/// Whether this is the name of a widget that has an id. No name that an app gives in [`Seen::set`]
/// has a quote in it and ends otherwise than with one.
pub(crate) fn is_name(key: &str) -> bool {
    key.ends_with(NAME) && key.contains('"')
}

/// A widget as a trace has it, to tell those that are meant from the others.
pub struct Widget<'a> {
    /// The named ones it is in, its role and its name: `Window "Tools" / Button "Save"`. With an
    /// id for tests, only the role and that: `Button id "save"`.
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) id: Option<String>,
    pub(crate) role: Role,
    pub(crate) rect: Rect,
    node: Node<'a>,
}

impl Widget<'_> {
    /// What it is called, or what a label says.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its id for tests (see [`TestId`](crate::TestId)).
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub fn role(&self) -> Role {
        self.role
    }

    /// As it is named in a trace, but for the number that tells it from others alike:
    /// `Window "Tools" / Button "Save"`.
    pub fn path(&self) -> &str {
        &self.key
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Whether a click is for it: not for a text, which only lets itself be selected.
    pub fn takes_click(&self) -> bool {
        let node = self.node.accesskit_node();
        self.role != Role::Label && !node.is_disabled() && node.data().supports_action(Action::Click)
    }

    fn state(&self, layout: bool) -> String {
        let node = self.node.accesskit_node();
        let mut words = Vec::new();
        // The text of a label is its name, unless it has an id: then it is what the label says.
        if let Some(value) = node.value()
            && (self.role != Role::Label || self.id.is_some())
        {
            words.push(format!("{value:?}"));
        }
        words.extend(node.numeric_value().map(number));
        words.extend(node.toggled().map(|toggled| {
            let word = match toggled {
                Toggled::False => "off",
                Toggled::True => "on",
                Toggled::Mixed => "mixed",
            };
            word.to_owned()
        }));
        words.extend(node.data().is_expanded().map(|e| if e { "expanded" } else { "collapsed" }.to_owned()));
        for (is, word) in [
            (node.is_selected() == Some(true), "selected"),
            (node.is_disabled(), "disabled"),
            (node.is_focused(), "focused"),
        ] {
            if is {
                words.push(word.to_owned());
            }
        }
        if layout {
            let (min, size) = (self.rect.min, self.rect.size());
            let [x, y, w, h] = [min.x, min.y, size.x, size.y].map(|n| number(n.into()));
            words.push(format!("at {x} {y} size {w} {h}"));
        }
        words.join(" ")
    }
}

/// The widgets there are, in the order of the tree. Mere containers are left out.
pub(crate) fn widgets<'a, State>(harness: &'a Harness<'_, State>) -> Vec<Widget<'a>> {
    widgets_but(harness, |_| false)
}

/// The widgets but those to `leave_out`, which the others are not numbered by either.
pub(crate) fn widgets_but<'a, State>(
    harness: &'a Harness<'_, State>,
    leave_out: impl Fn(&Widget<'_>) -> bool,
) -> Vec<Widget<'a>> {
    let mut found = Vec::new();
    for child in harness.root().children() {
        walk(child, "", &mut found);
    }
    found.retain(|widget| !leave_out(widget));
    // Those that are alike are told apart by a number.
    let mut times = BTreeMap::new();
    for widget in &mut found {
        let n = times.entry(widget.key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            let _ = write!(widget.key, " #{n}");
        }
    }
    found
}

fn walk<'a>(node: Node<'a>, path: &str, found: &mut Vec<Widget<'a>>) {
    let inner = node.accesskit_node();
    let role = inner.role();
    // The runs of a text say again what its value does.
    if role == Role::TextRun {
        return;
    }
    let name = if role == Role::Label { inner.value().or(inner.label()) } else { inner.label() };
    let name = name.unwrap_or_default();
    let id = inner.author_id().map(str::to_owned);
    let key = match &id {
        // Not what it is in: that may be called something else too.
        Some(id) => format!("{role:?} id {id:?}"),
        None if name.is_empty() => format!("{path}{role:?}"),
        None => format!("{path}{role:?} {name:?}"),
    };
    let container = matches!(role, Role::GenericContainer | Role::Unknown);
    let acts = [Action::Click, Action::Focus].iter().any(|&a| inner.data().supports_action(a));
    let shown = id.is_some()
        || !name.is_empty()
        || inner.value().is_some()
        || inner.numeric_value().is_some()
        || inner.toggled().is_some()
        || inner.is_focused()
        || (acts && !container);
    let path = if id.is_none() && name.is_empty() { path.to_owned() } else { format!("{key} / ") };
    if shown {
        found.push(Widget { key, name, id, role, rect: node.rect(), node });
    }
    for child in node.children() {
        walk(child, &path, found);
    }
}

/// Note the widgets but those to `leave_out`, with where they are if `layout`.
pub(crate) fn see_widgets<State>(
    harness: &Harness<'_, State>,
    layout: bool,
    leave_out: impl Fn(&Widget<'_>) -> bool,
    seen: &mut Seen,
) {
    for widget in widgets_but(harness, leave_out) {
        let state = widget.state(layout);
        if widget.id.is_some() && widget.role != Role::Label && !widget.name.is_empty() {
            seen.insert(format!("{}{NAME}", widget.key), format!("{:?}", widget.name));
        }
        seen.insert(widget.key, state);
    }
}

/// Note the cursor and what was asked of the system in this frame.
pub(crate) fn see_output<State>(harness: &Harness<'_, State>, seen: &mut Seen) {
    let output = harness.output();
    let cursor = output.platform_output.cursor_icon;
    if cursor != egui::CursorIcon::Default {
        seen.set("cursor", format!("{cursor:?}"));
    }
    let asked = output.platform_output.commands.iter().map(|command| match command {
        OutputCommand::CopyText(text) => format!("copy {text:?}"),
        OutputCommand::TextSelectionSettled(text) => format!("select {text:?}"),
        OutputCommand::CopyImage(image) => format!("copy image {} {}", image.size[0], image.size[1]),
        OutputCommand::OpenUrl(open) => format!("open {:?}", open.url),
    });
    let viewport = output.viewport_output.get(&ViewportId::ROOT);
    let window = viewport.into_iter().flat_map(|v| &v.commands).map(|command| match command {
        // Not its pixels.
        ViewportCommand::Icon(_) => "window Icon".to_owned(),
        command => format!("window {command:?}"),
    });
    for (n, what) in asked.chain(window).enumerate() {
        seen.insert(format!("asked {}", n + 1), what.replace('\n', " "));
    }
}

/// Note what was called in this frame, in order.
pub(crate) fn see_calls(calls: &[Call], seen: &mut Seen) {
    for (n, call) in calls.iter().enumerate() {
        seen.insert(format!("call {}", n + 1), call.text.clone());
    }
}

/// Why the last frame was run: the places in the code that asked for a repaint.
///
/// Not egui's own `Context`: it asks for one after any input, whatever the app does.
pub(crate) fn repaint_causes<State>(harness: &Harness<'_, State>) -> String {
    let mut causes: Vec<String> = Vec::new();
    for cause in harness.ctx.repaint_causes() {
        let file = short(cause.file);
        if file.starts_with("egui-") && file.ends_with("/src/context.rs") {
            continue;
        }
        let cause = format!("{file}:{} {}", cause.line, cause.reason).trim_end().replace('\n', " ");
        if !causes.contains(&cause) {
            causes.push(cause);
        }
    }
    causes.join(", ")
}

/// The path of a source file without where the crate lies, which is another on every machine.
fn short(file: &str) -> String {
    let file = file.replace('\\', "/");
    if !file.starts_with('/') && !file.contains(':') {
        return file;
    }
    let of_crate = file.rfind("/src/").unwrap_or(0);
    let start = file[..of_crate].rfind('/').map_or(0, |at| at + 1);
    file[start..].to_owned()
}
