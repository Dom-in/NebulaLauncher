//! Words each thread has of its own that code written by hand reaches in one instruction. PengVIn's lie at a fixed distance from Linux's `fs`; the like
//! on Windows are the first 64 slots of `TlsAlloc`, which lie in the thread's own block behind `gs`. They are nought in every thread to begin with.

use windows_sys::Win32::System::Threading::{TLS_OUT_OF_INDEXES, TlsAlloc, TlsFree};

/// `TEB::TlsSlots`, and how many there are.
const SLOTS: usize = 0x1480;
const THERE: u32 = 64;

/// `words` words of eight bytes in a row, for good: where they lie behind `gs`. `None`: there are no such any more.
pub fn seat(words: u32) -> Option<i32> {
    let mut others = Vec::new();
    let mut row: Vec<u32> = Vec::new();
    while row.len() < words as usize {
        // SAFETY: a plain request.
        let index = unsafe { TlsAlloc() };
        if index == TLS_OUT_OF_INDEXES {
            break;
        }
        if index >= THERE {
            others.push(index);
            break;
        }
        if row.last().is_some_and(|&last| last + 1 != index) {
            others.append(&mut row);
        }
        row.push(index);
    }
    let found = (row.len() == words as usize).then(|| (SLOTS + 8 * row[0] as usize) as i32);
    if found.is_none() {
        others.append(&mut row);
    }
    for index in others {
        // SAFETY: just asked for, and used by nobody.
        unsafe { TlsFree(index) };
    }
    found
}

/// Where such a word of this thread lies.
#[inline(always)]
pub fn here(offset: i32) -> usize {
    let block: usize;
    // SAFETY: the thread's block begins with its own address there, as Windows lays it out for every 64-bit program.
    unsafe { core::arch::asm!("mov {}, gs:[0x30]", out(reg) block, options(nostack, pure, readonly, preserves_flags)) };
    block + offset as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_thread_has_its_own_nought_and_gs_reaches_it() {
        let offset = seat(2).unwrap();
        let look = move || {
            let at = here(offset + 8) as *mut u64;
            // SAFETY: this thread's own word; nobody else knows of it.
            unsafe {
                let first = at.read_volatile();
                at.write_volatile(first + 7);
                let direct: u64;
                core::arch::asm!("mov {}, gs:[{}]", out(reg) direct, in(reg) offset as usize + 8, options(nostack, readonly));
                (first, direct)
            }
        };
        assert_eq!(look(), (0, 7));
        assert_eq!(std::thread::spawn(look).join().unwrap(), (0, 7));
        assert_ne!(seat(1), Some(offset));
    }
}
