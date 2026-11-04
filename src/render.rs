//! Draws annotations onto pixels. The editor preview and the saved picture
//! both come from here, so what you see is what gets saved.

use ab_glyph::{Font, FontRef, GlyphId, OutlineCurve, ScaleFont};
use egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use image::RgbaImage;
use std::sync::OnceLock;
use tiny_skia::{
    BlendMode, Color, FillRule, IntSize, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    Stroke, Transform,
};

use crate::doc::{Annotation, Shape};

pub const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");

/// Space between a sticky note's edge and its text.
pub const NOTE_PADDING: f32 = 14.0;
pub const NOTE_INK: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);

fn font() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef<'static>> = OnceLock::new();
    FONT.get_or_init(|| FontRef::try_from_slice(FONT_BYTES).expect("bundled font is valid"))
}

fn sk_color(color: Color32) -> Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color::from_rgba8(r, g, b, a)
}

fn paint_of(color: Color32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(sk_color(color));
    paint.anti_alias = true;
    paint
}

fn stroke_of(width: f32) -> Stroke {
    Stroke {
        width: width.max(0.5),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// Copies an image into a pixmap, which stores premultiplied colour.
pub fn image_to_pixmap(image: &RgbaImage) -> Pixmap {
    let mut data = image.as_raw().clone();
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        if alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * alpha + 127) / 255) as u8;
            }
        }
    }
    let size = IntSize::from_wh(image.width().max(1), image.height().max(1)).expect("non-empty");
    Pixmap::from_vec(data, size).expect("buffer matches its size")
}

pub fn pixmap_to_image(pixmap: &Pixmap) -> RgbaImage {
    let mut out = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        out.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    RgbaImage::from_raw(pixmap.width(), pixmap.height(), out).expect("buffer matches its size")
}

/// The base picture with every annotation drawn on top, in order.
pub fn composite(base: &RgbaImage, annotations: &[Annotation]) -> Pixmap {
    let mut pixmap = image_to_pixmap(base);
    for annotation in annotations {
        draw(&mut pixmap, annotation);
    }
    pixmap
}

pub fn draw(pixmap: &mut Pixmap, annotation: &Annotation) {
    let color = annotation.color;
    let width = annotation.width;
    match &annotation.shape {
        Shape::Pen(points) => draw_stroke(pixmap, points, color, width, BlendMode::SourceOver),
        Shape::Highlight(points) => {
            // Multiplying keeps text readable, like real marker ink. The thin wash on
            // top keeps the mark visible on dark backgrounds, where multiplying alone
            // would leave nothing to see.
            draw_stroke(pixmap, points, color, width * 4.0, BlendMode::Multiply);
            let [r, g, b, _] = color.to_srgba_unmultiplied();
            let wash = Color32::from_rgba_unmultiplied(r, g, b, 56);
            draw_stroke(pixmap, points, wash, width * 4.0, BlendMode::SourceOver);
        }
        Shape::Line(a, b) => draw_stroke(pixmap, &[*a, *b], color, width, BlendMode::SourceOver),
        Shape::Arrow(a, b) => draw_arrow(pixmap, *a, *b, color, width),
        Shape::Rect(rect) => {
            if let Some(shape) = sk_rect(*rect) {
                let path = PathBuilder::from_rect(shape);
                let mut stroke = stroke_of(width);
                stroke.line_join = LineJoin::Miter;
                pixmap.stroke_path(
                    &path,
                    &paint_of(color),
                    &stroke,
                    Transform::identity(),
                    None,
                );
            }
        }
        Shape::Ellipse(rect) => {
            if let Some(path) = sk_rect(*rect).and_then(PathBuilder::from_oval) {
                pixmap.stroke_path(
                    &path,
                    &paint_of(color),
                    &stroke_of(width),
                    Transform::identity(),
                    None,
                );
            }
        }
        Shape::Text { pos, text, size } => draw_text(pixmap, *pos, text, *size, color, None),
        Shape::Note { rect, text, size } => draw_note(pixmap, *rect, text, *size, color),
        Shape::Redact(rect) => pixelate(pixmap, *rect),
    }
}

fn sk_rect(rect: Rect) -> Option<tiny_skia::Rect> {
    tiny_skia::Rect::from_ltrb(rect.min.x, rect.min.y, rect.max.x, rect.max.y)
}

/// A smooth line through the points, used for pen and highlighter strokes.
fn stroke_path(points: &[Pos2]) -> Option<Path> {
    let mut builder = PathBuilder::new();
    let first = points.first()?;
    builder.move_to(first.x, first.y);
    match points {
        [only] => builder.line_to(only.x + 0.01, only.y),
        [_, second] => builder.line_to(second.x, second.y),
        _ => {
            for pair in points[1..].windows(2) {
                let middle = pair[0] + (pair[1] - pair[0]) / 2.0;
                builder.quad_to(pair[0].x, pair[0].y, middle.x, middle.y);
            }
            let last = points[points.len() - 1];
            builder.line_to(last.x, last.y);
        }
    }
    builder.finish()
}

fn draw_stroke(pixmap: &mut Pixmap, points: &[Pos2], color: Color32, width: f32, blend: BlendMode) {
    if let Some(path) = stroke_path(points) {
        let mut paint = paint_of(color);
        paint.blend_mode = blend;
        pixmap.stroke_path(
            &path,
            &paint,
            &stroke_of(width),
            Transform::identity(),
            None,
        );
    }
}

/// Where the arrow's shaft ends and the two back corners of its head.
pub fn arrow_head(a: Pos2, b: Pos2, width: f32) -> (Pos2, Pos2, Pos2) {
    let length = a.distance(b).max(0.001);
    let direction: Vec2 = (b - a) / length;
    let normal = vec2(-direction.y, direction.x);
    let head = (width * 4.0).max(12.0).min(length);
    let base = b - direction * head;
    (base, base + normal * head * 0.5, base - normal * head * 0.5)
}

fn draw_arrow(pixmap: &mut Pixmap, a: Pos2, b: Pos2, color: Color32, width: f32) {
    let (base, left, right) = arrow_head(a, b, width);
    draw_stroke(pixmap, &[a, base], color, width, BlendMode::SourceOver);
    let mut builder = PathBuilder::new();
    builder.move_to(b.x, b.y);
    builder.line_to(left.x, left.y);
    builder.line_to(right.x, right.y);
    builder.close();
    if let Some(path) = builder.finish() {
        pixmap.fill_path(
            &path,
            &paint_of(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// One positioned glyph, with its baseline position relative to the text's top-left corner.
struct Placed {
    id: GlyphId,
    pos: Pos2,
}

/// Lays out text with line breaks, wrapping at spaces when `max_width` is given.
fn layout(text: &str, size: f32, max_width: Option<f32>) -> (Vec<Placed>, Vec2) {
    let scaled = font().as_scaled(size);
    let line_height = scaled.height() + scaled.line_gap();
    let mut placed = Vec::new();
    let mut y = scaled.ascent();
    let mut widest = 0.0f32;
    let mut lines = 0;

    let advance_of = |word: &str| -> f32 {
        word.chars()
            .map(|c| scaled.h_advance(font().glyph_id(c)))
            .sum()
    };

    for paragraph in text.split('\n') {
        lines += 1;
        let mut x = 0.0f32;
        let mut previous: Option<GlyphId> = None;
        let mut pieces = paragraph.split_inclusive(' ').peekable();
        if pieces.peek().is_none() {
            y += line_height;
            continue;
        }
        for piece in pieces {
            if let Some(limit) = max_width {
                let trimmed = advance_of(piece.trim_end());
                if x > 0.0 && x + trimmed > limit {
                    widest = widest.max(x);
                    x = 0.0;
                    y += line_height;
                    lines += 1;
                    previous = None;
                }
            }
            for c in piece.chars() {
                let id = font().glyph_id(c);
                if let Some(before) = previous {
                    x += scaled.kern(before, id);
                }
                if let Some(limit) = max_width
                    && x > 0.0
                    && x + scaled.h_advance(id) > limit
                {
                    widest = widest.max(x);
                    x = 0.0;
                    y += line_height;
                    lines += 1;
                }
                placed.push(Placed {
                    id,
                    pos: pos2(x, y),
                });
                x += scaled.h_advance(id);
                previous = Some(id);
            }
        }
        widest = widest.max(x);
        y += line_height;
    }
    (placed, vec2(widest, lines.max(1) as f32 * line_height))
}

pub fn measure_text(text: &str, size: f32, max_width: Option<f32>) -> Vec2 {
    layout(text, size, max_width).1
}

fn draw_text(
    pixmap: &mut Pixmap,
    pos: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    max_width: Option<f32>,
) {
    let (placed, _) = layout(text, size, max_width);
    let scale = font().as_scaled(size).scale_factor();
    let mut builder = PathBuilder::new();
    for glyph in placed {
        let Some(outline) = font().outline(glyph.id) else {
            continue;
        };
        let origin = pos + glyph.pos.to_vec2();
        let map = |p: ab_glyph::Point| {
            (
                origin.x + p.x * scale.horizontal,
                origin.y - p.y * scale.vertical,
            )
        };
        let mut last: Option<ab_glyph::Point> = None;
        for curve in outline.curves {
            let start = match curve {
                OutlineCurve::Line(a, _)
                | OutlineCurve::Quad(a, _, _)
                | OutlineCurve::Cubic(a, _, _, _) => a,
            };
            if last != Some(start) {
                if last.is_some() {
                    builder.close();
                }
                let (x, y) = map(start);
                builder.move_to(x, y);
            }
            match curve {
                OutlineCurve::Line(_, b) => {
                    let (x, y) = map(b);
                    builder.line_to(x, y);
                    last = Some(b);
                }
                OutlineCurve::Quad(_, c, b) => {
                    let (cx, cy) = map(c);
                    let (x, y) = map(b);
                    builder.quad_to(cx, cy, x, y);
                    last = Some(b);
                }
                OutlineCurve::Cubic(_, c1, c2, b) => {
                    let (ax, ay) = map(c1);
                    let (bx, by) = map(c2);
                    let (x, y) = map(b);
                    builder.cubic_to(ax, ay, bx, by, x, y);
                    last = Some(b);
                }
            }
        }
        if last.is_some() {
            builder.close();
        }
    }
    if let Some(path) = builder.finish() {
        pixmap.fill_path(
            &path,
            &paint_of(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn rounded_rect(rect: Rect, radius: f32) -> Option<Path> {
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let (l, t, r, b) = (rect.min.x, rect.min.y, rect.max.x, rect.max.y);
    let mut builder = PathBuilder::new();
    builder.move_to(l + radius, t);
    builder.line_to(r - radius, t);
    builder.quad_to(r, t, r, t + radius);
    builder.line_to(r, b - radius);
    builder.quad_to(r, b, r - radius, b);
    builder.line_to(l + radius, b);
    builder.quad_to(l, b, l, b - radius);
    builder.line_to(l, t + radius);
    builder.quad_to(l, t, l + radius, t);
    builder.close();
    builder.finish()
}

/// A note's paper colour: the chosen colour softened so dark text stays readable.
pub fn note_paper(color: Color32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let soften = |channel: u8| (channel as f32 * 0.55 + 255.0 * 0.45) as u8;
    Color32::from_rgb(soften(r), soften(g), soften(b))
}

/// The height a note needs so that all of its text fits.
pub fn note_height(text: &str, size: f32, width: f32) -> f32 {
    measure_text(text, size, Some(note_text_width(width))).y + NOTE_PADDING * 2.0
}

pub fn note_text_width(width: f32) -> f32 {
    (width - NOTE_PADDING * 2.0).max(10.0)
}

fn draw_note(pixmap: &mut Pixmap, rect: Rect, text: &str, size: f32, color: Color32) {
    for (grow, alpha) in [(6.0, 18u8), (3.0, 30), (1.0, 42)] {
        if let Some(shadow) = rounded_rect(rect.translate(vec2(0.0, 3.0)).expand(grow), 10.0) {
            pixmap.fill_path(
                &shadow,
                &paint_of(Color32::from_black_alpha(alpha)),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    if let Some(paper) = rounded_rect(rect, 8.0) {
        pixmap.fill_path(
            &paper,
            &paint_of(note_paper(color)),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    draw_text(
        pixmap,
        rect.min + vec2(NOTE_PADDING, NOTE_PADDING),
        text,
        size,
        NOTE_INK,
        Some(note_text_width(rect.width())),
    );
}

/// Replaces an area with large flat blocks, hiding what is underneath.
fn pixelate(pixmap: &mut Pixmap, rect: Rect) {
    let (width, height) = (pixmap.width() as i64, pixmap.height() as i64);
    let left = (rect.min.x.floor() as i64).clamp(0, width);
    let right = (rect.max.x.ceil() as i64).clamp(0, width);
    let top = (rect.min.y.floor() as i64).clamp(0, height);
    let bottom = (rect.max.y.ceil() as i64).clamp(0, height);
    if left >= right || top >= bottom {
        return;
    }
    let block = ((bottom - top) / 6).clamp(14, 40);
    let data = pixmap.data_mut();
    let mut y = top;
    while y < bottom {
        let y_end = (y + block).min(bottom);
        let mut x = left;
        while x < right {
            let x_end = (x + block).min(right);
            let mut sum = [0u64; 4];
            let count = ((y_end - y) * (x_end - x)) as u64;
            for row in y..y_end {
                for column in x..x_end {
                    let index = ((row * width + column) * 4) as usize;
                    for (total, value) in sum.iter_mut().zip(&data[index..index + 4]) {
                        *total += *value as u64;
                    }
                }
            }
            let average = sum.map(|total| (total / count) as u8);
            for row in y..y_end {
                for column in x..x_end {
                    let index = ((row * width + column) * 4) as usize;
                    data[index..index + 4].copy_from_slice(&average);
                }
            }
            x = x_end;
        }
        y = y_end;
    }
}

/// Outline of the classic mouse pointer, with its tip at (0, 0) and a height of about 22.
pub const POINTER_OUTLINE: [(f32, f32); 7] = [
    (0.0, 0.0),
    (0.0, 17.0),
    (4.0, 13.5),
    (7.0, 20.5),
    (10.0, 19.0),
    (7.0, 12.5),
    (12.0, 12.5),
];

/// Burns a mouse pointer into a picture, for the "show pointer" option.
pub fn draw_pointer(image: &mut RgbaImage, at: Pos2, scale: f32) {
    let mut pixmap = image_to_pixmap(image);
    let mut builder = PathBuilder::new();
    for (index, (x, y)) in POINTER_OUTLINE.iter().enumerate() {
        let (px, py) = (at.x + x * scale, at.y + y * scale);
        if index == 0 {
            builder.move_to(px, py);
        } else {
            builder.line_to(px, py);
        }
    }
    builder.close();
    if let Some(path) = builder.finish() {
        pixmap.fill_path(
            &path,
            &paint_of(Color32::WHITE),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        pixmap.stroke_path(
            &path,
            &paint_of(Color32::BLACK),
            &stroke_of(1.2 * scale),
            Transform::identity(),
            None,
        );
    }
    *image = pixmap_to_image(&pixmap);
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn white(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]))
    }

    fn annotation(shape: Shape, color: Color32, width: f32) -> Annotation {
        Annotation {
            shape,
            color,
            width,
        }
    }

    fn changed_pixels(a: &RgbaImage, b: &RgbaImage) -> usize {
        a.pixels().zip(b.pixels()).filter(|(x, y)| x != y).count()
    }

    fn render(shape: Shape, color: Color32) -> RgbaImage {
        pixmap_to_image(&composite(
            &white(300, 200),
            &[annotation(shape, color, 6.0)],
        ))
    }

    #[test]
    fn every_annotation_type_changes_the_picture() {
        let base = {
            let mut image = white(300, 200);
            for (x, y, pixel) in image.enumerate_pixels_mut() {
                let shade = if (x / 3 + y / 3) % 2 == 0 { 0 } else { 255 };
                *pixel = Rgba([shade, shade, shade, 255]);
            }
            image
        };
        let area = Rect::from_min_size(pos2(40.0, 40.0), vec2(120.0, 80.0));
        for shape in [
            Shape::Pen(vec![pos2(10.0, 10.0), pos2(50.0, 40.0), pos2(90.0, 20.0)]),
            Shape::Highlight(vec![pos2(10.0, 100.0), pos2(200.0, 100.0)]),
            Shape::Line(pos2(5.0, 5.0), pos2(200.0, 150.0)),
            Shape::Arrow(pos2(5.0, 150.0), pos2(200.0, 20.0)),
            Shape::Rect(area),
            Shape::Ellipse(area),
            Shape::Text {
                pos: pos2(20.0, 20.0),
                text: "Hello".into(),
                size: 28.0,
            },
            Shape::Note {
                rect: area,
                text: "Remember".into(),
                size: 18.0,
            },
            Shape::Redact(area),
        ] {
            let out = pixmap_to_image(&composite(
                &base,
                &[annotation(shape.clone(), Color32::RED, 6.0)],
            ));
            assert!(changed_pixels(&base, &out) > 50, "{shape:?} drew nothing");
        }
    }

    #[test]
    fn redacting_replaces_every_pixel_in_flat_blocks() {
        let mut base = white(64, 64);
        for (x, _, pixel) in base.enumerate_pixels_mut() {
            *pixel = if x % 2 == 0 {
                Rgba([0, 0, 0, 255])
            } else {
                Rgba([255, 255, 255, 255])
            };
        }
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(64.0, 64.0));
        let out = pixmap_to_image(&composite(
            &base,
            &[annotation(Shape::Redact(area), Color32::RED, 1.0)],
        ));
        for pixel in out.pixels() {
            assert!((100..=155).contains(&pixel[0]), "stripes must be gone");
        }
    }

    #[test]
    fn the_highlighter_keeps_dark_text_readable() {
        let mut base = white(100, 40);
        for x in 0..100 {
            base.put_pixel(x, 20, Rgba([0, 0, 0, 255]));
        }
        let out = pixmap_to_image(&composite(
            &base,
            &[annotation(
                Shape::Highlight(vec![pos2(0.0, 20.0), pos2(100.0, 20.0)]),
                Color32::from_rgb(255, 225, 0),
                6.0,
            )],
        ));
        let ink = out.get_pixel(50, 20);
        assert!(ink[0] < 90, "ink stays dark: {ink:?}");
        let paper = out.get_pixel(50, 15);
        assert!(
            paper[0] > 240 && paper[2] < 40,
            "paper turns yellow: {paper:?}"
        );
    }

    #[test]
    fn the_highlighter_shows_up_on_dark_backgrounds() {
        let base = RgbaImage::from_pixel(100, 40, Rgba([10, 10, 10, 255]));
        let out = pixmap_to_image(&composite(
            &base,
            &[annotation(
                Shape::Highlight(vec![pos2(0.0, 20.0), pos2(100.0, 20.0)]),
                Color32::from_rgb(255, 225, 0),
                6.0,
            )],
        ));
        assert!(out.get_pixel(50, 20)[0] > 45, "{:?}", out.get_pixel(50, 20));
    }

    #[test]
    fn text_uses_the_chosen_colour() {
        let out = render(
            Shape::Text {
                pos: pos2(10.0, 10.0),
                text: "HHH".into(),
                size: 60.0,
            },
            Color32::from_rgb(0, 0, 255),
        );
        assert!(out.pixels().any(|p| p.0 == [0, 0, 255, 255]));
    }

    #[test]
    fn long_notes_wrap_inside_their_width() {
        let text = "a fairly long sentence that certainly needs several lines";
        let size = measure_text(text, 20.0, Some(150.0));
        assert!(size.x <= 150.0, "{size:?}");
        assert!(size.y > measure_text("one line", 20.0, Some(150.0)).y * 2.0);
    }

    #[test]
    fn a_word_wider_than_the_note_is_split() {
        let size = measure_text(&"w".repeat(60), 20.0, Some(120.0));
        assert!(size.x <= 120.0, "{size:?}");
    }

    #[test]
    fn line_breaks_and_empty_lines_count() {
        let one = measure_text("a", 20.0, None).y;
        assert!((measure_text("a\n\nb", 20.0, None).y - one * 3.0).abs() < 0.01);
    }

    #[test]
    fn accented_letters_have_glyphs_in_the_bundled_font() {
        for c in "ășțîâéüñЖΩ".chars() {
            assert_ne!(font().glyph_id(c).0, 0, "{c} is missing");
        }
    }

    #[test]
    fn transparent_pictures_survive_the_round_trip() {
        let base = RgbaImage::from_pixel(4, 4, Rgba([200, 100, 50, 128]));
        let out = pixmap_to_image(&image_to_pixmap(&base));
        let pixel = out.get_pixel(1, 1);
        assert_eq!(pixel[3], 128);
        assert!((pixel[0] as i32 - 200).abs() <= 2);
    }

    #[test]
    fn annotations_outside_the_picture_do_not_panic() {
        let far = Rect::from_min_size(pos2(5000.0, 5000.0), vec2(50.0, 50.0));
        for shape in [
            Shape::Redact(far),
            Shape::Rect(far),
            Shape::Ellipse(far),
            Shape::Note {
                rect: far,
                text: "x".into(),
                size: 12.0,
            },
        ] {
            render(shape, Color32::RED);
        }
    }

    #[test]
    fn the_pointer_is_drawn_at_the_requested_place() {
        let mut image = white(100, 100);
        draw_pointer(&mut image, pos2(20.0, 20.0), 2.0);
        assert!(image.get_pixel(20, 22)[0] < 200, "pointer edge is dark");
        assert_eq!(image.get_pixel(90, 90)[0], 255);
    }
}
