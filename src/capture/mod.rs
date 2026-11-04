//! Taking the actual screenshot. Each desktop system has its own way of doing it.

use egui::Rect;
use image::RgbaImage;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod other;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use other as platform;

#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub title: String,
    pub rect: Rect,
}

/// A frozen picture of the desktop. All areas are in image pixels.
pub struct Captured {
    pub image: RgbaImage,
    pub monitors: Vec<Rect>,
    /// Topmost first. Empty when the system does not list windows.
    pub windows: Vec<WindowInfo>,
}

#[derive(Debug, PartialEq)]
pub enum CaptureError {
    /// The person dismissed the desktop's question; nothing went wrong.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Cancelled,
    /// The desktop won't hand over a picture without permission. On GNOME the question
    /// can only come from the focused app, which this app isn't before it has a window.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Refused,
    Failed(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "The screenshot was cancelled."),
            Self::Refused => write!(
                f,
                "The desktop did not allow Shotcraft to capture the screen.\nThe README explains how to allow it."
            ),
            Self::Failed(reason) => write!(f, "{reason}"),
        }
    }
}

/// Grabs the whole desktop.
pub fn grab_desktop() -> Result<Captured, CaptureError> {
    platform::grab_desktop()
}
