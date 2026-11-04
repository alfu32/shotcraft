//! A made-up desktop picture for tests and trying the app, so that running
//! `--screenshot` never takes a picture of the person's real screen.

use egui::{Color32, Rect, pos2, vec2};
use image::{Rgba, RgbaImage};

use crate::capture::{Captured, WindowInfo};
use crate::doc::{Annotation, Shape};

fn fill(image: &mut RgbaImage, rect: Rect, color: [u8; 3]) {
    for y in rect.min.y as u32..(rect.max.y as u32).min(image.height()) {
        for x in rect.min.x as u32..(rect.max.x as u32).min(image.width()) {
            image.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
        }
    }
}

fn fake_window(image: &mut RgbaImage, rect: Rect, bar: [u8; 3], body: [u8; 3], ink: [u8; 3]) {
    fill(image, rect.expand(1.0), [20, 20, 28]);
    fill(image, rect, body);
    fill(
        image,
        Rect::from_min_size(rect.min, vec2(rect.width(), 34.0)),
        bar,
    );
    let mut y = rect.min.y + 58.0;
    let mut row = 0;
    while y + 10.0 < rect.max.y - 16.0 {
        let share = [0.92, 0.74, 0.86, 0.55, 0.8, 0.35][row % 6];
        fill(
            image,
            Rect::from_min_size(
                pos2(rect.min.x + 22.0, y),
                vec2((rect.width() - 44.0) * share, 9.0),
            ),
            ink,
        );
        y += 26.0;
        row += 1;
    }
}

pub fn desktop(width: u32, height: u32) -> Captured {
    let mut image = RgbaImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let t = y as f32 / height as f32;
        let s = x as f32 / width as f32;
        *pixel = Rgba([
            (58.0 + 90.0 * t + 36.0 * s) as u8,
            (42.0 + 40.0 * t) as u8,
            (108.0 + 60.0 * s - 30.0 * t) as u8,
            255,
        ]);
    }
    let (w, h) = (width as f32, height as f32);
    fill(
        &mut image,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 28.0)),
        [24, 24, 28],
    );
    let back = Rect::from_min_size(pos2(w * 0.05, h * 0.09), vec2(w * 0.46, h * 0.58));
    let front = Rect::from_min_size(pos2(w * 0.40, h * 0.22), vec2(w * 0.52, h * 0.62));
    fake_window(
        &mut image,
        back,
        [52, 52, 60],
        [36, 36, 42],
        [120, 120, 134],
    );
    fake_window(
        &mut image,
        front,
        [226, 226, 230],
        [250, 250, 250],
        [90, 94, 104],
    );
    Captured {
        image,
        monitors: vec![Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))],
        windows: vec![
            WindowInfo {
                title: "Sample document".into(),
                rect: front,
            },
            WindowInfo {
                title: "Sample terminal".into(),
                rect: back,
            },
        ],
    }
}

/// One of each annotation, for trying the editor.
pub fn annotations(width: f32, height: f32) -> Vec<Annotation> {
    let at = |x: f32, y: f32| pos2(width * x, height * y);
    let red = Color32::from_rgb(0xe0, 0x1b, 0x24);
    let yellow = Color32::from_rgb(0xf8, 0xe4, 0x5c);
    let blue = Color32::from_rgb(0x35, 0x84, 0xe4);
    let wave: Vec<_> = (0..40)
        .map(|i| {
            let t = i as f32 / 39.0;
            at(
                0.10 + t * 0.26,
                0.74 + (t * std::f32::consts::TAU * 2.0).sin() * 0.022,
            )
        })
        .collect();
    vec![
        Annotation {
            shape: Shape::Highlight(vec![at(0.46, 0.355), at(0.80, 0.355)]),
            color: yellow,
            width: 7.0,
        },
        Annotation {
            shape: Shape::Rect(Rect::from_two_pos(at(0.44, 0.42), at(0.70, 0.54))),
            color: red,
            width: 5.0,
        },
        Annotation {
            shape: Shape::Arrow(at(0.26, 0.50), at(0.43, 0.48)),
            color: red,
            width: 6.0,
        },
        Annotation {
            shape: Shape::Ellipse(Rect::from_two_pos(at(0.74, 0.40), at(0.89, 0.56))),
            color: blue,
            width: 5.0,
        },
        Annotation {
            shape: Shape::Pen(wave),
            color: blue,
            width: 5.0,
        },
        Annotation {
            shape: Shape::Redact(Rect::from_two_pos(at(0.45, 0.62), at(0.72, 0.72))),
            color: red,
            width: 5.0,
        },
        Annotation {
            shape: Shape::Text {
                pos: at(0.08, 0.14),
                text: "Look here first".into(),
                size: 30.0,
            },
            color: Color32::WHITE,
            width: 5.0,
        },
        Annotation {
            shape: Shape::Note {
                rect: Rect::from_min_size(at(0.70, 0.04), vec2(250.0, 118.0)),
                text: "Sticky note:\nask about this number on Monday".into(),
                size: 18.0,
            },
            color: yellow,
            width: 5.0,
        },
    ]
}
