//! Dragging a rectangle by its body or handles. Used by the capture screen,
//! the crop tool and resizing annotations.

use egui::{CursorIcon, Pos2, Rect, Vec2, pos2};

/// Handles run clockwise from the top-left corner.
pub const HANDLES: usize = 8;

pub fn handle_pos(rect: Rect, handle: usize) -> Pos2 {
    let (l, r, t, b, cx, cy) = (
        rect.min.x,
        rect.max.x,
        rect.min.y,
        rect.max.y,
        rect.center().x,
        rect.center().y,
    );
    match handle {
        0 => pos2(l, t),
        1 => pos2(cx, t),
        2 => pos2(r, t),
        3 => pos2(r, cy),
        4 => pos2(r, b),
        5 => pos2(cx, b),
        6 => pos2(l, b),
        _ => pos2(l, cy),
    }
}

pub fn handle_cursor(handle: usize) -> CursorIcon {
    match handle {
        0 | 4 => CursorIcon::ResizeNwSe,
        2 | 6 => CursorIcon::ResizeNeSw,
        1 | 5 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeHorizontal,
    }
}

/// The handle under `p`, if any. Corners win over edges because they come first.
pub fn handle_at(rect: Rect, p: Pos2, reach: f32) -> Option<usize> {
    [0, 2, 4, 6, 1, 3, 5, 7]
        .into_iter()
        .find(|handle| handle_pos(rect, *handle).distance(p) <= reach)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// A fresh rectangle growing from this corner.
    New(Pos2),
    Body {
        start: Pos2,
        original: Rect,
    },
    Handle {
        handle: usize,
        original: Rect,
    },
}

impl Grab {
    /// What pressing at `p` (screen units) starts, given the rectangle on screen and in image units.
    pub fn begin(
        on_screen: Rect,
        in_image: Rect,
        p_screen: Pos2,
        p_image: Pos2,
        reach: f32,
    ) -> Self {
        if let Some(handle) = handle_at(on_screen, p_screen, reach) {
            Self::Handle {
                handle,
                original: in_image,
            }
        } else if on_screen.contains(p_screen) {
            Self::Body {
                start: p_image,
                original: in_image,
            }
        } else {
            Self::New(p_image)
        }
    }

    /// The rectangle while the pointer is at `p`, kept inside `bounds`.
    pub fn apply(self, p: Pos2, bounds: Rect) -> Rect {
        let p = bounds.clamp(p);
        match self {
            Self::New(anchor) => Rect::from_two_pos(bounds.clamp(anchor), p),
            Self::Body { start, original } => move_inside(original, p - start, bounds),
            Self::Handle { handle, original } => {
                let (mut min, mut max) = (original.min, original.max);
                match handle {
                    0 | 6 | 7 => min.x = p.x,
                    2..=4 => max.x = p.x,
                    _ => {}
                }
                match handle {
                    0..=2 => min.y = p.y,
                    4..=6 => max.y = p.y,
                    _ => {}
                }
                Rect::from_two_pos(min, max)
            }
        }
    }
}

fn move_inside(rect: Rect, delta: Vec2, bounds: Rect) -> Rect {
    let mut moved = rect.translate(delta);
    let push_in = Vec2::new(
        (bounds.min.x - moved.min.x).max(0.0) + (bounds.max.x - moved.max.x).min(0.0),
        (bounds.min.y - moved.min.y).max(0.0) + (bounds.max.y - moved.max.y).min(0.0),
    );
    moved = moved.translate(push_in);
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    fn bounds() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0))
    }

    #[test]
    fn dragging_a_new_rectangle_works_in_any_direction() {
        let grab = Grab::New(pos2(50.0, 50.0));
        let rect = grab.apply(pos2(20.0, 80.0), bounds());
        assert_eq!(rect, Rect::from_min_max(pos2(20.0, 50.0), pos2(50.0, 80.0)));
    }

    #[test]
    fn dragging_outside_the_picture_stops_at_the_edge() {
        let rect = Grab::New(pos2(50.0, 50.0)).apply(pos2(500.0, -20.0), bounds());
        assert_eq!(rect, Rect::from_min_max(pos2(50.0, 0.0), pos2(100.0, 50.0)));
    }

    #[test]
    fn starting_outside_the_picture_begins_at_its_edge() {
        let rect = Grab::New(pos2(-40.0, -30.0)).apply(pos2(50.0, 60.0), bounds());
        assert_eq!(rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(50.0, 60.0)));
    }

    #[test]
    fn moving_keeps_the_size_and_stays_inside() {
        let original = Rect::from_min_size(pos2(10.0, 10.0), vec2(30.0, 20.0));
        let grab = Grab::Body {
            start: pos2(20.0, 20.0),
            original,
        };
        let moved = grab.apply(pos2(99.0, 99.0), bounds());
        assert_eq!(moved.size(), original.size());
        assert!(moved.max.x <= 100.0 && moved.max.y <= 100.0);
    }

    #[test]
    fn each_handle_moves_only_its_edges() {
        let original = Rect::from_min_max(pos2(20.0, 20.0), pos2(60.0, 60.0));
        let at = |handle| Grab::Handle { handle, original }.apply(pos2(70.0, 10.0), bounds());
        assert_eq!(
            at(1),
            Rect::from_min_max(pos2(20.0, 10.0), pos2(60.0, 60.0))
        );
        assert_eq!(
            at(2),
            Rect::from_min_max(pos2(20.0, 10.0), pos2(70.0, 60.0))
        );
        assert_eq!(
            at(3),
            Rect::from_min_max(pos2(20.0, 20.0), pos2(70.0, 60.0))
        );
    }

    #[test]
    fn dragging_a_handle_past_the_far_edge_flips_cleanly() {
        let original = Rect::from_min_max(pos2(20.0, 20.0), pos2(60.0, 60.0));
        let rect = Grab::Handle {
            handle: 3,
            original,
        }
        .apply(pos2(5.0, 40.0), bounds());
        assert_eq!(rect, Rect::from_min_max(pos2(5.0, 20.0), pos2(20.0, 60.0)));
    }

    #[test]
    fn pressing_chooses_handle_then_body_then_new() {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(50.0, 50.0));
        let begin = |p| Grab::begin(rect, rect, p, p, 6.0);
        assert!(matches!(
            begin(pos2(11.0, 11.0)),
            Grab::Handle { handle: 0, .. }
        ));
        assert!(matches!(begin(pos2(30.0, 30.0)), Grab::Body { .. }));
        assert!(matches!(begin(pos2(90.0, 90.0)), Grab::New(_)));
    }
}
