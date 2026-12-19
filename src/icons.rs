//! Toolbar icons, drawn as lines so they stay crisp at any display scale.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Select,
    Crop,
    Pen,
    Highlighter,
    Eraser,
    Arrow,
    Line,
    Rectangle,
    Ellipse,
    Text,
    Note,
    Redact,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    Fit,
    Copy,
    Save,
    SaveAs,
    Notes,
    Open,
    Close,
    Minimize,
    Maximize,
    Restore,
    Selection,
    Screen,
    Screens,
    Freeform,
    Window,
    Pointer,
}

/// Draws `icon` inside `rect`, on a 24-unit grid.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let unit = rect.width().min(rect.height()) / 24.0;
    let origin = rect.center() - vec2(12.0, 12.0) * unit;
    let p = |x: f32, y: f32| origin + vec2(x, y) * unit;
    let stroke = Stroke::new(1.7 * unit, color);
    let line = |points: &[(f32, f32)]| {
        let points: Vec<Pos2> = points.iter().map(|(x, y)| p(*x, *y)).collect();
        painter.add(Shape::line(points, stroke));
    };
    let closed = |points: &[(f32, f32)]| {
        let points: Vec<Pos2> = points.iter().map(|(x, y)| p(*x, *y)).collect();
        painter.add(Shape::closed_line(points, stroke));
    };
    let solid = |points: &[(f32, f32)]| {
        let points: Vec<Pos2> = points.iter().map(|(x, y)| p(*x, *y)).collect();
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    let frame = |x0: f32, y0: f32, x1: f32, y1: f32, radius: f32| {
        painter.rect_stroke(
            Rect::from_min_max(p(x0, y0), p(x1, y1)),
            CornerRadius::same((radius * unit) as u8),
            stroke,
            StrokeKind::Middle,
        );
    };
    match icon {
        Icon::Select => {
            closed(&[
                (6.0, 3.0),
                (6.0, 19.0),
                (10.0, 15.5),
                (13.0, 21.0),
                (15.5, 19.8),
                (12.8, 14.5),
                (18.0, 14.5),
            ]);
        }
        Icon::Crop => {
            line(&[(7.0, 2.5), (7.0, 17.0), (21.5, 17.0)]);
            line(&[(2.5, 7.0), (17.0, 7.0), (17.0, 21.5)]);
        }
        Icon::Pen => {
            closed(&[
                (4.0, 20.0),
                (5.0, 15.5),
                (16.0, 4.5),
                (19.5, 8.0),
                (8.5, 19.0),
            ]);
            line(&[(13.5, 7.0), (17.0, 10.5)]);
        }
        Icon::Highlighter => {
            closed(&[(8.0, 12.0), (15.0, 4.0), (20.0, 9.0), (12.0, 16.0)]);
            closed(&[(8.0, 12.0), (12.0, 16.0), (10.0, 18.0), (6.0, 14.0)]);
            line(&[(6.5, 16.5), (3.5, 20.5), (9.0, 20.5)]);
        }
        Icon::Eraser => {
            closed(&[
                (3.5, 14.5),
                (13.0, 5.0),
                (20.5, 12.0),
                (12.0, 20.5),
                (8.0, 20.5),
            ]);
            line(&[(8.5, 9.5), (15.8, 16.8)]);
            line(&[(12.0, 20.5), (21.0, 20.5)]);
        }
        Icon::Arrow => {
            line(&[(4.0, 20.0), (19.0, 5.0)]);
            line(&[(10.5, 4.5), (19.5, 4.5), (19.5, 13.5)]);
        }
        Icon::Line => line(&[(4.0, 20.0), (20.0, 4.0)]),
        Icon::Rectangle => frame(3.5, 6.0, 20.5, 18.0, 1.0),
        Icon::Ellipse => {
            let ring: Vec<Pos2> = (0..40)
                .map(|i| {
                    let angle = i as f32 / 40.0 * std::f32::consts::TAU;
                    p(12.0 + 9.0 * angle.cos(), 12.0 + 7.0 * angle.sin())
                })
                .collect();
            painter.add(Shape::closed_line(ring, stroke));
        }
        Icon::Text => {
            line(&[(5.0, 7.5), (5.0, 4.5), (19.0, 4.5), (19.0, 7.5)]);
            line(&[(12.0, 4.5), (12.0, 19.5)]);
            line(&[(9.0, 19.5), (15.0, 19.5)]);
        }
        Icon::Note => {
            closed(&[
                (4.0, 4.0),
                (20.0, 4.0),
                (20.0, 15.0),
                (15.0, 20.0),
                (4.0, 20.0),
            ]);
            line(&[(20.0, 15.0), (15.0, 15.0), (15.0, 20.0)]);
            line(&[(8.0, 9.0), (16.0, 9.0)]);
            line(&[(8.0, 13.0), (12.0, 13.0)]);
        }
        Icon::Redact => {
            frame(3.5, 5.0, 20.5, 19.0, 1.0);
            for (x, y) in [
                (5.0, 7.0),
                (12.0, 7.0),
                (8.5, 12.0),
                (15.5, 12.0),
                (5.0, 12.0),
            ] {
                painter.rect_filled(
                    Rect::from_min_size(p(x, y), vec2(3.5, 5.0) * unit),
                    CornerRadius::ZERO,
                    color,
                );
            }
        }
        Icon::Undo => {
            line(&[(8.5, 4.5), (4.0, 9.0), (8.5, 13.5)]);
            line(&[
                (4.0, 9.0),
                (14.5, 9.0),
                (18.5, 11.0),
                (20.0, 14.5),
                (18.5, 18.0),
                (14.5, 20.0),
                (8.0, 20.0),
            ]);
        }
        Icon::Redo => {
            line(&[(15.5, 4.5), (20.0, 9.0), (15.5, 13.5)]);
            line(&[
                (20.0, 9.0),
                (9.5, 9.0),
                (5.5, 11.0),
                (4.0, 14.5),
                (5.5, 18.0),
                (9.5, 20.0),
                (16.0, 20.0),
            ]);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            let center = p(10.5, 10.5);
            painter.circle_stroke(center, 6.5 * unit, stroke);
            line(&[(15.5, 15.5), (21.0, 21.0)]);
            line(&[(7.5, 10.5), (13.5, 10.5)]);
            if icon == Icon::ZoomIn {
                line(&[(10.5, 7.5), (10.5, 13.5)]);
            }
        }
        Icon::Fit => {
            line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
            line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
            line(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]);
            line(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]);
        }
        Icon::Copy => {
            frame(8.5, 8.5, 20.5, 20.5, 2.0);
            line(&[
                (5.0, 15.5),
                (3.5, 15.5),
                (3.5, 3.5),
                (15.5, 3.5),
                (15.5, 5.0),
            ]);
        }
        Icon::Save | Icon::SaveAs => {
            closed(&[
                (4.0, 4.0),
                (17.0, 4.0),
                (20.0, 7.0),
                (20.0, 20.0),
                (4.0, 20.0),
            ]);
            line(&[(8.0, 4.0), (8.0, 9.0), (15.0, 9.0), (15.0, 4.0)]);
            frame(7.5, 13.5, 16.5, 20.0, 0.0);
            if icon == Icon::SaveAs {
                solid(&[(17.0, 15.5), (22.5, 15.5), (22.5, 21.0), (17.0, 21.0)]);
                line(&[(19.75, 16.8), (19.75, 19.7)]);
            }
        }
        Icon::Notes => {
            frame(4.0, 3.5, 20.0, 20.5, 2.0);
            line(&[(8.0, 8.5), (16.0, 8.5)]);
            line(&[(8.0, 12.0), (16.0, 12.0)]);
            line(&[(8.0, 15.5), (13.0, 15.5)]);
        }
        Icon::Open => {
            line(&[
                (3.5, 19.0),
                (3.5, 5.0),
                (9.5, 5.0),
                (11.5, 7.5),
                (19.5, 7.5),
                (19.5, 10.5),
            ]);
            closed(&[(3.5, 19.0), (6.5, 10.5), (22.0, 10.5), (19.0, 19.0)]);
        }
        Icon::Close => {
            line(&[(6.5, 6.5), (17.5, 17.5)]);
            line(&[(17.5, 6.5), (6.5, 17.5)]);
        }
        Icon::Minimize => line(&[(6.0, 12.0), (18.0, 12.0)]),
        Icon::Maximize => frame(6.5, 6.5, 17.5, 17.5, 1.0),
        Icon::Restore => {
            frame(5.5, 8.5, 15.5, 18.5, 1.0);
            line(&[
                (8.5, 8.5),
                (8.5, 5.5),
                (18.5, 5.5),
                (18.5, 15.5),
                (15.5, 15.5),
            ]);
        }
        Icon::Selection => {
            line(&[(4.0, 8.5), (4.0, 4.0), (8.5, 4.0)]);
            line(&[(15.5, 4.0), (20.0, 4.0), (20.0, 8.5)]);
            line(&[(20.0, 15.5), (20.0, 20.0), (15.5, 20.0)]);
            line(&[(8.5, 20.0), (4.0, 20.0), (4.0, 15.5)]);
            frame(9.0, 9.0, 15.0, 15.0, 0.0);
        }
        Icon::Screen => {
            frame(3.0, 4.5, 21.0, 16.5, 1.5);
            line(&[(12.0, 16.5), (12.0, 20.0)]);
            line(&[(8.0, 20.0), (16.0, 20.0)]);
        }
        Icon::Screens => {
            frame(2.0, 4.0, 12.5, 12.5, 1.0);
            frame(11.5, 9.5, 22.0, 18.0, 1.0);
            line(&[(7.0, 12.5), (7.0, 16.5)]);
            line(&[(4.5, 16.5), (9.0, 16.5)]);
            line(&[(16.7, 18.0), (16.7, 21.0)]);
            line(&[(14.0, 21.0), (19.5, 21.0)]);
        }
        Icon::Freeform => closed(&[
            (4.0, 10.0),
            (7.5, 4.5),
            (13.0, 6.5),
            (18.5, 4.0),
            (21.0, 10.5),
            (17.5, 14.0),
            (18.5, 19.5),
            (11.5, 18.0),
            (6.0, 20.0),
            (6.5, 14.5),
        ]),
        Icon::Window => {
            frame(3.5, 5.0, 20.5, 19.0, 2.0);
            line(&[(3.5, 9.5), (20.5, 9.5)]);
        }
        Icon::Pointer => {
            let tip = p(7.0, 3.5);
            let points: Vec<Pos2> = crate::render::POINTER_OUTLINE
                .iter()
                .map(|(x, y)| pos2(tip.x + x * unit * 0.85, tip.y + y * unit * 0.85))
                .collect();
            painter.add(Shape::closed_line(points, stroke));
        }
    }
}
