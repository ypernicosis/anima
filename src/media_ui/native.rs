//! Videos embedded in notes, played by AVKit in a surface over the note.
//!
//! The frames never cross into egui: each embedded video owns a native
//! `AVPlayerView`, placed at the rectangle the note gave it and hidden when
//! the note scrolled it out of sight or a menu covers it. On macOS this
//! works without ffmpeg; elsewhere `media_ui` keeps decoding with ffmpeg.

#[cfg(target_os = "macos")]
mod platform {
    use eframe::egui;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::{c_char, c_double, c_int, c_void, CString};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    extern "C" {
        fn ateliet_inline_is_main() -> bool;
        fn ateliet_inline_create() -> *mut c_void;
        fn ateliet_inline_open(handle: *mut c_void, path: *const c_char);
        fn ateliet_inline_place(handle: *mut c_void, view: *mut c_void, sw: f64, sh: f64,
            vx: f64, vy: f64, vw: f64, vh: f64,
            cx: f64, cy: f64, cw: f64, ch: f64, radius: f64, visible: c_int);
        fn ateliet_inline_status(handle: *mut c_void) -> c_int;
        fn ateliet_inline_size(handle: *mut c_void, w: *mut c_double, h: *mut c_double, seconds: *mut c_double);
        fn ateliet_inline_pause(handle: *mut c_void);
        fn ateliet_inline_destroy(handle: *mut c_void);
    }

    /// A video's readiness, size and length, once AVFoundation knows them.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Probe {
        /// 0 while loading, 1 ready, -1 refused by AVFoundation.
        pub status: i32,
        pub width: f64,
        pub height: f64,
        pub seconds: f64,
    }

    struct Player {
        handle: std::ptr::NonNull<c_void>,
        last_seen: Instant,
    }

    impl Player {
        fn new(path: &Path) -> Option<Player> {
            let handle = std::ptr::NonNull::new(unsafe { ateliet_inline_create() })?;
            let bytes = path.to_string_lossy();
            let Ok(path_c) = CString::new(bytes.as_bytes()) else {
                unsafe { ateliet_inline_destroy(handle.as_ptr()) };
                return None;
            };
            // SAFETY: the controller was just created on this (main) thread;
            // native code copies the UTF-8 path.
            unsafe { ateliet_inline_open(handle.as_ptr(), path_c.as_ptr()) };
            Some(Player { handle, last_seen: Instant::now() })
        }

        fn place(&mut self, frame: &eframe::Frame, screen: egui::Rect, at: Option<(egui::Rect, egui::Rect)>, radius: f32) {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let Ok(window) = frame.window_handle() else { self.pause(); return };
            let RawWindowHandle::AppKit(host) = window.as_raw() else { self.pause(); return };
            let (r, clip) = at.unwrap_or((egui::Rect::from_min_size(screen.min, egui::Vec2::ZERO), egui::Rect::from_min_size(screen.min, egui::Vec2::ZERO)));
            // SAFETY: eframe lends the live AppKit view on this thread for the
            // call; native code keeps it only while the surface is visible.
            unsafe {
                ateliet_inline_place(self.handle.as_ptr(), host.ns_view.as_ptr(),
                    screen.width() as f64, screen.height() as f64,
                    (r.min.x - screen.min.x) as f64, (r.min.y - screen.min.y) as f64,
                    r.width() as f64, r.height() as f64,
                    (clip.min.x - screen.min.x) as f64, (clip.min.y - screen.min.y) as f64,
                    clip.width() as f64, clip.height() as f64,
                    if at.is_some() { radius as f64 } else { 0.0 }, at.is_some() as c_int);
            }
        }

        fn pause(&mut self) { unsafe { ateliet_inline_pause(self.handle.as_ptr()) }; }

        fn probe(&self) -> Probe {
            let mut w = 0.0;
            let mut h = 0.0;
            let mut seconds = 0.0;
            let status = unsafe {
                let s = ateliet_inline_status(self.handle.as_ptr());
                ateliet_inline_size(self.handle.as_ptr(), &mut w, &mut h, &mut seconds);
                s
            };
            Probe { status, width: w, height: h, seconds }
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            // SAFETY: consumes exactly the retained reference from create.
            unsafe { ateliet_inline_destroy(self.handle.as_ptr()) };
        }
    }

    struct Request {
        path: PathBuf,
        rect: egui::Rect,
        clip: egui::Rect,
        radius: f32,
        /// The floating layer that lays this video out (the editing PiP):
        /// it covers its own rectangle and must not count as an obstruction.
        owner: Option<egui::Id>,
    }

    #[derive(Default)]
    struct State {
        requests: Vec<Request>,
        players: HashMap<PathBuf, Player>,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }

    /// A video the note is drawing this frame: where it sits, and the note's
    /// viewport (a video partly scrolled away is not placed).
    pub fn request(path: &Path, rect: egui::Rect, clip: egui::Rect, radius: f32, owner: Option<egui::Id>) {
        STATE.with(|s| s.borrow_mut().requests.push(Request { path: path.to_path_buf(), rect, clip, radius, owner }));
    }

    /// What AVFoundation already knows of a video asked for in an earlier
    /// frame: whether it loaded, its picture shape and its length.
    pub fn probe(path: &Path) -> Option<Probe> {
        STATE.with(|s| s.borrow().players.get(path).map(Player::probe))
    }

    /// Places every video requested this frame and hides the rest. Runs at
    /// the end of the frame so no dialog or menu is left underneath.
    pub fn sync(ctx: &egui::Context, frame: &eframe::Frame) {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let requests = std::mem::take(&mut s.requests);
            let screen = ctx.screen_rect();
            // A visible floating layer (menu, dialog, tooltip) covers the note.
            let layers: Vec<(egui::LayerId, egui::Rect)> = ctx.memory(|m| {
                m.areas().visible_layer_ids().iter().filter_map(|layer| {
                    if layer.order == egui::Order::Background { None } else { m.area_rect(layer.id).map(|r| (*layer, r)) }
                }).collect()
            });
            let mut placed: Vec<&Path> = Vec::new();
            for r in &requests {
                let owner = r.owner.map(|id| egui::LayerId::new(egui::Order::Foreground, id));
                let visible = r.clip.intersects(r.rect)
                    && screen.intersects(r.rect)
                    && !layers.iter().any(|(layer, area)| Some(*layer) != owner && area.intersects(r.rect));
                if !visible || placed.contains(&r.path.as_path()) { continue; }
                if !s.players.contains_key(&r.path) {
                    if let Some(player) = Player::new(&r.path) { s.players.insert(r.path.clone(), player); }
                }
                let Some(player) = s.players.get_mut(&r.path) else { continue };
                player.last_seen = Instant::now();
                player.place(frame, screen, Some((r.rect, r.clip)), r.radius);
                placed.push(&r.path);
            }
            for (path, player) in s.players.iter_mut() {
                if placed.contains(&path.as_path()) { continue; }
                player.place(frame, screen, None, 0.0);
                if player.last_seen.elapsed() > Duration::from_secs(8) { player.pause(); }
            }
            s.players.retain(|_, p| p.last_seen.elapsed() <= Duration::from_secs(8));
            // Loading size and length is asynchronous: ask again soon.
            if placed.iter().any(|p| s.players.get(*p).is_some_and(|p| p.probe().status == 0)) {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        });
    }

    /// Releases every surface (app closing or changing vault).
    pub fn shutdown() {
        STATE.with(|s| s.borrow_mut().players.clear());
    }

    /// Whether this is AppKit's main thread (headless tests are not).
    pub fn on_main_thread() -> bool {
        unsafe { ateliet_inline_is_main() }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use eframe::egui;
    use std::path::Path;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Probe {
        pub status: i32,
        pub width: f64,
        pub height: f64,
        pub seconds: f64,
    }

    pub fn request(_: &Path, _: egui::Rect, _: egui::Rect, _: f32, _: Option<egui::Id>) {}
    pub fn probe(_: &Path) -> Option<Probe> { None }
    pub fn sync(_: &egui::Context, _: &eframe::Frame) {}
    pub fn shutdown() {}
    pub fn on_main_thread() -> bool { false }
}

pub use platform::{on_main_thread, probe, request, shutdown, sync};

/// Whether notes can play a video without ffmpeg (the native macOS surface,
/// only from AppKit's main thread; a headless test keeps the fallback card).
pub fn available() -> bool {
    cfg!(target_os = "macos") && on_main_thread()
}
