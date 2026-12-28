//! Which functions are called: the spans that `#[tracing::instrument]` opens.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Dispatch, Event, Metadata, Subscriber};

#[derive(Clone, Debug)]
pub(crate) struct Call {
    pub name: String,
    /// With the ones it was called from and the arguments: `ui > save(path="a")`.
    pub text: String,
}

impl Call {
    /// Whether it is of the function `name`, given alone or with its arguments.
    pub fn is(&self, name: &str) -> bool {
        self.name == name || self.text == name || self.text.ends_with(&format!(" > {name}"))
    }
}

#[derive(Default)]
struct State {
    /// The path of each span so far; its id is its place here, counted from 1.
    spans: Vec<String>,
    entered: Vec<usize>,
    calls: Vec<Call>,
}

/// Takes the calls made in the thread that [`Calls::during`] runs in.
#[derive(Clone)]
pub(crate) struct Calls {
    state: Arc<Mutex<State>>,
    dispatch: Dispatch,
}

impl Calls {
    /// Those of the crates or modules `of`; all there are for `""`.
    pub fn new(of: Vec<String>) -> Self {
        let state = Arc::<Mutex<State>>::default();
        let dispatch = Dispatch::new(Recorder { of, state: state.clone() });
        Self { state, dispatch }
    }

    pub fn during<R>(&self, run: impl FnOnce() -> R) -> R {
        tracing::dispatcher::with_default(&self.dispatch, run)
    }

    /// The calls since this was last asked.
    pub fn take(&self) -> Vec<Call> {
        std::mem::take(&mut lock(&self.state).calls)
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Recorder {
    of: Vec<String>,
    state: Arc<Mutex<State>>,
}

impl Subscriber for Recorder {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        let within = |of: &String| {
            let rest = metadata.target().strip_prefix(of.as_str());
            of.is_empty() || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
        };
        metadata.is_span() && self.of.iter().any(within)
    }

    fn new_span(&self, span: &Attributes<'_>) -> Id {
        let mut arguments = Arguments(Vec::new());
        // Before the lock: a `Debug` may well be instrumented itself.
        span.record(&mut arguments);
        let name = span.metadata().name();
        let mut state = lock(&self.state);
        let from = state.entered.last().map(|&at| format!("{} > ", state.spans[at])).unwrap_or_default();
        state.calls.push(Call { name: name.to_owned(), text: format!("{from}{name}({})", arguments.0.join(", ")) });
        state.spans.push(format!("{from}{name}"));
        Id::from_u64(state.spans.len() as u64)
    }

    fn enter(&self, span: &Id) {
        lock(&self.state).entered.push(span.into_u64() as usize - 1);
    }

    fn exit(&self, span: &Id) {
        let mut state = lock(&self.state);
        let at = span.into_u64() as usize - 1;
        if let Some(last) = state.entered.iter().rposition(|&entered| entered == at) {
            state.entered.remove(last);
        }
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {}
}

struct Arguments(Vec<String>);

impl Visit for Arguments {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0.push(format!("{}={value:?}", field.name()).replace(['\n', '\r'], " "));
    }
}
