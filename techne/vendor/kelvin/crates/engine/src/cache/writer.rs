use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use super::{Cache, Key, Kind};

static WRITES: AtomicUsize = AtomicUsize::new(0);

pub(super) fn written() -> usize {
    WRITES.load(Ordering::Relaxed)
}

struct Pending {
    cache: Cache,
    kind: Kind,
    key: Key,
    payload: Box<dyn FnOnce() -> Vec<u8> + Send>,
}

fn write(pending: Pending) {
    if pending.cache.put(pending.kind, &pending.key, &(pending.payload)()) {
        WRITES.fetch_add(1, Ordering::Relaxed);
        pending.cache.sweep(super::BOUND_BYTES);
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) struct Writer {
    thread: Mutex<Option<(SyncSender<Pending>, JoinHandle<()>)>>,
    held: Mutex<bool>,
    released: Condvar,
}

impl Writer {
    pub(super) const fn new() -> Writer {
        Writer { thread: Mutex::new(None), held: Mutex::new(false), released: Condvar::new() }
    }

    pub(super) fn store(&'static self, cache: Cache, kind: Kind, key: Key, payload: impl FnOnce() -> Vec<u8> + Send + 'static) {
        let mut thread = locked(&self.thread);
        if thread.is_none() {
            let (send, receive) = sync_channel::<Pending>(1);
            let spawned = std::thread::Builder::new().name("cache write".into()).spawn(move || {
                for pending in receive {
                    drop(self.released.wait_while(locked(&self.held), |held| *held));
                    write(pending);
                }
            });
            *thread = spawned.ok().map(|handle| (send, handle));
        }
        if let Some((send, _)) = &*thread {
            let _ = send.try_send(Pending { cache, kind, key, payload: Box::new(payload) });
        }
    }

    pub(super) fn hold(&self) {
        *locked(&self.held) = true;
    }

    pub(super) fn release(&self) {
        *locked(&self.held) = false;
        self.released.notify_all();
    }

    pub(super) fn finish(&self) {
        self.release();
        let mut thread = locked(&self.thread);
        if let Some((send, handle)) = thread.take() {
            drop(send);
            let _ = handle.join();
        }
    }
}

static WRITER: Writer = Writer::new();

pub(super) fn store(cache: Cache, kind: Kind, key: Key, payload: impl FnOnce() -> Vec<u8> + Send + 'static) {
    WRITER.store(cache, kind, key, payload);
}

pub fn hold_writes() {
    WRITER.hold();
}

pub fn release_writes() {
    WRITER.release();
}

pub fn finish_writes() {
    WRITER.finish();
}
