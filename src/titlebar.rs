//! The editor's own title bar. The desktop's bar has no room for our buttons, so on
//! Windows and Linux the window is created without one and this takes its place.

use egui::viewport::ResizeDirection;
use egui::{
    Align, Context, CornerRadius, CursorIcon, Event, Frame, Id, Layout, Modifiers, PointerButton,
    RawInput, Rect, RichText, Sense, Stroke, StrokeKind, Ui, ViewportCommand, pos2, vec2,
};

use crate::icons::Icon;
use crate::support::Support;
use crate::theme;

/// macOS keeps its native bar, whose buttons sit on the other side.
pub const OWN: bool = !cfg!(target_os = "macos");

const HEIGHT: f32 = 38.0;
const EDGE: f32 = 4.0;
const CORNER: f32 = 10.0;

/// Whether the window can't be resized by its edges right now.
fn fills_screen(ctx: &Context) -> bool {
    ctx.input(|input| {
        let viewport = input.viewport();
        viewport.maximized == Some(true) || viewport.fullscreen == Some(true)
    })
}

fn handed_over() -> Id {
    Id::unique("drag-handed-over")
}

/// Moving and resizing is done by the desktop, which keeps the rest of the drag to itself.
fn let_desktop_drag(ctx: &Context, command: ViewportCommand) {
    ctx.send_viewport_cmd(command);
    ctx.data_mut(|data| data.insert_temp(handed_over(), true));
    ctx.request_repaint();
}

/// Lets go of the mouse button after the desktop took over a drag. The real release never
/// reaches this window, and without one the next press would be ignored.
pub fn release_after_drag(ctx: &Context, raw: &mut RawInput) {
    if ctx.data_mut(|data| data.remove_temp::<bool>(handed_over())) != Some(true) {
        return;
    }
    if let Some(pos) = ctx.input(|input| input.pointer.latest_pos()) {
        raw.events.insert(
            0,
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        );
    }
}

pub fn show(ui: &mut Ui, title: &str, support: &mut Support) {
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|input| input.viewport().maximized == Some(true));
    egui::Panel::top("titlebar")
        .frame(Frame::new().fill(theme::BAR_LOW))
        .show_separator_line(false)
        .exact_size(HEIGHT)
        .show(ui, |ui| {
            // Placed first, so that the buttons on top of it get their own clicks.
            let bar = ui.interact(
                ui.max_rect(),
                Id::unique("titlebar"),
                Sense::click_and_drag(),
            );
            if bar.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            } else if bar.drag_started_by(PointerButton::Primary) {
                let_desktop_drag(&ctx, ViewportCommand::StartDrag);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let size = vec2(44.0, HEIGHT);
                if theme::sized_icon_button(ui, Icon::Close, false, true, "Close", size).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let (icon, hint) = if maximized {
                    (Icon::Restore, "Restore")
                } else {
                    (Icon::Maximize, "Maximize")
                };
                if theme::sized_icon_button(ui, icon, false, true, hint, size).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if theme::sized_icon_button(ui, Icon::Minimize, false, true, "Minimize", size)
                    .clicked()
                {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ui.add_space(10.0);
                support.button(ui);
                ui.add_space(12.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(14.0);
                    let title = RichText::new(title).size(13.0).color(theme::INK);
                    ui.add(egui::Label::new(title).selectable(false).truncate());
                });
            });
        });
}

/// The strips along the window's border that resize it, corners last so they win.
fn edges(window: Rect) -> [(Rect, ResizeDirection, CursorIcon); 8] {
    let (min, max) = (window.min, window.max);
    let strip = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    use ResizeDirection as To;
    [
        (
            strip(min.x, min.y, max.x, min.y + EDGE),
            To::North,
            CursorIcon::ResizeNorth,
        ),
        (
            strip(min.x, max.y - EDGE, max.x, max.y),
            To::South,
            CursorIcon::ResizeSouth,
        ),
        (
            strip(min.x, min.y, min.x + EDGE, max.y),
            To::West,
            CursorIcon::ResizeWest,
        ),
        (
            strip(max.x - EDGE, min.y, max.x, max.y),
            To::East,
            CursorIcon::ResizeEast,
        ),
        (
            strip(min.x, min.y, min.x + CORNER, min.y + CORNER),
            To::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            strip(max.x - CORNER, min.y, max.x, min.y + CORNER),
            To::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            strip(min.x, max.y - CORNER, min.x + CORNER, max.y),
            To::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            strip(max.x - CORNER, max.y - CORNER, max.x, max.y),
            To::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
    ]
}

/// Makes the window's border resize it. Goes after everything else, to be on top.
pub fn resize_border(ui: &mut Ui, window: Rect) {
    let ctx = ui.ctx().clone();
    if fills_screen(&ctx) {
        return;
    }
    ui.painter().rect_stroke(
        window,
        CornerRadius::ZERO,
        Stroke::new(1.0, theme::HOVER),
        StrokeKind::Inside,
    );
    for (index, (rect, direction, cursor)) in edges(window).into_iter().enumerate() {
        let edge = ui
            .interact(rect, Id::unique(("window-edge", index)), Sense::drag())
            .on_hover_cursor(cursor);
        if edge.drag_started_by(PointerButton::Primary) {
            let_desktop_drag(&ctx, ViewportCommand::BeginResize(direction));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mouse_button_is_let_go_once_after_the_desktop_takes_a_drag() {
        let ctx = Context::default();
        let at = |pressed| Event::PointerButton {
            pos: pos2(5.0, 5.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let run = |events: Vec<Event>, hand_over: bool| {
            let mut raw = RawInput {
                events,
                ..Default::default()
            };
            release_after_drag(&ctx, &mut raw);
            let mut down = false;
            let mut output = ctx.run_ui(raw, |ui| {
                down = ui.input(|input| input.pointer.primary_down());
                if hand_over {
                    let_desktop_drag(ui.ctx(), ViewportCommand::StartDrag);
                }
            });
            output.textures_delta.clear();
            down
        };
        assert!(run(vec![at(true)], true));
        assert!(!run(Vec::new(), false), "let go without a real release");
        assert!(run(vec![at(true)], false), "the next press counts");
        assert!(run(Vec::new(), false), "and is held like any other");
    }

    #[test]
    fn every_edge_and_corner_resizes_its_own_way() {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        // The last strip containing a point is the one on top.
        let at = |x: f32, y: f32| {
            edges(window)
                .into_iter()
                .rev()
                .find(|(rect, ..)| rect.contains(pos2(x, y)))
                .map(|(_, direction, _)| direction)
        };
        assert_eq!(at(500.0, 1.0), Some(ResizeDirection::North));
        assert_eq!(at(500.0, 599.0), Some(ResizeDirection::South));
        assert_eq!(at(1.0, 300.0), Some(ResizeDirection::West));
        assert_eq!(at(999.0, 300.0), Some(ResizeDirection::East));
        assert_eq!(at(2.0, 2.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(998.0, 2.0), Some(ResizeDirection::NorthEast));
        assert_eq!(at(2.0, 598.0), Some(ResizeDirection::SouthWest));
        assert_eq!(at(998.0, 598.0), Some(ResizeDirection::SouthEast));
        assert_eq!(at(500.0, 300.0), None);
    }
}
