#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod benchmark;
mod capture;
mod demo;
mod doc;
mod editor;
mod home;
mod icons;
mod method;
mod overlay;
mod render;
mod selection;
mod support;
mod theme;
mod titlebar;

use eframe::egui_wgpu::wgpu::PowerPreference;
use eframe::{Renderer, egui};
use egui::ViewportCommand;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use capture::{CaptureError, Captured};
use editor::{Editor, EditorAction};
use home::{Home, HomeAction};
use method::{Method, Request};
use overlay::{Overlay, OverlayAction};

pub const APP_NAME: &str = "Shotcraft";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const ICON_PNG: &[u8] = include_bytes!("../packaging/shotcraft.png");
const USAGE: &str = "\
Shotcraft: take a screenshot, then crop, annotate and add notes.

Usage: shotcraft [OPTIONS] [PICTURE]

  PICTURE              Annotate this picture instead of taking a screenshot
  --capture METHOD     Start capturing right away: all, display, window, rectangle,
                       freeform
  --delay SECONDS      Wait this long before taking the picture
  --demo               Try the app on a made-up desktop picture
  --view VIEW          With --demo or --screenshot, start in: home, capture, editor
  --benchmark TIER     Time the drawing work and print it: small, medium, high, heavy
  --screenshot FILE    Draw about 120 frames of the made-up desktop, save the
                       window as a PNG picture, then exit
  --version            Show the version
  --help               Show this help
";

const EDITOR_SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);
const EDITOR_SMALLEST: egui::Vec2 = egui::vec2(980.0, 560.0);
/// How long a window that was just closed or minimized may take to leave the screen.
const WINDOW_HIDES: Duration = Duration::from_millis(450);

/// Frames drawn before `--screenshot` saves its picture.
const SCREENSHOT_FRAME: u64 = 120;
/// Gives up if the graphics system never delivers the picture.
const SCREENSHOT_GIVE_UP_FRAME: u64 = 600;

#[derive(Clone, Copy, PartialEq, Debug)]
enum StartView {
    Home,
    Capture,
    Editor,
}

#[derive(Debug, Default, PartialEq)]
struct Options {
    file: Option<PathBuf>,
    capture: Option<Method>,
    delay: u32,
    demo: bool,
    view: Option<String>,
    screenshot: Option<PathBuf>,
    benchmark: Option<String>,
    show_version: bool,
    show_help: bool,
}

impl Options {
    fn request(&self) -> Request {
        Request {
            method: self.capture.unwrap_or_default(),
            delay: self.delay,
        }
    }
}

fn parse_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        match text.as_str() {
            "--version" | "-V" => options.show_version = true,
            "--help" | "-h" => options.show_help = true,
            "--demo" => options.demo = true,
            "--capture" => {
                let value = args.next().ok_or("--capture needs a method")?;
                let value = value.to_string_lossy();
                options.capture = Some(Method::from_name(&value).ok_or_else(|| {
                    format!(
                        "Unknown method: {value} (use all, display, window, rectangle or freeform)"
                    )
                })?);
            }
            "--delay" => {
                let value = args.next().ok_or("--delay needs a number of seconds")?;
                options.delay = value
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| "--delay needs a whole number of seconds")?;
            }
            "--view" => {
                let value = args.next().ok_or("--view needs: home, capture or editor")?;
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
        Some("home") => Ok(StartView::Home),
        Some("editor") => Ok(StartView::Editor),
        Some(other) => Err(format!(
            "Unknown view: {other} (use home, capture or editor)"
        )),
    }
}

enum Screen {
    Home(Box<Home>),
    Capture(Box<Overlay>),
    AskingPermission(Box<AskingPermission>),
    Edit(Box<Editor>),
}

impl Screen {
    /// Whether this screen covers the whole desktop.
    fn is_capture(&self) -> bool {
        matches!(self, Self::Capture(_) | Self::AskingPermission(_))
    }
}

/// GNOME only lets the focused app ask for permission to take screenshots, so the
/// question waits until this window has focus. The answer is remembered by the desktop.
struct AskingPermission {
    request: Request,
    overlay: Overlay,
    answer: Option<mpsc::Receiver<Result<Captured, CaptureError>>>,
}

impl AskingPermission {
    fn new(request: Request) -> Self {
        Self {
            request,
            overlay: Overlay::new(
                None,
                Some(
                    "Shotcraft needs permission to capture the screen.\nThe desktop asks you once."
                        .to_owned(),
                ),
                request.method,
            ),
            answer: None,
        }
    }

    /// The desktop's answer, once it has given one.
    fn poll(&mut self, ctx: &egui::Context) -> Option<Result<Captured, CaptureError>> {
        // The question can take a while, and focus can arrive without any other event.
        ctx.request_repaint_after(Duration::from_millis(100));
        let Some(answer) = &self.answer else {
            if ctx.input(|input| input.viewport().focused == Some(true)) {
                let (sender, receiver) = mpsc::channel();
                let waker = ctx.clone();
                std::thread::spawn(move || {
                    let _ = sender.send(capture::grab_desktop());
                    waker.request_repaint();
                });
                self.answer = Some(receiver);
            }
            return None;
        };
        match answer.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(CaptureError::Failed(
                "The screenshot request stopped unexpectedly.".to_owned(),
            ))),
        }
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
    /// The capture this copy of the app was started for.
    request: Request,
    run: Option<ScreenshotRun>,
    /// Keeps the window at its given size instead of going fullscreen, for tries and tests.
    windowed: bool,
    title: String,
    /// The exit status once closed.
    exit_code: Arc<AtomicU8>,
}

/// Starts a new copy of the app, which takes the next picture in its own window. It waits
/// a moment first, so whoever calls this can get its own window off the screen.
fn start_capture(request: Request) -> Result<(), String> {
    // Inside an AppImage the running file disappears when this copy exits.
    let program = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .map_or_else(std::env::current_exe, Ok)
        .map_err(|error| error.to_string())?;
    let mut command = std::process::Command::new(program);
    command.args(request.arguments());
    command.spawn().map_err(|error| error.to_string())?;
    Ok(())
}

impl App {
    fn begin_editing(&mut self, ctx: &egui::Context, mut editor: Editor) {
        editor.request = self.request;
        self.screen = Screen::Edit(Box::new(editor));
        self.become_window(ctx, EDITOR_SIZE, EDITOR_SMALLEST);
    }

    fn go_home(&mut self, ctx: &egui::Context, message: Option<String>) {
        self.screen = Screen::Home(Box::new(Home::new(self.request, message)));
        self.become_window(ctx, home::SIZE, home::SIZE);
    }

    /// Turns the window, which may cover the whole screen, into an ordinary one.
    fn become_window(&self, ctx: &egui::Context, size: egui::Vec2, smallest: egui::Vec2) {
        if !self.windowed {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd(ViewportCommand::Decorations(!titlebar::OWN));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(smallest));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
    }

    fn apply_overlay_action(&mut self, ctx: &egui::Context, action: OverlayAction) {
        match action {
            OverlayAction::Captured(image) => {
                self.begin_editing(ctx, Editor::new(image, Vec::new()));
            }
            OverlayAction::Cancel => self.go_home(ctx, None),
        }
    }

    /// Leaves the capture to a fresh copy of the app and takes this window away at once.
    fn hand_over(&mut self, ctx: &egui::Context, request: Request) {
        self.request = request;
        match start_capture(request) {
            Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(error) => {
                self.go_home(ctx, Some(format!("Could not start the capture: {error}")));
            }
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
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        titlebar::release_after_drag(ctx, raw);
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
            Screen::Home(_) | Screen::Capture(_) | Screen::AskingPermission(_) => {
                format!("{APP_NAME} {VERSION}")
            }
            Screen::Edit(editor) => editor.title(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        match &mut self.screen {
            Screen::Home(home) => match home.ui(&ctx, ui) {
                Some(HomeAction::Capture(request)) => self.hand_over(&ctx, request),
                Some(HomeAction::Open(path)) => match Editor::open(&path) {
                    Ok(editor) => self.begin_editing(&ctx, editor),
                    Err(error) => self.screen = home_message(self.request, error),
                },
                None => {}
            },
            Screen::Capture(overlay) => {
                if let Some(action) = overlay.ui(&ctx, ui) {
                    self.apply_overlay_action(&ctx, action);
                }
            }
            Screen::AskingPermission(asking) => {
                let action = asking.overlay.ui(&ctx, ui);
                let answer = asking.poll(&ctx);
                if let Some(action) = action {
                    self.apply_overlay_action(&ctx, action);
                } else if let Some(answer) = answer {
                    match answer {
                        // This picture shows this window, so the real one comes from a fresh start.
                        Ok(_) => {
                            let request = asking.request;
                            self.hand_over(&ctx, request);
                        }
                        Err(error) => self.go_home(&ctx, Some(error.to_string())),
                    }
                }
            }
            Screen::Edit(editor) => match editor.ui(&ctx, ui) {
                Some(EditorAction::Quit) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Some(EditorAction::NewScreenshot(request)) => {
                    // This window keeps its picture, out of the way of the next one.
                    match start_capture(request) {
                        Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                        Err(error) => {
                            editor.show_status(format!("Could not start a new capture: {error}"));
                        }
                    }
                }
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
            StartView::Home => home_screen(options.request()),
            StartView::Capture => Screen::Capture(Box::new(Overlay::new(
                Some(shot),
                None,
                options.request().method,
            ))),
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
            Err(error) => home_message(options.request(), error),
        };
    }
    if options.capture.is_none() {
        return home_screen(options.request());
    }

    // Taken before any window exists, so this app can't get in its own picture.
    // Waiting without a window also leaves the focus alone, so menus stay open.
    std::thread::sleep(Duration::from_secs(options.delay.into()).max(WINDOW_HIDES));
    from_desktop(capture::grab_desktop(), options.request())
}

fn home_screen(request: Request) -> Screen {
    Screen::Home(Box::new(Home::new(request, None)))
}

fn home_message(request: Request, message: String) -> Screen {
    Screen::Home(Box::new(Home::new(request, Some(message))))
}

/// The screen after asking for the whole desktop.
fn from_desktop(result: Result<Captured, CaptureError>, request: Request) -> Screen {
    match result {
        // With nothing left to choose, the picture goes straight to the editor.
        Ok(shot)
            if request.method == Method::All
                || request.method == Method::Display && shot.monitors.len() < 2 =>
        {
            let mut editor = Editor::new(shot.image, Vec::new());
            editor.request = request;
            Screen::Edit(Box::new(editor))
        }
        Ok(shot) => Screen::Capture(Box::new(Overlay::new(Some(shot), None, request.method))),
        Err(CaptureError::Refused) => {
            Screen::AskingPermission(Box::new(AskingPermission::new(request)))
        }
        Err(error) => home_message(request, error.to_string()),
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
    let (size, smallest) = match first {
        Screen::Home(_) => (home::SIZE, home::SIZE),
        _ => (EDITOR_SIZE, EDITOR_SMALLEST),
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("{APP_NAME} {VERSION}"))
        .with_app_id("shotcraft")
        .with_icon(window_icon())
        .with_decorations(!titlebar::OWN)
        .with_inner_size(size)
        .with_min_inner_size(smallest);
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
    let request = options.request();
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
                request,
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
    fn a_plain_start_captures_nothing_and_offers_the_choices() {
        let options = parse(&[]).unwrap();
        assert_eq!(options, Options::default());
        assert!(matches!(
            build_screen(&options, StartView::Capture),
            Screen::Home(_)
        ));
    }

    #[test]
    fn a_new_copy_understands_the_request_it_is_given() {
        for method in Method::EVERY {
            let request = Request { method, delay: 3 };
            let options = parse_args(request.arguments().into_iter().map(Into::into)).unwrap();
            assert_eq!(options.capture, Some(method));
            assert_eq!(options.request(), request);
        }
        assert!(parse(&["--capture"]).is_err());
        assert!(parse(&["--capture", "everything"]).is_err());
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

    fn request(method: Method) -> Request {
        Request { method, delay: 0 }
    }

    #[test]
    fn methods_with_a_choice_left_open_the_capture_screen() {
        for method in [Method::Window, Method::Rectangle, Method::Freeform] {
            assert!(matches!(
                from_desktop(shot(), request(method)),
                Screen::Capture(_)
            ));
        }
        let mut two = shot().unwrap();
        two.monitors.push(two.monitors[0]);
        assert!(matches!(
            from_desktop(Ok(two), request(Method::Display)),
            Screen::Capture(_)
        ));
    }

    #[test]
    fn everything_or_the_only_display_goes_straight_to_the_editor() {
        for method in [Method::All, Method::Display] {
            match from_desktop(shot(), request(method)) {
                Screen::Edit(editor) => assert_eq!(editor.request.method, method),
                _ => panic!("expected the editor"),
            }
        }
    }

    #[test]
    fn a_refusal_asks_for_permission_from_this_apps_own_window() {
        let screen = from_desktop(Err(CaptureError::Refused), request(Method::All));
        assert!(matches!(screen, Screen::AskingPermission(_)));
        assert!(screen.is_capture(), "it opens like the capture screen");
    }

    #[test]
    fn a_failure_explains_itself_on_the_start_window() {
        let failure = Err(CaptureError::Failed("no display".into()));
        let screen = from_desktop(failure, request(Method::Window));
        assert!(matches!(screen, Screen::Home(_)));
    }

    #[test]
    fn the_picker_option_is_gone() {
        assert!(parse(&["--picker"]).is_err());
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
