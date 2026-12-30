//! What PengVIn's files ask of the system's memory (`crates/pengvin-linux/src/mem.rs`), of Windows.

use std::ops::Range;
use std::ptr::NonNull;
use std::{fmt, io};

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_FREE, MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
    VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

pub const PAGE: usize = 0x1000;
const REACH: usize = 1 << 31;
/// What Windows deals out addresses in.
const GRAIN: usize = 64 << 10;

/// Stretches whose protection could not be put back, and which it was.
pub type Left = Vec<(Range<usize>, i32)>;

#[derive(Debug)]
pub struct PatchError {
    pub source: io::Error,
    pub written: bool,
    pub left: Left,
}

impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.source)?;
        if self.written {
            f.write_str(", after the bytes went in")?;
        }
        for (range, _) in &self.left {
            write!(f, "; {:#x}..{:#x} left writable", range.start, range.end)?;
        }
        Ok(())
    }
}

impl std::error::Error for PatchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn query(at: usize) -> io::Result<MEMORY_BASIC_INFORMATION> {
    // SAFETY: plain data the call fills.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is as long as is said; any address may be asked about.
    match unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(info),
    }
}

/// The protections of whole pages, stretch by stretch.
fn protections(pages: &Range<usize>) -> io::Result<Left> {
    let mut found = Vec::new();
    let mut at = pages.start;
    while at < pages.end {
        let info = query(at)?;
        if info.State != MEM_COMMIT {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let end = (info.BaseAddress as usize + info.RegionSize).min(pages.end);
        found.push((at..end, info.Protect as i32));
        at = end;
    }
    Ok(found)
}

fn set_protection(range: &Range<usize>, protection: u32) -> io::Result<()> {
    let mut before = 0;
    // SAFETY: changes the protection only; whoever asks for less than there is knows the stretch.
    match unsafe { VirtualProtect(range.start as *const _, range.len(), protection, &mut before) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

pub fn reprotect(parts: &[(Range<usize>, i32)]) -> Result<(), (io::Error, Left)> {
    let mut first = None;
    let mut refused = Vec::new();
    for (range, protection) in parts {
        if let Err(error) = set_protection(range, *protection as u32) {
            first.get_or_insert(error);
            refused.push((range.clone(), *protection));
        }
    }
    first.map_or(Ok(()), |error| Err((error, refused)))
}

/// # Safety
/// No other reference to those bytes is in use while `f` runs, and nobody runs them; what `f` writes is what the program finds there.
pub unsafe fn patch<R>(at: usize, len: usize, f: impl FnOnce(&mut [u8]) -> R) -> io::Result<R> {
    // SAFETY: as this function's contract.
    unsafe { patch_reporting(at, len, f) }.map_err(|error| error.source)
}

/// # Safety
/// As [`patch`].
pub unsafe fn patch_reporting<R>(at: usize, len: usize, f: impl FnOnce(&mut [u8]) -> R) -> Result<R, PatchError> {
    let refused = |source| PatchError { source, written: false, left: Vec::new() };
    if len == 0 {
        return Ok(f(&mut []));
    }
    let end = at.checked_add(len).ok_or_else(|| refused(io::Error::from(io::ErrorKind::InvalidInput)))?;
    let pages = at & !(PAGE - 1)..end.next_multiple_of(PAGE);
    let before = protections(&pages).map_err(refused)?;
    for (done, (range, _)) in before.iter().enumerate() {
        // (Windows takes one call for each stretch of an image, and no more than one stretch a call.)
        if let Err(source) = set_protection(range, PAGE_EXECUTE_READWRITE) {
            let left = reprotect(&before[..done]).err().map(|(_, left)| left).unwrap_or_default();
            return Err(PatchError { source, written: false, left });
        }
    }
    // SAFETY: committed and writable now; nobody else has a reference, by contract.
    let result = f(unsafe { std::slice::from_raw_parts_mut(at as *mut u8, len) });
    // SAFETY: the process's own memory.
    unsafe { FlushInstructionCache(GetCurrentProcess(), at as *const _, len) };
    match reprotect(&before) {
        Ok(()) => Ok(result),
        Err((source, left)) => Err(PatchError { source, written: true, left }),
    }
}

/// `len` bytes of nought, writable, that a 32-bit displacement reaches from everywhere in `range` and that reach all of it.
pub fn near(range: Range<usize>, len: usize) -> io::Result<NonNull<u8>> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let len = len.checked_next_multiple_of(PAGE).filter(|&len| len > 0 && range.start <= range.end).ok_or_else(invalid)?;
    let lowest = range.end.saturating_sub(REACH).max(GRAIN).next_multiple_of(GRAIN);
    let highest = range.start.checked_add(REACH).ok_or_else(invalid)?;
    // Behind the range first, then before it, each time the nearest.
    let mut at = range.end.next_multiple_of(GRAIN);
    while at.checked_add(len).is_some_and(|end| end <= highest) {
        let info = query(at)?;
        let end = info.BaseAddress as usize + info.RegionSize;
        if info.State == MEM_FREE && end - at >= len {
            if let Some(place) = take(at, len) {
                return Ok(place);
            }
            at += GRAIN;
        } else {
            at = end.next_multiple_of(GRAIN);
        }
    }
    let mut below = range.start;
    while below > lowest {
        let info = query(below - 1)?;
        let first = info.BaseAddress as usize;
        if info.State == MEM_FREE
            && let Some(at) = below.checked_sub(len).map(|at| at & !(GRAIN - 1)).filter(|&at| at >= first.max(lowest))
        {
            if let Some(place) = take(at, len) {
                return Ok(place);
            }
            below = at;
        } else {
            below = first;
        }
    }
    Err(io::Error::from(io::ErrorKind::OutOfMemory))
}

fn take(at: usize, len: usize) -> Option<NonNull<u8>> {
    // SAFETY: asks for addresses nobody has; Windows refuses if somebody was faster.
    NonNull::new(unsafe { VirtualAlloc(at as *const _, len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) }.cast())
}

/// Closes `len` bytes of a [`near`] mapping from its start (whole pages) as code.
pub fn seal(at: NonNull<u8>, len: usize) -> io::Result<()> {
    let start = at.as_ptr() as usize;
    set_protection(&(start..start + len.next_multiple_of(PAGE)), PAGE_EXECUTE_READ)?;
    // SAFETY: the process's own memory.
    unsafe { FlushInstructionCache(GetCurrentProcess(), start as *const _, len) };
    Ok(())
}

/// Gives a [`near`] mapping back that nobody refers to.
pub fn unmap_near(at: NonNull<u8>) {
    // SAFETY: a mapping of ours, by contract unused.
    unsafe { VirtualFree(at.as_ptr().cast(), 0, MEM_RELEASE) };
}

/// A copy of `bytes` that can be run, for good.
pub fn code(bytes: &[u8]) -> io::Result<NonNull<u8>> {
    // SAFETY: a fresh mapping.
    let place = unsafe { VirtualAlloc(std::ptr::null(), bytes.len().max(1), MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
    let place = NonNull::new(place.cast::<u8>()).ok_or_else(io::Error::last_os_error)?;
    // SAFETY: at least as long, and nobody else's.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), place.as_ptr(), bytes.len()) };
    seal(place, bytes.len().max(1))?;
    Ok(place)
}

pub mod dirty {
    /// Which pages of somebody else's memory were written. Windows tells that only of memory that was asked for so, and the title's was not:
    /// there is never one, and whoever asks looks through the title's tables as the title does.
    #[derive(Debug)]
    pub struct Own(std::convert::Infallible);

    impl Own {
        pub fn new(_at: usize, _len: usize) -> Option<Self> {
            None
        }

        pub fn drain(&self, _pages: &mut Vec<usize>) -> bool {
            match self.0 {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_memory_is_in_reach_of_both_ends_and_can_be_sealed_and_patched() {
        let here = near_memory_is_in_reach_of_both_ends_and_can_be_sealed_and_patched as *const () as usize;
        let range = here..here + 0x100_0000;
        let place = near(range.clone(), PAGE + 1).unwrap();
        let at = place.as_ptr() as usize;
        assert!(range.end.abs_diff(at) < REACH && (at + 2 * PAGE).abs_diff(range.start) <= REACH);
        seal(place, PAGE).unwrap();
        // SAFETY: ours alone.
        unsafe { patch_reporting(at, 2, |code| code.copy_from_slice(&[0x90, 0xc3])) }.unwrap();
        assert_eq!(query(at).unwrap().Protect, PAGE_EXECUTE_READ);
        assert_eq!(query(at + PAGE).unwrap().Protect, PAGE_READWRITE);
        // SAFETY: `nop; ret`.
        unsafe { std::mem::transmute::<usize, extern "win64" fn()>(at)() };
        unmap_near(place);
    }
}
