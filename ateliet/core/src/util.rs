//! Small platform helpers shared by the core.

use std::ffi::OsStr;
use std::process::Command;

/// A command for an external console program (ffmpeg, tar, gallery-dl…).
/// On Windows the GUI app must not flash a console window for each one.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}
