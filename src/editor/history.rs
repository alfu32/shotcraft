//! Changing the document: tools, crop, undo, colours and typed words.

use egui::{Color32, Context, Pos2, Vec2};

use super::{CropEdit, Editor, Tool, Typing};
use crate::doc::{Annotation, Shape};
use crate::render;

impl Editor {
    pub(super) fn set_tool(&mut self, ctx: &Context, tool: Tool) {
        self.finish_typing();
        if self.tool == Tool::Crop && tool != Tool::Crop {
            self.apply_crop();
        }
        if tool == Tool::Crop && self.crop.is_none() {
            self.crop = Some(CropEdit {
                rect: self.doc.visible_rect(),
                grab: None,
                before: self.tool,
            });
            self.pan = Vec2::ZERO;
            self.fit = true;
        }
        self.tool = tool;
        if tool != Tool::Select {
            self.selected = None;
        }
        ctx.request_repaint();
    }

    pub(super) fn apply_crop(&mut self) {
        if let Some(edit) = self.crop.take() {
            let full = self.doc.full_rect();
            let rect = edit.rect.intersect(full);
            if rect.width() >= 8.0 && rect.height() >= 8.0 {
                let is_full = (rect.size() - full.size()).length() < 1.0;
                let crop = (!is_full).then_some(rect);
                if crop != self.doc.state.crop {
                    self.doc.checkpoint();
                    self.doc.state.crop = crop;
                    self.status = format!(
                        "Cropped to {} × {}. Press Undo, or choose Crop again, to change it.",
                        rect.width() as u32,
                        rect.height() as u32
                    );
                }
            }
            self.tool = edit.before;
            self.pan = Vec2::ZERO;
            self.fit = true;
            self.changed();
        }
    }

    pub(super) fn cancel_crop(&mut self) {
        if let Some(edit) = self.crop.take() {
            self.tool = edit.before;
            self.pan = Vec2::ZERO;
            self.fit = true;
        }
    }

    fn leave_crop_for_history(&mut self) {
        if let Some(edit) = self.crop.take() {
            self.tool = edit.before;
        }
    }

    pub(super) fn undo(&mut self) {
        self.finish_typing();
        self.leave_crop_for_history();
        if self.doc.undo() {
            self.selected = None;
            self.changed();
        }
    }

    pub(super) fn redo(&mut self) {
        self.finish_typing();
        self.leave_crop_for_history();
        if self.doc.redo() {
            self.selected = None;
            self.changed();
        }
    }

    pub(super) fn delete_selected(&mut self) {
        if let Some(index) = self.selected.take()
            && index < self.doc.state.annotations.len()
        {
            self.doc.checkpoint();
            self.doc.state.annotations.remove(index);
            self.changed();
        }
    }

    pub(super) fn uses_text_size(&self) -> bool {
        let selected_text = self
            .selected
            .and_then(|index| self.doc.state.annotations.get(index))
            .is_some_and(|annotation| {
                matches!(annotation.shape, Shape::Text { .. } | Shape::Note { .. })
            });
        matches!(self.tool, Tool::Text | Tool::Note) || selected_text
    }

    pub(super) fn current_color(&self) -> Color32 {
        if self.tool == Tool::Highlighter {
            self.highlight_color
        } else {
            self.color
        }
    }

    pub(super) fn pick_color(&mut self, color: Color32) {
        if self.tool == Tool::Highlighter {
            self.highlight_color = color;
        } else {
            self.color = color;
        }
        if let Some(typing) = &mut self.typing {
            typing.color = color;
        }
        if let Some(index) = self.selected
            && self
                .doc
                .state
                .annotations
                .get(index)
                .is_some_and(|annotation| annotation.color != color)
        {
            self.doc.checkpoint();
            self.doc.state.annotations[index].color = color;
            self.changed();
        }
    }

    /// Applies the size slider to the selected mark. `first` marks the start of one adjustment.
    pub(super) fn apply_size(&mut self, value: f32, first: bool) {
        if let Some(typing) = &mut self.typing {
            typing.size = value;
        }
        if let Some(index) = self.selected
            && index < self.doc.state.annotations.len()
        {
            if first {
                self.doc.checkpoint();
            }
            let annotation = &mut self.doc.state.annotations[index];
            match &mut annotation.shape {
                Shape::Text { size, .. } => *size = value,
                Shape::Note { size, rect, text } => {
                    *size = value;
                    let needed = render::note_height(text, value, rect.width());
                    rect.max.y = rect.min.y + needed.max(rect.height());
                }
                _ => annotation.width = value,
            }
            self.changed();
        }
    }

    pub(super) fn begin_typing_new(&mut self, pos: Pos2, note: Option<egui::Rect>) {
        self.typing = Some(Typing {
            index: self.doc.state.annotations.len(),
            original: None,
            text: String::new(),
            pos,
            note,
            size: self.text_size,
            color: self.current_color(),
            focus: true,
        });
    }

    pub(super) fn begin_typing_existing(&mut self, index: usize) {
        let annotation = self.doc.state.annotations.remove(index);
        let (text, pos, note, size) = match &annotation.shape {
            Shape::Text { pos, text, size } => (text.clone(), *pos, None, *size),
            Shape::Note { rect, text, size } => (text.clone(), rect.min, Some(*rect), *size),
            _ => {
                self.doc.state.annotations.insert(index, annotation);
                return;
            }
        };
        self.typing = Some(Typing {
            index,
            text,
            pos,
            note,
            size,
            color: annotation.color,
            original: Some(annotation),
            focus: true,
        });
        self.selected = None;
        self.changed();
    }

    /// Puts typed words into the document as one undoable step.
    pub(super) fn finish_typing(&mut self) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        let index = typing.index.min(self.doc.state.annotations.len());
        if let Some(original) = typing.original.clone() {
            self.doc.state.annotations.insert(index, original);
        }
        let shape = match typing.note {
            Some(rect) => {
                let needed = render::note_height(&typing.text, typing.size, rect.width());
                let mut rect = rect;
                rect.max.y = rect.min.y + needed.max(rect.height());
                Shape::Note {
                    rect,
                    text: typing.text.clone(),
                    size: typing.size,
                }
            }
            None => Shape::Text {
                pos: typing.pos,
                text: typing.text.clone(),
                size: typing.size,
            },
        };
        let result = Annotation {
            shape,
            color: typing.color,
            width: self.width,
        };
        let keep = !typing.text.trim().is_empty();
        match (typing.original.is_some(), keep) {
            (true, true) => {
                if self.doc.state.annotations[index] != result {
                    self.doc.checkpoint();
                    self.doc.state.annotations[index] = result;
                }
            }
            (true, false) => {
                self.doc.checkpoint();
                self.doc.state.annotations.remove(index);
            }
            (false, true) => {
                self.doc.checkpoint();
                self.doc.state.annotations.insert(index, result);
            }
            (false, false) => {}
        }
        self.changed();
    }

    /// Leaves the text box without changing anything.
    pub(super) fn cancel_typing(&mut self) {
        if let Some(typing) = self.typing.take() {
            if let Some(original) = typing.original {
                let index = typing.index.min(self.doc.state.annotations.len());
                self.doc.state.annotations.insert(index, original);
            }
            self.changed();
        }
    }
}
