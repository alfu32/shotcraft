//! Choosing what to capture on the frozen desktop: a display, a window, or an area drawn
//! as a rectangle or freehand. The picture is taken as soon as the choice is made.

use egui::{
    Color32, Context, CornerRadius, CursorIcon, FontId, Key, PointerButton, Pos2, Rect, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2, pos2, vec2,
};
use image::RgbaImage;
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

use crate::capture::Captured;
use crate::icons::{self, Icon};
use crate::method::Method;
use crate::render;
use crate::theme;

/// Smaller areas than this, in pixels, are slips of the hand.
const SMALLEST: f32 = 4.0;

pub enum OverlayAction {
    Captured(RgbaImage),
    Cancel,
}

pub struct Overlay {
    shot: Option<Captured>,
    message: Option<String>,
    texture: Option<TextureHandle>,
    method: Method,
    /// The line being drawn, in image pixels. A rectangle only uses its two ends.
    drawn: Vec<Pos2>,
    /// The display or window under the pointer.
    under: Option<usize>,
    show_pointer: bool,
    pointer_at: Option<Pos2>,
}

impl Overlay {
    pub fn new(shot: Option<Captured>, message: Option<String>, method: Method) -> Self {
        let no_windows = shot.as_ref().is_some_and(|shot| shot.windows.is_empty());
        let (method, message) = if method == Method::Window && no_windows {
            let reason = "This desktop doesn't tell Shotcraft where its windows are. Drag around the window instead.";
            (Method::Rectangle, message.or(Some(reason.to_owned())))
        } else {
            (method, message)
        };
        Self {
            shot,
            message,
            texture: None,
            method,
            drawn: Vec::new(),
            under: None,
            show_pointer: false,
            pointer_at: None,
        }
    }

    pub fn ui(&mut self, ctx: &Context, ui: &mut Ui) -> Option<OverlayAction> {
        let area = ui.max_rect();
        ui.painter()
            .rect_filled(area, CornerRadius::ZERO, Color32::BLACK);
        if let Some(shot) = &self.shot
            && self.texture.is_none()
        {
            theme::upload(ctx, &mut self.texture, "desktop", &shot.image, false);
        }

        let mut action = None;
        if let Some(picture) = self.picture_rect(area) {
            action = self.handle_canvas(ctx, ui, area, picture);
            self.paint_canvas(ui, area, picture);
        } else if let Some(message) = &self.message {
            pill(ui, area.center(), message, FontId::proportional(15.0));
        }
        // Out of the way while drawing, so everything can be reached.
        if self.drawn.is_empty() && self.bar(ui, area) {
            action = Some(OverlayAction::Cancel);
        }
        let (cancel, pointer) = ctx.input(|input| {
            (
                input.key_pressed(Key::Escape),
                input.key_pressed(Key::P) && !input.modifiers.command,
            )
        });
        if pointer {
            self.show_pointer = !self.show_pointer;
        }
        if cancel {
            action = Some(OverlayAction::Cancel);
        }
        action
    }

    /// Where the frozen desktop sits, scaled to fill the screen without distortion.
    fn picture_rect(&self, area: Rect) -> Option<Rect> {
        let shot = self.shot.as_ref()?;
        let size = vec2(shot.image.width() as f32, shot.image.height() as f32);
        let scale = (area.width() / size.x).min(area.height() / size.y);
        Some(Rect::from_center_size(area.center(), size * scale))
    }

    fn handle_canvas(
        &mut self,
        ctx: &Context,
        ui: &mut Ui,
        area: Rect,
        picture: Rect,
    ) -> Option<OverlayAction> {
        let shot = self.shot.as_ref()?;
        let size = vec2(shot.image.width() as f32, shot.image.height() as f32);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let scale = size.x / picture.width();
        let to_image = |p: Pos2| ((p - picture.min) * scale).to_pos2();

        let response = ui.interact(area, ui.scope_id().with("canvas"), Sense::click_and_drag());
        let hover = response.hover_pos().map(to_image);
        if self.pointer_at.is_none() {
            // The pointer has not moved since the picture was taken, so this is where it was.
            self.pointer_at = hover;
        }

        match self.method {
            Method::Rectangle | Method::Freeform => {
                if response.hovered() || response.dragged() {
                    ctx.set_cursor_icon(CursorIcon::Crosshair);
                }
                if response.drag_started_by(PointerButton::Primary)
                    && let Some(origin) = ctx.input(|input| input.pointer.press_origin())
                {
                    self.drawn = vec![bounds.clamp(to_image(origin))];
                }
                if let Some(p) = response.interact_pointer_pos()
                    && !self.drawn.is_empty()
                {
                    self.draw_to(bounds.clamp(to_image(p)));
                }
                if response.drag_stopped() {
                    let picture = self.finish();
                    self.drawn.clear();
                    return picture.map(OverlayAction::Captured);
                }
                None
            }
            Method::Display | Method::Window | Method::All => {
                if response.hovered() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                self.under = hover.and_then(|p| self.choice_at(p));
                response
                    .clicked()
                    .then(|| self.finish())
                    .flatten()
                    .map(OverlayAction::Captured)
            }
        }
    }

    /// The display or window at this place in the picture.
    fn choice_at(&self, p: Pos2) -> Option<usize> {
        let shot = self.shot.as_ref()?;
        match self.method {
            Method::Display => shot.monitors.iter().position(|m| m.contains(p)),
            Method::Window => shot.windows.iter().position(|w| w.rect.contains(p)),
            _ => None,
        }
    }

    fn draw_to(&mut self, p: Pos2) {
        if self.method == Method::Rectangle {
            self.drawn.truncate(1);
            self.drawn.push(p);
        } else if self.drawn.last().is_none_or(|last| last.distance(p) >= 1.5) {
            self.drawn.push(p);
        }
    }

    /// The area that would be captured right now, in image pixels.
    fn target(&self) -> Option<Rect> {
        let shot = self.shot.as_ref()?;
        match self.method {
            Method::All => Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(shot.image.width() as f32, shot.image.height() as f32),
            )),
            Method::Display => shot.monitors.get(self.under?).copied(),
            Method::Window => shot.windows.get(self.under?).map(|window| window.rect),
            Method::Rectangle | Method::Freeform => {
                (self.drawn.len() > 1).then(|| Rect::from_points(&self.drawn))
            }
        }
    }

    /// The chosen part of the picture, or nothing if too little was chosen.
    fn finish(&self) -> Option<RgbaImage> {
        let shot = self.shot.as_ref()?;
        let target = self.target()?;
        if target.width() < SMALLEST || target.height() < SMALLEST {
            return None;
        }
        let pointer = self.show_pointer.then_some(self.pointer_at).flatten();
        let mut picture = crop_with_pointer(&shot.image, target, pointer, self.pointer_scale());
        if self.method == Method::Freeform {
            let corner = vec2(target.min.x.round(), target.min.y.round());
            let outline: Vec<Pos2> = self.drawn.iter().map(|p| *p - corner).collect();
            keep_inside(&mut picture, &outline);
        }
        Some(picture)
    }

    fn paint_canvas(&self, ui: &mut Ui, area: Rect, picture: Rect) {
        let (Some(shot), Some(texture)) = (&self.shot, &self.texture) else {
            return;
        };
        let painter = ui.painter();
        painter.image(
            texture.id(),
            picture,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let scale = picture.width() / shot.image.width() as f32;
        let point = |p: Pos2| picture.min + p.to_vec2() * scale;
        let target = self
            .target()
            .map(|rect| Rect::from_min_max(point(rect.min), point(rect.max)));

        let dim = Color32::from_black_alpha(110);
        match target {
            Some(target) if self.method != Method::Freeform => {
                for piece in surrounding(area, target) {
                    painter.rect_filled(piece, CornerRadius::ZERO, dim);
                }
                painter.rect_stroke(
                    target,
                    CornerRadius::ZERO,
                    Stroke::new(1.5, Color32::WHITE),
                    StrokeKind::Outside,
                );
            }
            _ => {
                painter.rect_filled(area, CornerRadius::ZERO, dim);
                let mut line: Vec<Pos2> = self.drawn.iter().map(|p| point(*p)).collect();
                if let (true, Some(first)) = (line.len() > 1, line.first().copied()) {
                    let last = line[line.len() - 1];
                    let closing = Stroke::new(1.0, Color32::from_white_alpha(120));
                    painter.extend(egui::Shape::dashed_line(&[last, first], closing, 6.0, 5.0));
                    line.dedup();
                    painter.add(egui::Shape::line(line, Stroke::new(2.0, Color32::WHITE)));
                }
            }
        }
        if let (Some(rect), Some(target)) = (self.target(), target) {
            let size = format!("{} × {}", rect.width() as u32, rect.height() as u32);
            let title = self
                .under
                .filter(|_| self.method == Method::Window)
                .and_then(|index| shot.windows.get(index))
                .map(|window| format!("{}\n{size}", window.title));
            label_pill(ui, target, &title.unwrap_or(size));
        }

        if self.show_pointer
            && let Some(at) = self.pointer_at
        {
            let tip = point(at);
            let outline: Vec<Pos2> = render::POINTER_OUTLINE
                .iter()
                .map(|(x, y)| tip + vec2(*x, *y) * self.pointer_scale() * scale)
                .collect();
            painter.add(egui::Shape::convex_polygon(
                outline.clone(),
                Color32::WHITE,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::closed_line(
                outline,
                Stroke::new(1.0, Color32::BLACK),
            ));
        }
    }

    fn pointer_scale(&self) -> f32 {
        // Larger pictures come from high-resolution screens with larger pointers.
        let height = self.shot.as_ref().map_or(1080, |shot| shot.image.height()) as f32;
        (height / 1080.0).clamp(1.0, 3.0)
    }

    /// The bar at the top that says what to do. Returns true to cancel the capture.
    fn bar(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let text = match (&self.shot, &self.message, self.method) {
            (None, ..) => "Esc cancels",
            (_, Some(message), _) => message,
            (.., Method::All | Method::Display) => "Click the display to capture",
            (.., Method::Window) => "Click the window to capture",
            (.., Method::Rectangle) => "Drag across the area to capture",
            (.., Method::Freeform) => "Draw around the area to capture",
        };
        let galley =
            ui.painter()
                .layout_no_wrap(text.to_owned(), FontId::proportional(14.0), theme::INK);
        let size = vec2(galley.size().x + 122.0, 48.0);
        let bar = Rect::from_center_size(pos2(area.center().x, area.min.y + 48.0), size);
        // Swallow clicks so the bar doesn't start a selection behind it.
        ui.interact(bar, ui.scope_id().with("bar"), Sense::click_and_drag());
        ui.painter()
            .rect_filled(bar, CornerRadius::same(14), theme::PANEL);
        let at = pos2(bar.min.x + 18.0, bar.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, theme::INK);

        let cell = |right: f32| {
            Rect::from_center_size(pos2(bar.max.x - right, bar.center().y), Vec2::splat(36.0))
        };
        if self.shot.is_some()
            && bar_button(
                ui,
                cell(66.0),
                Icon::Pointer,
                "Show the mouse pointer in the picture (P)",
                self.show_pointer,
            )
        {
            self.show_pointer = !self.show_pointer;
        }
        bar_button(ui, cell(26.0), Icon::Close, "Cancel (Esc)", false)
    }
}

fn bar_button(ui: &mut Ui, rect: Rect, icon: Icon, hint: &str, selected: bool) -> bool {
    let response = ui
        .interact(
            rect,
            ui.scope_id().with(("bar", icon as u8)),
            Sense::click(),
        )
        .on_hover_text(hint);
    if selected || response.hovered() {
        let fill = if selected {
            theme::ACCENT
        } else {
            theme::HOVER
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    }
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(20.0)),
        icon,
        theme::INK,
    );
    response.clicked()
}

/// Makes everything outside the outline transparent. The outline is closed by itself.
fn keep_inside(picture: &mut RgbaImage, outline: &[Pos2]) {
    let mut builder = PathBuilder::new();
    let Some((first, rest)) = outline.split_first() else {
        return;
    };
    builder.move_to(first.x, first.y);
    for p in rest {
        builder.line_to(p.x, p.y);
    }
    builder.close();
    let (Some(path), Some(mut mask)) = (
        builder.finish(),
        Mask::new(picture.width(), picture.height()),
    ) else {
        return;
    };
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    for (pixel, inside) in picture.pixels_mut().zip(mask.data()) {
        if *inside == 0 {
            // Nothing from outside the outline may stay hidden in the file.
            pixel.0 = [0; 4];
        } else {
            pixel[3] = (pixel[3] as u32 * *inside as u32 / 255) as u8;
        }
    }
}

/// Cuts the chosen area out of the desktop picture, adding the pointer if asked.
pub fn crop_with_pointer(
    image: &RgbaImage,
    area: Rect,
    pointer: Option<Pos2>,
    scale: f32,
) -> RgbaImage {
    let x = (area.min.x.round().max(0.0) as u32).min(image.width().saturating_sub(1));
    let y = (area.min.y.round().max(0.0) as u32).min(image.height().saturating_sub(1));
    let w = (area.width().round().max(1.0) as u32).min(image.width() - x);
    let h = (area.height().round().max(1.0) as u32).min(image.height() - y);
    let mut out = image::imageops::crop_imm(image, x, y, w, h).to_image();
    if let Some(at) = pointer {
        render::draw_pointer(&mut out, at - vec2(x as f32, y as f32), scale);
    }
    out
}

/// The four rectangles of `area` around `hole`.
fn surrounding(area: Rect, hole: Rect) -> [Rect; 4] {
    let hole = hole.intersect(area);
    [
        Rect::from_min_max(area.min, pos2(area.max.x, hole.min.y)),
        Rect::from_min_max(pos2(area.min.x, hole.max.y), area.max),
        Rect::from_min_max(pos2(area.min.x, hole.min.y), pos2(hole.min.x, hole.max.y)),
        Rect::from_min_max(pos2(hole.max.x, hole.min.y), pos2(area.max.x, hole.max.y)),
    ]
}

fn pill(ui: &Ui, center: Pos2, text: &str, font: FontId) {
    let galley = ui
        .painter()
        .layout(text.to_owned(), font, theme::INK, 620.0);
    let box_rect = Rect::from_center_size(center, galley.size() + vec2(24.0, 12.0));
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(10), theme::PANEL);
    ui.painter()
        .galley(box_rect.center() - galley.size() / 2.0, galley, theme::INK);
}

fn label_pill(ui: &Ui, target: Rect, text: &str) {
    let below = target.max.y + 22.0;
    let y = if below < ui.max_rect().max.y - 40.0 {
        below
    } else {
        target.max.y - 22.0
    };
    pill(
        ui,
        pos2(target.center().x, y),
        text,
        FontId::proportional(12.5),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn colourful(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, 9, 255]))
    }

    fn overlay(method: Method) -> Overlay {
        Overlay::new(Some(crate::demo::desktop(400, 300)), None, method)
    }

    #[test]
    fn cropping_keeps_exactly_the_chosen_pixels() {
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(30.0, 40.0));
        let out = crop_with_pointer(&colourful(100, 100), area, None, 1.0);
        assert_eq!(out.dimensions(), (30, 40));
        assert_eq!(out.get_pixel(0, 0).0, [10, 20, 9, 255]);
        assert_eq!(out.get_pixel(29, 39).0, [39, 59, 9, 255]);
    }

    #[test]
    fn a_selection_hanging_off_the_picture_is_trimmed() {
        let area = Rect::from_min_size(pos2(90.0, 90.0), vec2(50.0, 50.0));
        let out = crop_with_pointer(&colourful(100, 100), area, None, 1.0);
        assert_eq!(out.dimensions(), (10, 10));
    }

    #[test]
    fn the_pointer_only_appears_when_asked_for() {
        let image = RgbaImage::from_pixel(60, 60, Rgba([0, 0, 0, 255]));
        let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(40.0, 40.0));
        let without = crop_with_pointer(&image, area, None, 1.0);
        assert!(without.pixels().all(|pixel| pixel[0] == 0));
        let with = crop_with_pointer(&image, area, Some(pos2(20.0, 20.0)), 1.0);
        assert!(
            with.get_pixel(12, 14)[0] > 200,
            "pointer lands at its desktop place"
        );
    }

    #[test]
    fn the_hole_and_its_surroundings_cover_the_whole_area() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 80.0));
        let hole = Rect::from_min_size(pos2(20.0, 10.0), vec2(30.0, 30.0));
        let total: f32 = surrounding(area, hole).iter().map(|r| r.area()).sum();
        assert_eq!(total + hole.area(), area.area());
    }

    #[test]
    fn a_rectangle_captures_what_was_dragged_across() {
        let mut o = overlay(Method::Rectangle);
        assert!(o.finish().is_none(), "nothing drawn yet");
        o.drawn = vec![pos2(60.0, 50.0)];
        o.draw_to(pos2(200.0, 200.0));
        o.draw_to(pos2(10.0, 10.0));
        assert_eq!(o.finish().unwrap().dimensions(), (50, 40));
    }

    #[test]
    fn a_slip_of_the_hand_captures_nothing() {
        for method in [Method::Rectangle, Method::Freeform] {
            let mut o = overlay(method);
            o.drawn = vec![pos2(60.0, 50.0)];
            o.draw_to(pos2(62.0, 51.0));
            assert!(o.finish().is_none());
        }
    }

    #[test]
    fn a_freeform_capture_keeps_only_the_inside_of_the_shape() {
        let mut o = overlay(Method::Freeform);
        o.drawn = vec![pos2(100.0, 100.0)];
        o.draw_to(pos2(180.0, 100.0));
        o.draw_to(pos2(100.0, 180.0));
        let picture = o.finish().unwrap();
        assert_eq!(picture.dimensions(), (80, 80));
        let original = o.shot.as_ref().unwrap().image.get_pixel(110, 110);
        assert_eq!(picture.get_pixel(10, 10), original);
        assert_eq!(
            picture.get_pixel(75, 75).0,
            [0; 4],
            "outside leaves no trace"
        );
    }

    #[test]
    fn a_window_or_display_is_captured_by_pointing_at_it() {
        let mut o = overlay(Method::Window);
        assert!(o.finish().is_none(), "no window chosen yet");
        let back = o.shot.as_ref().unwrap().windows[1].rect;
        o.under = o.choice_at(back.min + vec2(2.0, 2.0));
        assert_eq!(o.under, Some(1));
        assert_eq!(o.finish().unwrap().width(), back.width().round() as u32);

        let mut o = overlay(Method::Display);
        o.shot.as_mut().unwrap().monitors = vec![
            Rect::from_min_size(pos2(0.0, 0.0), vec2(150.0, 300.0)),
            Rect::from_min_size(pos2(150.0, 0.0), vec2(250.0, 200.0)),
        ];
        o.under = o.choice_at(pos2(300.0, 100.0));
        assert_eq!(o.finish().unwrap().dimensions(), (250, 200));
    }

    #[test]
    fn a_desktop_without_a_window_list_lets_you_draw_instead() {
        let mut shot = crate::demo::desktop(200, 100);
        shot.windows.clear();
        let o = Overlay::new(Some(shot), None, Method::Window);
        assert_eq!(o.method, Method::Rectangle);
        assert!(o.message.is_some());
    }

    #[test]
    fn without_a_picture_there_is_nothing_to_capture() {
        let o = Overlay::new(None, Some("failed".into()), Method::All);
        assert!(o.finish().is_none());
    }
}
