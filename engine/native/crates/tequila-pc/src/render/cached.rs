//! Memory the engine writes for the card and reads itself: the processor's own, with a copy on the card.
//!
//! On the console three of the frame heaps and a few pools (what is placed in the world, draws, transforms) are memory the processor keeps
//! in its caches, and the card does not look into those. So the engine says of every stretch when it is done with it, and has the caches
//! written back: of the frame heaps once a frame, in a job whose end the card waits for, and piece by piece of what is added later. (One
//! function does it, called from 33 places.)
//!
//! On a PC such memory is ordinary memory, which the card reads over the bus, and it reads much of it in small pieces: 1.5 ms of a frame at
//! 2560x1440. In the card's memory it cannot be: the processor reads that 65 times slower, and the game went at 12 frames a second. So there
//! are both, and a stretch goes to the card when the engine says that it is done. The rule is the engine's own; nothing is watched, compared
//! or guessed.
//!
//! The engine forgets one thing, which nobody sees on the console because the caches are small there and what is in them reaches the memory
//! soon enough: the record of a draw that no batch takes ([`super::hooks`], `draw_described`). We say that for it.
//! `LARP_PC_RENDER_CACHED_CHECK=1` looks for more of that kind, in the frame heaps at each of their turns and in all of it now and then.
//!
//! Exactly the bytes that were named are copied, though the console writes back whole lines of a cache: two threads that are done with
//! neighbours in one line would else put the other's old bytes over its new ones.
//!
//! What the job copies is large, and threads go on with the lasting data in it. A cache has the newest bytes whoever writes them back; of two
//! copies the last one stays, and that may have begun first. So the job looks after each [`BLOCK`] whether somebody was done with a piece of
//! it meanwhile, and copies that block again.
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

/// A line of a cache, and what the card's memory is best written in.
const LINE: usize = 64;
/// What the check looks at in one piece.
const PAGE: usize = 4096;
/// A large stretch is copied in blocks of this many bytes, each until nobody was at work in it.
const BLOCK: usize = 64 << 10;
/// From this many bytes on the time of a copy is taken.
const LARGE: usize = 64 << 10;
/// One stretch in [`Cached::sent`]; the bytes lie below.
const ONE: u64 = 1 << 40;
/// In a word of [`Cached::pieces`]: the lower bits count who is copying a piece of the block now, those from here on how often somebody did.
const TIME: u64 = 1 << 24;
/// No count: the card may have other bytes there than [`Lasting::bytes`].
const UNKNOWN: u64 = u64::MAX;

/// What the card has of the lasting data. The engine has all of it written back once a frame, 11.5 MB, of which less than one percent is new
/// (Darner's count, c2eeaa63): only the lines that changed go over the bus.
struct Lasting {
    off: usize,
    bytes: Box<[u8]>,
    /// Of each block the count in [`Cached::pieces`] when `bytes` was last what the card has.
    known: Box<[u64]>,
}

// Pass 12, Nerr / beef-71 (d0e52bc, GPL-3.0-or-later). Separate hot counters from read-only mappings.
const SHARDS: usize = 16;
static NEXT: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static SLOT: usize = NEXT.fetch_add(1, Relaxed) % SHARDS;
}

#[repr(align(64))]
#[derive(Default)]
struct Sent(AtomicU64);

#[repr(align(64))]
#[derive(Default)]
struct Counters {
    large: AtomicU64,
    ns: AtomicU64,
    again: AtomicU64,
}

pub(crate) struct Cached {
    /// Where the processor has it, and where it finds the card's copy.
    own: usize,
    card: usize,
    len: usize,
    small_copy: bool,
    /// One stretch (ONE) and the byte count per update, distributed over cache lines.
    sent: Box<[Sent]>,
    counters: Counters,
    /// Of each block how often somebody was done with a piece of it; and how many blocks were copied again since the last line.
    pieces: Box<[AtomicU64]>,
    lasting: Mutex<Option<Lasting>>,
    /// Bytes of the lasting data looked at, and those sent, since the last line.
    looked: [AtomicU64; 2],
    /// `LARP_PC_LASTING_DIFF=0` sends all of it each time.
    only_new: bool,
    /// With `LARP_PC_RENDER_CACHED_CHECK=1`.
    watch: Option<Watch>,
}

/// What the engine said, to find what it did not.
struct Watch {
    /// What the card must have.
    shadow: Mutex<Vec<u8>>,
    /// Who said something: the place in the engine's code, how often, and of how many bytes.
    who: Mutex<HashMap<usize, (u64, u64)>>,
    /// Pages with bytes it had not said when last looked at, each with a mark of what was in it.
    open: Mutex<Vec<(usize, u64)>>,
}

impl Watch {
    fn new(len: usize) -> Watch {
        Watch { shadow: Mutex::new(vec![0; len]), who: Mutex::default(), open: Mutex::default() }
    }

    fn shadow(&self) -> MutexGuard<'_, Vec<u8>> {
        self.shadow.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Bytes that are others now than the engine last said: where a stretch of them begins, its length, and how many of it they are.
pub(crate) type Unsaid = (usize, usize, usize);

/// Whether what the engine never said is looked for.
fn checked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_PC_RENDER_CACHED_CHECK").is_ok_and(|v| v.trim() == "1"))
}

impl Cached {
    /// # Safety
    /// Both are `len` bytes of nought, mapped for as long as this lives, and lie alike within a [`LINE`].
    pub(crate) unsafe fn new(own: usize, card: usize, len: usize) -> Cached {
        debug_assert_eq!(own % LINE, card % LINE);
        let pieces = (0..len.div_ceil(BLOCK)).map(|_| AtomicU64::new(0)).collect();
        let shards = if super::dlss_inputs::says("LARP_PC_CACHED_SHARDS") { SHARDS } else { 1 };
        Cached {
            own, card, len, pieces,
            lasting: Mutex::default(),
            looked: Default::default(),
            only_new: super::dlss_inputs::says("LARP_PC_LASTING_DIFF"),
            small_copy: super::dlss_inputs::says("LARP_PC_CACHED_SMALL_COPY"),
            sent: (0..shards).map(|_| Sent::default()).collect(),
            counters: Counters::default(),
            watch: checked().then(|| Watch::new(len)),
        }
    }

    /// The engine is done with a stretch of memory: the card is to see it. `false`: nothing of it is in here.
    ///
    /// # Safety
    /// As the engine promises: the stretch is memory of its own, and nobody writes to it now.
    pub(crate) unsafe fn written_back(&self, at: usize, bytes: usize) -> bool {
        let Some((off, n)) = self.inside(at, bytes) else { return false };
        let began = (n >= LARGE).then(Instant::now);
        // (First: who is copying the block sees it, or is over before this begins.)
        let blocks = &self.pieces[off / BLOCK..=(off + n - 1) / BLOCK];
        blocks.iter().for_each(|p| _ = p.fetch_add(TIME + 1, SeqCst));
        // SAFETY: inside; the rest is the caller's.
        unsafe { self.copy(off, n) };
        blocks.iter().for_each(|p| _ = p.fetch_sub(1, SeqCst));
        self.said(n, began);
        true
    }

    /// The same for a large stretch in which threads may be at work: whatever they are done with, here too, the card has their newest bytes in
    /// the end.
    ///
    /// # Safety
    /// The stretch is memory of the engine's. What is written to it meanwhile is said to be done, or comes with the next call.
    pub(crate) unsafe fn written_back_whole(&self, at: usize, bytes: usize) {
        // SAFETY: inside; the rest is the caller's.
        self.whole(at, bytes, |off, n| unsafe { self.copy(off, n) });
    }

    /// The same for data that stays from frame to frame: what the card has already is not sent again. A block in which somebody was at work since
    /// is sent whole, for what he sent is not in [`Lasting::bytes`]. After Darner's c2eeaa63 (dude-VIctory-lmao, GPL-3.0-or-later).
    ///
    /// # Safety
    /// As [`Self::written_back_whole`].
    pub(crate) unsafe fn written_back_lasting(&self, at: usize, bytes: usize) {
        if !self.only_new || self.watch.is_some() || !std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: the caller's.
            return unsafe { self.written_back_whole(at, bytes) };
        }
        let Some((off, n)) = self.inside(at, bytes) else { return };
        let began = Instant::now();
        let mut lasting = self.lasting.lock().unwrap_or_else(|e| e.into_inner());
        if lasting.as_ref().is_none_or(|l| l.off != off || l.bytes.len() != n) {
            let blocks = (off + n - 1) / BLOCK - off / BLOCK + 1;
            *lasting = Some(Lasting { off, bytes: vec![0; n].into(), known: vec![UNKNOWN; blocks].into() });
        }
        let Some(Lasting { bytes: have, known, .. }) = lasting.as_mut() else { return };
        let (mut from, mut sent) = (off, 0);
        while from < off + n {
            let (block, to) = (&self.pieces[from / BLOCK], ((from / BLOCK + 1) * BLOCK).min(off + n));
            let known = &mut known[from / BLOCK - off / BLOCK];
            // (An end, as in `whole`.)
            for _ in 0..1000 {
                let before = block.load(Acquire);
                let all = *known != before;
                // SAFETY: inside, for all three; the processor has AVX2.
                sent += unsafe {
                    send_new((self.own + from) as *const u8, (self.card + from) as *mut u8, have[from - off..to - off].as_mut_ptr(), to - from, all)
                };
                // SAFETY: every x86-64 processor has it. (As in `whole`: the look comes after the copy, also after one that found nothing new.)
                unsafe { std::arch::x86_64::_mm_mfence() };
                if block.load(Acquire) == before {
                    // (With somebody still at it, his bytes may come after ours.)
                    *known = if before % TIME == 0 { before } else { UNKNOWN };
                    break;
                }
                *known = UNKNOWN;
                self.counters.again.fetch_add(1, Relaxed);
            }
            from = to;
        }
        self.looked[0].fetch_add(n as u64, Relaxed);
        self.looked[1].fetch_add(sent as u64, Relaxed);
        self.said(sent, Some(began));
    }

    /// `copy` copies some bytes at a place in here.
    fn whole(&self, at: usize, bytes: usize, copy: impl Fn(usize, usize)) {
        let Some((off, n)) = self.inside(at, bytes) else { return };
        let began = Instant::now();
        let mut from = off;
        while from < off + n {
            let (block, to) = (&self.pieces[from / BLOCK], ((from / BLOCK + 1) * BLOCK).min(off + n));
            // (An end, should somebody never stop: then he is the last one to copy.)
            for _ in 0..1000 {
                let before = block.load(Acquire);
                copy(from, to - from);
                // What was copied is there before it is looked: a load does not wait for the stores in front of it.
                // SAFETY: every x86-64 processor has it.
                unsafe { std::arch::x86_64::_mm_mfence() };
                if block.load(Acquire) == before {
                    break;
                }
                self.counters.again.fetch_add(1, Relaxed);
            }
            from = to;
        }
        self.said(n, Some(began));
    }

    /// The part of a stretch that is in here: where it begins, and its bytes.
    fn inside(&self, at: usize, bytes: usize) -> Option<(usize, usize)> {
        let (from, to) = (at.max(self.own), at.saturating_add(bytes).min(self.own + self.len));
        (from < to).then(|| (from - self.own, to - from))
    }

    /// # Safety
    /// `n` bytes at `off` are in here.
    unsafe fn copy(&self, off: usize, n: usize) {
        let from = (self.own + off) as *const u8;
        // SAFETY: the caller's.
        unsafe { send(from, (self.card + off) as *mut u8, n, self.small_copy) };
        if let Some(w) = &self.watch {
            // SAFETY: as above.
            unsafe { std::ptr::copy_nonoverlapping(from, w.shadow().as_mut_ptr().add(off), n) };
        }
    }

    fn said(&self, n: usize, began: Option<Instant>) {
        let slot = SLOT.with(|&i| i) & (self.sent.len() - 1);
        self.sent[slot].0.fetch_add(ONE + n as u64, Relaxed);
        if let Some(began) = began {
            self.counters.large.fetch_add(n as u64, Relaxed);
            self.counters.ns.fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        }
    }

    /// The pages of 4 KiB with bytes that are others now than the engine last said, with a mark of what is in them.
    fn open(&self, w: &Watch) -> Vec<(usize, u64)> {
        let shadow = w.shadow();
        // SAFETY: mapped for as long as this lives; that others write to it meanwhile is what is looked for.
        let own = unsafe { std::slice::from_raw_parts(self.own as *const u8, self.len) };
        let pages = own.chunks(PAGE).zip(shadow.chunks(PAGE)).enumerate().filter(|(_, (a, b))| a != b);
        pages
            .map(|(i, (a, _))| {
                let mut mark = DefaultHasher::new();
                mark.write(a);
                (i * PAGE, mark.finish())
            })
            .collect()
    }

    /// Looks at all of it, for [`Self::forgotten`] some frames later. (There are such pages at any time: what the engine is writing for the
    /// next frame.)
    pub(crate) fn look(&self) {
        if let Some(w) = &self.watch {
            let now = self.open(w);
            *w.open.lock().unwrap_or_else(|e| e.into_inner()) = now;
        }
    }

    /// Stretches (address, length) of pages that hold what they held when last looked at, and the engine still did not say so.
    pub(crate) fn forgotten(&self) -> Vec<(usize, usize)> {
        let Some(w) = &self.watch else { return Vec::new() };
        let before: HashMap<_, _> = std::mem::take(&mut *w.open.lock().unwrap_or_else(|e| e.into_inner())).into_iter().collect();
        let mut all: Vec<(usize, usize)> = Vec::new();
        for (at, _) in self.open(w).into_iter().filter(|(at, mark)| before.get(at) == Some(mark)) {
            match all.last_mut() {
                Some((from, len)) if *from + *len == self.own + at => *len += PAGE,
                _ => all.push((self.own + at, PAGE)),
            }
        }
        all
    }

    /// Whether what the engine never said is looked for.
    pub(crate) fn watched(&self) -> bool {
        self.watch.is_some()
    }

    /// The bytes of a stretch of memory that are others now than the engine last said; what lies less than two lines apart is one.
    pub(crate) fn unsaid_of(&self, at: usize, bytes: usize) -> Vec<Unsaid> {
        let (from, to) = (at.max(self.own), at.saturating_add(bytes).min(self.own + self.len));
        let Some(w) = self.watch.as_ref().filter(|_| from < to) else { return Vec::new() };
        let shadow = w.shadow();
        // SAFETY: as in [`Self::open`].
        let own = unsafe { std::slice::from_raw_parts(from as *const u8, to - from) };
        let mut all: Vec<Unsaid> = Vec::new();
        for (i, _) in own.iter().zip(&shadow[from - self.own..to - self.own]).enumerate().filter(|(_, (a, b))| a != b) {
            match all.last_mut() {
                Some((first, len, n)) if from + i < *first + *len + 2 * LINE => (*len, *n) = (from + i + 1 - *first, *n + 1),
                _ => all.push((from + i, 1, 1)),
            }
        }
        all
    }

    /// The place in the engine's code said it is done with some bytes, if that is looked for.
    pub(crate) fn said_by(&self, by: impl FnOnce() -> usize, bytes: usize) {
        if let Some(w) = &self.watch {
            let by = by();
            let mut who = w.who.lock().unwrap_or_else(|e| e.into_inner());
            let (n, sum) = who.entry(by).or_default();
            (*n, *sum) = (*n + 1, *sum + bytes as u64);
        }
    }

    /// Who said so since the last time, the most bytes first: place in the code, how often, and of how many bytes.
    pub(crate) fn who(&self) -> Vec<(usize, u64, u64)> {
        let Some(w) = &self.watch else { return Vec::new() };
        let who = std::mem::take(&mut *w.who.lock().unwrap_or_else(|e| e.into_inner()));
        let mut all: Vec<_> = who.into_iter().map(|(by, (n, bytes))| (by, n, bytes)).collect();
        all.sort_by_key(|(_, _, bytes)| std::cmp::Reverse(*bytes));
        all
    }

    /// Its bytes.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// For the log.
    pub(crate) fn line(&self) -> String {
        let (mut stretches, mut bytes) = (0, 0);
        for shard in &self.sent {
            let sent = shard.0.swap(0, Relaxed);
            stretches += sent / ONE;
            bytes += sent % ONE;
        }
        let [looked, new] = [0, 1].map(|i| self.looked[i].swap(0, Relaxed));
        let [large, ns, again] = [&self.counters.large, &self.counters.ns, &self.counters.again].map(|c| c.swap(0, Relaxed));
        format!(
            "{} stretches the engine was done with since the last line ({} MiB) copied there, the large ones ({} MiB) in {:.1} ms, {again} blocks of them \
             again because somebody was at work there; {:.1} of {} MiB of the lasting data were new",
            stretches,
            bytes >> 20,
            large >> 20,
            ns as f64 / 1e6,
            new as f64 / f64::from(1 << 20),
            looked >> 20
        )
    }
}

/// Copies into memory of the card's that the processor writes: whole lines past the caches, as that memory takes them best.
///
/// # Safety
/// Both are `bytes` long, do not overlap, and lie alike within a [`LINE`].
unsafe fn send(from: *const u8, to: *mut u8, bytes: usize, small_copy: bool) {
    if small_copy && bytes < 256 {
        // SAFETY: same disjoint spans. The mapping can still be write-combined.
        unsafe {
            std::ptr::copy_nonoverlapping(from, to, bytes);
            std::arch::x86_64::_mm_sfence();
        }
        return;
    }
    let head = (from as usize).wrapping_neg() % LINE;
    let head = head.min(bytes);
    let lines = (bytes - head) / LINE * LINE;
    // SAFETY: the caller's; the parts lie one behind the other. (The game itself needs a processor with AVX2.)
    unsafe {
        std::ptr::copy_nonoverlapping(from, to, head);
        lines_of(from.add(head), to.add(head), lines);
        std::ptr::copy_nonoverlapping(from.add(head + lines), to.add(head + lines), bytes - head - lines);
        std::arch::x86_64::_mm_sfence();
    }
}

/// Sends the lines that are others than in `have`, or `all`, and keeps them there. Every line is read once: what goes to the card is what is kept,
/// whoever writes to it meanwhile. The bytes sent. The caller has the stores done with.
///
/// # Safety
/// As [`send`], and `have` is as long and lies elsewhere.
#[target_feature(enable = "avx2")]
unsafe fn send_new(from: *const u8, to: *mut u8, have: *mut u8, bytes: usize, all: bool) -> usize {
    use std::arch::x86_64::{__m256i, _mm256_loadu_si256, _mm256_or_si256, _mm256_storeu_si256, _mm256_stream_si256, _mm256_testz_si256, _mm256_xor_si256};
    let head = ((to as usize).wrapping_neg() % LINE).min(bytes);
    let lines = (bytes - head) / LINE * LINE;
    let mut sent = 0;
    // SAFETY: the caller's.
    let mut ends = |at: usize, n: usize| unsafe {
        let mut now = [0u8; LINE];
        std::ptr::copy_nonoverlapping(from.add(at), now.as_mut_ptr(), n);
        if all || now[..n] != *std::slice::from_raw_parts(have.add(at), n) {
            std::ptr::copy_nonoverlapping(now.as_ptr(), have.add(at), n);
            std::ptr::copy_nonoverlapping(now.as_ptr(), to.add(at), n);
            sent += n;
        }
    };
    ends(0, head);
    ends(head + lines, bytes - head - lines);
    let (from, to, have) = (from.wrapping_add(head), to.wrapping_add(head), have.wrapping_add(head));
    // SAFETY: the caller's; whole lines, and `to` begins on one.
    unsafe {
        let line = |p: *const u8, at: usize| -> [__m256i; 2] { [_mm256_loadu_si256(p.add(at).cast()), _mm256_loadu_si256(p.add(at + 32).cast())] };
        let other = |a: [__m256i; 2], b: [__m256i; 2]| _mm256_or_si256(_mm256_xor_si256(a[0], b[0]), _mm256_xor_si256(a[1], b[1]));
        let mut at = 0;
        while at < lines {
            // (Nearly all of it is old: four lines at a time.)
            if !all && at + 4 * LINE <= lines {
                let of = |i: usize| other(line(from, at + i * LINE), line(have, at + i * LINE));
                let any = _mm256_or_si256(_mm256_or_si256(of(0), of(1)), _mm256_or_si256(of(2), of(3)));
                if _mm256_testz_si256(any, any) != 0 {
                    at += 4 * LINE;
                    continue;
                }
            }
            let end = (at + 4 * LINE).min(lines);
            while at < end {
                let now = line(from, at);
                let differs = other(now, line(have, at));
                if all || _mm256_testz_si256(differs, differs) == 0 {
                    for (i, half) in now.into_iter().enumerate() {
                        _mm256_storeu_si256(have.add(at + 32 * i).cast(), half);
                        _mm256_stream_si256(to.add(at + 32 * i).cast(), half);
                    }
                    sent += LINE;
                }
                at += LINE;
            }
        }
    }
    sent
}

/// # Safety
/// As [`send`], with both on a line and whole lines of bytes.
#[target_feature(enable = "avx")]
unsafe fn lines_of(from: *const u8, to: *mut u8, bytes: usize) {
    use std::arch::x86_64::{_mm256_load_si256, _mm256_stream_si256};
    for at in (0..bytes).step_by(LINE) {
        // SAFETY: the caller's.
        unsafe {
            let (a, b) = (_mm256_load_si256(from.add(at).cast()), _mm256_load_si256(from.add(at + 32).cast()));
            _mm256_stream_si256(to.add(at).cast(), a);
            _mm256_stream_si256(to.add(at + 32).cast(), b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_the_lasting_data_only_what_is_new_goes_to_the_card() {
        const LEN: usize = 2 * BLOCK + 4096;
        let room = || vec![0u64; LEN / 8 + 8];
        let (mut own, mut card) = (room(), room());
        let at = |v: &mut Vec<u64>| (v.as_mut_ptr() as usize).next_multiple_of(LINE);
        let (from, to) = (at(&mut own), at(&mut card));
        let put = |base: usize, at: usize, byte: u8| unsafe { ((base + at) as *mut u8).write_volatile(byte) };
        let get = |base: usize, at: usize| unsafe { ((base + at) as *const u8).read_volatile() };
        let same = || (0..LEN).all(|i| get(from, i) == get(to, i));
        (0..LEN).for_each(|i| put(from, i, (i * 13 ^ i >> 5) as u8));
        // SAFETY: both are ours, on a line, and stay.
        let c = unsafe { Cached::new(from, to, LEN) };
        // (With ends that are no whole lines.)
        let go = || {
            let before = c.looked[1].load(Relaxed);
            unsafe { c.written_back_lasting(from + 5, LEN - 12) };
            c.looked[1].load(Relaxed) - before
        };
        assert_eq!(go(), LEN as u64 - 12);
        (0..5).chain(LEN - 7..LEN).for_each(|i| put(to, i, get(from, i)));
        assert!(same());
        assert_eq!(go(), 0);
        // One byte in the first piece, in the middle, and in the last.
        [5, BLOCK + 300, LEN - 8].iter().for_each(|&i| put(from, i, !get(from, i)));
        assert_eq!(go(), 59 + 64 + 57);
        assert!(same());
        // Somebody sends a piece himself, and then it is again what it was when all was last looked at.
        let old = get(from, BLOCK + 256);
        put(from, BLOCK + 256, !old);
        assert!(unsafe { c.written_back(from + BLOCK + 256, 4) });
        put(from, BLOCK + 256, old);
        assert_eq!(go(), BLOCK as u64);
        assert!(same());
        assert_eq!(go(), 0);
        // While he is at it, the block goes whole each time.
        c.pieces[1].fetch_add(TIME + 1, SeqCst);
        assert_eq!((go(), go()), (BLOCK as u64, BLOCK as u64));
        c.pieces[1].fetch_sub(1, SeqCst);
        assert_eq!((go(), go()), (BLOCK as u64, 0));
    }

    #[test]
    fn the_lasting_data_reaches_the_card_whoever_is_at_work_in_it() {
        const LEN: usize = 4 * BLOCK;
        let (own, card) = (vec![0u64; LEN / 8 + 8], vec![0u64; LEN / 8 + 8]);
        let at = |v: &Vec<u64>| (v.as_ptr() as usize).next_multiple_of(LINE);
        let (from, to) = (at(&own), at(&card));
        // SAFETY: as above.
        let c = unsafe { Cached::new(from, to, LEN) };
        std::thread::scope(|s| {
            for t in 0..4usize {
                let c = &c;
                s.spawn(move || {
                    for i in 0..20_000usize {
                        // (Each has words of its own, which lie in lines with those of the others.)
                        let word = from + ((i * 7919 + t) * 16 % LEN) / 16 * 16 + t * 4;
                        unsafe {
                            (word as *mut u32).write_volatile((i % 3) as u32);
                            c.written_back(word, 4);
                        }
                    }
                });
            }
            s.spawn(|| (0..400).for_each(|_| unsafe { c.written_back_lasting(from, LEN) }));
        });
        unsafe { c.written_back_lasting(from, LEN) };
        let bytes = |at: usize| unsafe { std::slice::from_raw_parts(at as *const u8, LEN) };
        assert!(bytes(from) == bytes(to));
        drop((own, card));
    }

    #[repr(align(64))]
    struct Memory([u8; 1 << 14]);

    #[test]
    fn shards_count_each_stretch_once_and_small_copies_are_exact() {
        let mut from = Memory([0; 1 << 14]);
        let mut to = Memory([0; 1 << 14]);
        let (a, b) = (from.0.as_mut_ptr(), to.0.as_mut_ptr());
        // SAFETY: disjoint aligned arrays that outlive the test.
        let cached = unsafe { Cached::new(a as usize, b as usize, from.0.len()) };
        std::thread::scope(|scope| {
            for _ in 0..32 {
                scope.spawn(|| cached.said(1 << 15, None));
            }
        });
        assert!(cached.line().starts_with("32 stretches the engine was done with since the last line (1 MiB)"));
        assert!(cached.line().starts_with("0 stretches"));
        drop(cached);
        from.0.fill(7);
        for fast in [false, true] {
            for n in [1, 63, 64, 65, 255, 256, 257] {
                to.0.fill(0);
                // SAFETY: both ranges start three bytes into the arrays and fit.
                unsafe { send(from.0.as_ptr().add(3), to.0.as_mut_ptr().add(3), n, fast) };
                assert_eq!((to.0[2], to.0[3 + n]), (0, 0));
                assert_eq!(&to.0[3..3 + n], &from.0[3..3 + n]);
            }
        }
    }

    #[test]
    fn exactly_what_the_engine_names_is_copied() {
        let (mut own, mut card) = (Box::new(Memory([0; 1 << 14])), Box::new(Memory([0; 1 << 14])));
        own.0.iter_mut().enumerate().for_each(|(i, b)| *b = (i * 7 % 251 + 1) as u8);
        let at = own.0.as_ptr() as usize;
        // The memory in here begins a line into the test's and ends a line before its end.
        let (from, len) = (at + LINE, own.0.len() - 2 * LINE);
        // SAFETY: the test's memory, which outlives it.
        let mut c = unsafe { Cached::new(from, card.0.as_mut_ptr() as usize + LINE, len) };
        c.watch = Some(Watch::new(len));
        let mut must = vec![0u8; own.0.len()];
        // Within a line, over the edge of one, whole ones, many with a piece at both ends, and nothing.
        for (off, n) in [(70, 5), (190, 10), (256, 128), (1001, 3333), (5000, 0)] {
            // SAFETY: as above.
            assert_eq!(unsafe { c.written_back(at + off, n) }, n != 0);
            must[off..off + n].copy_from_slice(&own.0[off..off + n]);
            assert!(card.0[..] == must[..], "{off}+{n}");
        }
        // What begins before the memory or ends behind it: the part inside. What lies outside: nothing.
        let end = own.0.len();
        for (off, n, inside) in [(0, 80, LINE..80), (end - 100, 100, end - 100..end - LINE), (0, LINE, 0..0), (end - LINE, 64, 0..0)] {
            // SAFETY: as above.
            assert_eq!(unsafe { c.written_back(at + off, n) }, !inside.is_empty());
            must[inside.clone()].copy_from_slice(&own.0[inside]);
            assert!(card.0[..] == must[..], "{off}+{n}");
        }
        let line = c.line();
        assert!(line.starts_with("6 stretches the engine was done with since the last line (0 MiB)"), "{line}");
        assert!(c.line().starts_with("0 stretches"));
        // Everything said: nothing is missing. A byte written and not said: its page is.
        // SAFETY: as above.
        unsafe { c.written_back(from, len) };
        c.look();
        assert_eq!((c.forgotten(), c.unsaid_of(from, len)), (vec![], vec![]));
        for i in [5000, 5007, 5200] {
            own.0[LINE + i] ^= 1;
        }
        assert_eq!(c.unsaid_of(from, len), vec![(from + 5000, 8, 2), (from + 5200, 1, 1)]);
        assert_eq!((c.unsaid_of(from + 4990, 10), c.unsaid_of(from + 5001, 100)), (vec![], vec![(from + 5007, 1, 1)]));
        // Two pages with something new, one of which goes on changing: the other was forgotten.
        own.0[LINE + 9000] ^= 1;
        c.look();
        own.0[LINE + 9001] ^= 1;
        assert_eq!((c.forgotten(), c.forgotten()), (vec![(from + 4096, 4096)], vec![]));
        // Who said what, once.
        [(7, 100), (9, 5000), (7, 200)].into_iter().for_each(|(by, n)| c.said_by(|| by, n));
        assert_eq!((c.who(), c.who()), (vec![(9, 1, 5000), (7, 2, 300)], vec![]));
    }

    /// Somebody changes a word and is done with it between the moment a block is read and the one it is written to the card.
    #[test]
    fn the_newest_bytes_stay_whoever_copies_last() {
        const LEN: usize = 3 * BLOCK + 4096;
        let room = || vec![0u64; LEN / 8 + 8];
        let (own, card) = (room(), room());
        let line = |v: &[u64]| (v.as_ptr() as usize).next_multiple_of(LINE);
        let (from, to) = (line(&own), line(&card));
        // SAFETY: the test's memory, which outlives it.
        let c = unsafe { Cached::new(from, to, LEN) };
        let words = |at: usize| (0..LEN / 4).map(move |i| unsafe { ((at + 4 * i) as *const u32).read_volatile() });
        let word = |off: usize, value: u32| unsafe { ((from + off) as *mut u32).write_volatile(value) };
        let blocks = Mutex::new(Vec::new());
        // SAFETY: as above, for all of these; nobody but this thread is there.
        c.whole(from, LEN, |off, n| unsafe {
            let read = std::slice::from_raw_parts((from + off) as *const u8, n).to_vec();
            let mut blocks = blocks.lock().unwrap();
            blocks.push(off / BLOCK);
            match blocks[..] {
                // In the block at work: twice, so that it is copied three times. In one that comes later, and in one that is over.
                [0] | [0, 0] => (word(8, 5 + blocks.len() as u32), c.written_back(from + 8, 4)),
                [0, 0, 0] => (word(BLOCK + 8, 8), c.written_back(from + BLOCK + 8, 4)),
                [0, 0, 0, 1] => (word(12, 9), c.written_back(from + 12, 4)),
                _ => ((), true),
            };
            std::ptr::copy_nonoverlapping(read.as_ptr(), (to + off) as *mut u8, n);
        });
        assert_eq!(*blocks.lock().unwrap(), [0, 0, 0, 1, 2, 3]);
        assert_eq!(words(to).take(4).collect::<Vec<_>>(), [0, 0, 7, 9]);
        assert!(words(from).eq(words(to)), "old bytes over new ones");
        let line = c.line();
        assert!(line.starts_with("5 stretches") && line.contains(", 2 blocks of them again"), "{line}");
        // A stretch within: just that.
        // SAFETY: as above.
        unsafe {
            (0..LEN / 4).for_each(|i| ((from + 4 * i) as *mut u32).write(77));
            c.written_back_whole(from + BLOCK - 100, BLOCK + 200);
        }
        let there: Vec<_> = words(to).enumerate().filter(|(_, w)| *w == 77).map(|(i, _)| i).collect();
        assert_eq!((there[0], there.len(), there[there.len() - 1]), ((BLOCK - 100) / 4, (BLOCK + 200) / 4, (2 * BLOCK + 100) / 4 - 1));
    }
}
