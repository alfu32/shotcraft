//! The annotation window, with tools in the spirit of the Windows snipping tool:
//! a toolbar on top, colour and size below it, and the picture in the middle.

mod canvas;
mod history;
mod saving;
#[cfg(test)]
mod tests;
mod ui;

pub use saving::notes_path;

use egui::{Color32, Context, Key, Pos2, Rect, TextureHandle, Vec2, vec2};
use image::RgbaImage;
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

use crate::doc::{Annotation, DocState, Document, Shape};
use crate::icons::Icon;
use crate::method::Request;
use crate::render;
use crate::selection::Grab;
use crate::support::Support;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Select,
    Crop,
    Pen,
    Highlighter,
    Eraser,
    Arrow,
    Line,
    Rectangle,
    Ellipse,
    Text,
    Note,
    Redact,
}

const TOOLS: [(Tool, Icon, &str, Key); 12] = [
    (Tool::Select, Icon::Select, "Select and move (V)", Key::V),
    (Tool::Crop, Icon::Crop, "Crop (C)", Key::C),
    (Tool::Pen, Icon::Pen, "Pen (P)", Key::P),
    (
        Tool::Highlighter,
        Icon::Highlighter,
        "Highlighter (H)",
        Key::H,
    ),
    (
        Tool::Eraser,
        Icon::Eraser,
        "Eraser: touch a mark to remove it (E)",
        Key::E,
    ),
    (Tool::Arrow, Icon::Arrow, "Arrow (A)", Key::A),
    (Tool::Line, Icon::Line, "Line (L)", Key::L),
    (Tool::Rectangle, Icon::Rectangle, "Rectangle (R)", Key::R),
    (Tool::Ellipse, Icon::Ellipse, "Ellipse (O)", Key::O),
    (Tool::Text, Icon::Text, "Text (T)", Key::T),
    (Tool::Note, Icon::Note, "Sticky note (N)", Key::N),
    (
        Tool::Redact,
        Icon::Redact,
        "Hide part of the picture (B)",
        Key::B,
    ),
];

const PALETTE: [Color32; 8] = [
    Color32::from_rgb(0xe0, 0x1b, 0x24),
    Color32::from_rgb(0xff, 0x78, 0x00),
    Color32::from_rgb(0xf8, 0xe4, 0x5c),
    Color32::from_rgb(0x33, 0xd1, 0x7a),
    Color32::from_rgb(0x35, 0x84, 0xe4),
    Color32::from_rgb(0x91, 0x41, 0xac),
    Color32::from_rgb(0x1a, 0x1a, 0x1a),
    Color32::WHITE,
];

const HIGHLIGHT_YELLOW: Color32 = Color32::from_rgb(0xf8, 0xe4, 0x5c);

/// How far from a handle, in screen units, a press still grabs it.
const HANDLE_REACH: f32 = 11.0;

pub enum EditorAction {
    NewScreenshot(Request),
    Quit,
}

/// What to do once the person has decided about unsaved work.
enum Pending {
    Quit,
    Open(PathBuf),
}

/// A mark being drawn or moved right now.
enum Gesture {
    Drawing(Annotation, Pos2),
    Moving {
        index: usize,
        start: Pos2,
        original: Annotation,
    },
    Resizing {
        index: usize,
        grab: Grab,
        from: Rect,
        original: Annotation,
    },
    Erasing,
}

/// Words being typed on the picture. The mark itself is out of the document meanwhile.
struct Typing {
    index: usize,
    original: Option<Annotation>,
    text: String,
    pos: Pos2,
    /// The sticky note's area; `None` for free text.
    note: Option<Rect>,
    size: f32,
    color: Color32,
    focus: bool,
}

struct CropEdit {
    rect: Rect,
    grab: Option<Grab>,
    before: Tool,
}

pub struct Editor {
    doc: Document,
    tool: Tool,
    color: Color32,
    highlight_color: Color32,
    width: f32,
    text_size: f32,
    selected: Option<usize>,
    gesture: Option<Gesture>,
    typing: Option<Typing>,
    crop: Option<CropEdit>,
    notes: String,
    notes_open: bool,

    base_pixmap: Pixmap,
    committed: Option<Pixmap>,
    texture: Option<TextureHandle>,
    texture_stale: bool,

    fit: bool,
    zoom: f32,
    pan: Vec2,
    last_canvas: Rect,

    status: String,
    path: Option<PathBuf>,
    saved_state: Option<DocState>,
    saved_notes: String,
    pending: Option<Pending>,
    support: Support,
    /// What the capture buttons start, and what Ctrl+N repeats.
    pub request: Request,
    /// Stays alive so the copied picture can still be pasted elsewhere.
    clipboard: Option<arboard::Clipboard>,
}

/// Keeps a fresh mark straight, square or round while Shift is held.
fn constrain(anchor: Pos2, to: Pos2, tool: Tool) -> Pos2 {
    let delta = to - anchor;
    match tool {
        Tool::Rectangle | Tool::Ellipse | Tool::Redact => {
            let side = delta.x.abs().max(delta.y.abs());
            anchor + vec2(side * delta.x.signum(), side * delta.y.signum())
        }
        Tool::Line | Tool::Arrow => {
            let step = std::f32::consts::FRAC_PI_4;
            let angle = (delta.y.atan2(delta.x) / step).round() * step;
            anchor + vec2(angle.cos(), angle.sin()) * delta.length()
        }
        _ => to,
    }
}

impl Editor {
    pub fn new(image: RgbaImage, annotations: Vec<Annotation>) -> Self {
        let base_pixmap = render::image_to_pixmap(&image);
        let mut doc = Document::new(image);
        doc.state.annotations = annotations;
        Self {
            doc,
            tool: Tool::Pen,
            color: PALETTE[0],
            highlight_color: HIGHLIGHT_YELLOW,
            width: 5.0,
            text_size: 28.0,
            selected: None,
            gesture: None,
            typing: None,
            crop: None,
            notes: String::new(),
            notes_open: false,
            base_pixmap,
            committed: None,
            texture: None,
            texture_stale: true,
            fit: true,
            zoom: 1.0,
            pan: Vec2::ZERO,
            last_canvas: Rect::NOTHING,
            status: "Draw on your screenshot, then Save or Copy.".to_owned(),
            path: None,
            saved_state: None,
            saved_notes: String::new(),
            pending: None,
            support: Support::default(),
            request: Request::default(),
            clipboard: None,
        }
    }

    /// Opens a picture from disk, picking up any notes saved beside it.
    pub fn open(path: &Path) -> Result<Self, String> {
        let image = image::open(path)
            .map_err(|error| format!("Could not open {}: {error}", path.display()))?
            .to_rgba8();
        let mut editor = Self::new(image, Vec::new());
        editor.path = Some(path.to_owned());
        editor.saved_state = Some(editor.doc.state.clone());
        editor.status = format!("Opened {}", path.display());
        if let Ok(notes) = std::fs::read_to_string(notes_path(path)) {
            editor.notes_open = true;
            editor.saved_notes = notes.clone();
            editor.notes = notes;
        }
        Ok(editor)
    }

    pub fn show_status(&mut self, status: String) {
        self.status = status;
    }

    /// Lets the window close without asking about unsaved work.
    pub fn discard_changes(&mut self) {
        self.saved_state = Some(self.doc.state.clone());
        self.saved_notes = self.notes.clone();
        self.typing = None;
    }

    pub fn set_notes(&mut self, notes: String) {
        self.notes = notes;
        self.notes_open = true;
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "new screenshot".to_owned());
        let mark = if self.modified() { " *" } else { "" };
        format!("{} {} — {name}{mark}", crate::APP_NAME, crate::VERSION)
    }

    fn modified(&self) -> bool {
        self.saved_state.as_ref() != Some(&self.doc.state)
            || self.saved_notes != self.notes
            || self.typing.is_some()
    }

    fn refresh_texture(&mut self, ctx: &Context) {
        let drawing = match &self.gesture {
            Some(Gesture::Drawing(annotation, _)) => Some(annotation),
            _ => None,
        };
        if !self.texture_stale && drawing.is_none() {
            return;
        }
        if self.committed.is_none() {
            let mut pixmap = self.base_pixmap.clone();
            for annotation in &self.doc.state.annotations {
                render::draw(&mut pixmap, annotation);
            }
            self.committed = Some(pixmap);
        }
        let committed = self.committed.as_ref().expect("just filled");
        let live;
        let shown = match drawing {
            // A note being dragged out has no words yet; it shows as an outline instead.
            Some(annotation) if !matches!(annotation.shape, Shape::Note { .. }) => {
                let mut pixmap = committed.clone();
                render::draw(&mut pixmap, annotation);
                live = pixmap;
                &live
            }
            _ => committed,
        };
        let image = RgbaImage::from_raw(shown.width(), shown.height(), shown.data().to_vec())
            .expect("buffer matches its size");
        theme::upload(ctx, &mut self.texture, "picture", &image, true);
        self.texture_stale = drawing.is_some();
    }

    /// Call after anything in the document changed.
    fn changed(&mut self) {
        self.committed = None;
        self.texture_stale = true;
    }

    fn view_rect(&self) -> Rect {
        match &self.crop {
            Some(_) => self.doc.full_rect(),
            None => self.doc.visible_rect(),
        }
    }

    fn set_view(&mut self, ctx: &Context, canvas: Rect) {
        if self.fit {
            let view = self.view_rect();
            let room = canvas.shrink(16.0);
            let ppp = ctx.pixels_per_point();
            self.zoom = (room.width() / view.width())
                .min(room.height() / view.height())
                .min(1.0 / ppp);
            self.pan = Vec2::ZERO;
        }
    }

    fn origin(&self, canvas: Rect) -> Pos2 {
        let size = self.view_rect().size() * self.zoom;
        canvas.center() - size / 2.0 + self.pan
    }

    fn to_screen(&self, canvas: Rect, p: Pos2) -> Pos2 {
        self.origin(canvas) + (p - self.view_rect().min) * self.zoom
    }

    fn rect_to_screen(&self, canvas: Rect, rect: Rect) -> Rect {
        Rect::from_min_max(
            self.to_screen(canvas, rect.min),
            self.to_screen(canvas, rect.max),
        )
    }

    fn to_image(&self, canvas: Rect, p: Pos2) -> Pos2 {
        self.view_rect().min + (p - self.origin(canvas)) / self.zoom
    }

    fn zoom_percent(&self, ctx: &Context) -> f32 {
        self.zoom * ctx.pixels_per_point() * 100.0
    }

    fn zoom_around(&mut self, screen: Pos2, factor: f32) {
        let canvas = self.last_canvas;
        let before = self.to_image(canvas, screen);
        self.zoom = (self.zoom * factor).clamp(0.05, 16.0);
        self.fit = false;
        let after = self.to_screen(canvas, before);
        self.pan += screen - after;
    }

    fn zoom_step(&mut self, factor: f32) {
        self.zoom_around(self.last_canvas.center(), factor);
    }

    fn zoom_to_actual(&mut self, ctx: &Context) {
        self.fit = false;
        self.zoom = 1.0 / ctx.pixels_per_point();
        self.pan = Vec2::ZERO;
    }
}
