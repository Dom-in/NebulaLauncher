//! The title's queue of the scene. PengVIn can move it out of the image; here it stays where the title has it.

const QUEUE: usize = 0x0940_bff0;

pub fn queue(base: usize) -> usize {
    base + QUEUE
}

pub fn as_shipped(_start: usize, _code: &mut [u8]) {}
