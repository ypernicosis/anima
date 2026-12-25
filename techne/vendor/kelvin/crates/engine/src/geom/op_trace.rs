use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static ENABLED: OnceLock<bool> = OnceLock::new();

pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("KELVIN_FILL_TRACE").is_some())
}

#[derive(Default)]
struct Total {
    calls: u64,
    nanos: u64,
    longest: u64,
    vertices_in: u64,
    vertices_out: u64,
}

struct Log {
    epoch: Instant,
    totals: HashMap<(String, &'static str), Total>,
    intervals: Vec<(u64, u64)>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

thread_local! {
    static PATH: RefCell<String> = const { RefCell::new(String::new()) };
}

fn with_log<R>(f: impl FnOnce(&mut Log) -> R) -> R {
    let mut guard = LOG.lock().expect("the trace lock is never poisoned");
    f(guard.get_or_insert_with(|| Log { epoch: Instant::now(), totals: HashMap::new(), intervals: Vec::new() }))
}

pub struct Scope {
    keep: usize,
    started: Instant,
}

impl Drop for Scope {
    fn drop(&mut self) {
        let nanos = self.started.elapsed().as_nanos() as u64;
        let path = PATH.with(|path| {
            let mut path = path.borrow_mut();
            let full = path.clone();
            path.truncate(self.keep);
            full
        });
        with_log(|log| {
            let total = log.totals.entry((path, "scope")).or_default();
            total.calls += 1;
            total.nanos += nanos;
            total.longest = total.longest.max(nanos);
        });
    }
}

pub fn scope(name: &str) -> Option<Scope> {
    if !enabled() {
        return None;
    }
    PATH.with(|path| {
        let mut path = path.borrow_mut();
        let keep = path.len();
        path.push('/');
        path.push_str(name);
        Some(Scope { keep, started: Instant::now() })
    })
}

pub fn context() -> String {
    if !enabled() {
        return String::new();
    }
    PATH.with(|path| path.borrow().clone())
}

pub struct Adopted {
    previous: String,
}

impl Drop for Adopted {
    fn drop(&mut self) {
        PATH.with(|path| *path.borrow_mut() = std::mem::take(&mut self.previous));
    }
}

pub fn adopt(context: &str) -> Option<Adopted> {
    if !enabled() {
        return None;
    }
    PATH.with(|path| Some(Adopted { previous: std::mem::replace(&mut *path.borrow_mut(), context.to_string()) }))
}

pub struct Probe {
    name: &'static str,
    started: Instant,
    vertices_in: u64,
}

pub fn start(name: &'static str, vertices_in: impl FnOnce() -> u64) -> Option<Probe> {
    enabled().then(|| Probe { name, started: Instant::now(), vertices_in: vertices_in() })
}

impl Probe {
    pub fn finish(self, vertices_out: u64) {
        let ended = Instant::now();
        let nanos = (ended - self.started).as_nanos() as u64;
        let path = PATH.with(|path| path.borrow().clone());
        with_log(|log| {
            let begin = (self.started - log.epoch).as_micros() as u64;
            let end = (ended - log.epoch).as_micros() as u64;
            log.intervals.push((begin, end));
            let total = log.totals.entry((path, self.name)).or_default();
            total.calls += 1;
            total.nanos += nanos;
            total.longest = total.longest.max(nanos);
            total.vertices_in += self.vertices_in;
            total.vertices_out += vertices_out;
        });
    }
}

pub fn reset() {
    if enabled() {
        *LOG.lock().expect("the trace lock is never poisoned") = None;
        with_log(|_| ());
    }
}

pub fn report(title: &str) {
    if !enabled() {
        return;
    }
    let mut guard = LOG.lock().expect("the trace lock is never poisoned");
    let Some(log) = guard.take() else { return };
    let wall = log.epoch.elapsed().as_secs_f64();
    let mut rows: Vec<(&(String, &'static str), &Total)> = log.totals.iter().collect();
    rows.sort_by(|a, b| b.1.nanos.cmp(&a.1.nanos).then_with(|| a.0.cmp(b.0)));
    let busy: f64 = rows.iter().filter(|((_, name), _)| *name != "scope").map(|(_, t)| t.nanos as f64 / 1e9).sum();
    eprintln!("TRACE {title}: wall {wall:.3} s, traced op time {busy:.3} s, {} ops", log.intervals.len());
    for ((path, name), total) in rows.iter() {
        eprintln!(
            "TRACE {:9.3} s {:7} calls {:9.3} s longest {:12} in {:12} out  {name:<14} {path}",
            total.nanos as f64 / 1e9,
            total.calls,
            total.longest as f64 / 1e9,
            total.vertices_in,
            total.vertices_out,
        );
    }
    let mut events: Vec<(u64, i32)> = log.intervals.iter().flat_map(|&(a, b)| [(a, 1), (b, -1)]).collect();
    events.sort();
    let mut at_level = vec![0u64; 64];
    let (mut level, mut last) = (0i32, 0u64);
    for (time, delta) in events {
        at_level[(level.max(0) as usize).min(63)] += time - last;
        level += delta;
        last = time;
    }
    let total: u64 = at_level.iter().sum::<u64>().max(1);
    let mean: f64 = at_level.iter().enumerate().map(|(k, &t)| k as f64 * t as f64).sum::<f64>() / total as f64;
    let shares: Vec<String> = (0..=32).filter(|&k| at_level[k] * 200 > total).map(|k| format!("{k}:{:.0}%", at_level[k] as f64 * 100.0 / total as f64)).collect();
    eprintln!("TRACE concurrency of traced ops over their span: mean {mean:.2}; share of time at k concurrent ops: {}", shares.join(" "));
}

pub struct Stages(Option<Scope>);

impl Stages {
    pub fn new() -> Stages {
        Stages(None)
    }

    pub fn next(&mut self, name: &str) {
        self.0 = None;
        self.0 = scope(name);
    }
}

impl Default for Stages {
    fn default() -> Stages {
        Stages::new()
    }
}
