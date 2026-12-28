//! Adapted from m3ll0w's Better Larp 2.0.8 (24bea18, am-not-a-dog's change), GPL-3.0-or-later.
//!
//! `LARP_MIP_RELEASE_LATER` (on by default): a mip handle the title gives back
//! ([`super::release`]) is taken apart by a worker after the next submission, not by the title's
//! render thread.
//!
//! Late is safe: until the worker has it the handle keeps its record, its index and its texture, so
//! nothing it holds is freed or used again early. What it rests on: the title does not use a handle
//! it has given back (Better Larp's check found no such use in 210,000 releases).
//!
//! The handles' lock is taken for one handle at a time, so the title's threads wait for one at most.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering::{Acquire, Release}};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread::Thread;

/// With this many waiting (no submission comes) a handle is released where it is.
const MOST: usize = 512;
static GIVEN: Mutex<VecDeque<u64>> = Mutex::new(VecDeque::new());
static WAITING: AtomicUsize = AtomicUsize::new(0);
static WORKER: OnceLock<Option<Thread>> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Other tests release a handle and look at once: there it is off unless a test queues by hand.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    !cfg!(test)
        && crate::perf_flags::env_bool_default_on(&ON, "LARP_MIP_RELEASE_LATER", "textures given back are taken apart by a worker")
}

fn worker() -> Option<&'static Thread> {
    WORKER
        .get_or_init(|| {
            std::thread::Builder::new().name("larp-mip-release".into()).spawn(serve).ok().map(|t| t.thread().clone())
        })
        .as_ref()
}

/// Leaves `handle` to the worker; false: the caller releases it.
pub(super) fn give(handle: u64) -> bool {
    on() && worker().is_some() && queue(handle)
}

fn queue(handle: u64) -> bool {
    let mut given = lock(&GIVEN);
    if given.len() >= MOST {
        return false;
    }
    given.push_back(handle);
    WAITING.fetch_add(1, Release);
    true
}

/// A submission took the handles' copies: what was given back until now can go.
pub(super) fn submitted() {
    if WAITING.load(Acquire) != 0
        && let Some(worker) = worker()
    {
        worker.unpark();
    }
}

fn serve() {
    // It takes the handles' lock, which the title's threads wait for: put aside with it in hand by busier threads above
    // it, it would hold them all until Windows lets a starved thread run, seconds later.
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
        // SAFETY: this thread's own pseudo-handle.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    }
    loop {
        std::thread::park();
        run();
    }
}

/// Releases every handle waiting.
fn run() {
    loop {
        let Some(handle) = lock(&GIVEN).pop_front() else { return };
        WAITING.fetch_sub(1, Release);
        super::release_now(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Kind, Range, hand_out, record, with_mips};
    use super::*;
    use std::time::Instant;

    fn handed() -> u64 {
        // A 64x64 texture of one level, as the title describes it, or nothing the layer can lay out:
        // the handle and its record are the same.
        hand_out(&Range {
            kind: Kind::Whole,
            texinfo: 0,
            class: 0,
            desc: [0; 14],
            first: 0,
            size: 0,
            cpu_read: false,
            shifted: false,
            content: None,
        })
    }

    fn lives(handle: u64) -> bool {
        with_mips(|m| record(m, handle).is_ok())
    }

    /// One test: the queue is the process's.
    #[test]
    fn a_handle_given_back_lives_until_the_worker_has_it_and_no_handle_is_lost() {
        let (a, b, now) = (handed(), handed(), handed());
        assert!(!give(a), "off: the caller releases it");
        super::super::release(now);
        assert!(!lives(now), "off: gone at once");

        assert!(queue(a) && queue(b));
        assert!(lives(a) && lives(b), "still whole, its index not free");
        let next = handed();
        assert!(next != a && next != b);
        run();
        assert!(!lives(a) && !lives(b) && lives(next));
        assert_eq!(WAITING.load(Acquire), 0);

        // Full: the caller does it.
        let many: Vec<u64> = (0..MOST).map(|_| handed()).collect();
        assert!(many.iter().all(|&h| queue(h)));
        assert!(!queue(next));
        // The worker is woken by a submission and takes them all.
        submitted();
        let end = Instant::now() + std::time::Duration::from_secs(10);
        while many.iter().any(|&h| lives(h)) {
            assert!(Instant::now() < end, "the worker released them");
            std::thread::yield_now();
        }
        super::super::release(next);
        assert!(!lives(next));
    }
}
