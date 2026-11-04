//! Windows and macOS: every monitor is captured and joined into one picture,
//! the same shape Linux desktops hand back.

use egui::{Rect, pos2, vec2};
use image::{RgbaImage, imageops};
use xcap::{Monitor, Window};

use super::{CaptureError, Captured, WindowInfo};

fn failed(reason: impl std::fmt::Display) -> CaptureError {
    let hint = if cfg!(target_os = "macos") {
        " On a Mac, allow Shotcraft under System Settings, Privacy & Security, Screen Recording."
    } else {
        ""
    };
    CaptureError::Failed(format!("Could not capture the screen: {reason}.{hint}"))
}

struct Screen {
    image: RgbaImage,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

pub fn grab_desktop() -> Result<Captured, CaptureError> {
    let mut screens = Vec::new();
    for monitor in Monitor::all().map_err(failed)? {
        screens.push(Screen {
            image: monitor.capture_image().map_err(failed)?,
            x: monitor.x().map_err(failed)? as f32,
            y: monitor.y().map_err(failed)? as f32,
            width: monitor.width().map_err(failed)? as f32,
            height: monitor.height().map_err(failed)? as f32,
        });
    }
    if screens.is_empty() {
        return Err(failed("no monitor was found"));
    }

    // macOS reports positions in points, while its pictures are in pixels.
    let scale = screens
        .iter()
        .map(|screen| screen.image.width() as f32 / screen.width.max(1.0))
        .fold(1.0, f32::max);
    let left = screens.iter().map(|s| s.x).fold(f32::INFINITY, f32::min);
    let top = screens.iter().map(|s| s.y).fold(f32::INFINITY, f32::min);
    let right = screens
        .iter()
        .map(|s| s.x + s.width)
        .fold(f32::NEG_INFINITY, f32::max);
    let bottom = screens
        .iter()
        .map(|s| s.y + s.height)
        .fold(f32::NEG_INFINITY, f32::max);

    let mut canvas = RgbaImage::from_pixel(
        ((right - left) * scale).ceil() as u32,
        ((bottom - top) * scale).ceil() as u32,
        image::Rgba([0, 0, 0, 255]),
    );
    let mut monitors = Vec::new();
    for screen in &screens {
        let area = Rect::from_min_size(
            pos2((screen.x - left) * scale, (screen.y - top) * scale),
            vec2(screen.width * scale, screen.height * scale),
        );
        monitors.push(area);
        let resized;
        let picture = if screen.image.width() == area.width() as u32 {
            &screen.image
        } else {
            resized = imageops::resize(
                &screen.image,
                area.width() as u32,
                area.height() as u32,
                imageops::FilterType::Triangle,
            );
            &resized
        };
        imageops::replace(&mut canvas, picture, area.min.x as i64, area.min.y as i64);
    }

    let bounds = Rect::from_min_size(
        pos2(0.0, 0.0),
        vec2(canvas.width() as f32, canvas.height() as f32),
    );
    Ok(Captured {
        image: canvas,
        monitors,
        windows: list_windows(left, top, scale, bounds),
    })
}

/// Windows are a convenience: if the list is unavailable, the other modes still work.
fn list_windows(left: f32, top: f32, scale: f32, bounds: Rect) -> Vec<WindowInfo> {
    let Ok(windows) = Window::all() else {
        return Vec::new();
    };
    let mut listed: Vec<(i32, WindowInfo)> = windows
        .into_iter()
        .filter_map(|window| {
            if window.is_minimized().unwrap_or(true) {
                return None;
            }
            let rect = Rect::from_min_size(
                pos2(
                    (window.x().ok()? as f32 - left) * scale,
                    (window.y().ok()? as f32 - top) * scale,
                ),
                vec2(
                    window.width().ok()? as f32 * scale,
                    window.height().ok()? as f32 * scale,
                ),
            )
            .intersect(bounds);
            let title = window.title().unwrap_or_default();
            (rect.width() >= 8.0 && rect.height() >= 8.0 && !title.is_empty())
                .then_some((window.z().unwrap_or(0), WindowInfo { title, rect }))
        })
        .collect();
    listed.sort_by_key(|(z, _)| std::cmp::Reverse(*z));
    listed.into_iter().map(|(_, info)| info).collect()
}

pub fn grab_with_system_picker() -> Result<Captured, CaptureError> {
    Err(CaptureError::Failed(
        "This system has no screenshot picker of its own.".into(),
    ))
}

pub fn has_system_picker() -> bool {
    false
}
