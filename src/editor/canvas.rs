//! The picture itself: what pressing and dragging does with each tool.

use egui::{
    Color32, Context, CornerRadius, CursorIcon, FontId, Frame, PointerButton, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use super::{Editor, Gesture, HANDLE_REACH, Tool, constrain};
use crate::doc::{Annotation, Shape};
use crate::render;
use crate::selection::{self, Grab};
use crate::theme;

impl Editor {
    pub(super) fn canvas(&mut self, ctx: &Context, ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::CANVAS))
            .show(ui, |ui| {
                let canvas = ui.max_rect();
                self.last_canvas = canvas;
                self.set_view(ctx, canvas);
                let response = ui.interact(
                    canvas,
                    ui.scope_id().with("canvas"),
                    Sense::click_and_drag(),
                );
                self.navigate(ctx, &response, canvas);
                if self.crop.is_some() {
                    self.handle_crop(ctx, &response, canvas);
                } else if self.typing.is_none() {
                    self.handle_tool(ctx, &response, canvas);
                } else if response.clicked() || response.drag_started_by(PointerButton::Primary) {
                    self.finish_typing();
                }
                self.set_view(ctx, canvas);
                self.refresh_texture(ctx);

                let painter = ui.painter_at(canvas);
                self.paint_picture(&painter, canvas);
                if self.crop.is_some() {
                    self.paint_crop(&painter, canvas);
                } else {
                    self.paint_selection(&painter, canvas);
                }
                self.typing_box(ctx, &painter, canvas);
            });
    }

    fn navigate(&mut self, ctx: &Context, response: &egui::Response, canvas: Rect) {
        if let Some(p) = response.hover_pos() {
            let zoom = ctx.input(|input| input.zoom_delta());
            if (zoom - 1.0).abs() > 0.001 {
                self.zoom_around(p, zoom);
            }
            let scroll = ctx.input(|input| input.smooth_scroll_delta());
            if scroll != Vec2::ZERO && !self.fit {
                self.pan += scroll;
            }
        }
        if response.dragged_by(PointerButton::Middle) {
            self.pan += response.drag_delta();
            self.fit = false;
        }
        // Keep the picture from being pushed entirely out of sight.
        let size = self.view_rect().size() * self.zoom;
        let limit = ((size - canvas.size()) / 2.0 + Vec2::splat(40.0)).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-limit, limit);
    }

    fn handle_crop(&mut self, ctx: &Context, response: &egui::Response, canvas: Rect) {
        let full = self.doc.full_rect();
        let hover = response.hover_pos();
        let on_screen = self
            .crop
            .as_ref()
            .map(|edit| self.rect_to_screen(canvas, edit.rect))
            .unwrap_or(Rect::NOTHING);
        if response.drag_started_by(PointerButton::Primary)
            && let Some(origin) = ctx.input(|input| input.pointer.press_origin())
        {
            let image_point = self.to_image(canvas, origin);
            if let Some(edit) = &mut self.crop {
                edit.grab = Some(Grab::begin(
                    on_screen,
                    edit.rect,
                    origin,
                    image_point,
                    HANDLE_REACH,
                ));
            }
        }
        if response.dragged_by(PointerButton::Primary)
            && let Some(p) = response.interact_pointer_pos()
        {
            let image_point = self.to_image(canvas, p);
            if let Some(edit) = &mut self.crop
                && let Some(grab) = edit.grab
            {
                edit.rect = grab.apply(image_point, full);
            }
        }
        if response.drag_stopped()
            && let Some(edit) = &mut self.crop
        {
            edit.grab = None;
        }
        if let Some(p) = hover {
            let cursor = match selection::handle_at(on_screen, p, HANDLE_REACH) {
                Some(handle) => selection::handle_cursor(handle),
                None if on_screen.contains(p) => CursorIcon::Grab,
                None => CursorIcon::Crosshair,
            };
            ctx.set_cursor_icon(cursor);
        }
    }

    /// A new mark starting at `start`, or `None` for tools that don't draw by dragging.
    pub(super) fn new_mark(&self, start: Pos2) -> Option<Annotation> {
        let shape = match self.tool {
            Tool::Pen => Shape::Pen(vec![start]),
            Tool::Highlighter => Shape::Highlight(vec![start]),
            Tool::Line => Shape::Line(start, start),
            Tool::Arrow => Shape::Arrow(start, start),
            Tool::Rectangle => Shape::Rect(Rect::from_min_max(start, start)),
            Tool::Ellipse => Shape::Ellipse(Rect::from_min_max(start, start)),
            Tool::Redact => Shape::Redact(Rect::from_min_max(start, start)),
            // Dragging a note out sets its size; the words come right after.
            Tool::Note => Shape::Note {
                rect: Rect::from_min_max(start, start),
                text: String::new(),
                size: self.text_size,
            },
            _ => return None,
        };
        Some(Annotation {
            shape,
            color: self.current_color(),
            width: self.width,
        })
    }

    fn handle_tool(&mut self, ctx: &Context, response: &egui::Response, canvas: Rect) {
        let hover_image = response.hover_pos().map(|p| self.to_image(canvas, p));
        let tolerance = 5.0 / self.zoom;
        let shift = ctx.input(|input| input.modifiers.shift);

        // Double-clicking words edits them.
        if response.double_clicked()
            && self.tool == Tool::Select
            && let Some(p) = hover_image
            && let Some(index) = self.doc.hit_test(p, tolerance)
            && matches!(
                self.doc.state.annotations[index].shape,
                Shape::Text { .. } | Shape::Note { .. }
            )
        {
            self.begin_typing_existing(index);
            return;
        }

        if response.drag_started_by(PointerButton::Primary)
            && let Some(origin) = ctx.input(|input| input.pointer.press_origin())
        {
            let start = self.to_image(canvas, origin);
            self.gesture = match self.tool {
                Tool::Select => self.begin_select_drag(origin, start, canvas),
                Tool::Eraser => {
                    self.doc.checkpoint();
                    Some(Gesture::Erasing)
                }
                _ => self
                    .new_mark(start)
                    .map(|mark| Gesture::Drawing(mark, start)),
            };
        }

        if response.dragged_by(PointerButton::Primary)
            && let Some(p) = response.interact_pointer_pos()
        {
            let p = self.to_image(canvas, p);
            self.continue_gesture(p, shift, tolerance);
        }

        if response.drag_stopped() {
            self.end_gesture();
        }

        if response.clicked()
            && let Some(p) = hover_image
        {
            self.handle_click(p, tolerance);
        }

        if let Some(p) = response.hover_pos() {
            let on_image = self.rect_to_screen(canvas, self.view_rect()).contains(p);
            ctx.set_cursor_icon(self.cursor(p, canvas, on_image));
        }
    }

    fn begin_select_drag(&mut self, origin: Pos2, start: Pos2, canvas: Rect) -> Option<Gesture> {
        if let Some(index) = self.selected
            && let Some(annotation) = self.doc.state.annotations.get(index)
            && annotation.resizable()
        {
            let from = annotation.bounds();
            let on_screen = self.rect_to_screen(canvas, from);
            if let Some(handle) = selection::handle_at(on_screen, origin, HANDLE_REACH) {
                let original = annotation.clone();
                self.doc.checkpoint();
                return Some(Gesture::Resizing {
                    index,
                    grab: Grab::Handle {
                        handle,
                        original: from,
                    },
                    from,
                    original,
                });
            }
        }
        let tolerance = 5.0 / self.zoom;
        let index = self.doc.hit_test(start, tolerance)?;
        self.selected = Some(index);
        let original = self.doc.state.annotations[index].clone();
        self.doc.checkpoint();
        Some(Gesture::Moving {
            index,
            start,
            original,
        })
    }

    pub(super) fn continue_gesture(&mut self, p: Pos2, shift: bool, tolerance: f32) {
        let tool = self.tool;
        match &mut self.gesture {
            Some(Gesture::Drawing(mark, anchor)) => {
                let target = if shift {
                    constrain(*anchor, p, tool)
                } else {
                    p
                };
                match &mut mark.shape {
                    Shape::Pen(points) | Shape::Highlight(points) => {
                        if points.last().is_none_or(|last| last.distance(p) >= 0.75) {
                            points.push(p);
                        }
                    }
                    Shape::Line(_, end) | Shape::Arrow(_, end) => *end = target,
                    Shape::Rect(rect) | Shape::Ellipse(rect) | Shape::Redact(rect) => {
                        *rect = Rect::from_two_pos(*anchor, target);
                    }
                    Shape::Note { rect, .. } => *rect = Rect::from_two_pos(*anchor, target),
                    Shape::Text { .. } => {}
                }
            }
            Some(Gesture::Moving {
                index,
                start,
                original,
            }) => {
                let mut moved = original.clone();
                moved.translate(p - *start);
                self.doc.state.annotations[*index] = moved;
                self.changed();
            }
            Some(Gesture::Resizing {
                index,
                grab,
                from,
                original,
            }) => {
                let target = grab.apply(p, Rect::EVERYTHING);
                let mut resized = original.clone();
                resized.fit_bounds(*from, target);
                self.doc.state.annotations[*index] = resized;
                self.changed();
            }
            Some(Gesture::Erasing) => {
                if let Some(index) = self.doc.hit_test(p, tolerance) {
                    self.doc.state.annotations.remove(index);
                    self.changed();
                }
            }
            None => {}
        }
    }

    pub(super) fn end_gesture(&mut self) {
        match self.gesture.take() {
            Some(Gesture::Drawing(mark, _)) => {
                if let Shape::Note { rect, .. } = mark.shape {
                    // A tiny drag is really a click: give the note a sensible size.
                    let rect = if rect.width() < 60.0 || rect.height() < 40.0 {
                        Rect::from_min_size(rect.min, self.default_note_size())
                    } else {
                        rect
                    };
                    self.begin_typing_new(rect.min, Some(rect));
                } else if mark.is_meaningful() {
                    self.doc.checkpoint();
                    self.doc.state.annotations.push(mark);
                }
                self.changed();
            }
            Some(_) => self.changed(),
            None => {}
        }
    }

    fn default_note_size(&self) -> Vec2 {
        vec2(self.text_size * 10.0, self.text_size * 5.0)
    }

    fn handle_click(&mut self, p: Pos2, tolerance: f32) {
        match self.tool {
            Tool::Select => {
                self.selected = self.doc.hit_test(p, tolerance);
            }
            Tool::Eraser => {
                if let Some(index) = self.doc.hit_test(p, tolerance) {
                    self.doc.checkpoint();
                    self.doc.state.annotations.remove(index);
                    self.changed();
                }
            }
            Tool::Pen | Tool::Highlighter => {
                if let Some(mark) = self.new_mark(p) {
                    self.doc.checkpoint();
                    self.doc.state.annotations.push(mark);
                    self.changed();
                }
            }
            Tool::Text => {
                // Clicking existing words edits them instead of stacking new ones on top.
                let existing = self.doc.hit_test(p, tolerance).filter(|index| {
                    matches!(self.doc.state.annotations[*index].shape, Shape::Text { .. })
                });
                match existing {
                    Some(index) => self.begin_typing_existing(index),
                    None => self.begin_typing_new(p, None),
                }
            }
            Tool::Note => {
                let existing = self.doc.hit_test(p, tolerance).filter(|index| {
                    matches!(self.doc.state.annotations[*index].shape, Shape::Note { .. })
                });
                match existing {
                    Some(index) => self.begin_typing_existing(index),
                    None => {
                        let rect = Rect::from_min_size(p, self.default_note_size());
                        self.begin_typing_new(p, Some(rect));
                    }
                }
            }
            _ => {}
        }
    }

    fn cursor(&self, p: Pos2, canvas: Rect, on_image: bool) -> CursorIcon {
        if !on_image {
            return CursorIcon::Default;
        }
        match self.tool {
            Tool::Select => {
                if let Some(index) = self.selected
                    && let Some(annotation) = self.doc.state.annotations.get(index)
                    && annotation.resizable()
                    && let Some(handle) = selection::handle_at(
                        self.rect_to_screen(canvas, annotation.bounds()),
                        p,
                        HANDLE_REACH,
                    )
                {
                    return selection::handle_cursor(handle);
                }
                if self
                    .doc
                    .hit_test(self.to_image(canvas, p), 5.0 / self.zoom)
                    .is_some()
                {
                    CursorIcon::Move
                } else {
                    CursorIcon::Default
                }
            }
            Tool::Text | Tool::Note => CursorIcon::Text,
            Tool::Eraser => CursorIcon::PointingHand,
            _ => CursorIcon::Crosshair,
        }
    }

    fn paint_picture(&self, painter: &egui::Painter, canvas: Rect) {
        let Some(texture) = &self.texture else {
            return;
        };
        let view = self.view_rect();
        let full = self.doc.full_rect();
        let uv = Rect::from_min_max(
            (view.min.to_vec2() / full.size()).to_pos2(),
            (view.max.to_vec2() / full.size()).to_pos2(),
        );
        let on_screen = self.rect_to_screen(canvas, view);
        // Soft edge so the picture lifts off the background.
        for (grow, alpha) in [(6.0, 16u8), (3.0, 26), (1.0, 40)] {
            painter.rect_filled(
                on_screen.expand(grow),
                CornerRadius::same(3),
                Color32::from_black_alpha(alpha),
            );
        }
        painter.image(texture.id(), on_screen, uv, Color32::WHITE);
    }

    fn paint_crop(&self, painter: &egui::Painter, canvas: Rect) {
        let Some(edit) = &self.crop else {
            return;
        };
        let picture = self.rect_to_screen(canvas, self.doc.full_rect());
        let frame = self.rect_to_screen(canvas, edit.rect);
        let dim = Color32::from_black_alpha(150);
        for piece in [
            Rect::from_min_max(picture.min, pos2(picture.max.x, frame.min.y)),
            Rect::from_min_max(pos2(picture.min.x, frame.max.y), picture.max),
            Rect::from_min_max(
                pos2(picture.min.x, frame.min.y),
                pos2(frame.min.x, frame.max.y),
            ),
            Rect::from_min_max(
                pos2(frame.max.x, frame.min.y),
                pos2(picture.max.x, frame.max.y),
            ),
        ] {
            painter.rect_filled(piece, CornerRadius::ZERO, dim);
        }
        let thin = Stroke::new(1.0, Color32::from_white_alpha(110));
        for third in [1.0, 2.0] {
            let x = frame.min.x + frame.width() * third / 3.0;
            let y = frame.min.y + frame.height() * third / 3.0;
            painter.vline(x, frame.y_range(), thin);
            painter.hline(frame.x_range(), y, thin);
        }
        painter.rect_stroke(
            frame,
            CornerRadius::ZERO,
            Stroke::new(1.5, Color32::WHITE),
            StrokeKind::Outside,
        );
        for handle in 0..selection::HANDLES {
            let at = selection::handle_pos(frame, handle);
            let size = if handle % 2 == 0 { 13.0 } else { 10.0 };
            let square = Rect::from_center_size(at, Vec2::splat(size));
            painter.rect_filled(square, CornerRadius::same(2), Color32::WHITE);
            painter.rect_stroke(
                square,
                CornerRadius::same(2),
                Stroke::new(1.0, Color32::from_black_alpha(120)),
                StrokeKind::Outside,
            );
        }
    }

    fn paint_selection(&self, painter: &egui::Painter, canvas: Rect) {
        // A note is drawn as a light outline while its size is being dragged out.
        if let Some(Gesture::Drawing(mark, _)) = &self.gesture
            && let Shape::Note { rect, .. } = mark.shape
        {
            painter.rect_stroke(
                self.rect_to_screen(canvas, rect),
                CornerRadius::same(6),
                Stroke::new(1.5, theme::ACCENT),
                StrokeKind::Outside,
            );
        }
        let Some(annotation) = self
            .selected
            .and_then(|index| self.doc.state.annotations.get(index))
        else {
            return;
        };
        let frame = self.rect_to_screen(canvas, annotation.bounds());
        let dashes = egui::Shape::dashed_line(
            &[
                frame.left_top(),
                frame.right_top(),
                frame.right_bottom(),
                frame.left_bottom(),
                frame.left_top(),
            ],
            Stroke::new(1.5, theme::ACCENT),
            6.0,
            4.0,
        );
        painter.extend(dashes);
        if annotation.resizable() {
            for handle in 0..selection::HANDLES {
                let at = selection::handle_pos(frame, handle);
                painter.circle_filled(at, 5.0, Color32::WHITE);
                painter.circle_stroke(at, 5.0, Stroke::new(1.5, theme::ACCENT));
            }
        }
    }

    fn typing_box(&mut self, ctx: &Context, painter: &egui::Painter, canvas: Rect) {
        let zoom = self.zoom;
        let origin = self.origin(canvas);
        let view_min = self.view_rect().min;
        let to_screen = |p: Pos2| origin + (p - view_min) * zoom;
        let Some(typing) = &mut self.typing else {
            return;
        };
        let font = FontId::proportional((typing.size * zoom).max(4.0));
        let (start, width, ink) = match typing.note {
            Some(rect) => {
                let needed = render::note_height(&typing.text, typing.size, rect.width());
                let paper = Rect::from_min_size(
                    to_screen(rect.min),
                    vec2(rect.width(), needed.max(rect.height())) * zoom,
                );
                painter.rect_filled(
                    paper,
                    CornerRadius::same(6),
                    render::note_paper(typing.color),
                );
                (
                    paper.min + Vec2::splat(render::NOTE_PADDING * zoom),
                    render::note_text_width(rect.width()) * zoom,
                    render::NOTE_INK,
                )
            }
            None => {
                let measured = render::measure_text(&typing.text, typing.size, None).x * zoom;
                let at = to_screen(typing.pos);
                let width = (measured + typing.size * zoom * 2.0)
                    .max(180.0)
                    .min((canvas.max.x - at.x - 8.0).max(60.0));
                let height =
                    render::measure_text(&format!("{} ", typing.text), typing.size, None).y * zoom;
                painter.rect_stroke(
                    Rect::from_min_size(at, vec2(width, height)).expand(3.0),
                    CornerRadius::same(3),
                    Stroke::new(1.0, theme::ACCENT),
                    StrokeKind::Outside,
                );
                (at, width, typing.color)
            }
        };
        let focus_now = std::mem::take(&mut typing.focus);
        egui::Area::new(egui::Id::unique("shotcraft-typing"))
            .fixed_pos(start)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                // An area only offers the width it had last frame, which would keep
                // wrapping the words at the width of the empty box.
                ui.set_min_width(width);
                let edit = egui::TextEdit::multiline(&mut typing.text)
                    .font(font)
                    .text_color(ink)
                    .frame(Frame::NONE)
                    .desired_rows(1)
                    .desired_width(width)
                    .hint_text("Type here");
                let response = ui.add(edit);
                if focus_now {
                    response.request_focus();
                }
            });
    }
}
