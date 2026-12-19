//! What to capture and how long to wait first: the choices on the start window and in
//! the editor, and how they are handed to the copy of the app that takes the picture.

use egui::Ui;

use crate::icons::Icon;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Method {
    All,
    Display,
    Window,
    #[default]
    Rectangle,
    Freeform,
}

impl Method {
    pub const EVERY: [Self; 5] = [
        Self::All,
        Self::Display,
        Self::Window,
        Self::Rectangle,
        Self::Freeform,
    ];

    /// The name used on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Display => "display",
            Self::Window => "window",
            Self::Rectangle => "rectangle",
            Self::Freeform => "freeform",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::EVERY.into_iter().find(|method| method.name() == name)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Display => "Display",
            Self::Window => "Window",
            Self::Rectangle => "Rectangle",
            Self::Freeform => "Freeform",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::All => Icon::Screens,
            Self::Display => Icon::Screen,
            Self::Window => Icon::Window,
            Self::Rectangle => Icon::Selection,
            Self::Freeform => Icon::Freeform,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::All => "Capture all displays",
            Self::Display => "Capture one display",
            Self::Window => "Capture a window",
            Self::Rectangle => "Capture a rectangle you draw",
            Self::Freeform => "Capture a shape you draw",
        }
    }
}

/// The waiting times on offer, in seconds.
pub const DELAYS: [(u32, &str); 3] = [(0, "No delay"), (3, "3 seconds"), (10, "10 seconds")];
pub const DELAY_HINT: &str = "Time to open a menu or popup before the picture is taken";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Request {
    pub method: Method,
    pub delay: u32,
}

impl Request {
    /// What starts another copy of the app on this request.
    pub fn arguments(self) -> [String; 4] {
        [
            "--capture".to_owned(),
            self.method.name().to_owned(),
            "--delay".to_owned(),
            self.delay.to_string(),
        ]
    }

    /// The capture buttons and the delay for a toolbar. Returns true once one is pressed.
    pub fn toolbar(&mut self, ui: &mut Ui) -> bool {
        let mut pressed = false;
        for method in Method::EVERY {
            let hint = format!("{} in a new window", method.hint());
            if theme::icon_button(ui, method.icon(), false, true, &hint).clicked() {
                self.method = method;
                pressed = true;
            }
        }
        ui.add_space(4.0);
        let shown = DELAYS
            .iter()
            .find(|(seconds, _)| *seconds == self.delay)
            .map_or_else(
                || format!("{} seconds", self.delay),
                |(_, label)| (*label).to_owned(),
            );
        egui::ComboBox::from_id_salt("capture-delay")
            .width(96.0)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (seconds, label) in DELAYS {
                    ui.selectable_value(&mut self.delay, seconds, label);
                }
            })
            .response
            .on_hover_text(DELAY_HINT);
        pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_method_can_be_named_on_the_command_line() {
        for method in Method::EVERY {
            assert_eq!(Method::from_name(method.name()), Some(method));
        }
        assert_eq!(Method::from_name("everything"), None);
    }

    #[test]
    fn a_request_becomes_arguments() {
        let request = Request {
            method: Method::Freeform,
            delay: 10,
        };
        assert_eq!(
            request.arguments(),
            ["--capture", "freeform", "--delay", "10"]
        );
    }
}
