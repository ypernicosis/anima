//! A video wallpaper: AVFoundation decodes the file on a background queue and
//! publishes the latest frame as BGRA. Rust copies it at its own pace, which
//! keeps the egui thread free and lets the wallpaper be blurred and clipped
//! like any other image.

#[cfg(target_os = "macos")]
mod platform {
    use eframe::egui::ColorImage;
    use std::ffi::{c_char, c_int, c_ulong, c_void, CStr, CString};
    use std::path::Path;

    extern "C" {
        fn ateliet_wallpaper_video_create(path: *const c_char, max_width: c_int) -> *mut c_void;
        fn ateliet_wallpaper_video_read(handle: *mut c_void, dst: *mut u8, capacity: c_int, w: *mut c_int, h: *mut c_int, stride: *mut c_int, serial: *mut c_ulong) -> c_int;
        fn ateliet_wallpaper_video_error(handle: *mut c_void) -> *mut c_char;
        fn ateliet_wallpaper_video_free(value: *mut c_char);
        fn ateliet_wallpaper_video_destroy(handle: *mut c_void);
    }

    pub struct Video {
        handle: std::ptr::NonNull<c_void>,
        buffer: Vec<u8>,
        serial: u64,
    }

    // AppKit/AVFoundation objects stay on the main thread for creation and
    // destruction; the native worker only touches its own queue. The wrapper is
    // used from the window thread.
    impl Video {
        pub fn open(path: &Path, max_width: u32) -> Result<Self, String> {
            let text = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
            // SAFETY: called on the window thread; the native controller starts
            // its own decode queue and returns a retained handle.
            let handle = std::ptr::NonNull::new(unsafe { ateliet_wallpaper_video_create(text.as_ptr(), max_width as c_int) }).ok_or("Não foi possível abrir o vídeo do fundo.")?;
            Ok(Self { handle, buffer: Vec::new(), serial: 0 })
        }

        pub fn error(&self) -> String {
            // SAFETY: returns a malloc-owned UTF-8 string, released below.
            unsafe {
                let value = ateliet_wallpaper_video_error(self.handle.as_ptr());
                if value.is_null() {
                    return String::new();
                }
                let text = CStr::from_ptr(value).to_string_lossy().into_owned();
                ateliet_wallpaper_video_free(value);
                text
            }
        }

        /// The next frame, if the decoder published one since the last call.
        pub fn next(&mut self) -> Option<ColorImage> {
            loop {
                if self.buffer.is_empty() {
                    // enough for the largest frame the bridge can publish
                    self.buffer = vec![0u8; 1280 * 1280 * 4];
                }
                let (mut w, mut h, mut stride) = (0, 0, 0);
                let mut serial = self.serial as c_ulong;
                // SAFETY: live handle; destination has capacity bytes.
                let result = unsafe {
                    ateliet_wallpaper_video_read(self.handle.as_ptr(), self.buffer.as_mut_ptr(), self.buffer.len() as c_int, &mut w, &mut h, &mut stride, &mut serial)
                };
                match result {
                    1 if w > 0 && h > 0 && stride >= w * 4 => {
                        self.serial = serial as u64;
                        let (w, h, stride) = (w as usize, h as usize, stride as usize);
                        let mut rgba = Vec::with_capacity(w * h * 4);
                        for y in 0..h {
                            let row = &self.buffer[y * stride..y * stride + w * 4];
                            for px in row.chunks_exact(4) {
                                rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                            }
                        }
                        return Some(ColorImage::from_rgba_unmultiplied([w, h], &rgba));
                    }
                    -1 if w > 0 && h > 0 => {
                        let need = w as usize * h as usize * 4;
                        if self.buffer.len() >= need {
                            return None;
                        }
                        self.buffer.resize(need, 0);
                    }
                    _ => return None,
                }
            }
        }
    }

    impl Drop for Video {
        fn drop(&mut self) {
            // SAFETY: consumes the retained reference from create.
            unsafe { ateliet_wallpaper_video_destroy(self.handle.as_ptr()) };
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use eframe::egui::ColorImage;
    use std::path::Path;

    pub struct Video;
    impl Video {
        pub fn open(_: &Path, _: u32) -> Result<Self, String> {
            Err("O vídeo de fundo está disponível no macOS. Use uma cena animada ou uma imagem.".into())
        }
        pub fn error(&self) -> String {
            String::new()
        }
        pub fn next(&mut self) -> Option<ColorImage> {
            None
        }
    }
}

pub use platform::Video;
