use std::sync::OnceLock;
use std::time::Instant;

static EPOCH: OnceLock<Option<Instant>> = OnceLock::new();

pub fn mark(label: &str) {
    let Some(epoch) = EPOCH.get_or_init(|| std::env::var_os("KELVIN_OPEN_TRACE").map(|_| Instant::now())) else { return };
    let thread = std::thread::current();
    eprintln!("trace {:>9.1} cpu {:>9.1} {:<22} {label}", epoch.elapsed().as_secs_f64() * 1000.0, process_cpu_ms(), thread.name().unwrap_or("?"));
}

pub fn enabled() -> bool {
    EPOCH.get_or_init(|| std::env::var_os("KELVIN_OPEN_TRACE").map(|_| Instant::now())).is_some()
}

#[cfg(unix)]
pub fn process_cpu_ms() -> f64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    let usage = unsafe {
        libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr());
        usage.assume_init()
    };
    let seconds = |t: libc::timeval| t.tv_sec as f64 * 1e3 + t.tv_usec as f64 / 1e3;
    seconds(usage.ru_utime) + seconds(usage.ru_stime)
}

#[cfg(windows)]
pub fn process_cpu_ms() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    let done = unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) };
    let ticks = |t: FILETIME| ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64 / 1e4;
    if done == 0 { 0.0 } else { ticks(kernel) + ticks(user) }
}
