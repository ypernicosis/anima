//! Cinema engine services around the frame renderer: the persistent render
//! queue, the proxy mode shared by preview and export, and the library of
//! named effect presets.
//!
//! Everything here serialises to the vault's config folder
//! (`.anima/techne/`) and is pure enough to test without a window:
//!
//! - `cinema-queue.json` — the render queue (jobs, status, progress, output);
//! - `cinema.json` — preferences (proxy mode and the user's effect presets).

use crate::compositor::{Comp, Effect, Layer};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A subpasta do techne dentro da pasta de configuração do cofre.
pub const CONFIG_SUBDIR: &str = "techne";

/// A pasta onde os estúdios do techne guardam seu estado.
pub fn config_dir(root: &Path) -> PathBuf {
    crate::vault::config_dir(root).join(CONFIG_SUBDIR)
}

pub const QUEUE_FILE: &str = "cinema-queue.json";
pub const PREFS_FILE: &str = "cinema.json";

// ── Proxy mode ─────────────────────────────────────────────────────────────

/// How much the preview (and a render made in proxy mode) shrinks the
/// composition. Off is full resolution; Half and Quarter divide both sides so
/// the frame has a quarter or a sixteenth of the pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    #[default]
    Off,
    Half,
    Quarter,
}

impl ProxyMode {
    pub const ALL: [ProxyMode; 3] = [ProxyMode::Off, ProxyMode::Half, ProxyMode::Quarter];

    /// The linear scale applied to both dimensions.
    pub fn scale(self) -> f32 {
        match self {
            ProxyMode::Off => 1.0,
            ProxyMode::Half => 0.5,
            ProxyMode::Quarter => 0.25,
        }
    }

    pub fn on(self) -> bool {
        self != ProxyMode::Off
    }

    pub fn label(self) -> &'static str {
        match self {
            ProxyMode::Off => "completo",
            ProxyMode::Half => "proxy 1/2",
            ProxyMode::Quarter => "proxy 1/4",
        }
    }

    /// Cycles `completo → proxy 1/2 → proxy 1/4 → completo`.
    pub fn next(self) -> ProxyMode {
        match self {
            ProxyMode::Off => ProxyMode::Half,
            ProxyMode::Half => ProxyMode::Quarter,
            ProxyMode::Quarter => ProxyMode::Off,
        }
    }

    /// Rendered dimensions for a `w`×`h` composition in this mode. Even and
    /// at least 2, the same rule the encoder uses.
    pub fn dims(self, w: u32, h: u32) -> (u32, u32) {
        let s = self.scale();
        let dw = (((w as f32 * s).round() as u32) & !1).max(2);
        let dh = (((h as f32 * s).round() as u32) & !1).max(2);
        (dw, dh)
    }

    /// The preview render scale: the old fit scale (`720 / width`, clamped to
    /// 0.2..1.0) times the proxy factor. `render` then produces a smaller
    /// pixmap, and the viewer stretches it over the same frame.
    pub fn preview_scale(self, comp_width: u32) -> f32 {
        let base = (720.0 / comp_width.max(1) as f32).clamp(0.2, 1.0);
        (base * self.scale()).clamp(0.05, 1.0)
    }

    /// Proxy frames trade linear filtering for nearest: cheaper to sample,
    /// and the coarser pixels are honest about being a proxy.
    pub fn nearest(self) -> bool {
        self.on()
    }
}

// ── Render queue ───────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Done,
    Failed,
}

impl JobStatus {
    pub fn label(self) -> &'static str {
        match self {
            JobStatus::Queued => "na fila",
            JobStatus::Running => "renderizando",
            JobStatus::Done => "pronto",
            JobStatus::Failed => "falhou",
        }
    }
}

/// One render job: which composition, where it goes, how it was configured,
/// and where it stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderJob {
    pub id: u64,
    /// The composition's display name at the time it was queued.
    pub name: String,
    /// Vault-relative composition path (`.comp.json`, `.ecproj` or `.tcinema`).
    pub comp: String,
    /// Vault-relative output file.
    pub output: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration: f64,
    #[serde(default)]
    pub proxy: ProxyMode,
    pub status: JobStatus,
    /// 0.0..=1.0 while running, 1.0 when done.
    #[serde(default)]
    pub progress: f32,
    #[serde(default)]
    pub error: Option<String>,
    /// Snapshot of the project's output settings (codec/bitrate/resolution)
    /// at the time it was queued. Missing on jobs written by older versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<crate::nle::ExportSettings>,
}

impl RenderJob {
    /// Output dimensions this job will write, applying its proxy and the
    /// snapshotted resolution override (when present).
    pub fn dims(&self) -> (u32, u32) {
        let (bw, bh) = self
            .settings
            .as_ref()
            .map(|s| s.base_dims(self.width, self.height))
            .unwrap_or((self.width, self.height));
        self.proxy.dims(bw, bh)
    }
}

/// The queue as a whole. Stored as `.anima/techne/cinema-queue.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RenderQueue {
    #[serde(default)]
    pub jobs: Vec<RenderJob>,
    #[serde(default)]
    pub next_id: u64,
}

impl RenderQueue {
    pub fn path(root: &Path) -> PathBuf {
        config_dir(root).join(QUEUE_FILE)
    }

    /// Loads the queue from the vault. A job that was `Running` when the app
    /// closed is put back at the head of the queue (`Queued`, progress 0) so
    /// the next pump resumes it. A missing or corrupt file is an empty queue.
    pub fn load(root: &Path) -> RenderQueue {
        let mut q = std::fs::read_to_string(Self::path(root))
            .ok()
            .and_then(|text| serde_json::from_str::<RenderQueue>(&text).ok())
            .unwrap_or_default();
        q.requeue_interrupted();
        q
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::vault::write_atomic(&Self::path(root), &text).map_err(|e| e.to_string())
    }

    fn mint_id(&mut self) -> u64 {
        let max = self.jobs.iter().map(|j| j.id).max().unwrap_or(0);
        let id = self.next_id.max(max + 1).max(1);
        self.next_id = id + 1;
        id
    }

    /// Queues a composition as it is now. The job remembers the proxy mode
    /// and dimensions chosen at that moment.
    pub fn enqueue(&mut self, comp: &Comp, comp_rel: &str, output: &str, proxy: ProxyMode) -> u64 {
        let id = self.mint_id();
        self.jobs.push(RenderJob {
            id,
            name: comp.name.clone(),
            comp: comp_rel.to_string(),
            output: output.to_string(),
            width: comp.width,
            height: comp.height,
            fps: comp.fps,
            duration: comp.duration,
            proxy,
            status: JobStatus::Queued,
            progress: 0.0,
            error: None,
            settings: Some(comp.export.clone()),
        });
        id
    }

    pub fn get(&self, id: u64) -> Option<&RenderJob> {
        self.jobs.iter().find(|j| j.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut RenderJob> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.jobs.iter().position(|j| j.id == id)
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.jobs.len();
        self.jobs.retain(|j| j.id != id);
        before != self.jobs.len()
    }

    /// Moves a job one place earlier (`delta < 0`) or later (`delta > 0`).
    pub fn reorder(&mut self, id: u64, delta: i32) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let to = (from as i32 + delta).clamp(0, self.jobs.len() as i32 - 1) as usize;
        if to == from {
            return false;
        }
        let job = self.jobs.remove(from);
        self.jobs.insert(to, job);
        true
    }

    /// Sends a finished or failed job back to the queue ("render again").
    /// A job that is currently running cannot be requeued.
    pub fn requeue(&mut self, id: u64) -> bool {
        let Some(job) = self.get_mut(id) else {
            return false;
        };
        if job.status == JobStatus::Running {
            return false;
        }
        job.status = JobStatus::Queued;
        job.progress = 0.0;
        job.error = None;
        true
    }

    /// Every `Running` job becomes `Queued` again with progress reset. Returns
    /// how many were interrupted. This is the resume-after-restart rule.
    pub fn requeue_interrupted(&mut self) -> usize {
        let mut interrupted = Vec::new();
        let mut rest = Vec::new();
        for mut job in self.jobs.drain(..) {
            if job.status == JobStatus::Running {
                job.status = JobStatus::Queued;
                job.progress = 0.0;
                job.error = None;
                interrupted.push(job);
            } else {
                rest.push(job);
            }
        }
        // interrupted jobs go to the front so they resume first; everything
        // else keeps the order the person gave it
        let n = interrupted.len();
        interrupted.extend(rest);
        self.jobs = interrupted;
        n
    }

    /// The first job waiting for the worker.
    pub fn next_queued(&self) -> Option<&RenderJob> {
        self.jobs
            .iter()
            .find(|j| j.status == JobStatus::Queued && !j.comp.is_empty())
    }

    pub fn pending(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.status == JobStatus::Queued)
            .count()
    }

    pub fn running(&self) -> Option<u64> {
        self.jobs
            .iter()
            .find(|j| j.status == JobStatus::Running)
            .map(|j| j.id)
    }

    pub fn start(&mut self, id: u64) -> bool {
        let Some(job) = self.get_mut(id) else {
            return false;
        };
        if job.status != JobStatus::Queued {
            return false;
        }
        job.status = JobStatus::Running;
        job.progress = 0.0;
        job.error = None;
        true
    }

    pub fn set_progress(&mut self, id: u64, progress: f32) -> bool {
        let Some(job) = self.get_mut(id) else {
            return false;
        };
        if job.status != JobStatus::Running {
            return false;
        }
        let p = progress.clamp(0.0, 1.0);
        if (p - job.progress).abs() < 1e-6 {
            return false;
        }
        job.progress = p;
        true
    }

    pub fn mark_done(&mut self, id: u64) -> bool {
        let Some(job) = self.get_mut(id) else {
            return false;
        };
        job.status = JobStatus::Done;
        job.progress = 1.0;
        job.error = None;
        true
    }

    pub fn mark_failed(&mut self, id: u64, error: &str) -> bool {
        let Some(job) = self.get_mut(id) else {
            return false;
        };
        job.status = JobStatus::Failed;
        job.error = Some(error.to_string());
        true
    }
}

// ── Named effect presets ───────────────────────────────────────────────────

/// A named stack of effects, e.g. "bruma" = blur + glow. Builtins ship with
/// the app; the user's own are saved in the vault config.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NamedPreset {
    pub name: String,
    pub effects: Vec<Effect>,
}

impl PartialEq for NamedPreset {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && serde_json::to_value(&self.effects).ok() == serde_json::to_value(&other.effects).ok()
    }
}

/// The presets that ship with the studio. They are combinations, not single
/// effects: the single-effect catalogue stays in the cinema panel.
pub fn builtin_presets() -> Vec<NamedPreset> {
    vec![
        NamedPreset {
            name: "bruma".into(),
            effects: vec![
                Effect::Blur { radius: 10.0 },
                Effect::Glow {
                    radius: 28.0,
                    intensity: 0.5,
                    color: [0.82, 0.9, 1.0, 1.0],
                },
            ],
        },
        NamedPreset {
            name: "sombra longa".into(),
            effects: vec![Effect::Shadow {
                radius: 24.0,
                dx: 18.0,
                dy: 26.0,
                color: [0.0, 0.0, 0.0, 0.55],
            }],
        },
        NamedPreset {
            name: "recorte de luz".into(),
            effects: vec![
                Effect::RimLight {
                    settings: crate::sprite_light::Settings::default(),
                },
                Effect::Glow {
                    radius: 16.0,
                    intensity: 0.35,
                    color: [0.62, 0.85, 1.0, 1.0],
                },
            ],
        },
        NamedPreset {
            name: "zine".into(),
            effects: vec![
                Effect::Halftone {
                    settings: crate::halftone::Halftone::default(),
                },
                Effect::TornEdges {
                    settings: crate::halftone::TornEdges::default(),
                },
            ],
        },
    ]
}

/// Builtins plus the user's named presets. Saved as part of `cinema.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EffectLibrary {
    #[serde(default)]
    pub user: Vec<NamedPreset>,
}

impl EffectLibrary {
    pub fn new() -> EffectLibrary {
        EffectLibrary::default()
    }

    /// Builtins first, then the user's (most recent last).
    pub fn all(&self) -> Vec<NamedPreset> {
        let mut out = builtin_presets();
        out.extend(self.user.iter().cloned());
        out
    }

    /// Looks a preset up by name (trimmed, case-insensitive). A user preset
    /// with the same name as a builtin wins, so it can be overridden.
    pub fn find(&self, name: &str) -> Option<NamedPreset> {
        let key = name.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        self.user
            .iter()
            .find(|p| p.name.to_lowercase() == key)
            .cloned()
            .or_else(|| {
                builtin_presets()
                    .into_iter()
                    .find(|p| p.name.to_lowercase() == key)
            })
    }

    pub fn is_user(&self, name: &str) -> bool {
        let key = name.trim().to_lowercase();
        self.user.iter().any(|p| p.name.to_lowercase() == key)
    }

    /// Saves the layer's current effect stack under `name`, replacing a
    /// previous user preset with the same name.
    pub fn save_user(&mut self, name: &str, effects: &[Effect]) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("dê um nome ao preset.".into());
        }
        if effects.is_empty() {
            return Err("a camada não tem efeitos para guardar.".into());
        }
        let key = name.to_lowercase();
        let preset = NamedPreset {
            name: name.to_string(),
            effects: effects.to_vec(),
        };
        if let Some(pos) = self.user.iter().position(|p| p.name.to_lowercase() == key) {
            self.user[pos] = preset;
        } else {
            self.user.push(preset);
        }
        Ok(())
    }

    /// Deletes a user preset. Builtins cannot be deleted, so deleting one
    /// returns false.
    pub fn delete_user(&mut self, name: &str) -> bool {
        let key = name.trim().to_lowercase();
        let before = self.user.len();
        self.user.retain(|p| p.name.to_lowercase() != key);
        before != self.user.len()
    }

    /// Appends a preset's effects to the layer, in order, and returns how
    /// many were added. `None` when no preset has that name.
    pub fn apply(&self, name: &str, layer: &mut Layer) -> Option<usize> {
        let preset = self.find(name)?;
        let n = preset.effects.len();
        layer.effects.extend(preset.effects);
        Some(n)
    }
}

/// Preferences kept in `.anima/techne/cinema.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CinemaPrefs {
    #[serde(default)]
    pub proxy: ProxyMode,
    #[serde(default)]
    pub presets: EffectLibrary,
}

impl CinemaPrefs {
    pub fn path(root: &Path) -> PathBuf {
        config_dir(root).join(PREFS_FILE)
    }

    pub fn load(root: &Path) -> CinemaPrefs {
        std::fs::read_to_string(Self::path(root))
            .ok()
            .and_then(|text| serde_json::from_str::<CinemaPrefs>(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::vault::write_atomic(&Self::path(root), &text).map_err(|e| e.to_string())
    }
}

// ── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compositor::{Interp, LayerKind};

    fn comp() -> Comp {
        let mut c = Comp::new("curta", 1080, 1920, 30.0, 4.0);
        c.add(LayerKind::Solid {
            color: [1.0, 0.0, 0.0],
        });
        c
    }

    #[test]
    fn a_fila_salva_e_volta_igual() {
        let d = tempfile::tempdir().unwrap();
        let mut q = RenderQueue::default();
        let c = comp();
        let a = q.enqueue(
            &c,
            "Filmes/curta.comp.json",
            "Filmes/curta.mp4",
            ProxyMode::Off,
        );
        let b = q.enqueue(
            &c,
            "Filmes/outra.comp.json",
            "Filmes/outra.mp4",
            ProxyMode::Half,
        );
        let e = q.enqueue(
            &c,
            "Filmes/terceira.comp.json",
            "Filmes/terceira.mp4",
            ProxyMode::Quarter,
        );
        assert_eq!((a, b, e), (1, 2, 3));
        assert!(q.mark_done(a));
        assert!(q.start(b));
        assert!(q.set_progress(b, 0.4));
        assert!(q.mark_failed(e, "sem ffmpeg"));

        let p = RenderQueue::path(d.path());
        q.save(d.path()).unwrap();
        assert!(
            p.is_file(),
            "a fila mora no config do cofre: {}",
            p.display()
        );
        assert!(p.starts_with(d.path().join(crate::vault::CONFIG_DIR).join(CONFIG_SUBDIR)));

        let back = RenderQueue::load(d.path());
        assert_eq!(back.jobs.len(), 3);
        assert_eq!(back.next_id, q.next_id);
        // b was Running when saved: it comes back Queued with progress 0.
        let rb = back.get(b).unwrap();
        assert_eq!(
            rb.status,
            JobStatus::Queued,
            "o trabalho interrompido é retomado"
        );
        assert_eq!(rb.progress, 0.0);
        let ra = back.get(a).unwrap();
        assert_eq!(ra.status, JobStatus::Done);
        assert_eq!(ra.progress, 1.0);
        assert_eq!(ra.output, "Filmes/curta.mp4");
        let re = back.get(e).unwrap();
        assert_eq!(re.status, JobStatus::Failed);
        assert_eq!(re.error.as_deref(), Some("sem ffmpeg"));
        assert_eq!(re.proxy, ProxyMode::Quarter);
        assert_eq!(re.dims(), ProxyMode::Quarter.dims(1080, 1920));
        // the interrupted job was moved to the front so it resumes first
        assert_eq!(back.next_queued().map(|j| j.id), Some(b));
    }

    #[test]
    fn a_fila_retoma_o_trabalho_interrompido() {
        let d = tempfile::tempdir().unwrap();
        let mut q = RenderQueue::default();
        let c = comp();
        let a = q.enqueue(
            &c,
            "Filmes/curta.comp.json",
            "Filmes/curta.mp4",
            ProxyMode::Off,
        );
        let b = q.enqueue(
            &c,
            "Filmes/outra.comp.json",
            "Filmes/outra.mp4",
            ProxyMode::Off,
        );
        q.save(d.path()).unwrap();

        // simulate a crash halfway through job a
        assert!(q.start(a));
        assert!(q.set_progress(a, 0.55));
        q.save(d.path()).unwrap();
        let mut back = RenderQueue::load(d.path());
        assert_eq!(back.running(), None, "nada fica preso em 'renderizando'");
        assert_eq!(back.get(a).unwrap().status, JobStatus::Queued);
        assert_eq!(back.get(a).unwrap().progress, 0.0);
        assert_eq!(back.pending(), 2);

        // pump: take a, render it, then b
        let first = back.next_queued().unwrap().id;
        assert_eq!(first, a);
        assert!(back.start(first));
        assert!(back.set_progress(first, 1.0));
        assert!(back.mark_done(first));
        let next = back.next_queued().unwrap().id;
        assert_eq!(next, b);
        assert!(back.start(next));
        assert!(back.mark_done(next));
        assert_eq!(back.pending(), 0);
        back.save(d.path()).unwrap();
        let again = RenderQueue::load(d.path());
        assert_eq!(again.jobs.len(), 2);
        assert!(again.jobs.iter().all(|j| j.status == JobStatus::Done));
    }

    #[test]
    fn remover_reordenar_e_reexecutar() {
        let mut q = RenderQueue::default();
        let c = comp();
        let a = q.enqueue(&c, "a.comp.json", "a.mp4", ProxyMode::Off);
        let b = q.enqueue(&c, "b.comp.json", "b.mp4", ProxyMode::Off);
        let e = q.enqueue(&c, "c.comp.json", "c.mp4", ProxyMode::Off);

        assert!(q.reorder(e, -2));
        let order = |q: &RenderQueue| q.jobs.iter().map(|j| j.id).collect::<Vec<_>>();
        assert_eq!(order(&q), vec![e, a, b]);
        assert!(q.reorder(e, 1));
        assert_eq!(order(&q), vec![a, e, b]);
        assert!(!q.reorder(a, -1), "já está no topo");
        assert!(!q.reorder(b, 1), "já está no fim");

        assert!(q.start(a));
        assert!(!q.requeue(a), "não reenfileira o que está rodando");
        assert!(q.mark_failed(a, "erro"));
        assert!(q.requeue(a), "falhou: pode rodar de novo");
        assert_eq!(q.get(a).unwrap().status, JobStatus::Queued);
        assert_eq!(q.get(a).unwrap().error, None);
        assert_eq!(q.get(a).unwrap().progress, 0.0);
        assert!(q.mark_done(a));
        assert!(q.requeue(a), "pronto: pode rodar de novo");
        assert_eq!(q.get(a).unwrap().progress, 0.0);

        assert!(q.remove(e));
        assert!(!q.remove(999));
        assert_eq!(order(&q), vec![a, b]);
        assert_eq!(q.next_queued().map(|j| j.id), Some(a));
    }

    #[test]
    fn arquivo_corrompido_vira_fila_vazia() {
        let d = tempfile::tempdir().unwrap();
        let p = RenderQueue::path(d.path());
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "{ isto não é json").unwrap();
        assert_eq!(RenderQueue::load(d.path()), RenderQueue::default());
        let p2 = CinemaPrefs::path(d.path());
        std::fs::write(&p2, "lixo").unwrap();
        assert_eq!(CinemaPrefs::load(d.path()), CinemaPrefs::default());
    }

    #[test]
    fn proxy_reduz_as_dimensoes_e_o_preview() {
        assert_eq!(ProxyMode::Off.dims(1080, 1920), (1080, 1920));
        assert_eq!(ProxyMode::Half.dims(1080, 1920), (540, 960));
        assert_eq!(ProxyMode::Quarter.dims(1080, 1920), (270, 480));
        // even sizes always, and never zero
        assert_eq!(ProxyMode::Half.dims(641, 361), (320, 180));
        assert_eq!(ProxyMode::Quarter.dims(4, 4), (2, 2));

        let full = ProxyMode::Off.preview_scale(1080);
        let half = ProxyMode::Half.preview_scale(1080);
        let quarter = ProxyMode::Quarter.preview_scale(1080);
        assert!((half - full / 2.0).abs() < 1e-6);
        assert!((quarter - full / 4.0).abs() < 1e-6);
        assert!(!ProxyMode::Off.nearest() && ProxyMode::Half.nearest());
        assert_eq!(
            ProxyMode::ALL.iter().fold(ProxyMode::Off, |m, _| m.next()),
            ProxyMode::Off,
            "o ciclo volta ao completo"
        );

        // the render itself shrinks when the preview scale does
        let c = comp();
        let root = tempfile::tempdir().unwrap();
        let mut cache = crate::compositor::RenderCache::default();
        let a = c
            .render(
                root.path(),
                0.0,
                ProxyMode::Off.preview_scale(c.width),
                &mut cache,
            )
            .unwrap();
        let b = c
            .render(
                root.path(),
                0.0,
                ProxyMode::Half.preview_scale(c.width),
                &mut cache,
            )
            .unwrap();
        let e = c
            .render(
                root.path(),
                0.0,
                ProxyMode::Quarter.preview_scale(c.width),
                &mut cache,
            )
            .unwrap();
        assert_eq!((a.width(), a.height()), (720, 1280));
        assert_eq!((b.width(), b.height()), (360, 640));
        assert_eq!((e.width(), e.height()), (180, 320));
        assert_eq!(c.export_dims(ProxyMode::Half), (540, 960));
        assert_eq!(c.export_dims(ProxyMode::Quarter), (270, 480));
    }

    #[test]
    fn presets_de_efeito_salvam_aplicam_e_excluem() {
        let mut lib = EffectLibrary::new();
        let names: Vec<String> = lib.all().into_iter().map(|p| p.name).collect();
        assert!(names.contains(&"bruma".to_string()));
        assert!(names.contains(&"zine".to_string()));
        assert!(lib.find("BRUMA").is_some(), "busca ignora caixa");
        assert!(!lib.is_user("bruma"));

        // apply a builtin to a layer
        let mut layer = Layer::default();
        let n = lib.apply("bruma", &mut layer).unwrap();
        assert_eq!(n, 2);
        assert_eq!(layer.effects.len(), 2);
        assert!(matches!(layer.effects[0], Effect::Blur { .. }));
        assert!(matches!(layer.effects[1], Effect::Glow { .. }));
        assert!(lib.apply("não existe", &mut layer).is_none());
        assert!(!lib.delete_user("bruma"), "builtin não se apaga");
    }

    #[test]
    fn preset_do_usuario_persiste_e_sobrevive_ao_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let mut prefs = CinemaPrefs::default();
        prefs.proxy = ProxyMode::Half;
        assert!(prefs
            .presets
            .save_user("  ", &[Effect::Blur { radius: 4.0 }])
            .is_err());
        assert!(prefs.presets.save_user("meu", &[]).is_err());
        let effects = vec![
            Effect::Blur { radius: 6.0 },
            Effect::Shadow {
                radius: 10.0,
                dx: 4.0,
                dy: 6.0,
                color: [0.0, 0.0, 0.0, 0.6],
            },
        ];
        prefs.presets.save_user("meu traço", &effects).unwrap();
        // saving the same name replaces instead of duplicating
        prefs
            .presets
            .save_user("MEU TRAÇO", &[Effect::Blur { radius: 12.0 }])
            .unwrap();
        assert_eq!(prefs.presets.user.len(), 1);
        assert_eq!(prefs.presets.user[0].name, "MEU TRAÇO");
        prefs.presets.save_user("meu traço", &effects).unwrap();
        assert_eq!(prefs.presets.user.len(), 1);

        let path = CinemaPrefs::path(d.path());
        prefs.save(d.path()).unwrap();
        assert!(path.is_file(), "preferências no config do cofre");
        assert!(path.starts_with(d.path().join(crate::vault::CONFIG_DIR).join(CONFIG_SUBDIR)));

        let back = CinemaPrefs::load(d.path());
        assert_eq!(back.proxy, ProxyMode::Half);
        assert_eq!(back.presets.user, prefs.presets.user);
        let found = back.presets.find("meu traço").expect("o preset volta");
        assert_eq!(found.effects.len(), 2);
        let mut layer = Layer::default();
        assert_eq!(back.presets.apply("meu traço", &mut layer), Some(2));
        assert_eq!(layer.effects.len(), 2);
        assert!(matches!(layer.effects[0], Effect::Blur { radius } if (radius - 6.0).abs() < 1e-6));

        // delete persists too
        let mut edit = back;
        assert!(edit.presets.delete_user("meu traço"));
        edit.save(d.path()).unwrap();
        let after = CinemaPrefs::load(d.path());
        assert!(after.presets.find("meu traço").is_none());
        assert!(after.presets.find("bruma").is_some(), "builtins continuam");
    }

    #[test]
    fn keys_do_compositor_continuam_validos_para_a_fila() {
        // a comp with an animated layer queues with its real duration
        let mut c = comp();
        let i = c.add(LayerKind::Solid {
            color: [0.0, 1.0, 0.0],
        });
        c.layers[i].opacity.set(0.0, 0.0, Interp::Linear);
        c.layers[i].opacity.set(1.0, 100.0, Interp::Linear);
        let mut q = RenderQueue::default();
        let id = q.enqueue(
            &c,
            "Filmes/curta.comp.json",
            "Filmes/curta.mp4",
            ProxyMode::Half,
        );
        let job = q.get(id).unwrap();
        assert_eq!(job.width, 1080);
        assert_eq!(job.duration, 4.0);
        assert_eq!(job.output, "Filmes/curta.mp4");
    }
}
