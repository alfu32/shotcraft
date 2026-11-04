//! Draws the app icon: a rounded blue square with a white viewfinder and a pen stroke.
//! Regenerate with: cargo run --example make_icon

use std::path::Path;
use tiny_skia::{FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

fn rounded_square(size: f32, inset: f32, radius: f32) -> tiny_skia::Path {
    let (a, b) = (inset, size - inset);
    let mut path = PathBuilder::new();
    path.move_to(a + radius, a);
    path.line_to(b - radius, a);
    path.quad_to(b, a, b, a + radius);
    path.line_to(b, b - radius);
    path.quad_to(b, b, b - radius, b);
    path.line_to(a + radius, b);
    path.quad_to(a, b, a, b - radius);
    path.line_to(a, a + radius);
    path.quad_to(a, a, a + radius, a);
    path.close();
    path.finish().expect("valid path")
}

fn draw(size: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(size, size).expect("valid size");
    let s = size as f32;
    let unit = s / 256.0;

    let paint = Paint {
        anti_alias: true,
        shader: tiny_skia::LinearGradient::new(
            tiny_skia::Point::from_xy(0.0, 0.0),
            tiny_skia::Point::from_xy(0.0, s),
            vec![
                tiny_skia::GradientStop::new(
                    0.0,
                    tiny_skia::Color::from_rgba8(0x4a, 0x96, 0xf0, 255),
                ),
                tiny_skia::GradientStop::new(
                    1.0,
                    tiny_skia::Color::from_rgba8(0x1c, 0x64, 0xc4, 255),
                ),
            ],
            tiny_skia::SpreadMode::Pad,
            Transform::identity(),
        )
        .expect("valid gradient"),
        ..Paint::default()
    };
    pixmap.fill_path(
        &rounded_square(s, 10.0 * unit, 48.0 * unit),
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let mut white = Paint::default();
    white.set_color_rgba8(255, 255, 255, 255);
    white.anti_alias = true;
    let corners = Stroke {
        width: 15.0 * unit,
        line_cap: LineCap::Round,
        ..Stroke::default()
    };
    for ((x0, y0), (x1, y1), (x2, y2)) in [
        ((56.0, 92.0), (56.0, 56.0), (92.0, 56.0)),
        ((164.0, 56.0), (200.0, 56.0), (200.0, 92.0)),
        ((200.0, 164.0), (200.0, 200.0), (164.0, 200.0)),
        ((92.0, 200.0), (56.0, 200.0), (56.0, 164.0)),
    ] {
        let mut path = PathBuilder::new();
        path.move_to(x0 * unit, y0 * unit);
        path.line_to(x1 * unit, y1 * unit);
        path.line_to(x2 * unit, y2 * unit);
        pixmap.stroke_path(
            &path.finish().expect("valid path"),
            &white,
            &corners,
            Transform::identity(),
            None,
        );
    }

    let mut yellow = Paint::default();
    yellow.set_color_rgba8(0xf8, 0xe4, 0x5c, 255);
    yellow.anti_alias = true;
    let mut squiggle = PathBuilder::new();
    squiggle.move_to(88.0 * unit, 150.0 * unit);
    squiggle.cubic_to(
        108.0 * unit,
        92.0 * unit,
        124.0 * unit,
        92.0 * unit,
        128.0 * unit,
        128.0 * unit,
    );
    squiggle.cubic_to(
        132.0 * unit,
        164.0 * unit,
        148.0 * unit,
        164.0 * unit,
        168.0 * unit,
        106.0 * unit,
    );
    pixmap.stroke_path(
        &squiggle.finish().expect("valid path"),
        &yellow,
        &Stroke {
            width: 13.0 * unit,
            line_cap: LineCap::Round,
            ..Stroke::default()
        },
        Transform::identity(),
        None,
    );
    pixmap
}

fn png_bytes(size: u32) -> Vec<u8> {
    draw(size).encode_png().expect("encodes")
}

/// One small icon in the classic uncompressed form, which every Windows tool accepts.
fn dib_bytes(size: u32) -> Vec<u8> {
    let pixmap = draw(size);
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&(size * 2).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for y in (0..size).rev() {
        for x in 0..size {
            let pixel = pixmap.pixel(x, y).expect("inside").demultiply();
            out.extend_from_slice(&[pixel.blue(), pixel.green(), pixel.red(), pixel.alpha()]);
        }
    }
    // The transparency mask is unused at 32 bits but must still be present.
    let mask_row = size.div_ceil(32) * 4;
    out.resize(out.len() + (mask_row * size) as usize, 0);
    out
}

/// A Windows icon file: a small header, then one picture per size.
fn ico_bytes(sizes: &[u32]) -> Vec<u8> {
    let pictures: Vec<Vec<u8>> = sizes
        .iter()
        .map(|size| {
            if *size >= 256 {
                png_bytes(*size)
            } else {
                dib_bytes(*size)
            }
        })
        .collect();
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (size, picture) in sizes.iter().zip(&pictures) {
        let edge = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[edge, edge, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(picture.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += picture.len() as u32;
    }
    for picture in &pictures {
        out.extend_from_slice(picture);
    }
    out
}

fn main() {
    let packaging = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging");
    std::fs::create_dir_all(packaging.join("windows")).expect("folder");
    std::fs::write(packaging.join("shotcraft.png"), png_bytes(512)).expect("png");
    std::fs::write(
        packaging.join("windows/shotcraft.ico"),
        ico_bytes(&[16, 24, 32, 48, 64, 128, 256]),
    )
    .expect("ico");
}
