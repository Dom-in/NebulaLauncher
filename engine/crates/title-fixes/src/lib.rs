//! Repairs in the title's own code, for the classic renderer: see [`mod@fixes`].
//!
//! From Shiraz 4.1 (`crates/shiraz-fixes`, 2026-12-30, GPL-3.0-or-later), which took most of them from Mandy classic and the guards from Bedrock 0.9.1.
//! Left out here: those this engine has already (the job pool, the draw records, the record sets, the emptied requests, the pools' empty takes, the children without a table, the slots, a vehicle's
//! distances, the search for a vehicle, a model that is none, an entry without a type) and those that change how the
//! game plays. Their switches are named `LARP_FIX_*`.
#![cfg(windows)]

pub(crate) use larp_loader as loader;

mod fixes;

pub use fixes::{BUILD, install};
pub use fixes::switch::on_by_default;
use fixes::switch;

/// Asks the engine how many frames it has made.
static FRAMES: std::sync::OnceLock<fn() -> u64> = std::sync::OnceLock::new();

/// The engine's count of its frames, for the guard that has to know whether the game still goes on. Before [`install`].
pub fn frames_by(count: fn() -> u64) {
    let _ = FRAMES.set(count);
}

pub(crate) fn frames() -> u64 {
    FRAMES.get().map_or(0, |count| count())
}
