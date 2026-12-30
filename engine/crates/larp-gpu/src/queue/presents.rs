//! Presents that wait their turn. Adapted from Bedrock 0.9.1
//! (`crates/larp-gpu/src/queue/presents.rs`, GPL-3.0-or-later).
//!
//! The title posts its present on a queue, behind the frame's submissions, and
//! on the console it waits there with them while the queue stands at a wait.
//! Here a present is made in the title's call when its queue holds nothing,
//! which is as good as always. When the queue does hold something the present
//! goes behind it ([`Held::Present`]), and the title's call is over, as on the
//! console. Once the queue comes to it the thread here makes it
//! ([`make_presents`]), and the queue goes on behind it.
//!
//! The title's own thread is not kept in its call for that: what the queue
//! stands at may be met by work the same thread gives later, and then neither
//! would move again. The presents' thread holds no lock of the queues' while it
//! makes one, and no pass over the queues waits for it.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock};
use std::time::Instant;

use super::{Held, ON_PRESENT, Plane, Releaser, held_report, lock, queue, release, release_held};
use crate::object::This;
use crate::resource::HostTexture;

/// Presents called while their queue held something, those of them not made
/// yet, and the longest from the call to the present, in microseconds.
static BEHIND: AtomicU64 = AtomicU64::new(0);
static NOT_MADE: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);

/// `LARP_PRESENT_FORCE=1`: what the queues still hold at a present runs then
/// and there, past waits that are not met, as before 1.11.
pub(super) fn force() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_PRESENT_FORCE").is_ok_and(|v| v.trim() == "1"))
}

/// What a present shows: the host sides of its planes.
pub(super) struct Picture {
    frame: u64,
    base: Arc<HostTexture>,
    /// The other planes, laid over the base in order.
    over: Vec<Arc<HostTexture>>,
    /// Diagnostics ([`super::blinks`]): the base's title resource, and the draws.
    #[cfg(feature = "diagnostics")]
    of: (usize, u64),
}

impl Picture {
    /// The picture of `planes`, none if there is nothing to show. `draws`:
    /// those run on the host so far, for the diagnostics.
    pub(super) fn of(planes: &[Plane], frame: u64, draws: u64) -> Option<Picture> {
        #[cfg(not(feature = "diagnostics"))]
        let _ = draws;
        // Under HDR10 with two planes (Series S), `frame_end` passes the sRGB HUD
        // plane first and the HDR10 scene plane (DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 = 12)
        // second. The HDR10 scene is the base and the HUD blends over it.
        const HDR10_COLOUR_SPACE: u32 = 12;
        let shows = |p: &Plane| p.count > 0 && !p.resources.is_null();
        let base = planes.iter().position(|p| p.colour_space == HDR10_COLOUR_SPACE && shows(p)).unwrap_or(0);
        let plane = planes.get(base).filter(|p| shows(p))?;
        // SAFETY: the plane lists `count` resources.
        let resource = unsafe { *plane.resources };
        let (texture, _) = crate::resource::host_side(resource)?;
        #[cfg(feature = "diagnostics")]
        if crate::capture::listed(frame) {
            tracing::debug!(frame, resource = ?resource, layouts = ?texture.layouts(), "present: a captured frame's picture");
        }
        // The remaining planes, laid over the base plane in order.
        let over = planes
            .iter()
            .enumerate()
            .filter(|&(i, p)| i != base && shows(p))
            // SAFETY: each plane lists `count` resources.
            .filter_map(|(_, p)| crate::resource::host_copy(unsafe { *p.resources }))
            .collect();
        Some(Picture {
            frame,
            base: texture,
            over,
            #[cfg(feature = "diagnostics")]
            of: (resource as usize, draws),
        })
    }

    /// Shows it in our window.
    pub(super) fn show(&self, host: &crate::host::Host) {
        let reflex = crate::reflex::present_begin();
        let shown = host.present(&self.base, &self.over, self.frame);
        crate::reflex::present_end(reflex);
        // Register the title's base plane for subsequent draws and
        // retire any copy the presenters did not take this frame.
        if crate::hudless::wanted() {
            crate::hudless::presented(&self.base.texture);
        }
        #[cfg(feature = "diagnostics")]
        super::blinks(self.frame, self.of.0 as This, shown, self.of.1);
        #[cfg(not(feature = "diagnostics"))]
        let _ = shown;
    }
}

/// What follows a present once the host's has returned, on its thread.
pub(super) fn made() {
    if let Some(hook) = ON_PRESENT.get() {
        hook();
    }
    // The profiler's frame: from present to present.
    larp_tracy::frame_mark();
}

/// A present behind what its queue holds: the title goes on to its next frame
/// meanwhile.
pub(super) struct HeldPresent {
    picture: Option<Picture>,
    called: Instant,
}

impl HeldPresent {
    /// (Called with its queue locked, as it goes behind what that holds.)
    pub(super) fn called(picture: Option<Picture>) -> Box<Self> {
        BEHIND.fetch_add(1, Relaxed);
        NOT_MADE.fetch_add(1, Relaxed);
        Box::new(HeldPresent { picture, called: Instant::now() })
    }

    /// Its turn has come.
    fn make(mut self: Box<Self>) {
        LONGEST_US.fetch_max(self.called.elapsed().as_micros() as u64, Relaxed);
        if let Some(picture) = self.picture.take()
            && let Some(host) = crate::host::host()
        {
            picture.show(host);
            // The title may have let go of its textures since the call. They
            // stay until the card has run the copy, which was not sent then.
            crate::host::retire(picture);
        }
        made();
    }
}

impl Drop for HeldPresent {
    fn drop(&mut self) {
        NOT_MADE.fetch_sub(1, Relaxed);
    }
}

/// Presents whose turn has come, with their queue and a reference to it.
static DUE: (Mutex<VecDeque<(usize, Box<HeldPresent>)>>, Condvar) = (Mutex::new(VecDeque::new()), Condvar::new());

/// The queue at `queue`, which the caller took a reference to, has come to
/// `present`. A leaf: called with the queue locked.
pub(super) fn due(queue: usize, present: Box<HeldPresent>) {
    lock(&DUE.0).push_back((queue, present));
    DUE.1.notify_one();
}

/// The title presents on a queue that still holds something: said, and the
/// thread is started by the first such present.
#[cold]
pub(super) fn held_at_present() {
    let behind = BEHIND.load(Relaxed);
    if behind <= 4 || behind.is_power_of_two() {
        tracing::info!(
            times = behind,
            longest_ms = LONGEST_US.load(Relaxed) as f64 / 1e3,
            "present: it waits its turn behind what its queue holds: {}",
            held_report().join("; ")
        );
    }
    static THREAD: Once = Once::new();
    THREAD.call_once(|| {
        if let Err(e) = std::thread::Builder::new().name("larp-present".into()).spawn(make_presents) {
            // Without it a present that waits its turn would never be made.
            crate::host::fail(format_args!("no thread for the presents that wait behind what their queue holds: {e}"));
        }
    });
}

/// The thread that makes the presents that waited, in the order their turns
/// came. It never ends; the process ends it.
fn make_presents() {
    // SAFETY: this thread's own handle.
    unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    loop {
        let (at, present) = {
            let mut due = lock(&DUE.0);
            loop {
                match due.pop_front() {
                    Some(next) => break next,
                    None => due = DUE.1.wait(due).unwrap_or_else(|e| e.into_inner()),
                }
            }
        };
        let this = at as This;
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| present.make())).is_err() {
            // Without this thread the queue would stand here for good.
            tracing::error!("present: making one that waited its turn panicked; aborting");
            std::process::abort();
        }
        // Its place goes, and what the queue holds behind it goes on.
        let place = lock(&queue(this).held).pop_front();
        debug_assert!(matches!(place, Some(Held::Present(None))));
        release_held(false, Releaser::Present);
        // The reference that came with it.
        release(this);
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null;
    use std::time::Duration;

    use super::*;
    use crate::object::S_OK;
    use crate::queue::{QUEUE_IIDS, QUEUE_TEST, QueueDesc, create, present, signal, wait};

    const BOUND: Duration = Duration::from_secs(10);

    fn a_queue() -> This {
        let desc = QueueDesc { kind: 0, priority: 0, flags: 0, nodes: 0 };
        let mut q = null();
        assert_eq!(create(null(), &desc, &QUEUE_IIDS[0], &mut q), S_OK);
        q
    }

    fn fences<const N: usize>() -> [This; N] {
        std::array::from_fn(|_| {
            let mut fence = null();
            assert_eq!(crate::fence::create(null(), 0, 0, &crate::fence::FENCE_IIDS[0], &mut fence), S_OK);
            fence
        })
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + BOUND;
        while !done() {
            assert!(Instant::now() < end, "{what}: not within {BOUND:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The queue stands at a wait: the present's call is over at once, nothing
    /// behind the wait has run, and once the wait is met the present and what
    /// is behind it go in the order they were given. The thread that presents
    /// is the one that meets the wait.
    #[test]
    fn a_present_waits_its_turn_and_passes_no_wait() {
        let _one = lock(&QUEUE_TEST);
        let q = a_queue();
        let [gate, before, behind] = fences();
        for frame in 1..=20 {
            assert_eq!(wait(q, gate, frame), S_OK);
            assert_eq!(signal(q, before, frame), S_OK);
            assert_eq!(present(q, 0, null(), null()), S_OK);
            assert_eq!(signal(q, behind, frame), S_OK);
            assert_eq!([before, behind].map(crate::fence::value), [frame - 1; 2], "a wait was passed unmet");
            assert_eq!(crate::fence::signal(gate, frame), S_OK);
            until("the queue ran to its end", || crate::fence::value(behind) == frame);
            assert_eq!(crate::fence::value(before), frame);
        }
        until("the presents made", || NOT_MADE.load(Relaxed) == 0);
        assert!(BEHIND.load(Relaxed) >= 20);
        // Nothing held: made in the call.
        let so_far = BEHIND.load(Relaxed);
        assert_eq!(present(q, 0, null(), null()), S_OK);
        assert_eq!(BEHIND.load(Relaxed), so_far);
    }
}
