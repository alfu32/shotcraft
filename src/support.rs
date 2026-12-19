//! The "Buy me a coffee" button, and the window with the QR code and link it opens.

use egui::{
    Color32, Context, CornerRadius, Frame, Margin, Rect, RichText, Role, Sense, TextureHandle, Ui,
    WidgetInfo, pos2, vec2,
};

use crate::theme;

pub const PAGE: &str = "https://buymeacoffee.com/alfu32";
const LABEL: &str = "Buy me a coffee";

const BUTTON_PNG: &[u8] = include_bytes!("../assets/support/button.png");
const CODE_PNG: &[u8] = include_bytes!("../assets/support/qr.png");

const BUTTON_HEIGHT: f32 = 28.0;
const CODE_SIZE: f32 = 200.0;

#[derive(Default)]
pub struct Support {
    open: bool,
    button: Option<TextureHandle>,
    code: Option<TextureHandle>,
}

/// The picture on the graphics card, uploaded the first time it is needed.
fn texture<'a>(
    ctx: &Context,
    slot: &'a mut Option<TextureHandle>,
    name: &str,
    png: &[u8],
) -> Option<&'a TextureHandle> {
    if slot.is_none() {
        let picture = image::load_from_memory(png).ok()?.to_rgba8();
        theme::upload(ctx, slot, name, &picture, false);
    }
    slot.as_ref()
}

impl Support {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn button(&mut self, ui: &mut Ui) {
        let Some(picture) = texture(ui.ctx(), &mut self.button, "support-button", BUTTON_PNG)
        else {
            return;
        };
        let [width, height] = picture.size();
        let size = vec2(BUTTON_HEIGHT * width as f32 / height as f32, BUTTON_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, LABEL));
        let tint = if response.is_pointer_button_down_on() {
            Color32::from_gray(205)
        } else if response.hovered() {
            Color32::from_gray(232)
        } else {
            Color32::WHITE
        };
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(picture.id(), rect, whole, tint);
        if response.on_hover_text("Support Shotcraft").clicked() {
            self.open = true;
        }
    }

    /// The QR code and the link, while they are open.
    pub fn window(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }
        let code = texture(ctx, &mut self.code, "support-code", CODE_PNG);
        let mut done = false;
        let modal = egui::Modal::new(egui::Id::unique("shotcraft-support")).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(code) = code {
                    // Scanners need the white edge around the code.
                    Frame::new()
                        .fill(Color32::WHITE)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            let size = vec2(CODE_SIZE, CODE_SIZE);
                            ui.add(egui::Image::new((code.id(), size)).alt_text(PAGE));
                        });
                }
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.add_space(34.0);
                    ui.label(RichText::new(format!("☕ {LABEL}")).strong().size(18.0));
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Scan the code, or open the page:").color(theme::INK_DIM),
                    );
                    ui.hyperlink_to(PAGE.trim_start_matches("https://"), PAGE);
                    ui.add_space(16.0);
                    done = ui.button("Close").clicked();
                });
            });
        });
        if done || modal.should_close() {
            self.open = false;
        }
    }
}
