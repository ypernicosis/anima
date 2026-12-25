use std::alloc::{GlobalAlloc, Layout};
use std::backtrace::Backtrace;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

pub struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static BLOCKS: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static PROBE: AtomicUsize = AtomicUsize::new(0);
static SAMPLING: AtomicBool = AtomicBool::new(true);
static RATE: AtomicU64 = AtomicU64::new(131_072);
const CLASSES: usize = 40;
static CLASS_BLOCKS: [AtomicUsize; CLASSES] = [const { AtomicUsize::new(0) }; CLASSES];
static CLASS_BYTES: [AtomicUsize; CLASSES] = [const { AtomicUsize::new(0) }; CLASSES];
const FILTER_BITS: u32 = 22;
static FILTER: [AtomicU64; 1 << (FILTER_BITS - 6)] = [const { AtomicU64::new(0) }; 1 << (FILTER_BITS - 6)];

thread_local! {
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static GAP: Cell<i64> = const { Cell::new(0) };
    static SEED: Cell<u64> = const { Cell::new(0) };
}

struct Sample {
    stack: Arc<Backtrace>,
    size: usize,
}

fn samples() -> &'static Mutex<HashMap<usize, Sample>> {
    static SAMPLES: OnceLock<Mutex<HashMap<usize, Sample>>> = OnceLock::new();
    SAMPLES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn totals() -> &'static Mutex<Vec<(Arc<Backtrace>, usize)>> {
    static TOTALS: OnceLock<Mutex<Vec<(Arc<Backtrace>, usize)>>> = OnceLock::new();
    TOTALS.get_or_init(|| Mutex::new(Vec::new()))
}

const SMALL: usize = 16 * 1024;

fn class_of(size: usize) -> usize {
    (usize::BITS - size.leading_zeros()) as usize
}

fn filter_slot(ptr: usize) -> (usize, u64) {
    let hash = ((ptr >> 4) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - FILTER_BITS);
    ((hash >> 6) as usize, 1 << (hash & 63))
}

fn next_gap() -> i64 {
    let seed = SEED.try_with(|seed| {
        let mut x = seed.get();
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15 ^ (seed as *const Cell<u64> as u64);
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        seed.set(x);
        x
    });
    let uniform = ((seed.unwrap_or(1) >> 11) as f64 + 1.0) / (1u64 << 53) as f64;
    (-uniform.ln() * RATE.load(Relaxed) as f64) as i64
}

fn sample(ptr: *mut u8, size: usize) {
    if !SAMPLING.load(Relaxed) {
        return;
    }
    let _ = BUSY.try_with(|busy| {
        if busy.get() {
            return;
        }
        let due = GAP.try_with(|gap| {
            let left = gap.get() - size as i64;
            if left > 0 {
                gap.set(left);
                false
            } else {
                gap.set(next_gap());
                true
            }
        });
        if due != Ok(true) {
            return;
        }
        busy.set(true);
        let stack = Arc::new(Backtrace::force_capture());
        totals().lock().unwrap_or_else(PoisonError::into_inner).push((stack.clone(), size));
        samples().lock().unwrap_or_else(PoisonError::into_inner).insert(ptr as usize, Sample { stack, size });
        let (slot, bit) = filter_slot(ptr as usize);
        FILTER[slot].fetch_or(bit, Relaxed);
        busy.set(false);
    });
}

fn ours() -> bool {
    BUSY.try_with(Cell::get) == Ok(true)
}

fn record(ptr: *mut u8, size: usize) {
    if ours() {
        PROBE.fetch_add(size, Relaxed);
        return;
    }
    let live = LIVE.fetch_add(size, Relaxed) + size;
    BLOCKS.fetch_add(1, Relaxed);
    CLASS_BLOCKS[class_of(size).min(CLASSES - 1)].fetch_add(1, Relaxed);
    CLASS_BYTES[class_of(size).min(CLASSES - 1)].fetch_add(size, Relaxed);
    PEAK.fetch_max(live, Relaxed);
    sample(ptr, size);
}

fn forget(ptr: *mut u8, size: usize) {
    if ours() {
        PROBE.fetch_sub(size, Relaxed);
        return;
    }
    LIVE.fetch_sub(size, Relaxed);
    BLOCKS.fetch_sub(1, Relaxed);
    CLASS_BLOCKS[class_of(size).min(CLASSES - 1)].fetch_sub(1, Relaxed);
    CLASS_BYTES[class_of(size).min(CLASSES - 1)].fetch_sub(size, Relaxed);
    let (slot, bit) = filter_slot(ptr as usize);
    if FILTER[slot].load(Relaxed) & bit == 0 {
        return;
    }
    let _ = BUSY.try_with(|busy| {
        if !busy.get() {
            busy.set(true);
            let removed = samples().lock().unwrap_or_else(PoisonError::into_inner).remove(&(ptr as usize));
            drop(removed);
            busy.set(false);
        }
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { std::alloc::System.alloc(layout) };
        if !ptr.is_null() {
            record(ptr, layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record(ptr, layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        forget(ptr, layout.size());
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        forget(ptr, layout.size());
        let moved = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if moved.is_null() {
            record(ptr, layout.size());
        } else {
            record(moved, new_size);
        }
        moved
    }
}

pub fn live() -> usize {
    LIVE.load(Relaxed)
}

pub fn blocks() -> usize {
    BLOCKS.load(Relaxed)
}

pub fn peak() -> usize {
    PEAK.load(Relaxed)
}

type Census = Vec<(Arc<Backtrace>, usize)>;

fn census() -> Census {
    samples().lock().unwrap_or_else(PoisonError::into_inner).values().map(|sample| (sample.stack.clone(), sample.size)).collect()
}

fn weight(size: usize) -> f64 {
    let rate = RATE.load(Relaxed) as f64;
    size as f64 / (1.0 - (-(size as f64) / rate).exp()).max(f64::MIN_POSITIVE)
}

fn frames(stack: &Backtrace) -> Vec<String> {
    let text = stack.to_string();
    text.lines()
        .filter_map(|line| {
            let (index, name) = line.trim_start().split_once(": ")?;
            index.chars().all(|c| c.is_ascii_digit()).then(|| match name.rfind("::h") {
                Some(at) if name.len() - at == 19 => name[..at].to_string(),
                _ => name.to_string(),
            })
        })
        .filter(|name| !name.contains("kprobe::") && !name.starts_with("std::backtrace") && !name.starts_with("alloc::alloc::") && !name.starts_with("__rust"))
        .take(48)
        .collect()
}

fn stacks_text(tag: &str, census: &Census, out: &mut String) {
    let mut merged: HashMap<Vec<String>, (f64, usize)> = HashMap::new();
    for (stack, size) in census {
        let entry = merged.entry(frames(stack)).or_default();
        entry.0 += weight(*size);
        entry.1 += 1;
    }
    let total: f64 = merged.values().map(|(bytes, _)| bytes).sum();
    let _ = writeln!(out, "{tag}\ttotal\t{total:.0}\tstacks\t{}", merged.len());
    for (frames, (bytes, count)) in merged {
        let _ = writeln!(out, "{tag}\t{bytes:.0}\t{count}\t{}", frames.join(";"));
    }
}

struct Timeline {
    started: Instant,
    points: Vec<(u64, usize, usize)>,
    best: usize,
    best_at: u64,
    at_peak: Census,
}

fn timeline() -> &'static Mutex<Timeline> {
    static TIMELINE: OnceLock<Mutex<Timeline>> = OnceLock::new();
    TIMELINE.get_or_init(|| Mutex::new(Timeline { started: Instant::now(), points: Vec::new(), best: 0, best_at: 0, at_peak: Vec::new() }))
}

static FIRST_FRAME_MS: AtomicU64 = AtomicU64::new(0);
static GPU: OnceLock<fn(&mut String)> = OnceLock::new();

pub fn gpu_report(write: fn(&mut String)) {
    let _ = GPU.set(write);
}

pub fn start() {
    if let Some(rate) = std::env::var("KPROBE_RATE").ok().and_then(|v| v.parse().ok()) {
        RATE.store(rate, Relaxed);
    }
    let _ = BUSY.try_with(|busy| busy.set(true));
    timeline();
    let _ = BUSY.try_with(|busy| busy.set(false));
    std::thread::Builder::new()
        .name("kprobe-timeline".into())
        .spawn(|| {
            let _ = BUSY.try_with(|busy| busy.set(true));
            let mut taken = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(20));
                if let Ok(trigger) = std::env::var("KPROBE_TRIGGER") {
                    let light = format!("{trigger}.light");
                    if std::fs::remove_file(&light).is_ok() {
                        let mut text = String::new();
                        let _ = writeln!(text, "H\tlive\t{}\tblocks\t{}\tpeak\t{}\trate\t{}\tprobe\t{}", live(), blocks(), peak(), RATE.load(Relaxed), PROBE.load(Relaxed));
                        process_text(&mut text);
                        let _ = std::fs::write(format!("{light}.report"), text);
                    }
                }
                if let Ok(trigger) = std::env::var("KPROBE_TRIGGER")
                    && std::fs::remove_file(&trigger).is_ok()
                {
                    taken += 1;
                    let text = report();
                    SAMPLING.store(true, Relaxed);
                    let _ = std::fs::write(format!("{trigger}.report.{taken}"), text);
                }
                let live = live();
                {
                    let mut line = timeline().lock().unwrap_or_else(PoisonError::into_inner);
                    let ms = line.started.elapsed().as_millis() as u64;
                    line.points.push((ms, live, blocks()));
                    if live > line.best + line.best / 100 && live > 64 << 20 && SAMPLING.load(Relaxed) {
                        line.best = live;
                        line.best_at = ms;
                        line.at_peak = census();
                    }
                }
            }
        })
        .expect("the probe thread starts");
}

pub fn first_full_frame() {
    if FIRST_FRAME_MS.load(Relaxed) != 0 {
        return;
    }
    let ms = timeline().lock().unwrap_or_else(PoisonError::into_inner).started.elapsed().as_millis() as u64;
    FIRST_FRAME_MS.store(ms.max(1), Relaxed);
    let Some(rest) = std::env::var("KPROBE_REST").ok().and_then(|v| v.parse::<f64>().ok()) else { return };
    std::thread::Builder::new()
        .name("kprobe-report".into())
        .spawn(move || {
            let _ = BUSY.try_with(|busy| busy.set(true));
            std::thread::sleep(Duration::from_secs_f64(rest));
            let text = report();
            match std::env::var("KPROBE_OUT") {
                Ok(path) => match std::fs::write(&path, &text) {
                    Ok(()) => eprintln!("kprobe: report written"),
                    Err(error) => eprintln!("kprobe: could not write the report to {path}: {error}"),
                },
                Err(_) => {
                    eprint!("{text}");
                    eprintln!("kprobe: report written");
                }
            }
            if std::env::var("KPROBE_EXIT").is_ok() {
                std::process::exit(0);
            }
        })
        .expect("the probe report thread starts");
}

fn report() -> String {
    let mut out = String::new();
    compact_text(&mut out);
    let rest = census();
    let (live_now, blocks_now, peak_now) = (live(), blocks(), peak());
    SAMPLING.store(false, Relaxed);
    let _ = writeln!(out, "H\tlive\t{live_now}\tblocks\t{blocks_now}\tpeak\t{peak_now}\trate\t{}\tprobe\t{}", RATE.load(Relaxed), PROBE.load(Relaxed));
    for class in 0..CLASSES {
        let (count, bytes) = (CLASS_BLOCKS[class].load(Relaxed), CLASS_BYTES[class].load(Relaxed));
        if count > 0 {
            let _ = writeln!(out, "C\t{}\t{count}\t{bytes}", if class == 0 { 0 } else { 1usize << (class - 1) });
        }
    }
    let first = FIRST_FRAME_MS.load(Relaxed);
    let (points, best_at, peak_census) = {
        let mut line = timeline().lock().unwrap_or_else(PoisonError::into_inner);
        (std::mem::take(&mut line.points), line.best_at, std::mem::take(&mut line.at_peak))
    };
    let _ = writeln!(out, "F\tfirst_full_frame_ms\t{first}\tpeak_snapshot_ms\t{best_at}");
    let mut next = 0;
    for &(ms, live, blocks) in &points {
        if ms >= next {
            let _ = writeln!(out, "T\t{ms}\t{live}\t{blocks}");
            next = ms + 250;
        }
    }
    process_text(&mut out);
    gpu_text(&mut out);
    stacks_text("S", &rest, &mut out);
    let small_rest: Census = rest.iter().filter(|(_, size)| *size < SMALL).cloned().collect();
    stacks_text("Q", &small_rest, &mut out);
    let small_total: Census = totals().lock().unwrap_or_else(PoisonError::into_inner).iter().filter(|(_, size)| *size < SMALL).cloned().collect();
    stacks_text("Z", &small_total, &mut out);
    stacks_text("P", &peak_census, &mut out);
    out
}

#[cfg(windows)]
fn compact_text(out: &mut String) {
    use windows_sys::Win32::System::Memory::{GetProcessHeaps, HEAP_SUMMARY, HeapCompact, HeapSummary};
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut heaps = [std::ptr::null_mut(); 64];
    let count = (unsafe { GetProcessHeaps(heaps.len() as u32, heaps.as_mut_ptr()) } as usize).min(64);
    let mut before: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    before.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&mut before as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), before.cb) };
    let _ = writeln!(out, "W1\tbefore_heap_compact_working_set\t{}\tprivate\t{}", before.WorkingSetSize, before.PrivateUsage);
    let largest: usize = heaps.iter().take(count).map(|&heap| unsafe { HeapCompact(heap, 0) }).max().unwrap_or(0);
    let mut counters: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), counters.cb) } != 0 {
        let _ = writeln!(out, "W2\tafter_heap_compact_working_set\t{}\tprivate\t{}\tlargest_free_block\t{largest}", counters.WorkingSetSize, counters.PrivateUsage);
    }
    for &heap in heaps.iter().take(count) {
        let mut summary: HEAP_SUMMARY = unsafe { std::mem::zeroed() };
        summary.cb = std::mem::size_of::<HEAP_SUMMARY>() as u32;
        if unsafe { HeapSummary(heap, 0, &mut summary) } != 0 && summary.cbCommitted > 1 << 20 {
            let _ = writeln!(out, "Y2\tallocated\t{}\tcommitted\t{}", summary.cbAllocated, summary.cbCommitted);
        }
    }
}

#[cfg(not(windows))]
fn compact_text(_out: &mut String) {}

fn gpu_text(out: &mut String) {
    if let Some(write) = GPU.get() {
        write(out);
    }
}

#[cfg(windows)]
fn process_text(out: &mut String) {
    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::Memory::{GetProcessHeaps, HEAP_SUMMARY, HeapSummary, MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    use windows_sys::Win32::System::ProcessStatus::{
        K32EnumProcessModules, K32GetModuleFileNameExW, K32GetModuleInformation, K32GetProcessMemoryInfo, K32QueryWorkingSetEx, MODULEINFO, PROCESS_MEMORY_COUNTERS_EX,
        PSAPI_WORKING_SET_EX_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let process = unsafe { GetCurrentProcess() };
    let mut counters: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    if unsafe { K32GetProcessMemoryInfo(process, (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), counters.cb) } != 0 {
        let _ = writeln!(out, "W\tworking_set\t{}\tprivate\t{}\tpeak_working_set\t{}", counters.WorkingSetSize, counters.PrivateUsage, counters.PeakWorkingSetSize);
    }
    let mut heaps = [std::ptr::null_mut(); 64];
    let count = unsafe { GetProcessHeaps(heaps.len() as u32, heaps.as_mut_ptr()) } as usize;
    for &heap in heaps.iter().take(count.min(64)) {
        let mut summary: HEAP_SUMMARY = unsafe { std::mem::zeroed() };
        summary.cb = std::mem::size_of::<HEAP_SUMMARY>() as u32;
        if unsafe { HeapSummary(heap, 0, &mut summary) } != 0 {
            let _ = writeln!(out, "Y\tallocated\t{}\tcommitted\t{}", summary.cbAllocated, summary.cbCommitted);
        }
    }
    let mut modules = vec![0 as HMODULE; 1024];
    let mut needed = 0u32;
    let mut named: Vec<(usize, usize, String)> = Vec::new();
    if unsafe { K32EnumProcessModules(process, modules.as_mut_ptr(), (modules.len() * std::mem::size_of::<HMODULE>()) as u32, &mut needed) } != 0 {
        for &module in modules.iter().take(needed as usize / std::mem::size_of::<HMODULE>()) {
            let mut info: MODULEINFO = unsafe { std::mem::zeroed() };
            let mut name = [0u16; 260];
            if unsafe { K32GetModuleInformation(process, module, &mut info, std::mem::size_of::<MODULEINFO>() as u32) } != 0 {
                let length = unsafe { K32GetModuleFileNameExW(process, module, name.as_mut_ptr(), name.len() as u32) } as usize;
                named.push((info.lpBaseOfDll as usize, info.SizeOfImage as usize, String::from_utf16_lossy(&name[..length])));
            }
        }
    }
    let mut totals = [[0usize; 2]; 4];
    let mut by_module: HashMap<usize, usize> = HashMap::new();
    let mut address = 0usize;
    loop {
        let mut region: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(address as *const _, &mut region, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, length) = (region.BaseAddress as usize, region.RegionSize);
        if region.State == MEM_COMMIT {
            let kind = match region.Type {
                MEM_IMAGE => 1,
                MEM_MAPPED => 2,
                MEM_PRIVATE => 3,
                _ => 0,
            };
            let mut resident = 0usize;
            for chunk in (0..length / 4096).collect::<Vec<_>>().chunks(2048) {
                let mut pages: Vec<PSAPI_WORKING_SET_EX_INFORMATION> =
                    chunk.iter().map(|&page| PSAPI_WORKING_SET_EX_INFORMATION { VirtualAddress: (base + page * 4096) as *mut _, VirtualAttributes: unsafe { std::mem::zeroed() } }).collect();
                if unsafe { K32QueryWorkingSetEx(process, pages.as_mut_ptr().cast(), (pages.len() * std::mem::size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32) } != 0 {
                    resident += pages.iter().filter(|page| unsafe { page.VirtualAttributes.Flags } & 1 == 1).count() * 4096;
                }
            }
            totals[kind][0] += length;
            totals[kind][1] += resident;
            if kind == 1 {
                if let Some(at) = named.iter().position(|(start, size, _)| base >= *start && base < start + size) {
                    *by_module.entry(at).or_default() += resident;
                }
            }
        }
        address = base + length;
    }
    for (kind, name) in ["other", "image", "mapped", "private"].into_iter().enumerate() {
        let _ = writeln!(out, "R\t{name}\tcommitted\t{}\tresident\t{}", totals[kind][0], totals[kind][1]);
    }
    let mut modules: Vec<(usize, &String)> = by_module.into_iter().map(|(at, resident)| (resident, &named[at].2)).collect();
    modules.sort_by(|a, b| b.0.cmp(&a.0));
    for (resident, name) in modules.into_iter().take(16) {
        let _ = writeln!(out, "L\t{resident}\t{name}");
    }
}

#[cfg(not(windows))]
fn process_text(_out: &mut String) {}


