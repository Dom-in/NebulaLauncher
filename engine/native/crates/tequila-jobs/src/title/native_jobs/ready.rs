//! PengVIn's queue of jobs is not here (see `lib.rs`): these are the answers its other jobs get where it does not run.

pub(super) fn runs() -> bool {
    false
}

pub(super) fn level() -> Option<usize> {
    None
}

pub(super) fn home_rests() -> u32 {
    0
}

pub(super) fn batch() -> usize {
    0
}

#[inline(always)]
pub(super) fn identify(_family: usize) {}

#[inline(always)]
pub(super) fn objects(_count: u32, _reused: u32) {}
