//! Audio plugin hosting (VST3 and, on macOS, Audio Unit).
//!
//! FL Studio itself is available as an Audio Unit on macOS, and the
//! plugins it hosts are normally VST2/VST3/AU. VST2 is a retired SDK and is
//! deliberately not implemented; VST3 and AU cover the modern plugins on
//! this machine. FL's *native* Fruity plugins are not VST/AU at all — they
//! only run inside FL — so the browser reports them separately and the
//! engine never pretends to load them.
//!
//! A plugin slot lives in the session as a plain [`PluginRef`] (format,
//! path/id, category, parameters and opaque state). Rendering instantiates
//! the plugin, activates a stereo layout, applies the saved state and
//! parameters, processes the track in 512-frame blocks, then tears it down.
//! That keeps the offline mix deterministic and lets the same chain run for
//! playback, stems and export.

use serde::{Deserialize, Serialize};
use truce_rack::core::{Event, EventBody, MidiData, Plugin, PluginCore};
use truce_rack::core::editor::{PluginEditor, WindowHandle};
use truce_rack::core::scanner::PluginScanner;
use std::path::{Path, PathBuf};
use crate::daw::session::MidiNote;

const BLOCK: usize = 512;

/// One insert in a track's chain, persisted with the session.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PluginRef {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub unique_id: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub has_editor: bool,
    #[serde(default)]
    pub bypass: bool,
    /// Opaque plugin state from `PluginCore::save_state`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state: Vec<u8>,
    #[serde(default)]
    pub params: Vec<PluginParam>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PluginParam {
    pub id: u32,
    pub value: f64,
}

/// A parameter, for the inspector UI (not persisted).
#[derive(Clone, Debug, Default)]
pub struct PluginParameter {
    pub id: u32,
    pub name: String,
    pub short_name: String,
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub value: f64,
    pub step_count: u32,
}

#[derive(Clone, Debug)]
pub struct FlNative {
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct ScanReport {
    pub plugins: Vec<PluginRef>,
    pub errors: Vec<String>,
    pub au: usize,
    pub vst3: usize,
    pub fl_native: Vec<FlNative>,
    pub fl_installed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ChainReport {
    pub processed: Vec<String>,
    pub errors: Vec<String>,
}

impl PluginRef {
    pub fn from_info(info: &truce_rack::core::PluginInfo) -> PluginRef {
        PluginRef {
            name: info.name.clone(),
            vendor: info.vendor.clone(),
            format: info.format.to_string(),
            unique_id: info.unique_id.clone(),
            path: info.path.to_string_lossy().replace('\\', "/"),
            category: category_name(info.category),
            version: info.version,
            has_editor: info.has_editor,
            ..Default::default()
        }
    }

    pub fn info(&self) -> truce_rack::core::PluginInfo {
        truce_rack::core::PluginInfo {
            name: self.name.clone(),
            vendor: self.vendor.clone(),
            version: self.version,
            category: category_from_str(&self.category),
            path: PathBuf::from(&self.path),
            unique_id: self.unique_id.clone(),
            format: match self.format.as_str() {
                "au" => "au",
                _ => "vst3",
            },
            has_editor: self.has_editor,
            accepts_midi: self.category == "instrument" || self.category == "note effect",
        }
    }

    pub fn is_effect(&self) -> bool {
        matches!(self.category.as_str(), "effect" | "analyzer" | "tool")
    }

    pub fn is_fl_studio(&self) -> bool {
        self.name.to_lowercase().contains("fl studio")
    }

    pub fn param(&self, id: u32) -> Option<f64> {
        self.params.iter().find(|p| p.id == id).map(|p| p.value)
    }

    pub fn set_param(&mut self, id: u32, value: f64) {
        if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
            p.value = value;
        } else {
            self.params.push(PluginParam { id, value });
        }
    }

    pub fn label(&self) -> String {
        if self.vendor.is_empty() {
            format!("{} [{}]", self.name, self.format)
        } else {
            format!("{} · {} [{}]", self.name, self.vendor, self.format)
        }
    }
}

fn category_name(c: truce_rack::core::PluginCategory) -> String {
    use truce_rack::core::PluginCategory::*;
    match c {
        Effect => "effect",
        Instrument => "instrument",
        NoteEffect => "note effect",
        Analyzer => "analyzer",
        Tool => "tool",
    }
    .into()
}

fn category_from_str(s: &str) -> truce_rack::core::PluginCategory {
    use truce_rack::core::PluginCategory::*;
    match s {
        "instrument" => Instrument,
        "note effect" => NoteEffect,
        "analyzer" => Analyzer,
        "tool" => Tool,
        _ => Effect,
    }
}

/// Discover AU + VST3 plugins and the FL Studio installation.
/// This is filesystem/registry work: call it from a worker thread.
pub fn scan_all() -> ScanReport {
    let mut report = ScanReport::default();
    #[cfg(target_vendor = "apple")]
    {
        let scanner = truce_rack::au::AuScanner::new();
        match scanner.scan() {
            Ok(list) => {
                report.au = list.len();
                for info in list {
                    report.plugins.push(PluginRef::from_info(&info));
                }
            }
            Err(e) => report.errors.push(format!("Audio Unit: {e}")),
        }
    }
    {
        let scanner = truce_rack::vst3::Vst3Scanner::new();
        match scanner.scan() {
            Ok(list) => {
                report.vst3 = list.len();
                for info in list {
                    report.plugins.push(PluginRef::from_info(&info));
                }
            }
            Err(e) => report.errors.push(format!("VST3: {e}")),
        }
    }
    report.plugins.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.vendor.cmp(&b.vendor)));
    let (native, installed) = fl_native_plugins();
    report.fl_native = native;
    report.fl_installed = installed;
    report
}

/// Read the FL Studio native plugin folders. These are *not* loadable
/// outside FL; the list is for the browser's note and search.
pub fn fl_native_plugins() -> (Vec<FlNative>, bool) {
    let roots = [
        PathBuf::from("/Applications/FL Studio 20.app/Contents/Resources/FL/Plugins/Fruity"),
        PathBuf::from("/Applications/FL Studio 21.app/Contents/Resources/FL/Plugins/Fruity"),
        PathBuf::from("/Applications/FL Studio 2024.app/Contents/Resources/FL/Plugins/Fruity"),
    ];
    for root in roots {
        if root.is_dir() {
            let mut out = Vec::new();
            for (kind, dir) in [("efeito", "Effects"), ("gerador", "Generators")] {
                let base = root.join(dir);
                let Ok(rd) = std::fs::read_dir(&base) else { continue };
                for e in rd.flatten() {
                    if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        continue;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    if matches!(name.as_str(), "Artwork" | "Data" | "Presets" | "System" | "Control Surface" | "module") {
                        continue;
                    }
                    out.push(FlNative { name, kind: kind.into() });
                }
            }
            out.sort_by(|a, b| a.name.cmp(&b.name));
            return (out, true);
        }
    }
    (Vec::new(), false)
}

fn load_plugin(slot: &PluginRef) -> Result<Box<dyn truce_rack::core::Plugin<f32>>, String> {
    use truce_rack::core::scanner::PluginScanner;
    let info = slot.info();
    match slot.format.as_str() {
        "vst3" => {
            let scanner = truce_rack::vst3::Vst3Scanner::new();
            let p = scanner.load(&info).map_err(|e| format!("{}: {e}", slot.name))?;
            Ok(Box::new(p))
        }
        "au" => {
            #[cfg(target_vendor = "apple")]
            {
                let scanner = truce_rack::au::AuScanner::new();
                let p = scanner.load(&info).map_err(|e| format!("{}: {e}", slot.name))?;
                Ok(Box::new(p))
            }
            #[cfg(not(target_vendor = "apple"))]
            {
                Err(format!("{}: Audio Unit só existe no macOS", slot.name))
            }
        }
        other => Err(format!("{}: formato {other} não suportado", slot.name)),
    }
}

/// Process an interleaved stereo buffer through the chain in order.
pub fn process_chain(samples: &mut [f32], rate: u32, bpm: f64, time_sig: (u32, u32), chain: &[PluginRef]) -> ChainReport {
    let mut report = ChainReport::default();
    if chain.is_empty() || samples.is_empty() {
        return report;
    }
    let rate = rate.max(8000);
    let total = samples.len() / 2;
    let mut in_l = vec![0.0f32; BLOCK];
    let mut in_r = vec![0.0f32; BLOCK];
    let mut out_l = vec![0.0f32; BLOCK];
    let mut out_r = vec![0.0f32; BLOCK];
    for slot in chain {
        if slot.bypass {
            continue;
        }
        if !slot.is_effect() {
            report.errors.push(format!(
                "{} é instrumento ({}); ainda não há faixa MIDI para ele",
                slot.name, slot.category
            ));
            continue;
        }
        let mut plugin = match load_plugin(slot) {
            Ok(p) => p,
            Err(e) => {
                report.errors.push(e);
                continue;
            }
        };
        let Some(layout) = plugin.supported_layouts().first().cloned() else {
            report.errors.push(format!("{}: nenhum layout de áudio", slot.name));
            continue;
        };
        if layout.total_input_channels() != 2 || layout.total_output_channels() != 2 {
            report.errors.push(format!("{}: o layout não é estéreo", slot.name));
            continue;
        }
        if let Err(e) = plugin.activate(layout, rate as f64, BLOCK) {
            report.errors.push(format!("{}: ativar: {e}", slot.name));
            continue;
        }
        if !slot.state.is_empty() {
            if let Err(e) = plugin.load_state(&slot.state) {
                report.errors.push(format!("{}: estado: {e}", slot.name));
            }
        }
        for p in &slot.params {
            let count = plugin.parameter_count();
            for i in 0..count {
                if let Ok(info) = plugin.parameter_info(i) {
                    if info.id == p.id {
                        let _ = plugin.set_parameter(i, p.value);
                        break;
                    }
                }
            }
        }
        let mut pos = 0usize;
        while pos < total {
            let frames = (total - pos).min(BLOCK);
            for f in 0..frames {
                in_l[f] = samples[(pos + f) * 2];
                in_r[f] = samples[(pos + f) * 2 + 1];
                out_l[f] = 0.0;
                out_r[f] = 0.0;
            }
            let inputs: [&[f32]; 2] = [&in_l[..frames], &in_r[..frames]];
            let mut outputs: [&mut [f32]; 2] = [&mut out_l[..frames], &mut out_r[..frames]];
            let bus_in = [truce_rack::core::buffer::BusRange::new(0, 2)];
            let bus_out = [truce_rack::core::buffer::BusRange::new(0, 2)];
            let mut buffer = truce_rack::core::AudioBuffer::new(&inputs, &mut outputs, frames, &bus_in, &bus_out);
            let events = truce_rack::core::EventList::default();
            let mut out_events = truce_rack::core::EventList::default();
            let song_beats = (pos as f64 / rate as f64) * (bpm.max(1.0) / 60.0);
            let transport = truce_rack::core::TransportInfo {
                tempo_bpm: Some(bpm),
                time_signature: Some(time_sig),
                song_position_beats: Some(song_beats),
                song_position_samples: Some(pos as i64),
                bar_start_beats: Some(0.0),
                playing: true,
                recording: false,
                loop_active: false,
            };
            let mut ctx = truce_rack::core::ProcessContext {
                sample_rate: rate as f64,
                max_block_size: BLOCK,
                transport: Some(transport),
                output_events: &mut out_events,
            };
            match plugin.process(&mut buffer, &events, &mut ctx) {
                Ok(_) => {
                    for f in 0..frames {
                        samples[(pos + f) * 2] = out_l[f];
                        samples[(pos + f) * 2 + 1] = out_r[f];
                    }
                }
                Err(e) => {
                    report.errors.push(format!("{}: processar: {e}", slot.name));
                    break;
                }
            }
            pos += frames;
        }
        plugin.deactivate();
        report.processed.push(slot.name.clone());
    }
    report
}

/// Render an instrument (AU/VST3i) from MIDI notes into an interleaved
/// stereo buffer. The instrument receives sample-accurate note-on/off
/// events; the input bus stays silent, as it does on a DAW instrument track.
pub fn process_instrument(samples: &mut [f32], rate: u32, bpm: f64, time_sig: (u32, u32), slot: &PluginRef, notes: &[MidiNote]) -> ChainReport {
    let mut report = ChainReport::default();
    if notes.is_empty() || samples.is_empty() {
        return report;
    }
    if slot.category != "instrument" {
        report.errors.push(format!("{} não é instrumento ({})", slot.name, slot.category));
        return report;
    }
    let rate = rate.max(8000);
    let total = samples.len() / 2;
    let mut plugin = match load_plugin(slot) {
        Ok(p) => p,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    let Some(layout) = plugin.supported_layouts().first().cloned() else {
        report.errors.push(format!("{}: nenhum layout de áudio", slot.name));
        return report;
    };
    if layout.total_input_channels() != 2 || layout.total_output_channels() != 2 {
        report.errors.push(format!("{}: o layout não é estéreo", slot.name));
        return report;
    }
    if let Err(e) = plugin.activate(layout, rate as f64, BLOCK) {
        report.errors.push(format!("{}: ativar: {e}", slot.name));
        return report;
    }
    if !slot.state.is_empty() {
        if let Err(e) = plugin.load_state(&slot.state) {
            report.errors.push(format!("{}: estado: {e}", slot.name));
        }
    }
    for p in &slot.params {
        let count = plugin.parameter_count();
        for i in 0..count {
            if let Ok(info) = plugin.parameter_info(i) {
                if info.id == p.id {
                    let _ = plugin.set_parameter(i, p.value);
                    break;
                }
            }
        }
    }
    // (frame, is_on, key, velocity); note-offs first at the same frame.
    let mut events: Vec<(u64, bool, u8, u8)> = Vec::with_capacity(notes.len() * 2);
    for n in notes {
        let on = (n.start.max(0.0) * rate as f64).round() as u64;
        let off = ((n.start.max(0.0) + n.duration.max(0.001)) * rate as f64).round().max(on as f64 + 1.0) as u64;
        events.push((on, true, n.key.min(127), n.velocity.clamp(1, 127)));
        events.push((off, false, n.key.min(127), 0));
    }
    events.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

    let mut in_l = vec![0.0f32; BLOCK];
    let mut in_r = vec![0.0f32; BLOCK];
    let mut out_l = vec![0.0f32; BLOCK];
    let mut out_r = vec![0.0f32; BLOCK];
    let mut event_list = truce_rack::core::EventList::default();
    let mut ei = 0usize;
    let mut pos = 0usize;
    while pos < total {
        let frames = (total - pos).min(BLOCK);
        event_list.clear();
        while ei < events.len() && events[ei].0 < (pos + frames) as u64 {
            let (frame, on, key, velocity) = events[ei];
            if frame >= pos as u64 {
                let body = if on {
                    MidiData::NoteOn { channel: 0, note: key, velocity }
                } else {
                    MidiData::NoteOff { channel: 0, note: key, velocity: 0 }
                };
                event_list.push(Event { sample_offset: (frame - pos as u64) as u32, body: EventBody::Midi(body) });
            }
            ei += 1;
        }
        for f in 0..frames {
            in_l[f] = 0.0;
            in_r[f] = 0.0;
            out_l[f] = 0.0;
            out_r[f] = 0.0;
        }
        let inputs: [&[f32]; 2] = [&in_l[..frames], &in_r[..frames]];
        let mut outputs: [&mut [f32]; 2] = [&mut out_l[..frames], &mut out_r[..frames]];
        let bus_in = [truce_rack::core::buffer::BusRange::new(0, 2)];
        let bus_out = [truce_rack::core::buffer::BusRange::new(0, 2)];
        let mut buffer = truce_rack::core::AudioBuffer::new(&inputs, &mut outputs, frames, &bus_in, &bus_out);
        let mut out_events = truce_rack::core::EventList::default();
        let song_beats = (pos as f64 / rate as f64) * (bpm.max(1.0) / 60.0);
        let transport = truce_rack::core::TransportInfo {
            tempo_bpm: Some(bpm),
            time_signature: Some(time_sig),
            song_position_beats: Some(song_beats),
            song_position_samples: Some(pos as i64),
            bar_start_beats: Some(0.0),
            playing: true,
            recording: false,
            loop_active: false,
        };
        let mut ctx = truce_rack::core::ProcessContext {
            sample_rate: rate as f64,
            max_block_size: BLOCK,
            transport: Some(transport),
            output_events: &mut out_events,
        };
        match plugin.process(&mut buffer, &event_list, &mut ctx) {
            Ok(_) => {
                for f in 0..frames {
                    samples[(pos + f) * 2] += out_l[f];
                    samples[(pos + f) * 2 + 1] += out_r[f];
                }
            }
            Err(e) => {
                report.errors.push(format!("{}: processar: {e}", slot.name));
                break;
            }
        }
        pos += frames;
    }
    plugin.deactivate();
    report.processed.push(slot.name.clone());
    report
}

/// Enumerate the parameters of an instantiated plugin, for the inspector.
/// Loading/activating is plugin code: call from a worker thread.
pub fn parameters(slot: &PluginRef) -> Result<Vec<PluginParameter>, String> {
    let mut plugin = load_plugin(slot)?;
    let Some(layout) = plugin.supported_layouts().first().cloned() else {
        return Err(format!("{}: nenhum layout de áudio", slot.name));
    };
    plugin.activate(layout, 48000.0, BLOCK).map_err(|e| format!("{}: {e}", slot.name))?;
    if !slot.state.is_empty() {
        let _ = plugin.load_state(&slot.state);
    }
    let count = plugin.parameter_count().min(400);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let Ok(info) = plugin.parameter_info(i) else { continue };
        if info.flags.contains(truce_rack::core::info::ParameterFlags::HIDDEN) {
            continue;
        }
        let value = plugin.parameter_value(i).unwrap_or(info.default);
        out.push(PluginParameter {
            id: info.id,
            name: info.name,
            short_name: info.short_name,
            unit: info.unit,
            min: info.min,
            max: info.max,
            default: info.default,
            value: slot.param(info.id).unwrap_or(value),
            step_count: info.step_count,
        });
    }
    plugin.deactivate();
    Ok(out)
}

/// Ask a plugin for its opaque state blob.
pub fn capture_state(slot: &PluginRef) -> Result<Vec<u8>, String> {
    let mut plugin = load_plugin(slot)?;
    let Some(layout) = plugin.supported_layouts().first().cloned() else {
        return Err(format!("{}: nenhum layout de áudio", slot.name));
    };
    plugin.activate(layout, 48000.0, BLOCK).map_err(|e| format!("{}: {e}", slot.name))?;
    let state = plugin.save_state().map_err(|e| format!("{}: {e}", slot.name))?;
    plugin.deactivate();
    Ok(state)
}

/// The path of the FL Studio native installation, if found.
pub fn fl_studio_path() -> Option<PathBuf> {
    for p in [
        "/Applications/FL Studio 20.app",
        "/Applications/FL Studio 21.app",
        "/Applications/FL Studio 2024.app",
    ] {
        let p = PathBuf::from(p);
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

/// Convenience for tests and the example: a ref from a scanned AU.
#[cfg(target_vendor = "apple")]
pub fn find_au(name: &str) -> Option<PluginRef> {
    use truce_rack::core::scanner::PluginScanner;
    let scanner = truce_rack::au::AuScanner::new();
    let list = scanner.scan().ok()?;
    list.into_iter().find(|p| p.name.to_lowercase().contains(&name.to_lowercase())).map(|p| PluginRef::from_info(&p))
}

/// Serialize a chain for the plugin cache/debug.
pub fn chain_json(chain: &[PluginRef]) -> String {
    serde_json::to_string_pretty(chain).unwrap_or_default()
}

/// A plugin instance kept alive while its native editor is open.
/// This is UI-thread state; audio rendering keeps using the session's
/// `PluginRef` and `state` captured after the editor configured the plugin.
pub struct NativeEditor {
    plugin: Box<dyn Plugin<f32>>,
    #[allow(dead_code)]
    rate: u32,
}

impl NativeEditor {
    /// Load, activate and open the plugin's native editor into `parent`
    /// (an `NSView*` on macOS).
    pub fn open(slot: &PluginRef, parent: *mut std::ffi::c_void, scale: f64) -> Result<NativeEditor, String> {
        #[cfg(target_vendor = "apple")]
        {
            let mut plugin = load_plugin(slot)?;
            let Some(layout) = plugin.supported_layouts().first().cloned() else {
                return Err(format!("{}: nenhum layout de áudio", slot.name));
            };
            plugin.activate(layout, 48000.0, BLOCK).map_err(|e| format!("{}: {e}", slot.name))?;
            let Some(editor) = plugin.editor() else {
                return Err(format!("{} não expõe editor nativo", slot.name));
            };
            editor.open(WindowHandle::NSView(parent), scale).map_err(|e| format!("{}: editor: {e}", slot.name))?;
            editor.show();
            Ok(NativeEditor { plugin, rate: 48000 })
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            let _ = (slot, parent, scale);
            Err("editor nativo AU só existe no macOS".into())
        }
    }

    pub fn size(&mut self) -> Option<(u32, u32)> {
        self.plugin.editor()?.size()
    }

    pub fn set_size(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        self.plugin.editor()?.set_size(width, height)
    }

    pub fn close(&mut self) {
        if let Some(e) = self.plugin.editor() {
            e.close();
        }
        self.plugin.deactivate();
    }

    pub fn save_state(&mut self) -> Result<Vec<u8>, String> {
        self.plugin.save_state().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_slot_volta_do_json_com_parametros_e_estado() {
        let mut p = PluginRef {
            name: "Teste".into(),
            vendor: "Techne".into(),
            format: "vst3".into(),
            unique_id: "abc".into(),
            path: "/x.vst3".into(),
            category: "effect".into(),
            ..Default::default()
        };
        p.set_param(7, 0.5);
        p.state = vec![1, 2, 3];
        let text = serde_json::to_string(&p).unwrap();
        let back: PluginRef = serde_json::from_str(&text).unwrap();
        assert_eq!(back.name, "Teste");
        assert_eq!(back.param(7), Some(0.5));
        assert_eq!(back.state, vec![1, 2, 3]);
        assert!(back.is_effect());
    }

    #[test]
    fn a_cadeia_vazia_nao_mexe_no_audio() {
        let mut s = vec![0.1, -0.1, 0.2, -0.2];
        let r = process_chain(&mut s, 48000, 130.0, (4, 4), &[]);
        assert!(r.processed.is_empty());
        assert_eq!(s, vec![0.1, -0.1, 0.2, -0.2]);
    }
}
