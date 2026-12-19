//! Saving, copying and asking about unsaved work.

use std::path::{Path, PathBuf};

use super::{Editor, EditorAction, Pending};

fn screenshots_folder() -> PathBuf {
    dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("Screenshots")
}

fn default_file_name() -> String {
    format!(
        "Screenshot From {}.png",
        chrono::Local::now().format("%Y-%m-%d %H-%M-%S")
    )
}

/// The file beside a picture that holds its written notes.
pub fn notes_path(picture: &Path) -> PathBuf {
    let stem = picture
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "screenshot".to_owned());
    picture.with_file_name(format!("{stem}.notes.txt"))
}

/// JPEG has no transparency, so what lies outside a freeform capture turns white.
fn on_white(picture: &image::RgbaImage) -> image::RgbImage {
    image::RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b, alpha] = picture.get_pixel(x, y).0;
        let blend = |channel: u8| {
            ((channel as u32 * alpha as u32 + 255 * (255 - alpha as u32) + 127) / 255) as u8
        };
        image::Rgb([blend(r), blend(g), blend(b)])
    })
}

impl Editor {
    pub(super) fn save(&mut self) {
        let path = self
            .path
            .clone()
            .unwrap_or_else(|| screenshots_folder().join(default_file_name()));
        self.save_to(path);
    }

    pub(super) fn save_as(&mut self) {
        let folder = self
            .path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_owned))
            .unwrap_or_else(screenshots_folder);
        let _ = std::fs::create_dir_all(&folder);
        let name = self
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(default_file_name);
        if let Some(path) = rfd::FileDialog::new()
            .set_directory(&folder)
            .set_file_name(name)
            .add_filter("PNG picture", &["png"])
            .add_filter("JPEG picture", &["jpg", "jpeg"])
            .save_file()
        {
            self.save_to(path);
        }
    }

    pub(super) fn save_to(&mut self, path: PathBuf) {
        self.finish_typing();
        self.apply_crop();
        match self.write_files(&path) {
            Ok(()) => {
                self.status = format!("Saved to {}", path.display());
                self.path = Some(path);
                self.saved_state = Some(self.doc.state.clone());
                self.saved_notes = self.notes.clone();
            }
            Err(error) => self.status = format!("Could not save: {error}"),
        }
    }

    fn write_files(&self, path: &Path) -> Result<(), String> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        let picture = self.doc.flatten();
        let jpeg = path.extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
        });
        let result = if jpeg {
            on_white(&picture).save(path)
        } else {
            picture.save(path)
        };
        result.map_err(|error| error.to_string())?;
        let notes = notes_path(path);
        if self.notes.trim().is_empty() {
            // Only clear a notes file this picture already had; never touch anything else.
            if notes.is_file() && !self.saved_notes.trim().is_empty() {
                std::fs::remove_file(notes).map_err(|error| error.to_string())?;
            }
        } else {
            std::fs::write(notes, &self.notes).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(super) fn copy(&mut self) {
        self.finish_typing();
        self.apply_crop();
        let picture = self.doc.flatten();
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let copied = self.clipboard.as_mut().is_some_and(|clipboard| {
            clipboard
                .set_image(arboard::ImageData {
                    width,
                    height,
                    bytes: std::borrow::Cow::Owned(picture.into_raw()),
                })
                .is_ok()
        });
        self.status = if copied {
            "Copied. You can paste the picture anywhere while Shotcraft stays open.".to_owned()
        } else {
            "Could not reach the clipboard. Use Save instead.".to_owned()
        };
    }

    pub(super) fn request(&mut self, pending: Pending) -> Option<EditorAction> {
        if self.modified() {
            self.pending = Some(pending);
            None
        } else {
            self.run(pending)
        }
    }

    pub(super) fn run(&mut self, pending: Pending) -> Option<EditorAction> {
        match pending {
            Pending::Quit => Some(EditorAction::Quit),
            Pending::Open(path) => {
                match Self::open(&path) {
                    Ok(editor) => *self = editor,
                    Err(error) => self.status = error,
                }
                None
            }
        }
    }

    pub(super) fn pick_file_to_open(&mut self) -> Option<EditorAction> {
        let path = rfd::FileDialog::new()
            .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()?;
        self.request(Pending::Open(path))
    }
}
