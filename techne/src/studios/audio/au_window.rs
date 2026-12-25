//! A small native window for Audio Unit editors on macOS.
//!
//! AUv2 editors are Cocoa NSViews. The plugin does not create its own window,
//! so the host gives it one: this module makes an NSWindow, returns its
//! contentView pointer and keeps the window alive while the editor is open.

#![cfg(target_os = "macos")]

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSBackingStoreType, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

pub struct AuWindow {
    window: Retained<NSWindow>,
}

impl AuWindow {
    /// Create a window and return it with the `NSView*` to use as parent.
    pub fn create(
        title: &str,
        width: f32,
        height: f32,
    ) -> Option<(AuWindow, *mut std::ffi::c_void)> {
        let mtm = MainThreadMarker::new()?;
        let rect = NSRect::new(
            NSPoint::new(140.0, 140.0),
            NSSize::new(width as f64, height as f64),
        );
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::Miniaturizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str(title));
        let view = window.contentView()?;
        let ptr = Retained::as_ptr(&view) as *mut std::ffi::c_void;
        window.center();
        window.makeKeyAndOrderFront(None);
        let app = NSApplication::sharedApplication(mtm);
        app.activate();
        Some((AuWindow { window }, ptr))
    }

    pub fn set_size(&self, width: f32, height: f32) {
        self.window
            .setContentSize(NSSize::new(width as f64, height as f64));
    }

    pub fn show(&self) {
        self.window.makeKeyAndOrderFront(None);
    }

    pub fn close(&self) {
        self.window.close();
    }
}
