use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Condvar, Mutex, MutexGuard};

struct Queue {
    ready: VecDeque<usize>,
    running: usize,
    failed: bool,
}

struct Dag<'a> {
    successors: &'a [Vec<usize>],
    in_degree: &'a [AtomicUsize],
    queue: Mutex<Queue>,
    changed: Condvar,
}

impl Dag<'_> {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn next(&self) -> Option<usize> {
        let mut queue = self.lock();
        loop {
            if queue.failed {
                return None;
            }
            if let Some(item) = queue.ready.pop_front() {
                queue.running += 1;
                return Some(item);
            }
            if queue.running == 0 {
                return None;
            }
            queue = self.changed.wait(queue).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn finish(&self, item: usize) {
        let mut queue = self.lock();
        if std::thread::panicking() {
            queue.failed = true;
        } else {
            for &next in &self.successors[item] {
                if self.in_degree[next].fetch_sub(1, AtomicOrdering::AcqRel) == 1 {
                    queue.ready.push_back(next);
                }
            }
        }
        queue.running -= 1;
        drop(queue);
        self.changed.notify_all();
    }
}

struct Running<'d, 'a> {
    dag: &'d Dag<'a>,
    item: usize,
}

impl Drop for Running<'_, '_> {
    fn drop(&mut self) {
        self.dag.finish(self.item);
    }
}

pub(super) fn run_dag(successors: &[Vec<usize>], in_degree: &[AtomicUsize], seeds: &[usize], work: &(dyn Fn(usize) + Sync)) {
    let dag = Dag { successors, in_degree, queue: Mutex::new(Queue { ready: seeds.iter().copied().collect(), running: 0, failed: false }), changed: Condvar::new() };
    let threads = rayon::current_num_threads().clamp(1, successors.len().max(1));
    let drain = || {
        while let Some(item) = dag.next() {
            let _running = Running { dag: &dag, item };
            work(item);
        }
    };
    std::thread::scope(|scope| {
        let started = (0..threads).take_while(|_| std::thread::Builder::new().name("kelvin-zone-fill".into()).spawn_scoped(scope, drain).is_ok()).count();
        if started == 0 {
            drain();
        }
    });
}

#[cfg(test)]
#[path = "dag_tests.rs"]
mod tests;
