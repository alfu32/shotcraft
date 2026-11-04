//! Colours, fonts and the small shared widgets.

use egui::{
    Color32, ColorImage, Context, CornerRadius, FontData, FontDefinitions, FontFamily, Response,
    Sense, TextureHandle, TextureOptions, Ui, Vec2, vec2,
};
use image::RgbaImage;
use std::sync::Arc;

use crate::icons::{self, Icon};

pub const ACCENT: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);
pub const BAR: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2f);
pub const BAR_LOW: Color32 = Color32::from_rgb(0x24, 0x24, 0x28);
pub const CANVAS: Color32 = Color32::from_rgb(0x17, 0x17, 0x1a);
pub const INK: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf4);
pub const INK_DIM: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xb0);
pub const INK_OFF: Color32 = Color32::from_rgb(0x5e, 0x5e, 0x66);
pub const HOVER: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x42);
pub const PANEL: Color32 = Color32::from_rgba_premultiplied(0x1a, 0x1a, 0x1d, 0xf2);

/// Dark look with the same font everywhere, including the picture's own text.
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "dejavu".to_owned(),
        Arc::new(FontData::from_static(crate::render::FONT_BYTES)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "dejavu".to_owned());
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals.selection.bg_fill = ACCENT;
        style.visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
        style.visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
        style.visuals.widgets.active.corner_radius = CornerRadius::same(6);
        style.spacing.item_spacing = vec2(4.0, 4.0);
    });
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
}

/// Uploads a picture, shrinking only what the graphics card cannot hold.
pub fn upload(
    ctx: &Context,
    slot: &mut Option<TextureHandle>,
    name: &str,
    image: &RgbaImage,
    premultiplied: bool,
) {
    let limit = ctx.input(|input| input.max_texture_side) as u32;
    let resized;
    let picture = if image.width() > limit || image.height() > limit {
        let scale = limit as f32 / image.width().max(image.height()) as f32;
        resized = image::imageops::resize(
            image,
            ((image.width() as f32 * scale) as u32).max(1),
            ((image.height() as f32 * scale) as u32).max(1),
            image::imageops::FilterType::Triangle,
        );
        &resized
    } else {
        image
    };
    let size = [picture.width() as usize, picture.height() as usize];
    let colour = if premultiplied {
        ColorImage::from_rgba_premultiplied(size, picture.as_raw())
    } else {
        ColorImage::from_rgba_unmultiplied(size, picture.as_raw())
    };
    match slot {
        Some(texture) => texture.set(colour, TextureOptions::LINEAR),
        None => *slot = Some(ctx.load_texture(name, colour, TextureOptions::LINEAR)),
    }
}

/// A square toolbar button holding one icon.
pub fn icon_button(ui: &mut Ui, icon: Icon, selected: bool, enabled: bool, hint: &str) -> Response {
    sized_icon_button(ui, icon, selected, enabled, hint, vec2(38.0, 38.0))
}

pub fn sized_icon_button(
    ui: &mut Ui,
    icon: Icon,
    selected: bool,
    enabled: bool,
    hint: &str,
    size: Vec2,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let colour = if !enabled {
        INK_OFF
    } else if selected {
        Color32::WHITE
    } else {
        INK
    };
    let background = if selected {
        Some(ACCENT)
    } else if enabled && response.is_pointer_button_down_on() {
        Some(Color32::from_rgb(0x4a, 0x4a, 0x52))
    } else if enabled && response.hovered() {
        Some(HOVER)
    } else {
        None
    };
    if let Some(fill) = background {
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    }
    let icon_size = (size.y - 16.0).clamp(14.0, 24.0);
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), Vec2::splat(icon_size)),
        icon,
        colour,
    );
    response.on_hover_text(hint)
}

/// A thin upright line between groups of toolbar buttons.
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(13.0, 26.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0, Color32::from_rgb(0x48, 0x48, 0x4f)),
    );
}
