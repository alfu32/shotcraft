//! The capture screen, modelled on GNOME's screenshot interface: the desktop
//! frozen and dimmed, a selection on top, and a dark panel with a round shutter.

use egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Key, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2, pos2, vec2,
};
use image::RgbaImage;
use std::path::PathBuf;

use crate::capture::Captured;
use crate::icons::{self, Icon};
use crate::render;
use crate::selection::{self, Grab};
use crate::theme;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Selection,
    Screen,
    Window,
}

/// Seconds offered by the timer button, cycled by clicking it.
const DELAYS: [u32; 4] = [0, 3, 5, 10];

pub enum OverlayAction {
    Captured(RgbaImage),
    Exit,
    /// Close this window, then take a new picture in a fresh start.
    Retake {
        delay: u32,
        picker: bool,
    },
    Open(PathBuf),
}

pub struct Overlay {
    shot: Option<Captured>,
    message: Option<String>,
    has_picker: bool,
    texture: Option<TextureHandle>,
    mode: Mode,
    selection: Rect,
    grab: Option<Grab>,
    screen: usize,
    window: Option<usize>,
    show_pointer: bool,
    pointer_at: Option<Pos2>,
    delay: usize,
}

impl Overlay {
    pub fn new(shot: Option<Captured>, message: Option<String>, has_picker: bool) -> Self {
        let selection = shot
            .as_ref()
            .map(|shot| {
                let size = vec2(shot.image.width() as f32, shot.image.height() as f32);
                Rect::from_center_size((size / 2.0).to_pos2(), size * 0.5)
            })
            .unwrap_or(Rect::NOTHING);
        Self {
            shot,
            message,
            has_picker,
            texture: None,
            mode: Mode::Selection,
            selection,
            grab: None,
            screen: 0,
            window: None,
            show_pointer: false,
            pointer_at: None,
            delay: 0,
        }
    }

    pub fn ui(&mut self, ctx: &Context, ui: &mut Ui) -> Option<OverlayAction> {
        let area = ui.max_rect();
        ui.painter()
            .rect_filled(area, CornerRadius::ZERO, Color32::BLACK);

        let mut action = None;
        if let Some(shot) = &self.shot
            && self.texture.is_none()
        {
            theme::upload(ctx, &mut self.texture, "desktop", &shot.image, false);
        }

        let picture = self.picture_rect(area);
        if let Some(picture) = picture {
            self.handle_canvas(ctx, ui, area, picture);
            self.paint_canvas(ui, area, picture);
        }
        if let Some(message) = &self.message {
            message_pill(ui, area, message);
        }

        if let Some(request) = self.panel(ui, area) {
            action = Some(request);
        }

        if action.is_none() {
            action = self.keys(ctx);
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

    fn keys(&mut self, ctx: &Context) -> Option<OverlayAction> {
        let (shutter, close) = ctx.input(|input| {
            (
                input.key_pressed(Key::Enter)
                    || input.key_pressed(Key::Space)
                    || input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Copy)),
                input.key_pressed(Key::Escape),
            )
        });
        ctx.input(|input| {
            if !input.modifiers.command {
                if input.key_pressed(Key::S) {
                    self.mode = Mode::Selection;
                }
                if input.key_pressed(Key::C) {
                    self.mode = Mode::Screen;
                }
                if input.key_pressed(Key::W) {
                    self.mode = Mode::Window;
                }
                if input.key_pressed(Key::P) {
                    self.show_pointer = !self.show_pointer;
                }
            }
        });
        if close {
            return Some(OverlayAction::Exit);
        }
        shutter.then(|| self.shutter()).flatten()
    }

    fn handle_canvas(&mut self, ctx: &Context, ui: &mut Ui, area: Rect, picture: Rect) {
        let Some(shot) = &self.shot else {
            return;
        };
        let scale = shot.image.width() as f32 / picture.width();
        let bounds = Rect::from_min_size(
            Pos2::ZERO,
            vec2(shot.image.width() as f32, shot.image.height() as f32),
        );
        let to_image = |p: Pos2| ((p - picture.min) * scale).to_pos2();
        let to_screen = |r: Rect| {
            Rect::from_min_max(
                picture.min + r.min.to_vec2() / scale,
                picture.min + r.max.to_vec2() / scale,
            )
        };

        let response = ui.interact(area, ui.scope_id().with("canvas"), Sense::click_and_drag());
        let hover = response.hover_pos();
        if self.pointer_at.is_none() {
            // The pointer has not moved since the picture was taken, so this is where it was.
            self.pointer_at = hover.map(to_image);
        }

        match self.mode {
            Mode::Selection => {
                let on_screen = to_screen(self.selection);
                if response.drag_started_by(egui::PointerButton::Primary)
                    && let Some(origin) = ctx.input(|input| input.pointer.press_origin())
                {
                    self.grab = Some(Grab::begin(
                        on_screen,
                        self.selection,
                        origin,
                        to_image(origin),
                        14.0,
                    ));
                }
                if let (Some(grab), Some(p)) = (self.grab, response.interact_pointer_pos())
                    && response.dragged_by(egui::PointerButton::Primary)
                {
                    self.selection = grab.apply(to_image(p), bounds);
                }
                if response.drag_stopped() {
                    self.grab = None;
                    if self.selection.width() < 4.0 || self.selection.height() < 4.0 {
                        self.selection =
                            Rect::from_center_size(self.selection.center(), bounds.size() * 0.25)
                                .intersect(bounds);
                    }
                }
                let cursor = match (self.grab, hover) {
                    (Some(Grab::Body { .. }), _) => CursorIcon::Grabbing,
                    (Some(Grab::Handle { handle, .. }), _) => selection::handle_cursor(handle),
                    (Some(Grab::New(_)), _) => CursorIcon::Crosshair,
                    (None, Some(p)) => match selection::handle_at(on_screen, p, 14.0) {
                        Some(handle) => selection::handle_cursor(handle),
                        None if on_screen.contains(p) => CursorIcon::Grab,
                        None => CursorIcon::Crosshair,
                    },
                    (None, None) => CursorIcon::Default,
                };
                if response.hovered() || self.grab.is_some() {
                    ctx.set_cursor_icon(cursor);
                }
            }
            Mode::Screen => {
                if let Some(p) = hover.map(to_image)
                    && response.clicked()
                    && let Some(index) = shot.monitors.iter().position(|m| m.contains(p))
                {
                    self.screen = index;
                }
            }
            Mode::Window => {
                let under = hover.map(to_image).and_then(|p| {
                    shot.windows
                        .iter()
                        .position(|window| window.rect.contains(p))
                });
                if response.clicked() {
                    self.window = under;
                }
                if under.is_some() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
                if self.window.is_none() {
                    self.window = under;
                }
            }
        }
    }

    /// The area the shutter would capture right now, in image pixels.
    fn target(&self) -> Option<Rect> {
        let shot = self.shot.as_ref()?;
        match self.mode {
            Mode::Selection => Some(self.selection),
            Mode::Screen => shot.monitors.get(self.screen).copied(),
            Mode::Window => self
                .window
                .and_then(|index| shot.windows.get(index))
                .map(|window| window.rect),
        }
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
        let to_screen = |r: Rect| {
            Rect::from_min_max(
                picture.min + r.min.to_vec2() * scale,
                picture.min + r.max.to_vec2() * scale,
            )
        };
        let dim = Color32::from_black_alpha(130);
        match self.target().map(to_screen) {
            Some(target) => {
                for piece in surrounding(area, target) {
                    painter.rect_filled(piece, CornerRadius::ZERO, dim);
                }
                painter.rect_stroke(
                    target,
                    CornerRadius::ZERO,
                    Stroke::new(1.5, Color32::WHITE),
                    StrokeKind::Outside,
                );
                if self.mode == Mode::Selection {
                    for handle in [0, 2, 4, 6] {
                        let at = selection::handle_pos(target, handle);
                        painter.circle_filled(at, 7.0, Color32::WHITE);
                        painter.circle_stroke(
                            at,
                            7.0,
                            Stroke::new(1.0, Color32::from_black_alpha(90)),
                        );
                    }
                }
                let size = self
                    .target()
                    .map(|rect| format!("{} × {}", rect.width() as u32, rect.height() as u32))
                    .unwrap_or_default();
                label_pill(ui, target, &size);
            }
            None => {
                painter.rect_filled(area, CornerRadius::ZERO, dim);
            }
        }

        if self.mode == Mode::Window {
            if shot.windows.is_empty() {
                let text = if self.has_picker {
                    "This desktop keeps its window list private.\nPress the round button to choose a window with its own picker."
                } else {
                    "No windows were found on this desktop."
                };
                message_pill(ui, area, text);
            } else if let Some(window) = self.window.and_then(|index| shot.windows.get(index))
                && !window.title.is_empty()
            {
                label_pill_above(ui, to_screen(window.rect), &window.title);
            }
        }

        if self.show_pointer
            && let Some(at) = self.pointer_at
        {
            let tip = picture.min + at.to_vec2() * scale;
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

    fn panel(&mut self, ui: &mut Ui, area: Rect) -> Option<OverlayAction> {
        const WIDTH: f32 = 616.0;
        const HEIGHT: f32 = 104.0;
        let panel = Rect::from_center_size(
            pos2(area.center().x, area.max.y - HEIGHT / 2.0 - 28.0),
            vec2(WIDTH, HEIGHT),
        );
        // Swallow clicks so the panel doesn't disturb the selection behind it.
        ui.interact(panel, ui.scope_id().with("panel"), Sense::click_and_drag());
        ui.painter()
            .rect_filled(panel, CornerRadius::same(28), theme::PANEL);

        let mut action = None;
        let enabled = self.shot.is_some();
        let top = panel.min.y + 16.0;
        let cell = vec2(76.0, 72.0);
        let cell_at = |x: f32| Rect::from_min_size(pos2(panel.min.x + x, top), cell);

        // The three capture modes sit on one rounded strip, like GNOME's.
        let strip = Rect::from_min_max(cell_at(16.0).min, cell_at(168.0).max);
        ui.painter().rect_filled(
            strip,
            CornerRadius::same(14),
            Color32::from_rgb(0x2c, 0x2c, 0x31),
        );
        for (index, (mode, icon, label, hint)) in [
            (
                Mode::Selection,
                Icon::Selection,
                "Selection",
                "Select an area (S)",
            ),
            (
                Mode::Screen,
                Icon::Screen,
                "Screen",
                "Capture a whole screen (C)",
            ),
            (Mode::Window, Icon::Window, "Window", "Capture a window (W)"),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = cell_at(16.0 + index as f32 * 76.0);
            if panel_cell(ui, rect, icon, label, hint, self.mode == mode, enabled).clicked() {
                self.mode = mode;
            }
        }

        let shutter_rect = Rect::from_center_size(panel.center(), vec2(72.0, 72.0));
        if shutter(ui, shutter_rect, enabled || self.has_picker).clicked() {
            action = self.shutter();
        }

        let delay = DELAYS[self.delay];
        let timer_label = if delay == 0 {
            "Timer".to_owned()
        } else {
            format!("{delay} s")
        };
        if panel_cell(
            ui,
            cell_at(372.0),
            Icon::Timer,
            &timer_label,
            "Wait before taking the picture, so you can open a menu",
            delay != 0,
            true,
        )
        .clicked()
        {
            self.delay = (self.delay + 1) % DELAYS.len();
        }
        if panel_cell(
            ui,
            cell_at(448.0),
            Icon::Pointer,
            "Pointer",
            "Show the mouse pointer in the picture (P)",
            self.show_pointer,
            enabled,
        )
        .clicked()
        {
            self.show_pointer = !self.show_pointer;
        }
        if panel_cell(
            ui,
            cell_at(524.0),
            Icon::Open,
            "Open",
            "Annotate a picture you already have",
            false,
            true,
        )
        .clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
        {
            action = Some(OverlayAction::Open(path));
        }

        // Close sits on the panel's corner.
        let close = Rect::from_center_size(panel.right_top() + vec2(-6.0, 6.0), vec2(34.0, 34.0));
        let response = ui
            .interact(close, ui.scope_id().with("close"), Sense::click())
            .on_hover_text("Close (Esc)");
        let fill = if response.hovered() {
            Color32::from_rgb(0x55, 0x55, 0x5e)
        } else {
            Color32::from_rgb(0x38, 0x38, 0x3e)
        };
        ui.painter().circle_filled(close.center(), 17.0, fill);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(close.center(), Vec2::splat(18.0)),
            Icon::Close,
            theme::INK,
        );
        if response.clicked() {
            action = Some(OverlayAction::Exit);
        }
        action
    }

    /// What pressing the shutter does in the current state.
    fn shutter(&mut self) -> Option<OverlayAction> {
        let delay = DELAYS[self.delay];
        if delay > 0 {
            return Some(OverlayAction::Retake {
                delay,
                picker: false,
            });
        }
        let Some(shot) = &self.shot else {
            return self.has_picker.then_some(OverlayAction::Retake {
                delay: 0,
                picker: true,
            });
        };
        if self.mode == Mode::Window && shot.windows.is_empty() {
            return self.has_picker.then_some(OverlayAction::Retake {
                delay: 0,
                picker: true,
            });
        }
        let target = self.target()?;
        let scale = self.pointer_scale();
        Some(OverlayAction::Captured(crop_with_pointer(
            &shot.image,
            target,
            self.show_pointer.then_some(self.pointer_at).flatten(),
            scale,
        )))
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

fn panel_cell(
    ui: &mut Ui,
    rect: Rect,
    icon: Icon,
    label: &str,
    hint: &str,
    selected: bool,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui
        .interact(rect, ui.scope_id().with(("cell", icon as u8)), sense)
        .on_hover_text(hint);
    let inner = rect.shrink(3.0);
    if selected {
        ui.painter()
            .rect_filled(inner, CornerRadius::same(12), Color32::from_white_alpha(46));
    } else if enabled && response.hovered() {
        ui.painter()
            .rect_filled(inner, CornerRadius::same(12), Color32::from_white_alpha(22));
    }
    let colour = if enabled { theme::INK } else { theme::INK_OFF };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center() - vec2(0.0, 11.0), Vec2::splat(26.0)),
        icon,
        colour,
    );
    ui.painter().text(
        rect.center() + vec2(0.0, 19.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        colour,
    );
    response
}

fn shutter(ui: &mut Ui, rect: Rect, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui
        .interact(rect, ui.scope_id().with("shutter"), sense)
        .on_hover_text("Take the screenshot (Enter)");
    let center = rect.center();
    let ring = if enabled {
        Color32::WHITE
    } else {
        theme::INK_OFF
    };
    ui.painter()
        .circle_stroke(center, 34.0, Stroke::new(4.0, ring));
    let inner = if !enabled {
        theme::INK_OFF
    } else if response.is_pointer_button_down_on() {
        Color32::from_gray(190)
    } else if response.hovered() {
        Color32::from_gray(225)
    } else {
        Color32::WHITE
    };
    ui.painter().circle_filled(center, 27.0, inner);
    response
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
    let y = if below < ui.max_rect().max.y - 160.0 {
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

fn label_pill_above(ui: &Ui, target: Rect, text: &str) {
    pill(
        ui,
        pos2(target.center().x, (target.min.y + 22.0).max(24.0)),
        text,
        FontId::proportional(12.5),
    );
}

fn message_pill(ui: &Ui, area: Rect, text: &str) {
    pill(ui, area.center(), text, FontId::proportional(15.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn colourful(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, 9, 255]))
    }

    fn overlay() -> Overlay {
        Overlay::new(Some(crate::demo::desktop(400, 300)), None, false)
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
    fn the_shutter_captures_the_current_selection() {
        let mut o = overlay();
        o.selection = Rect::from_min_size(pos2(10.0, 10.0), vec2(50.0, 40.0));
        match o.shutter() {
            Some(OverlayAction::Captured(image)) => assert_eq!(image.dimensions(), (50, 40)),
            _ => panic!("expected a picture"),
        }
    }

    #[test]
    fn the_shutter_captures_the_chosen_window() {
        let mut o = overlay();
        o.mode = Mode::Window;
        assert!(o.shutter().is_none(), "no window chosen yet");
        o.window = Some(1);
        let expected = o.shot.as_ref().unwrap().windows[1].rect;
        match o.shutter() {
            Some(OverlayAction::Captured(image)) => {
                assert_eq!(image.width(), expected.width().round() as u32)
            }
            _ => panic!("expected a picture"),
        }
    }

    #[test]
    fn the_timer_starts_a_fresh_capture_instead_of_using_the_frozen_picture() {
        let mut o = overlay();
        o.delay = 1;
        assert!(matches!(
            o.shutter(),
            Some(OverlayAction::Retake {
                delay: 3,
                picker: false
            })
        ));
    }

    #[test]
    fn a_desktop_without_a_window_list_falls_back_to_its_own_picker() {
        let mut shot = crate::demo::desktop(200, 100);
        shot.windows.clear();
        let mut o = Overlay::new(Some(shot), None, true);
        o.mode = Mode::Window;
        assert!(matches!(
            o.shutter(),
            Some(OverlayAction::Retake {
                delay: 0,
                picker: true
            })
        ));
    }

    #[test]
    fn without_a_picture_or_a_picker_the_shutter_does_nothing() {
        let mut o = Overlay::new(None, Some("failed".into()), false);
        assert!(o.shutter().is_none());
    }
}
