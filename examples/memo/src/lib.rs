//! A list of memos: a screen for the list, one to edit a memo, and a question before deleting.
//!
//! The functions that tests want to see called are marked `#[tracing::instrument]`. `skip_all`
//! leaves the arguments out, `fields(..)` names those to note.

use eframe::egui::{self, Key, Modifiers};
use eguitest_id::TestId as _;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Screen {
    #[default]
    List,
    Edit {
        memo: usize,
        text: String,
    },
    AskDelete {
        memo: usize,
    },
}

pub struct App {
    pub memos: Vec<String>,
    pub screen: Screen,
}

impl Default for App {
    fn default() -> Self {
        Self { memos: vec!["Buy milk".to_owned(), "Call Bob".to_owned()], screen: Screen::List }
    }
}

impl App {
    #[tracing::instrument(skip_all)]
    fn new_memo(&mut self) {
        // One past the last: it is in the list once it is saved.
        self.open(self.memos.len());
    }

    #[tracing::instrument(skip(self))]
    fn open(&mut self, memo: usize) {
        self.screen = Screen::Edit { memo, text: self.memos.get(memo).cloned().unwrap_or_default() };
    }

    #[tracing::instrument(skip(self, ctx))]
    fn save(&mut self, ctx: &egui::Context, memo: usize, text: &str) {
        match self.memos.get_mut(memo) {
            Some(before) => *before = text.to_owned(),
            None => self.memos.push(text.to_owned()),
        }
        self.screen = Screen::List;
        // The list is to be there at once, not when the mouse next moves.
        ctx.request_repaint();
    }

    #[tracing::instrument(skip(self))]
    fn delete(&mut self, memo: usize) {
        self.memos.remove(memo);
        self.screen = Screen::List;
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        ui.heading("Memos");
        let mut open = None;
        let mut ask = None;
        for (memo, text) in self.memos.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.button(text).test_id(format!("open-{memo}")).clicked() {
                    open = Some(memo);
                }
                let x =
                    ui.small_button("x").accessible_name(format!("Delete {text}")).test_id(format!("delete-{memo}"));
                if x.clicked() {
                    ask = Some(memo);
                }
            });
        }
        if ui.button("New").test_id("new").clicked() || ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            self.new_memo();
        } else if let Some(memo) = open {
            self.open(memo);
        } else if let Some(memo) = ask {
            self.screen = Screen::AskDelete { memo };
        }
    }

    fn edit(&mut self, ui: &mut egui::Ui, memo: usize, mut text: String) {
        ui.heading("Edit");
        let field = ui.text_edit_singleline(&mut text).accessible_name("Text").test_id("text");
        if ui.memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
        let (mut save, mut back) = (false, false);
        ui.horizontal(|ui| {
            save = ui.button("Save").test_id("save").clicked();
            back = ui.button("Back").test_id("back").clicked();
        });
        save |= ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        if save {
            self.save(&ui.ctx().clone(), memo, &text);
        } else if back {
            self.screen = Screen::List;
        } else {
            self.screen = Screen::Edit { memo, text };
        }
    }

    fn ask_delete(&mut self, ui: &mut egui::Ui, memo: usize) {
        ui.heading(format!("Delete {}?", self.memos[memo]));
        ui.horizontal(|ui| {
            if ui.button("Yes").test_id("yes").clicked() {
                self.delete(memo);
            }
            if ui.button("No").test_id("no").clicked() {
                self.screen = Screen::List;
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        match self.screen.clone() {
            Screen::List => self.list(ui),
            Screen::Edit { memo, text } => self.edit(ui, memo, text),
            Screen::AskDelete { memo } => self.ask_delete(ui, memo),
        }
    }
}
