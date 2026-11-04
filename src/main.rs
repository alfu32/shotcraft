#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod benchmark;
mod capture;
mod demo;
mod doc;
mod editor;
mod icons;
mod overlay;
mod render;
mod selection;
mod theme;

use eframe::egui_wgpu::wgpu::PowerPreference;
use eframe::{Renderer, egui};
use egui::ViewportCommand;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use capture::{CaptureError, Captured};
use editor::{Editor, EditorAction};
use overlay::{Overlay, OverlayAction};

pub const APP_NAME: &str = "Shotcraft";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const ICON_PNG: &[u8] = include_bytes!("../packaging/shotcraft.png");
const USAGE: &str = "\
Shotcraft: take a screenshot, then crop, annotate and add notes.

Usage: shotcraft [OPTIONS] [PICTURE]

  PICTURE              Annotate this picture instead of taking a screenshot
  --delay SECONDS      Wait before taking the screenshot
  --picker             Let the desktop's own picker choose what to capture
  --demo               Try the app on a made-up desktop picture
  --view VIEW          With --demo or --screenshot, start in: capture, editor
  --benchmark TIER     Time the drawing work and print it: small, medium, high, heavy
  --screenshot FILE    Draw about 120 frames of the made-up desktop, save the
                       window as a PNG picture, then exit
  --version            Show the version
  --help               Show this help
";

/// Frames drawn before `--screenshot` saves its picture.
const SCREENSHOT_FRAME: u64 = 120;
/// Gives up if the graphics system never delivers the picture.
const SCREENSHOT_GIVE_UP_FRAME: u64 = 600;

#[derive(Clone, Copy, PartialEq, Debug)]
enum StartView {
    Capture,
    Editor,
}

#[derive(Debug, Default, PartialEq)]
struct Options {
    file: Option<PathBuf>,
    delay: u32,
    picker: bool,
    demo: bool,
    view: Option<String>,
    screenshot: Option<PathBuf>,
    benchmark: Option<String>,
    show_version: bool,
    show_help: bool,
}

fn parse_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        match text.as_str() {
            "--version" | "-V" => options.show_version = true,
            "--help" | "-h" => options.show_help = true,
            "--demo" => options.demo = true,
            "--picker" => options.picker = true,
            "--delay" => {
                let value = args.next().ok_or("--delay needs a number of seconds")?;
                options.delay = value
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| "--delay needs a whole number of seconds")?;
            }
            "--view" => {
                let value = args.next().ok_or("--view needs: capture or editor")?;
                options.view = Some(value.to_string_lossy().into_owned());
            }
            "--benchmark" => {
                let value = args.next().ok_or("--benchmark needs a tier")?;
                options.benchmark = Some(value.to_string_lossy().into_owned());
            }
            "--screenshot" => {
                let value = args.next().ok_or("--screenshot needs a file name")?;
                options.screenshot = Some(PathBuf::from(value));
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(format!("Unknown option: {other}"));
            }
            _ => {
                if options.file.is_some() {
                    return Err("Only one picture can be opened at a time.".into());
                }
                options.file = Some(PathBuf::from(arg));
            }
        }
    }
    Ok(options)
}

fn start_view(options: &Options) -> Result<StartView, String> {
    match options.view.as_deref() {
        None | Some("capture") => Ok(StartView::Capture),
        Some("editor") => Ok(StartView::Editor),
        Some(other) => Err(format!("Unknown view: {other} (use capture or editor)")),
    }
}

enum Screen {
    Capture(Box<Overlay>),
    Edit(Box<Editor>),
}

impl Screen {
    fn is_capture(&self) -> bool {
        matches!(self, Self::Capture(_))
    }
}

/// Shuts the app after `--screenshot` once the picture has been written.
struct ScreenshotRun {
    path: PathBuf,
    frame: u64,
    requested: bool,
    state: Arc<AtomicU8>,
}

const RUN_WAITING: u8 = 0;
const RUN_SAVED: u8 = 1;
const RUN_FAILED: u8 = 2;

struct App {
    screen: Screen,
    run: Option<ScreenshotRun>,
    /// Keeps the window at its given size instead of going fullscreen, for tries and tests.
    windowed: bool,
    title: String,
    /// The exit status once closed.
    exit_code: Arc<AtomicU8>,
}

/// Starts a new copy of the app and leaves. A fresh start is the dependable way
/// to get this window off the screen before the next picture is taken.
fn retake(delay: u32, picker: bool) -> Result<(), String> {
    // Inside an AppImage the running file disappears when this copy exits.
    let program = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .map_or_else(std::env::current_exe, Ok)
        .map_err(|error| error.to_string())?;
    let mut command = std::process::Command::new(program);
    command.arg("--delay").arg(delay.to_string());
    if picker {
        command.arg("--picker");
    }
    command.spawn().map_err(|error| error.to_string())?;
    Ok(())
}

impl App {
    fn begin_editing(&mut self, ctx: &egui::Context, editor: Editor) {
        self.screen = Screen::Edit(Box::new(editor));
        if !self.windowed {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(1280.0, 800.0)));
        }
    }

    fn apply_overlay_action(&mut self, ctx: &egui::Context, action: OverlayAction) {
        match action {
            OverlayAction::Captured(image) => {
                self.begin_editing(ctx, Editor::new(image, Vec::new()));
            }
            OverlayAction::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            OverlayAction::Retake { delay, picker } => match retake(delay, picker) {
                Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Err(error) => {
                    self.screen = Screen::Capture(Box::new(Overlay::new(
                        None,
                        Some(format!("Could not start a new capture: {error}")),
                        capture::has_system_picker(),
                    )));
                }
            },
            OverlayAction::Open(path) => match Editor::open(&path) {
                Ok(editor) => self.begin_editing(ctx, editor),
                Err(error) => {
                    self.screen = Screen::Capture(Box::new(Overlay::new(
                        None,
                        Some(error),
                        capture::has_system_picker(),
                    )));
                }
            },
        }
    }

    /// Closes the window for `--screenshot`: nobody is there to answer "save first?".
    fn close_after_run(&mut self, ctx: &egui::Context) {
        if let Screen::Edit(editor) = &mut self.screen {
            editor.discard_changes();
        }
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn advance_screenshot_run(&mut self, ctx: &egui::Context) {
        let Some(run) = &mut self.run else {
            return;
        };
        run.frame += 1;
        ctx.request_repaint();
        if run.frame >= SCREENSHOT_FRAME && !run.requested {
            run.requested = true;
            let path = run.path.clone();
            let state = run.state.clone();
            let waker = ctx.clone();
            ctx.request_screenshot(move |image| {
                let outcome = match save_window_picture(&image, &path) {
                    Ok(()) => RUN_SAVED,
                    Err(error) => {
                        eprintln!("Could not save {}: {error}", path.display());
                        RUN_FAILED
                    }
                };
                state.store(outcome, Ordering::SeqCst);
                waker.request_repaint();
            });
        }
        match run.state.load(Ordering::SeqCst) {
            RUN_SAVED => self.close_after_run(ctx),
            RUN_FAILED => {
                self.exit_code.store(1, Ordering::SeqCst);
                self.close_after_run(ctx);
            }
            _ if run.frame > SCREENSHOT_GIVE_UP_FRAME => {
                eprintln!("The window's picture never arrived.");
                self.exit_code.store(1, Ordering::SeqCst);
                self.close_after_run(ctx);
            }
            _ => {}
        }
    }
}

fn save_window_picture(image: &egui::ColorImage, path: &std::path::Path) -> Result<(), String> {
    if let Some(folder) = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let [width, height] = image.size;
    let mut bytes = Vec::with_capacity(width * height * 4);
    for pixel in &image.pixels {
        let [r, g, b, _] = pixel.to_srgba_unmultiplied();
        bytes.extend_from_slice(&[r, g, b, 255]);
    }
    image::RgbaImage::from_raw(width as u32, height as u32, bytes)
        .ok_or("the window's picture has the wrong size")?
        .save(path)
        .map_err(|error| error.to_string())
}

impl eframe::App for App {
    /// The picture from `--screenshot` must not depend on what the mouse happens to do.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.run.is_some() {
            raw.events.clear();
            raw.hovered_files.clear();
            raw.dropped_files.clear();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.advance_screenshot_run(&ctx);

        let title = match &self.screen {
            Screen::Capture(_) => format!("{APP_NAME} {VERSION}"),
            Screen::Edit(editor) => editor.title(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        match &mut self.screen {
            Screen::Capture(overlay) => {
                if let Some(action) = overlay.ui(&ctx, ui) {
                    self.apply_overlay_action(&ctx, action);
                }
            }
            Screen::Edit(editor) => match editor.ui(&ctx, ui) {
                Some(EditorAction::Quit) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Some(EditorAction::NewScreenshot) => match retake(0, false) {
                    Ok(()) => {
                        // Already confirmed by the person, so nothing should stop the close.
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    Err(error) => eprintln!("Could not start a new capture: {error}"),
                },
                None => {}
            },
        }
    }
}

fn build_screen(options: &Options, view: StartView) -> Screen {
    if options.demo || options.screenshot.is_some() {
        let (width, height) = (1920, 1200);
        let shot = demo::desktop(width, height);
        return match view {
            StartView::Capture => Screen::Capture(Box::new(Overlay::new(Some(shot), None, false))),
            StartView::Editor => {
                let notes = demo::annotations(width as f32, height as f32);
                let mut editor = Editor::new(shot.image, notes);
                editor.set_notes(
                    "Written notes live here.\nThey are saved beside the picture.".into(),
                );
                Screen::Edit(Box::new(editor))
            }
        };
    }
    if let Some(path) = &options.file {
        return match Editor::open(path) {
            Ok(editor) => Screen::Edit(Box::new(editor)),
            Err(error) => Screen::Capture(Box::new(Overlay::new(
                None,
                Some(error),
                capture::has_system_picker(),
            ))),
        };
    }

    // Taken before any window exists, so this app can't get in its own picture.
    // After a fresh start, give the previous window a moment to disappear.
    if options.delay > 0 {
        std::thread::sleep(Duration::from_secs(options.delay as u64));
    } else if std::env::args_os().any(|arg| arg == "--delay") {
        std::thread::sleep(Duration::from_millis(350));
    }
    let has_picker = capture::has_system_picker();
    let screen = if options.picker {
        from_picker(capture::grab_with_system_picker(), has_picker)
    } else {
        from_desktop(
            capture::grab_desktop(),
            capture::grab_with_system_picker,
            has_picker,
        )
    };
    // Cancelling the desktop's own picker means the person changed their mind.
    screen.unwrap_or_else(|| std::process::exit(0))
}

fn capture_message(message: String, has_picker: bool) -> Screen {
    Screen::Capture(Box::new(Overlay::new(None, Some(message), has_picker)))
}

/// The screen after the desktop's own picker. Its answer is already the chosen area,
/// so it goes straight to the editor. `None` means the person cancelled.
fn from_picker(result: Result<Captured, CaptureError>, has_picker: bool) -> Option<Screen> {
    match result {
        Ok(shot) => Some(Screen::Edit(Box::new(Editor::new(shot.image, Vec::new())))),
        Err(CaptureError::Cancelled) => None,
        Err(error) => Some(capture_message(error.to_string(), has_picker)),
    }
}

/// The screen after asking for the whole desktop. When the desktop refuses, its own
/// picker still works, because the person chooses there and so no permission is needed.
fn from_desktop(
    result: Result<Captured, CaptureError>,
    picker: impl FnOnce() -> Result<Captured, CaptureError>,
    has_picker: bool,
) -> Option<Screen> {
    match result {
        Ok(shot) => Some(Screen::Capture(Box::new(Overlay::new(
            Some(shot),
            None,
            has_picker,
        )))),
        Err(CaptureError::Refused) if has_picker => from_picker(picker(), has_picker),
        Err(error) => Some(capture_message(error.to_string(), has_picker)),
    }
}

/// Set to `glow` or `wgpu` to choose how the window is drawn, and to report the choice.
const RENDERER_VARIABLE: &str = "SHOTCRAFT_RENDERER";

/// The ways of drawing to try, best first. OpenGL is the dependable choice on Linux,
/// where the alternative can land on an experimental driver.
fn renderer_order(chosen: Option<&str>, linux: bool) -> [Renderer; 2] {
    match chosen {
        Some("glow") => [Renderer::Glow, Renderer::Wgpu],
        Some("wgpu") => [Renderer::Wgpu, Renderer::Glow],
        _ if linux => [Renderer::Glow, Renderer::Wgpu],
        _ => [Renderer::Wgpu, Renderer::Glow],
    }
}

/// A screenshot editor has no need for a laptop's second graphics chip, whose driver may
/// also be the less dependable one. `WGPU_POWER_PREF` can still say otherwise.
fn power_preference(from_environment: Option<PowerPreference>) -> PowerPreference {
    from_environment.unwrap_or(PowerPreference::LowPower)
}

fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        setup.power_preference = power_preference(PowerPreference::from_env());
    }
    options
}

fn report_renderer(creation: &eframe::CreationContext<'_>) {
    if let Some(state) = &creation.wgpu_render_state {
        let info = state.adapter.get_info();
        eprintln!(
            "Drawing with wgpu on {} ({:?}, {})",
            info.name, info.backend, info.driver
        );
    }
    if let Some(gl) = &creation.gl {
        use eframe::glow::HasContext as _;
        // SAFETY: the context is current while the app is being created.
        let name = unsafe { gl.get_parameter_string(eframe::glow::RENDERER) };
        eprintln!("Drawing with OpenGL on {name}");
    }
}

fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(ICON_PNG).unwrap_or_default()
}

/// Opens the window with one way of drawing. Returns why it failed, if it did.
fn run_with(
    renderer: Renderer,
    options: &Options,
    screen: &mut Option<Screen>,
    exit_code: &Arc<AtomicU8>,
) -> Result<(), eframe::Error> {
    let windowed = options.screenshot.is_some() || options.demo;
    let first = screen.as_ref().expect("screen is ready");
    let fullscreen = first.is_capture() && !windowed;
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("{APP_NAME} {VERSION}"))
        .with_app_id("shotcraft")
        .with_icon(window_icon())
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([980.0, 560.0]);
    if fullscreen {
        viewport = viewport.with_fullscreen(true).with_decorations(false);
    }
    let native = eframe::NativeOptions {
        viewport,
        renderer,
        wgpu_options: wgpu_options(),
        ..Default::default()
    };

    let run = options.screenshot.clone().map(|path| ScreenshotRun {
        path,
        frame: 0,
        requested: false,
        state: Arc::new(AtomicU8::new(RUN_WAITING)),
    });
    let code = exit_code.clone();
    // Only handed over once a window really exists, so a retry still has it.
    let shared = Arc::new(std::sync::Mutex::new(screen.take()));
    let handed_over = shared.clone();
    let result = eframe::run_native(
        APP_NAME,
        native,
        Box::new(move |creation| {
            theme::install(&creation.egui_ctx);
            if std::env::var_os(RENDERER_VARIABLE).is_some() {
                report_renderer(creation);
            }
            let screen = handed_over
                .lock()
                .map_err(|_| "the start-up state was lost")?
                .take()
                .ok_or("the window was created twice")?;
            Ok(Box::new(App {
                screen,
                run,
                windowed,
                title: String::new(),
                exit_code: code,
            }))
        }),
    );
    if let Ok(mut left) = shared.lock() {
        *screen = left.take();
    }
    result
}

fn main() {
    let options = match parse_args(std::env::args_os().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    if options.show_version {
        println!("{APP_NAME} {VERSION}");
        return;
    }
    if options.show_help {
        print!("{USAGE}");
        return;
    }
    if let Some(tier) = &options.benchmark {
        match benchmark::run(tier) {
            Ok(report) => println!("{report}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    let view = match start_view(&options) {
        Ok(view) => view,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };

    let mut screen = Some(build_screen(&options, view));
    let exit_code = Arc::new(AtomicU8::new(0));
    let renderers = renderer_order(
        std::env::var(RENDERER_VARIABLE).ok().as_deref(),
        cfg!(target_os = "linux"),
    );
    let mut last_error = None;
    for renderer in renderers {
        match run_with(renderer, &options, &mut screen, &exit_code) {
            Ok(()) => {
                last_error = None;
                break;
            }
            Err(error) => {
                eprintln!("Could not start drawing with {renderer:?}: {error}");
                last_error = Some(error);
                if screen.is_none() {
                    break;
                }
            }
        }
    }
    if let Some(error) = last_error {
        eprintln!(
            "{APP_NAME} could not open its window: {error}\nA working graphics driver is needed."
        );
        std::process::exit(1);
    }
    std::process::exit(exit_code.load(Ordering::SeqCst) as i32);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        parse_args(args.iter().map(std::ffi::OsString::from))
    }

    #[test]
    fn a_plain_start_takes_a_screenshot() {
        let options = parse(&[]).unwrap();
        assert_eq!(options, Options::default());
        assert_eq!(start_view(&options), Ok(StartView::Capture));
    }

    #[test]
    fn options_are_read() {
        let options = parse(&["--screenshot", "out.png", "--view", "editor"]).unwrap();
        assert_eq!(options.screenshot, Some(PathBuf::from("out.png")));
        assert_eq!(start_view(&options), Ok(StartView::Editor));
        assert_eq!(parse(&["--delay", "5"]).unwrap().delay, 5);
        assert_eq!(
            parse(&["picture.png"]).unwrap().file,
            Some(PathBuf::from("picture.png"))
        );
        assert!(parse(&["--version"]).unwrap().show_version);
    }

    #[test]
    fn bad_options_are_refused() {
        assert!(parse(&["--nope"]).is_err());
        assert!(parse(&["--delay"]).is_err());
        assert!(parse(&["--delay", "soon"]).is_err());
        assert!(parse(&["--screenshot"]).is_err());
        assert!(parse(&["a.png", "b.png"]).is_err());
        assert!(start_view(&parse(&["--view", "x"]).unwrap()).is_err());
    }

    #[test]
    fn linux_draws_with_opengl_unless_told_otherwise() {
        assert_eq!(renderer_order(None, true)[0], Renderer::Glow);
        assert_eq!(renderer_order(None, false)[0], Renderer::Wgpu);
        assert_eq!(renderer_order(Some("wgpu"), true)[0], Renderer::Wgpu);
        assert_eq!(renderer_order(Some("glow"), false)[0], Renderer::Glow);
        assert_eq!(renderer_order(Some("nonsense"), true)[0], Renderer::Glow);
    }

    #[test]
    fn the_low_power_chip_is_preferred_unless_told_otherwise() {
        assert_eq!(power_preference(None), PowerPreference::LowPower);
        assert_eq!(
            power_preference(Some(PowerPreference::HighPerformance)),
            PowerPreference::HighPerformance
        );
    }

    fn shot() -> Result<Captured, CaptureError> {
        Ok(demo::desktop(64, 48))
    }

    #[test]
    fn a_full_desktop_picture_opens_the_capture_screen() {
        let picker = || panic!("the picker is not needed");
        assert!(from_desktop(shot(), picker, true).unwrap().is_capture());
    }

    #[test]
    fn a_refusal_falls_back_to_the_desktop_picker_and_then_the_editor() {
        let screen = from_desktop(Err(CaptureError::Refused), shot, true).unwrap();
        assert!(!screen.is_capture(), "the picked area goes to the editor");
    }

    #[test]
    fn cancelling_the_fallback_picker_closes_the_app() {
        let picker = || Err(CaptureError::Cancelled);
        assert!(from_desktop(Err(CaptureError::Refused), picker, true).is_none());
    }

    #[test]
    fn a_failing_fallback_picker_explains_itself_on_the_capture_screen() {
        let picker = || Err(CaptureError::Failed("no picker".into()));
        let screen = from_desktop(Err(CaptureError::Refused), picker, true).unwrap();
        assert!(screen.is_capture());
    }

    #[test]
    fn without_a_picker_a_refusal_is_reported() {
        let picker = || panic!("there is no picker to ask");
        let screen = from_desktop(Err(CaptureError::Refused), picker, false).unwrap();
        assert!(screen.is_capture());
    }

    #[test]
    fn the_window_picture_is_saved_opaque() {
        let folder = std::env::temp_dir().join(format!("shotcraft-main-{}", std::process::id()));
        let path = folder.join("nested/out.png");
        let image = egui::ColorImage::new([3, 2], vec![egui::Color32::from_rgb(9, 8, 7); 6]);
        save_window_picture(&image, &path).unwrap();
        let saved = image::open(&path).unwrap().to_rgba8();
        assert_eq!(saved.dimensions(), (3, 2));
        assert_eq!(saved.get_pixel(0, 0).0, [9, 8, 7, 255]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
