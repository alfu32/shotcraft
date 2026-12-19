//! The window Shotcraft starts with: choose what to capture and how long to wait.

use egui::{
    Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Key, Layout, Margin, Modifiers,
    Rect, RichText, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, vec2,
};
use std::path::PathBuf;

use crate::method::{DELAY_HINT, DELAYS, Method, Request};
use crate::support::Support;
use crate::{icons, theme, titlebar};

pub const SIZE: Vec2 = vec2(640.0, 320.0);

pub enum HomeAction {
    Capture(Request),
    Open(PathBuf),
}

pub struct Home {
    pub request: Request,
    /// Why the last capture didn't work, if it didn't.
    message: Option<String>,
    support: Support,
}

impl Home {
    pub fn new(request: Request, message: Option<String>) -> Self {
        Self {
            request,
            message,
            support: Support::default(),
        }
    }

    pub fn ui(&mut self, ctx: &Context, ui: &mut Ui) -> Option<HomeAction> {
        let window = ui.max_rect();
        let mut action = None;
        if !self.support.is_open() {
            let (start, open) = ctx.input_mut(|input| {
                (
                    input.consume_key(Modifiers::COMMAND, Key::N),
                    input.consume_key(Modifiers::COMMAND, Key::O),
                )
            });
            if start {
                action = Some(HomeAction::Capture(self.request));
            }
            if open {
                action = pick_picture();
            }
        }

        if titlebar::OWN {
            let title = format!("{} {}", crate::APP_NAME, crate::VERSION);
            titlebar::show(ui, &title, &mut self.support);
        }
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BAR)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let count = Method::EVERY.len() as f32;
                    let width = (ui.available_width() - 10.0 * (count - 1.0)) / count;
                    for method in Method::EVERY {
                        if method_button(ui, method, vec2(width, 104.0)) {
                            self.request.method = method;
                            action = Some(HomeAction::Capture(self.request));
                        }
                    }
                });
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_min_height(30.0);
                    ui.add(
                        egui::Label::new(RichText::new("Delay").color(theme::INK_DIM))
                            .selectable(false),
                    )
                    .on_hover_text(DELAY_HINT);
                    for (seconds, label) in DELAYS {
                        let chosen = self.request.delay == seconds;
                        let text = RichText::new(label).color(if chosen {
                            Color32::WHITE
                        } else {
                            theme::INK
                        });
                        let button = egui::Button::selectable(chosen, text)
                            .frame_when_inactive(true)
                            .min_size(vec2(0.0, 30.0));
                        if ui.add(button).on_hover_text(DELAY_HINT).clicked() {
                            self.request.delay = seconds;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let open = egui::Button::new("Open a picture…").min_size(vec2(0.0, 30.0));
                        if ui.add(open).on_hover_text("Ctrl+O").clicked() {
                            action = pick_picture();
                        }
                        if !titlebar::OWN {
                            self.support.button(ui);
                        }
                    });
                });
                ui.add_space(16.0);
                let (text, colour) = match &self.message {
                    Some(message) => (message.as_str(), Color32::from_rgb(0xff, 0xb4, 0x6b)),
                    None => (
                        "Shotcraft hides as soon as you choose what to capture. With a delay, use \
                         the time to open the menu or popup you want in the picture.",
                        theme::INK_DIM,
                    ),
                };
                let text = RichText::new(text).size(13.0).color(colour);
                ui.add(egui::Label::new(text).selectable(false));
            });
        if titlebar::OWN {
            titlebar::resize_border(ui, window);
        }
        self.support.window(ctx);
        action
    }
}

fn pick_picture() -> Option<HomeAction> {
    rfd::FileDialog::new()
        .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
        .pick_file()
        .map(HomeAction::Open)
}

fn method_button(ui: &mut Ui, method: Method, size: Vec2) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, method.hint()));
    let fill = if response.is_pointer_button_down_on() {
        Color32::from_rgb(0x4a, 0x4a, 0x52)
    } else if response.hovered() {
        theme::HOVER
    } else {
        theme::BAR_LOW
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), fill);
    if response.hovered() || response.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.5, theme::ACCENT),
            StrokeKind::Inside,
        );
    }
    icons::paint(
        painter,
        Rect::from_center_size(rect.center() - vec2(0.0, 14.0), Vec2::splat(36.0)),
        method.icon(),
        theme::INK,
    );
    painter.text(
        rect.center() + vec2(0.0, 30.0),
        Align2::CENTER_CENTER,
        method.label(),
        FontId::proportional(14.0),
        theme::INK,
    );
    response.on_hover_text(method.hint()).clicked()
}
