// Port of KiCad 10.0.8 common/widgets/progress_reporter_base.cpp (PROGRESS_REPORTER_BASE): the phase, the progress
// within it, the message and the cancel flag that a check on its own thread shares with the window.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use crate::background_jobs::BackgroundJob;

#[derive(Default)]
struct Mirror(Option<Arc<BackgroundJob>>);

impl std::fmt::Debug for Mirror {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Mirror")
    }
}

#[derive(Default)]
struct Watch(Option<Box<dyn Fn() -> bool + Send + Sync>>);

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Watch")
    }
}

#[derive(Debug, Default)]
pub struct ProgressReporter {
    mirror: Mirror,
    watch: Watch,
    phase: AtomicI32,
    num_phases: AtomicI32,
    progress: AtomicI32,
    max_progress: AtomicI32,
    cancelled: AtomicBool,
    message: Mutex<String>,
}

impl ProgressReporter {
    pub fn new(num_phases: i32) -> ProgressReporter {
        ProgressReporter { num_phases: AtomicI32::new(num_phases), max_progress: AtomicI32::new(1000), ..ProgressReporter::default() }
    }

    pub fn mirrored_to(num_phases: i32, job: Arc<BackgroundJob>) -> ProgressReporter {
        ProgressReporter { mirror: Mirror(Some(job)), ..ProgressReporter::new(num_phases) }
    }

    pub fn watching(stop: impl Fn() -> bool + Send + Sync + 'static) -> ProgressReporter {
        ProgressReporter { watch: Watch(Some(Box::new(stop))), ..ProgressReporter::new(0) }
    }

    fn mirrored(&self) {
        if let Some(job) = &self.mirror.0 {
            job.report(&self.message());
            job.set_current_progress(self.fraction().unwrap_or(0.0));
        }
    }

    pub fn advance_phase(&self, message: &str) {
        self.phase.fetch_add(1, Ordering::Relaxed);
        self.progress.store(0, Ordering::Relaxed);
        *self.message.lock().expect("the message lock is not poisoned") = message.to_string();
        self.mirrored();
    }

    pub fn report(&self, message: &str) {
        *self.message.lock().expect("the message lock is not poisoned") = message.to_string();
        self.mirrored();
    }

    pub fn set_max_progress(&self, max_progress: i32) {
        self.max_progress.store(max_progress, Ordering::Relaxed);
    }

    pub fn advance_progress(&self) {
        self.progress.fetch_add(1, Ordering::Relaxed);
        self.mirrored();
    }

    pub fn set_current_progress(&self, progress: f64) {
        self.max_progress.store(1000, Ordering::Relaxed);
        self.progress.store((progress * 1000.0) as i32, Ordering::Relaxed);
        self.mirrored();
    }

    pub fn fraction(&self) -> Option<f64> {
        let phases = self.num_phases.load(Ordering::Relaxed);
        let max = self.max_progress.load(Ordering::Relaxed);
        (phases > 0 && max > 0).then(|| {
            let within = f64::from(self.progress.load(Ordering::Relaxed)) / f64::from(max);
            ((f64::from(self.phase.load(Ordering::Relaxed) - 1).max(0.0) + within) / f64::from(phases)).clamp(0.0, 1.0)
        })
    }

    pub fn message(&self) -> String {
        self.message.lock().expect("the message lock is not poisoned").clone()
    }

    pub fn shows_progress(&self) -> bool {
        self.num_phases.load(Ordering::Relaxed) > 0
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed) || self.watch.0.as_ref().is_some_and(|stop| stop())
    }

    pub fn keep_refreshing(&self) -> bool {
        !self.is_cancelled()
    }
}
