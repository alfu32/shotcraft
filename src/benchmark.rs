//! `shotcraft --benchmark TIER`: times the drawing work on a made-up picture and prints
//! the result for the stress-test workflow. It opens no window and writes no file.

use egui::{Color32, Rect, pos2, vec2};
use image::RgbaImage;
use std::time::Instant;

use crate::doc::{Annotation, Document, Shape};
use crate::{demo, render};

/// Picture width, height and number of marks for each tier.
const TIERS: [(&str, u32, u32, usize); 4] = [
    ("small", 1280, 720, 10),
    ("medium", 1920, 1080, 100),
    ("high", 3840, 2160, 500),
    ("heavy", 7680, 4320, 2000),
];

/// Repeatable marks of every kind, spread across the picture.
fn marks(width: u32, height: u32, count: usize) -> Vec<Annotation> {
    let palette = [Color32::RED, Color32::BLUE, Color32::YELLOW, Color32::GREEN];
    let mut seed = 0x2545_f491u32;
    let mut next = move |limit: f32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 * limit
    };
    (0..count)
        .map(|index| {
            let (w, h) = (width as f32, height as f32);
            let at = pos2(next(w), next(h));
            let area = Rect::from_min_size(at, vec2(40.0 + next(200.0), 30.0 + next(150.0)));
            let stroke: Vec<_> = (0..24)
                .map(|step| at + vec2(step as f32 * 8.0, next(40.0)))
                .collect();
            let shape = match index % 9 {
                0 => Shape::Pen(stroke),
                1 => Shape::Highlight(stroke),
                2 => Shape::Line(area.min, area.max),
                3 => Shape::Arrow(area.min, area.max),
                4 => Shape::Rect(area),
                5 => Shape::Ellipse(area),
                6 => Shape::Text {
                    pos: at,
                    text: "Measured text".into(),
                    size: 24.0,
                },
                7 => Shape::Note {
                    rect: area,
                    text: "A sticky note that needs wrapping".into(),
                    size: 16.0,
                },
                _ => Shape::Redact(area),
            };
            Annotation {
                shape,
                color: palette[index % palette.len()],
                width: 5.0,
            }
        })
        .collect()
}

fn timed<T>(work: impl FnOnce() -> T) -> (T, f64) {
    let started = Instant::now();
    let result = work();
    (result, started.elapsed().as_secs_f64() * 1000.0)
}

/// Runs one tier and returns its measurements as a line of JSON.
pub fn run(tier: &str) -> Result<String, String> {
    let (name, width, height, count) = TIERS
        .iter()
        .find(|(name, ..)| *name == tier)
        .copied()
        .ok_or_else(|| format!("Unknown benchmark tier: {tier}"))?;
    let picture: RgbaImage = demo::desktop(width, height).image;
    let annotations = marks(width, height, count);

    let (committed, redraw) = timed(|| render::composite(&picture, &annotations));

    let stroke = Annotation {
        shape: Shape::Pen(
            (0..200)
                .map(|step| pos2(step as f32 * 4.0, 50.0 + (step % 40) as f32))
                .collect(),
        ),
        color: Color32::RED,
        width: 5.0,
    };
    let (_, live_stroke) = timed(|| {
        let mut live = committed.clone();
        render::draw(&mut live, &stroke);
        live
    });

    let mut document = Document::new(picture);
    document.state.annotations = annotations;
    let (finished, flatten) = timed(|| document.flatten());

    let (encoded, encode_png) = timed(|| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        finished
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map(|()| bytes.into_inner())
    });
    let encoded = encoded.map_err(|error| error.to_string())?;
    if encoded.is_empty() {
        return Err("The PNG came out empty.".into());
    }

    Ok(format!(
        "{{\"tier\":\"{name}\",\"width\":{width},\"height\":{height},\"marks\":{count},\"timings\":{{\"redraw\":{redraw:.3},\"live_stroke\":{live_stroke:.3},\"flatten\":{flatten:.3},\"encode_png\":{encode_png:.3}}}}}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_are_repeatable_and_cover_every_kind() {
        let first = marks(800, 600, 18);
        assert_eq!(first, marks(800, 600, 18));
        assert!(
            first
                .iter()
                .any(|mark| matches!(mark.shape, Shape::Redact(_)))
        );
        assert!(
            first
                .iter()
                .any(|mark| matches!(mark.shape, Shape::Note { .. }))
        );
    }

    #[test]
    fn a_run_reports_every_operation_for_its_tier() {
        let report = run("small").unwrap();
        for key in [
            "redraw",
            "live_stroke",
            "flatten",
            "encode_png",
            "\"marks\":10",
        ] {
            assert!(report.contains(key), "{report}");
        }
    }

    #[test]
    fn an_unknown_tier_is_refused() {
        assert!(run("gigantic").is_err());
    }
}
