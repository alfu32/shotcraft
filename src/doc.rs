//! The picture being edited: annotations, crop and undo history.
//! All coordinates are image pixels, so nothing depends on the zoom level.

use egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use image::RgbaImage;
use std::sync::Arc;

use crate::render;

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Pen(Vec<Pos2>),
    Highlight(Vec<Pos2>),
    Line(Pos2, Pos2),
    Arrow(Pos2, Pos2),
    Rect(Rect),
    Ellipse(Rect),
    Text { pos: Pos2, text: String, size: f32 },
    Note { rect: Rect, text: String, size: f32 },
    Redact(Rect),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub shape: Shape,
    pub color: Color32,
    pub width: f32,
}

fn points_bounds(points: &[Pos2]) -> Rect {
    let mut bounds = Rect::NOTHING;
    for point in points {
        bounds.extend_with(*point);
    }
    bounds
}

fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let length = ab.length_sq();
    if length <= f32::EPSILON {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / length).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

impl Annotation {
    pub fn bounds(&self) -> Rect {
        match &self.shape {
            Shape::Pen(points) | Shape::Highlight(points) => points_bounds(points),
            Shape::Line(a, b) | Shape::Arrow(a, b) => Rect::from_two_pos(*a, *b),
            Shape::Rect(rect) | Shape::Ellipse(rect) | Shape::Redact(rect) => *rect,
            Shape::Note { rect, .. } => *rect,
            Shape::Text { pos, text, size } => {
                Rect::from_min_size(*pos, render::measure_text(text, *size, None))
            }
        }
    }

    /// True when `p` touches the visible part of the annotation.
    pub fn hit(&self, p: Pos2, tolerance: f32) -> bool {
        let reach = self.width / 2.0 + tolerance;
        match &self.shape {
            Shape::Pen(points) => polyline_hit(points, p, reach),
            Shape::Highlight(points) => polyline_hit(points, p, self.width * 2.0 + tolerance),
            Shape::Line(a, b) | Shape::Arrow(a, b) => segment_distance(p, *a, *b) <= reach,
            Shape::Rect(rect) => rect.expand(reach).contains(p) && !rect.shrink(reach).contains(p),
            Shape::Ellipse(rect) => {
                let radius = rect.size() / 2.0;
                if radius.x < 1.0 || radius.y < 1.0 {
                    return rect.expand(reach).contains(p);
                }
                let offset = p - rect.center();
                let distance = vec2(offset.x / radius.x, offset.y / radius.y).length();
                (distance - 1.0).abs() * radius.x.min(radius.y) <= reach
            }
            Shape::Text { .. } | Shape::Note { .. } | Shape::Redact(_) => {
                self.bounds().expand(tolerance).contains(p)
            }
        }
    }

    pub fn translate(&mut self, delta: Vec2) {
        match &mut self.shape {
            Shape::Pen(points) | Shape::Highlight(points) => {
                for point in points {
                    *point += delta;
                }
            }
            Shape::Line(a, b) | Shape::Arrow(a, b) => {
                *a += delta;
                *b += delta;
            }
            Shape::Rect(rect) | Shape::Ellipse(rect) | Shape::Redact(rect) => {
                *rect = rect.translate(delta);
            }
            Shape::Note { rect, .. } => *rect = rect.translate(delta),
            Shape::Text { pos, .. } => *pos += delta,
        }
    }

    /// Text is sized by its font, so it has no resize handles.
    pub fn resizable(&self) -> bool {
        !matches!(self.shape, Shape::Text { .. })
    }

    /// Maps the annotation from one bounding box to another.
    pub fn fit_bounds(&mut self, from: Rect, to: Rect) {
        let map = |p: Pos2| {
            let x = if from.width() > 0.0 {
                (p.x - from.min.x) / from.width()
            } else {
                0.0
            };
            let y = if from.height() > 0.0 {
                (p.y - from.min.y) / from.height()
            } else {
                0.0
            };
            pos2(to.min.x + x * to.width(), to.min.y + y * to.height())
        };
        match &mut self.shape {
            Shape::Pen(points) | Shape::Highlight(points) => {
                for point in points {
                    *point = map(*point);
                }
            }
            Shape::Line(a, b) | Shape::Arrow(a, b) => {
                *a = map(*a);
                *b = map(*b);
            }
            Shape::Rect(rect) | Shape::Ellipse(rect) | Shape::Redact(rect) => {
                *rect = Rect::from_two_pos(map(rect.min), map(rect.max));
            }
            Shape::Note { rect, .. } => *rect = Rect::from_two_pos(map(rect.min), map(rect.max)),
            Shape::Text { .. } => {}
        }
    }

    /// False for scribbles too small to be intentional, such as a stray click.
    pub fn is_meaningful(&self) -> bool {
        match &self.shape {
            Shape::Pen(points) | Shape::Highlight(points) => !points.is_empty(),
            Shape::Line(a, b) | Shape::Arrow(a, b) => a.distance(*b) >= 3.0,
            Shape::Rect(rect) | Shape::Ellipse(rect) | Shape::Redact(rect) => {
                rect.width() >= 3.0 && rect.height() >= 3.0
            }
            Shape::Text { text, .. } | Shape::Note { text, .. } => !text.trim().is_empty(),
        }
    }
}

fn polyline_hit(points: &[Pos2], p: Pos2, reach: f32) -> bool {
    match points {
        [] => false,
        [only] => only.distance(p) <= reach,
        _ => points
            .windows(2)
            .any(|pair| segment_distance(p, pair[0], pair[1]) <= reach),
    }
}

/// The part of a document that undo and redo restore.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocState {
    pub annotations: Vec<Annotation>,
    pub crop: Option<Rect>,
}

pub struct Document {
    pub base: Arc<RgbaImage>,
    pub state: DocState,
    undo: Vec<DocState>,
    redo: Vec<DocState>,
}

impl Document {
    pub fn new(base: RgbaImage) -> Self {
        Self {
            base: Arc::new(base),
            state: DocState::default(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn full_rect(&self) -> Rect {
        Rect::from_min_size(
            Pos2::ZERO,
            vec2(self.base.width() as f32, self.base.height() as f32),
        )
    }

    /// The area that will end up in the saved picture.
    pub fn visible_rect(&self) -> Rect {
        self.state.crop.unwrap_or_else(|| self.full_rect())
    }

    /// Call before every change so it can be undone.
    pub fn checkpoint(&mut self) {
        self.undo.push(self.state.clone());
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(previous) => {
                self.redo.push(std::mem::replace(&mut self.state, previous));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.state, next));
                true
            }
            None => false,
        }
    }

    /// Index of the topmost annotation under `p`.
    pub fn hit_test(&self, p: Pos2, tolerance: f32) -> Option<usize> {
        self.state
            .annotations
            .iter()
            .rposition(|annotation| annotation.hit(p, tolerance))
    }

    /// Whole-pixel crop rectangle inside the image, never empty.
    pub fn pixel_crop(&self) -> (u32, u32, u32, u32) {
        let (width, height) = (self.base.width(), self.base.height());
        let rect = self.visible_rect();
        let x = (rect.min.x.round().max(0.0) as u32).min(width.saturating_sub(1));
        let y = (rect.min.y.round().max(0.0) as u32).min(height.saturating_sub(1));
        let w = (rect.width().round().max(1.0) as u32).min(width - x);
        let h = (rect.height().round().max(1.0) as u32).min(height - y);
        (x, y, w, h)
    }

    /// The finished picture: annotations burned in and the crop applied.
    pub fn flatten(&self) -> RgbaImage {
        let pixmap = render::composite(&self.base, &self.state.annotations);
        let full = render::pixmap_to_image(&pixmap);
        let (x, y, w, h) = self.pixel_crop();
        image::imageops::crop_imm(&full, x, y, w, h).to_image()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn doc() -> Document {
        Document::new(RgbaImage::from_pixel(200, 100, Rgba([255, 255, 255, 255])))
    }

    fn line(a: (f32, f32), b: (f32, f32)) -> Annotation {
        Annotation {
            shape: Shape::Line(pos2(a.0, a.1), pos2(b.0, b.1)),
            color: Color32::RED,
            width: 4.0,
        }
    }

    #[test]
    fn undo_and_redo_restore_annotations_and_crop() {
        let mut d = doc();
        d.checkpoint();
        d.state.annotations.push(line((0.0, 0.0), (50.0, 50.0)));
        d.checkpoint();
        d.state.crop = Some(Rect::from_min_max(pos2(10.0, 10.0), pos2(60.0, 60.0)));
        assert!(d.undo());
        assert_eq!(d.state.crop, None);
        assert_eq!(d.state.annotations.len(), 1);
        assert!(d.undo());
        assert!(d.state.annotations.is_empty());
        assert!(!d.undo());
        assert!(d.redo());
        assert!(d.redo());
        assert!(d.state.crop.is_some());
        assert!(!d.redo());
    }

    #[test]
    fn a_new_change_clears_redo() {
        let mut d = doc();
        d.checkpoint();
        d.state.annotations.push(line((0.0, 0.0), (5.0, 5.0)));
        d.undo();
        assert!(d.can_redo());
        d.checkpoint();
        assert!(!d.can_redo());
    }

    #[test]
    fn crop_changes_the_size_of_the_finished_picture() {
        let mut d = doc();
        d.state.crop = Some(Rect::from_min_size(pos2(20.0, 10.0), vec2(50.0, 30.0)));
        let out = d.flatten();
        assert_eq!(out.dimensions(), (50, 30));
    }

    #[test]
    fn crop_outside_the_picture_stays_valid() {
        let mut d = doc();
        d.state.crop = Some(Rect::from_min_size(pos2(500.0, 500.0), vec2(50.0, 30.0)));
        let (x, y, w, h) = d.pixel_crop();
        assert!(x + w <= 200 && y + h <= 100 && w > 0 && h > 0);
        assert!(d.flatten().width() > 0);
    }

    #[test]
    fn hit_test_returns_the_topmost_annotation() {
        let mut d = doc();
        d.state.annotations.push(line((0.0, 50.0), (200.0, 50.0)));
        d.state.annotations.push(line((100.0, 0.0), (100.0, 100.0)));
        assert_eq!(d.hit_test(pos2(100.0, 50.0), 2.0), Some(1));
        assert_eq!(d.hit_test(pos2(10.0, 50.0), 2.0), Some(0));
        assert_eq!(d.hit_test(pos2(10.0, 10.0), 2.0), None);
    }

    #[test]
    fn an_empty_rectangle_is_only_hit_on_its_outline() {
        let annotation = Annotation {
            shape: Shape::Rect(Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 50.0))),
            color: Color32::RED,
            width: 4.0,
        };
        assert!(annotation.hit(pos2(10.0, 30.0), 2.0));
        assert!(!annotation.hit(pos2(60.0, 35.0), 2.0));
    }

    #[test]
    fn moving_and_resizing_keep_the_shape_in_its_new_box() {
        let mut annotation = line((10.0, 10.0), (30.0, 20.0));
        annotation.translate(vec2(5.0, 5.0));
        assert_eq!(
            annotation.shape,
            Shape::Line(pos2(15.0, 15.0), pos2(35.0, 25.0))
        );
        let from = annotation.bounds();
        let to = Rect::from_min_size(pos2(0.0, 0.0), vec2(40.0, 20.0));
        annotation.fit_bounds(from, to);
        assert_eq!(annotation.bounds(), to);
    }
}
