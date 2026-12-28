//! An id for a widget, by which `eguitest` finds it whatever it is called.
//!
//! A crate of its own, for the app itself to depend on: it needs nothing but egui.
//!
//! ```
//! use eguitest_id::TestId as _;
//!
//! # egui::__run_test_ui(|ui| {
//! if ui.button("Save file").test_id("save").clicked() {
//!     // ...
//! }
//! # });
//! ```

use egui::accesskit::Rect;

/// Gives a widget an id for tests.
pub trait TestId {
    /// Name it `id` for tests. The id is not shown. Two widgets on the screen at once should not
    /// have the same.
    ///
    /// It is the `author_id` of the accessibility tree, and costs nothing while that is off.
    #[must_use = "this gives back the response"]
    fn test_id(self, id: impl Into<String>) -> Self;
}

impl TestId for egui::Response {
    fn test_id(self, id: impl Into<String>) -> Self {
        self.ctx.accesskit_node_builder(self.id, |node| {
            node.set_author_id(id.into());
            // A bare area, a canvas say, may not have told where it is.
            if node.bounds().is_none() {
                let (min, max) = (self.rect.min, self.rect.max);
                node.set_bounds(Rect { x0: min.x.into(), y0: min.y.into(), x1: max.x.into(), y1: max.y.into() });
            }
        });
        self
    }
}
