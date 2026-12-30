//! Reads that may meet memory somebody gave back: the read's own code names where it goes on then (PengVIn:
//! `crates/pengvin-linux/src/fault.rs`, `guard_counted`).

use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_IN_PAGE_ERROR};
use windows_sys::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS};

const REGIONS: usize = 16;
const GO_ON: i32 = -1;
const NOT_OURS: i32 = 0;

/// Start (nought: none), end, where it goes on, and what counts it.
static TABLE: [[AtomicUsize; 4]; REGIONS] = [const { [const { AtomicUsize::new(0) }; 4] }; REGIONS];
static REGISTERING: Mutex<()> = Mutex::new(());

fn install() -> Result<(), String> {
    static ON: OnceLock<bool> = OnceLock::new();
    // (First of all handlers: such a fault is no crash, and others would write one down.)
    // SAFETY: the handler lives for the process and touches only its own table and the context it is given.
    match ON.get_or_init(|| !unsafe { AddVectoredExceptionHandler(1, Some(handler)) }.is_null()) {
        true => Ok(()),
        false => Err("Windows took no exception handler".into()),
    }
}

unsafe extern "system" fn handler(pointers: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows hands over both records, valid for the call.
    unsafe {
        let code = (*(*pointers).ExceptionRecord).ExceptionCode;
        if code != EXCEPTION_ACCESS_VIOLATION && code != EXCEPTION_IN_PAGE_ERROR {
            return NOT_OURS;
        }
        let context = (*pointers).ContextRecord;
        let at = (*context).Rip as usize;
        for slot in &TABLE {
            let start = slot[0].load(Ordering::Acquire);
            if start == 0 {
                break;
            }
            if (start..slot[1].load(Ordering::Relaxed)).contains(&at) {
                (*(slot[3].load(Ordering::Relaxed) as *const AtomicU32)).fetch_add(1, Ordering::Relaxed);
                (*context).Rip = slot[2].load(Ordering::Relaxed) as u64;
                return GO_ON;
            }
        }
    }
    NOT_OURS
}

/// A fault of an instruction in `start..end` goes on at `exit`, and `caught` counts it.
pub fn guard_counted(start: usize, end: usize, exit: usize, caught: &'static AtomicU32) -> Result<(), String> {
    install()?;
    let _held = REGISTERING.lock().unwrap_or_else(|e| e.into_inner());
    for slot in &TABLE {
        match slot[0].load(Ordering::Acquire) {
            0 => {
                slot[1].store(end, Ordering::Relaxed);
                slot[2].store(exit, Ordering::Relaxed);
                slot[3].store(caught.as_ptr() as usize, Ordering::Relaxed);
                slot[0].store(start, Ordering::Release);
                return Ok(());
            }
            there if there == start => return Ok(()),
            _ => {}
        }
    }
    Err(format!("at most {REGIONS} guarded reads"))
}
