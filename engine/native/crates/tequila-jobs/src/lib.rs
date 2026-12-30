//! PengVIn's own versions of the jobs the title works out a frame with: the same results from less of the processor.
//!
//! `src/title` is PengVIn 0.3.3's `apps/pengvin/src/title/native_jobs` (868b0c8, GPL-3.0-or-later) nearly as it is, so that a later version
//! can be laid over it, and `replace.rs`, `detour.rs` and `near.rs` are its loader's. What they ask of Linux is answered for Windows here:
//! `mem.rs`, `fault.rs` and `own.rs`. Not here is its queue of jobs (`ready`): it counts on five recording threads and on Linux's futexes, and this
//! engine has its own (`tequila-pc`: `threads`, `futex`, `jobs`). PengVIn's jobs then go through the title's queue, a case they provide for.
//!
//! Every job compares the title's code with what it was written for, and stays out where that differs.
#![cfg(windows)]
#![allow(dead_code, clippy::all, unsafe_op_in_unsafe_fn)]

// (The names PengVIn's files know these parts by.)
extern crate self as pengvin_game;
extern crate self as pengvin_linux;
extern crate self as pengvin_loader;
extern crate self as pengvin_probe;

#[doc(hidden)]
pub mod detour;
#[doc(hidden)]
pub mod fault;
#[doc(hidden)]
pub mod hooks;
#[doc(hidden)]
pub mod mem;
#[doc(hidden)]
pub mod near;
#[doc(hidden)]
pub mod own;
#[doc(hidden)]
pub mod probe;
#[doc(hidden)]
pub mod replace;
#[doc(hidden)]
pub mod scene_pool;
mod title;

#[doc(hidden)]
pub use probe::{Mutex, MutexGuard, attached, code};

/// The one build of the game all of this was written for.
pub const RETAIL_BLAKE3: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// Puts the jobs in place. With `fast_simulation` people, cars and sounds far away or out of sight are worked out less often as well.
/// An error says that the title's code was left half changed: the game must not start then.
///
/// # Safety
/// The retail image is mapped at `base`, whole and with its imports, is the process's own program (its static thread-local data has index
/// nought), and nothing of it runs yet; nobody else changes its code meanwhile.
pub unsafe fn install(base: usize, fast_simulation: bool) -> Result<(), String> {
    if larp_loader::title_tls_index() != Some(0) {
        tracing::warn!("PengVIn's jobs: left out, the game is not this process's own program");
        return Ok(());
    }
    // SAFETY: by contract.
    unsafe { title::native_jobs::install(base, &hooks::RETAIL, fast_simulation) }.map_err(|error| format!("PengVIn's jobs: {error}"))?;
    let (places, calls) = replace::placed();
    tracing::info!(places, calls, fast_simulation, "PengVIn's jobs: in place");
    Ok(())
}
