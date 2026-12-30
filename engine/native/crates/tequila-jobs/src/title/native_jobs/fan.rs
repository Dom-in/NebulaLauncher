//! A job's pieces one after the other, on the thread that has the job. In PengVIn's own queue resting workers take some of them; the title's
//! has nobody to ask.

pub(in crate::title) fn fan(pieces: u32, body: &(dyn Fn(u32) + Sync)) {
    (0..pieces).for_each(body);
}

pub(in crate::title) fn offer(pieces: u32, body: &(dyn Fn(u32) + Sync)) {
    (0..pieces).for_each(body);
}

pub(in crate::title) fn lend(pieces: u32, body: &(dyn Fn(u32) + Sync)) {
    (0..pieces).for_each(body);
}

pub(in crate::title) fn hands() -> u32 {
    1
}
