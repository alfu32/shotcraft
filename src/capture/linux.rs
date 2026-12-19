//! Linux: X11 is read directly; Wayland only allows screenshots through the desktop portal.

use egui::{Pos2, Rect, Vec2, pos2, vec2};
use image::RgbaImage;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, MapState, VisualClass, Window,
    WindowClass,
};
use zbus::zvariant::{OwnedValue, Value};

use super::{CaptureError, Captured, WindowInfo};

fn failed(reason: impl std::fmt::Display) -> CaptureError {
    CaptureError::Failed(reason.to_string())
}

fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|value| value == "wayland")
}

pub fn grab_desktop() -> Result<Captured, CaptureError> {
    if wayland_session() {
        // The X11 compatibility layer on Wayland only shows a black root window.
        return portal_screenshot(Duration::from_secs(120));
    }
    match grab_x11() {
        Ok(captured) => Ok(captured),
        Err(x11) => portal_screenshot(Duration::from_secs(120))
            .map_err(|portal| failed(format!("{x11}; the desktop portal also failed: {portal}"))),
    }
}

// ---- Desktop portal ----

fn portal_screenshot(timeout: Duration) -> Result<Captured, CaptureError> {
    let (sender, receiver) = mpsc::channel();
    // Runs on its own thread because waiting for the answer has no timeout of its own.
    std::thread::spawn(move || {
        let _ = sender.send(portal_request());
    });
    let uri = receiver
        .recv_timeout(timeout)
        .map_err(|_| failed("The desktop did not answer the screenshot request in time."))??;
    let path =
        uri_to_path(&uri).ok_or_else(|| failed(format!("Unexpected picture address: {uri}")))?;
    let image = image::open(&path)
        .map_err(|error| failed(format!("Could not read {}: {error}", path.display())))?
        .to_rgba8();
    let mut captured = whole_picture(image);
    let size = vec2(
        captured.image.width() as f32,
        captured.image.height() as f32,
    );
    if let Some(monitors) = xwayland_monitors().and_then(|found| fit_monitors(&found, size)) {
        captured.monitors = monitors;
    }
    Ok(captured)
}

fn whole_picture(image: RgbaImage) -> Captured {
    let rect = Rect::from_min_size(
        pos2(0.0, 0.0),
        vec2(image.width() as f32, image.height() as f32),
    );
    Captured {
        image,
        monitors: vec![rect],
        windows: Vec::new(),
    }
}

/// The portal doesn't say where each display is, but the X11 compatibility layer does.
fn xwayland_monitors() -> Option<Vec<Rect>> {
    let (connection, screen_number) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen_number)?.root;
    x11_monitors(&connection, root)
}

/// Scales the displays onto a picture of them all. Gives up if the shapes don't agree.
fn fit_monitors(monitors: &[Rect], picture: Vec2) -> Option<Vec<Rect>> {
    let all = monitors.iter().copied().reduce(Rect::union)?;
    if all.width() < 1.0 || all.height() < 1.0 {
        return None;
    }
    let scale = picture / all.size();
    if (scale.x / scale.y - 1.0).abs() > 0.01 {
        return None;
    }
    let place = |p: Pos2| ((p - all.min) * scale).to_pos2();
    Some(
        monitors
            .iter()
            .map(|monitor| Rect::from_min_max(place(monitor.min), place(monitor.max)))
            .collect(),
    )
}

fn uri_to_path(uri: &str) -> Option<std::path::PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let decoded = percent_encoding::percent_decode_str(rest)
        .decode_utf8()
        .ok()?;
    Some(std::path::PathBuf::from(decoded.into_owned()))
}

/// Asks the portal for a screenshot and returns the address of the file it wrote.
fn portal_request() -> Result<String, CaptureError> {
    let connection = zbus::blocking::Connection::session()
        .map_err(|error| failed(format!("Could not reach the desktop session: {error}")))?;
    let token = format!("shotcraft{}", std::process::id());
    let sender = connection
        .unique_name()
        .ok_or_else(|| failed("The desktop session gave no connection name."))?
        .trim_start_matches(':')
        .replace('.', "_");
    let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

    // Subscribe before asking, otherwise a fast answer could be missed.
    let request = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        request_path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .map_err(failed)?;
    let mut responses = request.receive_signal("Response").map_err(failed)?;

    let portal = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Screenshot",
    )
    .map_err(failed)?;
    let mut options: HashMap<&str, Value> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("modal", Value::from(false));
    // Never the desktop's own screenshot screen: the capture screen is this app's.
    options.insert("interactive", Value::from(false));
    portal
        .call_method("Screenshot", &("", options))
        .map_err(|error| {
            failed(format!(
                "This desktop does not offer the screenshot service: {error}"
            ))
        })?;

    let message = responses
        .next()
        .ok_or_else(|| failed("The desktop closed the screenshot request."))?;
    let (code, results): (u32, HashMap<String, OwnedValue>) =
        message.body().deserialize().map_err(failed)?;
    match code {
        0 => {}
        1 => return Err(CaptureError::Cancelled),
        _ => return Err(CaptureError::Refused),
    }
    let uri = results
        .get("uri")
        .ok_or_else(|| failed("The desktop returned no picture."))?;
    <&str>::try_from(uri)
        .map(str::to_owned)
        .map_err(|_| failed("The desktop returned an unreadable picture address."))
}

// ---- X11 ----

fn grab_x11() -> Result<Captured, String> {
    let (connection, screen_number) =
        x11rb::connect(None).map_err(|error| format!("No X11 display: {error}"))?;
    let setup = connection.setup();
    let screen = &setup.roots[screen_number];
    let root = screen.root;
    let (width, height) = (screen.width_in_pixels, screen.height_in_pixels);

    let reply = connection
        .get_image(ImageFormat::Z_PIXMAP, root, 0, 0, width, height, !0)
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| format!("The display refused to share its picture: {error}"))?;

    let visual = screen
        .allowed_depths
        .iter()
        .flat_map(|depth| &depth.visuals)
        .find(|visual| visual.visual_id == reply.visual)
        .ok_or("The display uses an unknown colour format.")?;
    if visual.class != VisualClass::TRUE_COLOR && visual.class != VisualClass::DIRECT_COLOR {
        return Err("The display uses an unsupported colour format.".into());
    }
    let bits = setup
        .pixmap_formats
        .iter()
        .find(|format| format.depth == reply.depth)
        .map(|format| format.bits_per_pixel)
        .ok_or("The display uses an unknown pixel size.")?;

    let image = convert_pixels(
        &reply.data,
        width as u32,
        height as u32,
        bits,
        setup.image_byte_order == ImageOrder::MSB_FIRST,
        (visual.red_mask, visual.green_mask, visual.blue_mask),
    )?;

    let monitors = x11_monitors(&connection, root).unwrap_or_default();
    let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(width as f32, height as f32));
    Ok(Captured {
        image,
        monitors: if monitors.is_empty() {
            vec![bounds]
        } else {
            monitors
        },
        windows: x11_windows(&connection, root, bounds).unwrap_or_default(),
    })
}

fn channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let value = (pixel & mask) >> mask.trailing_zeros();
    let top = mask >> mask.trailing_zeros();
    (value * 255 / top) as u8
}

/// Turns raw display pixels into ordinary red-green-blue-alpha pixels.
fn convert_pixels(
    data: &[u8],
    width: u32,
    height: u32,
    bits_per_pixel: u8,
    big_endian: bool,
    masks: (u32, u32, u32),
) -> Result<RgbaImage, String> {
    let step = match bits_per_pixel {
        32 => 4,
        16 => 2,
        other => return Err(format!("{other}-bit displays are not supported.")),
    };
    let needed = width as usize * height as usize * step;
    if data.len() < needed {
        return Err("The display sent an incomplete picture.".into());
    }
    let mut out = Vec::with_capacity(width as usize * height as usize * 4);
    for bytes in data[..needed].chunks_exact(step) {
        let pixel = match (step, big_endian) {
            (4, false) => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            (4, true) => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            (_, false) => u16::from_le_bytes([bytes[0], bytes[1]]) as u32,
            (_, true) => u16::from_be_bytes([bytes[0], bytes[1]]) as u32,
        };
        out.extend_from_slice(&[
            channel(pixel, masks.0),
            channel(pixel, masks.1),
            channel(pixel, masks.2),
            255,
        ]);
    }
    RgbaImage::from_raw(width, height, out).ok_or_else(|| "Picture size mismatch.".to_string())
}

fn x11_monitors(connection: &impl Connection, root: Window) -> Option<Vec<Rect>> {
    let reply = connection
        .randr_get_monitors(root, true)
        .ok()?
        .reply()
        .ok()?;
    Some(
        reply
            .monitors
            .iter()
            .map(|monitor| {
                Rect::from_min_size(
                    pos2(monitor.x as f32, monitor.y as f32),
                    vec2(monitor.width as f32, monitor.height as f32),
                )
            })
            .collect(),
    )
}

fn atom(connection: &impl Connection, name: &str) -> Option<u32> {
    Some(
        connection
            .intern_atom(false, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom,
    )
}

fn window_list(connection: &impl Connection, root: Window, name: &str) -> Option<Vec<Window>> {
    let property = connection
        .get_property(
            false,
            root,
            atom(connection, name)?,
            AtomEnum::WINDOW,
            0,
            4096,
        )
        .ok()?
        .reply()
        .ok()?;
    let list: Vec<Window> = property.value32()?.collect();
    (!list.is_empty()).then_some(list)
}

fn window_title(connection: &impl Connection, window: Window) -> String {
    let read = |property: u32, kind: u32| -> Option<String> {
        let reply = connection
            .get_property(false, window, property, kind, 0, 512)
            .ok()?
            .reply()
            .ok()?;
        (!reply.value.is_empty()).then(|| String::from_utf8_lossy(&reply.value).into_owned())
    };
    atom(connection, "_NET_WM_NAME")
        .zip(atom(connection, "UTF8_STRING"))
        .and_then(|(name, kind)| read(name, kind))
        .or_else(|| read(AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()))
        .unwrap_or_default()
}

/// The window's area on screen, including the title bar drawn around it.
fn window_rect(connection: &impl Connection, root: Window, window: Window) -> Option<Rect> {
    let attributes = connection
        .get_window_attributes(window)
        .ok()?
        .reply()
        .ok()?;
    if attributes.map_state != MapState::VIEWABLE || attributes.class != WindowClass::INPUT_OUTPUT {
        return None;
    }
    let geometry = connection.get_geometry(window).ok()?.reply().ok()?;
    let origin = connection
        .translate_coordinates(window, root, 0, 0)
        .ok()?
        .reply()
        .ok()?;
    let mut rect = Rect::from_min_size(
        pos2(origin.dst_x as f32, origin.dst_y as f32),
        vec2(geometry.width as f32, geometry.height as f32),
    );
    if let Some(extents) = atom(connection, "_NET_FRAME_EXTENTS")
        .and_then(|name| {
            connection
                .get_property(false, window, name, AtomEnum::CARDINAL, 0, 4)
                .ok()
        })
        .and_then(|cookie| cookie.reply().ok())
        .and_then(|reply| reply.value32().map(|values| values.collect::<Vec<u32>>()))
        && let [left, right, top, bottom] = extents[..]
    {
        rect.min -= vec2(left as f32, top as f32);
        rect.max += vec2(right as f32, bottom as f32);
    }
    Some(rect)
}

/// Lists visible windows, topmost first.
fn x11_windows(
    connection: &impl Connection,
    root: Window,
    bounds: Rect,
) -> Option<Vec<WindowInfo>> {
    let managed = window_list(connection, root, "_NET_CLIENT_LIST_STACKING")
        .or_else(|| window_list(connection, root, "_NET_CLIENT_LIST"));
    let stack = match managed {
        Some(list) => list,
        // Without a window manager, the root's children are the windows.
        None => connection.query_tree(root).ok()?.reply().ok()?.children,
    };
    Some(
        stack
            .into_iter()
            .rev()
            .filter_map(|window| {
                let rect = window_rect(connection, root, window)?.intersect(bounds);
                (rect.width() >= 8.0 && rect.height() >= 8.0).then(|| WindowInfo {
                    title: window_title(connection, window),
                    rect,
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn little_endian_32_bit_pixels_become_rgba() {
        let image = convert_pixels(
            &[0x30, 0x20, 0x10, 0x00],
            1,
            1,
            32,
            false,
            (0x00ff_0000, 0x0000_ff00, 0x0000_00ff),
        )
        .unwrap();
        assert_eq!(image.get_pixel(0, 0).0, [0x10, 0x20, 0x30, 255]);
    }

    #[test]
    fn big_endian_32_bit_pixels_become_rgba() {
        let image = convert_pixels(
            &[0x00, 0x10, 0x20, 0x30],
            1,
            1,
            32,
            true,
            (0x00ff_0000, 0x0000_ff00, 0x0000_00ff),
        )
        .unwrap();
        assert_eq!(image.get_pixel(0, 0).0, [0x10, 0x20, 0x30, 255]);
    }

    #[test]
    fn sixteen_bit_pixels_reach_full_brightness() {
        let image =
            convert_pixels(&[0xff, 0xff], 1, 1, 16, false, (0xf800, 0x07e0, 0x001f)).unwrap();
        assert_eq!(image.get_pixel(0, 0).0, [255, 255, 255, 255]);
    }

    #[test]
    fn a_short_picture_is_an_error_not_a_crash() {
        assert!(convert_pixels(&[0; 4], 2, 2, 32, false, (0xff0000, 0xff00, 0xff)).is_err());
        assert!(convert_pixels(&[0; 64], 2, 2, 24, false, (0xff0000, 0xff00, 0xff)).is_err());
    }

    #[test]
    fn displays_are_placed_on_the_desktop_picture() {
        let displays = [
            Rect::from_min_size(pos2(0.0, 376.0), vec2(1920.0, 1080.0)),
            Rect::from_min_size(pos2(1920.0, 0.0), vec2(1920.0, 1080.0)),
        ];
        let same = fit_monitors(&displays, vec2(3840.0, 1456.0)).unwrap();
        assert_eq!(same, displays);
        let doubled = fit_monitors(&displays, vec2(7680.0, 2912.0)).unwrap();
        assert_eq!(doubled[1].min, pos2(3840.0, 0.0));
        assert_eq!(doubled[0].size(), vec2(3840.0, 2160.0));
        assert!(fit_monitors(&displays, vec2(1920.0, 1080.0)).is_none());
        assert!(fit_monitors(&[], vec2(1920.0, 1080.0)).is_none());
    }

    #[test]
    fn picture_addresses_are_decoded() {
        assert_eq!(
            uri_to_path("file:///home/me/My%20Pictures/shot%20%C8%99.png").unwrap(),
            std::path::PathBuf::from("/home/me/My Pictures/shot ș.png")
        );
        assert_eq!(uri_to_path("https://example.com/a.png"), None);
    }

    /// Talks to a stand-in screenshot service on a private session bus, so the real
    /// request and answer are exercised without touching this computer's desktop.
    /// Run with: dbus-run-session -- cargo test portal -- --ignored
    #[test]
    #[ignore = "needs a private bus: run under dbus-run-session"]
    fn the_portal_answer_is_read_back_as_a_picture() {
        let directory =
            std::env::temp_dir().join(format!("shotcraft-portal-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("from portal.png");
        RgbaImage::from_pixel(32, 24, image::Rgba([1, 2, 3, 255]))
            .save(&file)
            .unwrap();
        let uri = format!("file://{}", file.display()).replace(' ', "%20");

        let service = portal_stand_in::start(uri);
        let captured = portal_screenshot(Duration::from_secs(10)).unwrap();
        assert_eq!(captured.image.dimensions(), (32, 24));
        assert_eq!(captured.image.get_pixel(0, 0).0, [1, 2, 3, 255]);
        assert_eq!(captured.monitors.len(), 1);
        assert!(captured.windows.is_empty());

        service.answer_code(1);
        assert_eq!(
            portal_screenshot(Duration::from_secs(10)).err(),
            Some(CaptureError::Cancelled)
        );

        // What GNOME answers when the asking app doesn't have focus.
        service.answer_code(2);
        assert_eq!(
            portal_screenshot(Duration::from_secs(10)).err(),
            Some(CaptureError::Refused)
        );
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&directory).unwrap();
    }

    mod portal_stand_in {
        use std::collections::HashMap;
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::sync::{Arc, Mutex};
        use zbus::object_server::SignalEmitter;
        use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

        struct Screenshot {
            uri: String,
            code: Arc<AtomicU32>,
        }

        #[zbus::interface(name = "org.freedesktop.portal.Screenshot")]
        impl Screenshot {
            async fn screenshot(
                &self,
                #[zbus(header)] header: zbus::message::Header<'_>,
                #[zbus(connection)] connection: &zbus::Connection,
                _parent: &str,
                options: HashMap<String, Value<'_>>,
            ) -> zbus::fdo::Result<OwnedObjectPath> {
                let token = match options.get("handle_token") {
                    Some(Value::Str(token)) => token.to_string(),
                    _ => return Err(zbus::fdo::Error::InvalidArgs("no token".into())),
                };
                let sender = header
                    .sender()
                    .unwrap()
                    .trim_start_matches(':')
                    .replace('.', "_");
                let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
                let object = ObjectPath::try_from(path.as_str()).unwrap();
                let mut results: HashMap<&str, Value> = HashMap::new();
                results.insert("uri", Value::from(self.uri.as_str()));
                SignalEmitter::new(connection, object.clone())
                    .unwrap()
                    .emit(
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(self.code.load(Ordering::SeqCst), results),
                    )
                    .await
                    .unwrap();
                Ok(object.into())
            }
        }

        pub struct Service {
            code: Arc<AtomicU32>,
            _connection: Mutex<zbus::blocking::Connection>,
        }

        impl Service {
            pub fn answer_code(&self, code: u32) {
                self.code.store(code, Ordering::SeqCst);
            }
        }

        pub fn start(uri: String) -> Service {
            let code = Arc::new(AtomicU32::new(0));
            let connection = zbus::blocking::connection::Builder::session()
                .unwrap()
                .name("org.freedesktop.portal.Desktop")
                .unwrap()
                .serve_at(
                    "/org/freedesktop/portal/desktop",
                    Screenshot {
                        uri,
                        code: code.clone(),
                    },
                )
                .unwrap()
                .build()
                .unwrap();
            Service {
                code,
                _connection: Mutex::new(connection),
            }
        }
    }
}
