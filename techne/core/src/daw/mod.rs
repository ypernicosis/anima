//! The audio engine: containers, waveforms, sessions, MIDI and the renderer.
//!
//! The modules are independent of the window system and of rodio, so the
//! exact same mix can be rendered by a test, by the app's player, or by an
//! export job. The studio UI lives in `src/studios/audio.rs`.

pub mod import;
pub mod meta;
pub mod midi;
pub mod peaks;
pub mod plugin;
pub mod render;
pub mod session;
pub mod transcribe;
pub mod wav;

pub use import::{base_dir, import_folder, Imported};
pub use meta::MediaInfo;
pub use peaks::Peaks;
pub use plugin::{PluginParameter, PluginRef, ScanReport};
pub use render::{Depth, MixReport, RenderOptions};
pub use session::{Clip, Marker, MidiNote, Session, Track};
