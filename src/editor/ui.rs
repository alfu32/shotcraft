//! The bars around the picture: tools, colours, status, notes and the unsaved prompt.

use egui::{
    Align, Color32, Context, Event, Frame, Key, Layout, Margin, Modifiers, RichText, Sense, Stroke,
    Ui, Vec2, vec2,
};

use super::{Editor, EditorAction, PALETTE, Pending, TOOLS, Tool};
use crate::doc::Shape;
use crate::icons::Icon;
use crate::{theme, titlebar};

impl Editor {
    pub fn ui(&mut self, ctx: &Context, ui: &mut Ui) -> Option<EditorAction> {
        let window = ui.max_rect();
        // The keys belong to the support window while it is open.
        let mut action = if self.support.is_open() {
            None
        } else {
            self.shortcuts(ctx)
        };

        if ctx.input(|input| input.viewport().close_requested()) && self.modified() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.pending.is_none() {
                self.pending = Some(Pending::Quit);
            }
        }
        if let Some(path) = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .first()
                .map(|file| file.path().to_owned())
        }) {
            action = action.or(self.request(Pending::Open(path)));
        }

        if titlebar::OWN {
            let title = self.title();
            titlebar::show(ui, &title, &mut self.support);
        }
        if let Some(request) = self.capture_bar(ui) {
            action = Some(request);
        }
        self.toolbar(ctx, ui);
        self.properties(ui);
        self.status_bar(ctx, ui);
        self.notes_panel(ui);
        self.canvas(ctx, ui);
        if titlebar::OWN {
            titlebar::resize_border(ui, window);
        }

        // The question about unsaved work comes first.
        if self.pending.is_some() {
            self.support.close();
        }
        self.support.window(ctx);
        if let Some(request) = self.unsaved_prompt(ctx) {
            action = Some(request);
        }
        action
    }

    fn shortcuts(&mut self, ctx: &Context) -> Option<EditorAction> {
        let mut action = None;
        let typing_elsewhere = ctx.egui_wants_keyboard_input();
        let copy_event = ctx.input(|input| {
            input
                .events
                .iter()
                .any(|event| matches!(event, Event::Copy))
        });
        let shift_command = Modifiers::COMMAND | Modifiers::SHIFT;

        // The Shift versions go first so the plain versions don't swallow them.
        let (redo, save_as) = ctx.input_mut(|input| {
            (
                input.consume_key(shift_command, Key::Z)
                    || input.consume_key(Modifiers::COMMAND, Key::Y),
                input.consume_key(shift_command, Key::S),
            )
        });
        let (undo, save, new_shot, open, actual_size, fit) = ctx.input_mut(|input| {
            (
                input.consume_key(Modifiers::COMMAND, Key::Z),
                input.consume_key(Modifiers::COMMAND, Key::S),
                input.consume_key(Modifiers::COMMAND, Key::N),
                input.consume_key(Modifiers::COMMAND, Key::O),
                input.consume_key(Modifiers::COMMAND, Key::Num1),
                input.consume_key(Modifiers::COMMAND, Key::Num0),
            )
        });

        if save_as {
            self.save_as();
        }
        if save {
            self.save();
        }
        if new_shot {
            action = Some(EditorAction::NewScreenshot(self.request));
        }
        if open {
            action = action.or(self.pick_file_to_open());
        }
        if actual_size {
            self.zoom_to_actual(ctx);
        }
        if fit {
            self.fit = true;
        }

        if typing_elsewhere {
            // The text box handles its own undo; Esc and Ctrl+Enter leave it.
            if self.typing.is_some() {
                // Asking the key event itself is reliable even for very quick key presses.
                let (escape, done) = ctx.input_mut(|input| {
                    (
                        input.key_pressed(Key::Escape),
                        input.consume_key(Modifiers::COMMAND, Key::Enter),
                    )
                });
                if escape {
                    self.cancel_typing();
                } else if done {
                    self.finish_typing();
                }
            }
            return action;
        }

        if undo {
            self.undo();
        }
        if redo {
            self.redo();
        }
        if copy_event {
            self.copy();
        }

        let (escape, enter, delete, modifiers) = ctx.input(|input| {
            (
                input.key_pressed(Key::Escape),
                input.key_pressed(Key::Enter),
                input.key_pressed(Key::Delete) || input.key_pressed(Key::Backspace),
                input.modifiers,
            )
        });
        if escape {
            if self.crop.is_some() {
                self.cancel_crop();
            } else if self.typing.is_some() {
                self.cancel_typing();
            } else {
                self.gesture = None;
                self.selected = None;
                self.texture_stale = true;
            }
        }
        if enter && self.crop.is_some() {
            self.apply_crop();
        }
        if delete {
            self.delete_selected();
        }
        if !modifiers.command && !modifiers.alt {
            for (tool, _, _, key) in TOOLS {
                if ctx.input(|input| input.key_pressed(key)) {
                    self.set_tool(ctx, tool);
                }
            }
        }
        action
    }

    /// Starting another capture and getting this picture out, on one bar.
    fn capture_bar(&mut self, ui: &mut Ui) -> Option<EditorAction> {
        let mut action = None;
        egui::Panel::top("capture")
            .frame(
                Frame::new()
                    .fill(theme::BAR)
                    .inner_margin(Margin::symmetric(10, 5)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.request.toolbar(ui) {
                        action = Some(EditorAction::NewScreenshot(self.request));
                    }
                    theme::separator(ui);
                    if theme::icon_button(ui, Icon::Open, false, true, "Open a picture (Ctrl+O)")
                        .clicked()
                    {
                        action = action.take().or(self.pick_file_to_open());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.save_buttons(ui);
                        if !titlebar::OWN {
                            ui.add_space(8.0);
                            self.support.button(ui);
                        }
                    });
                });
            });
        action
    }

    fn toolbar(&mut self, ctx: &Context, ui: &mut Ui) {
        egui::Panel::top("toolbar")
            .frame(
                Frame::new()
                    .fill(theme::BAR_LOW)
                    .inner_margin(Margin::symmetric(10, 5)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (tool, icon, hint, _) in TOOLS {
                        if theme::icon_button(ui, icon, self.tool == tool, true, hint).clicked() {
                            self.set_tool(ctx, tool);
                        }
                        if matches!(tool, Tool::Crop | Tool::Eraser | Tool::Ellipse) {
                            theme::separator(ui);
                        }
                    }
                    theme::separator(ui);
                    let can_undo = self.doc.can_undo();
                    if theme::icon_button(ui, Icon::Undo, false, can_undo, "Undo (Ctrl+Z)")
                        .clicked()
                    {
                        self.undo();
                    }
                    let can_redo = self.doc.can_redo();
                    if theme::icon_button(ui, Icon::Redo, false, can_redo, "Redo (Ctrl+Y)")
                        .clicked()
                    {
                        self.redo();
                    }
                });
            });
    }

    fn save_buttons(&mut self, ui: &mut Ui) {
        if theme::icon_button(ui, Icon::SaveAs, false, true, "Save as… (Ctrl+Shift+S)").clicked()
        {
            self.save_as();
        }
        let save_hint = "Save to your Screenshots folder (Ctrl+S)";
        if theme::icon_button(ui, Icon::Save, false, true, save_hint).clicked() {
            self.save();
        }
        if theme::icon_button(ui, Icon::Copy, false, true, "Copy the picture (Ctrl+C)").clicked() {
            self.copy();
        }
        let notes_hint = "Written notes, saved beside the picture";
        if theme::icon_button(ui, Icon::Notes, self.notes_open, true, notes_hint).clicked() {
            self.notes_open = !self.notes_open;
        }
    }

    fn properties(&mut self, ui: &mut Ui) {
        egui::Panel::top("properties")
            .frame(
                Frame::new()
                    .fill(theme::BAR_LOW)
                    .inner_margin(Margin::symmetric(14, 6)),
            )
            .show_separator_line(false)
            .exact_size(40.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
 match self.tool {
                    Tool::Crop => self.crop_controls(ui),
                    Tool::Eraser => hint(ui, "Touch a mark to remove it."),
                    Tool::Redact => hint(
                        ui,
                        "Drag across anything private. It is replaced by blocks in the saved picture.",
                    ),
                    Tool::Select if self.selected.is_none() => hint(
                        ui,
                        "Click a mark to change it. Double-click text to edit it. Delete removes it.",
                    ),
                    _ => self.style_controls(ui),
                }
                });
            });
    }

    fn crop_controls(&mut self, ui: &mut Ui) {
        let size = self
            .crop
            .as_ref()
            .map(|edit| edit.rect.size())
            .unwrap_or(Vec2::ZERO);
        hint(
            ui,
            &format!(
                "Drag the frame to crop: {} × {}",
                size.x as u32, size.y as u32
            ),
        );
        ui.add_space(10.0);
        let apply =
            egui::Button::new(RichText::new("Apply").color(Color32::WHITE)).fill(theme::ACCENT);
        if ui.add(apply).on_hover_text("Enter").clicked() {
            self.apply_crop();
        }
        if ui.button("Cancel").on_hover_text("Esc").clicked() {
            self.cancel_crop();
        }
        if ui.button("Whole picture").clicked() {
            let full = self.doc.full_rect();
            if let Some(edit) = &mut self.crop {
                edit.rect = full;
            }
        }
    }

    fn style_controls(&mut self, ui: &mut Ui) {
        let current = self.current_color();
        for color in PALETTE {
            let (rect, response) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
            let radius = if response.hovered() { 11.0 } else { 10.0 };
            ui.painter().circle_filled(rect.center(), radius, color);
            ui.painter().circle_stroke(
                rect.center(),
                radius,
                Stroke::new(1.0, Color32::from_white_alpha(70)),
            );
            if color == current {
                ui.painter()
                    .circle_stroke(rect.center(), 12.5, Stroke::new(2.0, theme::INK));
            }
            if response.on_hover_text("Choose this colour").clicked() {
                self.pick_color(color);
            }
        }
        let mut custom = current;
        if egui::color_picker::color_edit_button_srgba(
            ui,
            &mut custom,
            egui::color_picker::Alpha::Opaque,
        )
        .on_hover_text("Any other colour")
        .changed()
        {
            self.pick_color(custom);
        }
        theme::separator(ui);

        let text = self.uses_text_size();
        let selected_value = self
            .selected
            .and_then(|index| self.doc.state.annotations.get(index))
            .map(|annotation| match &annotation.shape {
                Shape::Text { size, .. } | Shape::Note { size, .. } => *size,
                _ => annotation.width,
            });
        let mut value = selected_value.unwrap_or(if text { self.text_size } else { self.width });
        let (label, range) = if text {
            ("Text size", 10.0..=120.0)
        } else {
            ("Thickness", 1.0..=40.0)
        };
        hint(ui, label);
        let response = ui.add(egui::Slider::new(&mut value, range).integer().suffix(" px"));
        if response.changed() {
            if text {
                self.text_size = value;
            } else {
                self.width = value;
            }
            self.apply_size(value, response.drag_started() || !response.dragged());
        }
    }

    fn status_bar(&mut self, ctx: &Context, ui: &mut Ui) {
        egui::Panel::bottom("status")
            .frame(
                Frame::new()
                    .fill(theme::BAR_LOW)
                    .inner_margin(Margin::symmetric(12, 3)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&self.status).color(theme::INK_DIM).size(12.5));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.zoom_controls(ctx, ui);
                    });
                });
            });
    }

    fn zoom_controls(&mut self, ctx: &Context, ui: &mut Ui) {
        let small = vec2(26.0, 26.0);
        let fit = self.fit;
        if theme::sized_icon_button(
            ui,
            Icon::Fit,
            fit,
            true,
            "Fit in the window (Ctrl+0)",
            small,
        )
        .clicked()
        {
            self.fit = true;
        }
        if theme::sized_icon_button(
            ui,
            Icon::ZoomIn,
            false,
            true,
            "Zoom in (Ctrl+scroll)",
            small,
        )
        .clicked()
        {
            self.zoom_step(1.25);
        }
        let percent = format!("{:.0}%", self.zoom_percent(ctx));
        let actual = egui::Button::new(RichText::new(percent).size(12.5))
            .frame(false)
            .min_size(vec2(46.0, 22.0));
        if ui
            .add(actual)
            .on_hover_text("Actual size (Ctrl+1)")
            .clicked()
        {
            self.zoom_to_actual(ctx);
        }
        if theme::sized_icon_button(
            ui,
            Icon::ZoomOut,
            false,
            true,
            "Zoom out (Ctrl+scroll)",
            small,
        )
        .clicked()
        {
            self.zoom_step(0.8);
        }
        let (_, _, w, h) = self.doc.pixel_crop();
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!("{w} × {h}"))
                .color(theme::INK_DIM)
                .size(12.5),
        );
    }

    fn notes_panel(&mut self, ui: &mut Ui) {
        if !self.notes_open {
            return;
        }
        egui::Panel::right("notes")
            .frame(Frame::new().fill(theme::BAR).inner_margin(Margin::same(12)))
            .show_separator_line(false)
            .default_size(280.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Notes").strong().size(15.0).color(theme::INK));
                ui.label(
                    RichText::new("Kept in a text file beside the picture when you save.")
                        .size(12.0)
                        .color(theme::INK_DIM),
                );
                ui.add_space(6.0);
                let room = ui.available_size();
                ui.add_sized(
                    room,
                    egui::TextEdit::multiline(&mut self.notes)
                        .hint_text("Write anything about this screenshot…"),
                );
            });
    }

    fn unsaved_prompt(&mut self, ctx: &Context) -> Option<EditorAction> {
        self.pending.as_ref()?;
        let mut choice = 0;
        egui::Modal::new(egui::Id::unique("shotcraft-unsaved")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(
                RichText::new("Save your screenshot first?")
                    .strong()
                    .size(16.0),
            );
            ui.add_space(4.0);
            ui.label("Your picture and changes will be lost if you don't save them.");
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let save = egui::Button::new(RichText::new("Save").color(Color32::WHITE))
                    .fill(theme::ACCENT);
                if ui.add(save).clicked() {
                    choice = 1;
                }
                if ui.button("Don't save").clicked() {
                    choice = 2;
                }
                if ui.button("Cancel").clicked() {
                    choice = 3;
                }
            });
        });
        match choice {
            1 => {
                self.save();
                if self.modified() {
                    // Saving failed: stay here and show why.
                    self.pending = None;
                    None
                } else {
                    self.pending.take().and_then(|pending| self.run(pending))
                }
            }
            2 => {
                self.discard_changes();
                self.pending.take().and_then(|pending| self.run(pending))
            }
            3 => {
                self.pending = None;
                None
            }
            _ => None,
        }
    }
}

fn hint(ui: &mut Ui, text: &str) {
    let text = RichText::new(text).color(theme::INK_DIM);
    ui.add(egui::Label::new(text).selectable(false));
}
