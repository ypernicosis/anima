#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn show(message: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (text, caption) = (wide(message), wide("Kelvin"));
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10) };
}

#[cfg(not(windows))]
fn show(_message: &str) {}

fn main() {
    std::process::exit(kelvin_launcher::run(kelvin_launcher::Role::Gui, show));
}
