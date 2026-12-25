use std::sync::OnceLock;
use std::time::Instant;

fn traced() -> bool {
    static TRACED: OnceLock<bool> = OnceLock::new();
    *TRACED.get_or_init(|| std::env::var_os("KELVIN_DRC_TRACE").is_some())
}

pub struct Phase {
    name: &'static str,
    started: Option<Instant>,
}

pub fn phase(name: &'static str) -> Phase {
    Phase { name, started: traced().then(Instant::now) }
}

impl Drop for Phase {
    fn drop(&mut self) {
        if let Some(started) = self.started {
            eprintln!("phase {}: {:.2} ms", self.name, started.elapsed().as_secs_f64() * 1e3);
        }
    }
}

static ACCRUED: std::sync::Mutex<Vec<(&'static str, u64, u64)>> = std::sync::Mutex::new(Vec::new());

pub struct Accrual {
    name: &'static str,
    started: Option<Instant>,
}

pub fn accrue(name: &'static str) -> Accrual {
    Accrual { name, started: traced().then(Instant::now) }
}

impl Drop for Accrual {
    fn drop(&mut self) {
        if let Some(started) = self.started {
            let nanos = started.elapsed().as_nanos() as u64;
            let mut table = ACCRUED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match table.iter_mut().find(|entry| entry.0 == self.name) {
                Some(entry) => {
                    entry.1 += nanos;
                    entry.2 += 1;
                }
                None => table.push((self.name, nanos, 1)),
            }
        }
    }
}

pub fn report_accrued() {
    if traced() {
        let mut table = ACCRUED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (name, nanos, count) in table.drain(..) {
            eprintln!("accrued {name}: {:.2} ms in {count} calls", nanos as f64 / 1e6);
        }
    }
}
