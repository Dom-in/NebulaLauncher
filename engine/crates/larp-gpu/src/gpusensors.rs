//! Nebula: the card's temperature, power and clock for the F9 counter, from
//! NVIDIA's management library (`nvml.dll`, installed with the driver).
//!
//! Read only by the overlay's worker thread, while the full counter shows.
//! Without the library, or on another maker's card, every figure is `None`
//! and the counter leaves its place out. `NEBULA_SENSORS=0` turns it off.

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCSTR, w};

type InitFn = unsafe extern "C" fn() -> i32;
type HandleFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type TypedFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type PlainFn = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;

/// `NVML_TEMPERATURE_GPU` and `NVML_CLOCK_GRAPHICS`.
const TEMPERATURE_GPU: u32 = 0;
const CLOCK_GRAPHICS: u32 = 0;

/// One reading; what the library does not give is `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) temp_c: Option<u32>,
    pub(crate) power_w: Option<u32>,
    pub(crate) clock_mhz: Option<u32>,
}

struct Library {
    device: *mut c_void,
    temperature: TypedFn,
    clock: TypedFn,
    power: PlainFn,
}

// SAFETY: an NVML device handle may be used from any thread.
unsafe impl Send for Library {}
// SAFETY: NVML's calls are thread-safe.
unsafe impl Sync for Library {}

fn open() -> Option<Library> {
    if std::env::var("NEBULA_SENSORS").is_ok_and(|v| v.trim() == "0") {
        return None;
    }
    // SAFETY: the driver's own library, from System32 only; the names are
    // NUL-terminated and each function has the signature `nvml.h` gives it.
    unsafe {
        let dll = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let find = |name: &std::ffi::CStr| GetProcAddress(dll, PCSTR::from_raw(name.as_ptr().cast()));
        type Raw = unsafe extern "system" fn() -> isize;
        let init = std::mem::transmute::<Raw, InitFn>(find(c"nvmlInit_v2")?);
        let handle = std::mem::transmute::<Raw, HandleFn>(find(c"nvmlDeviceGetHandleByIndex_v2")?);
        let temperature = std::mem::transmute::<Raw, TypedFn>(find(c"nvmlDeviceGetTemperature")?);
        let clock = std::mem::transmute::<Raw, TypedFn>(find(c"nvmlDeviceGetClockInfo")?);
        let power = std::mem::transmute::<Raw, PlainFn>(find(c"nvmlDeviceGetPowerUsage")?);
        if init() != 0 {
            return None;
        }
        let mut device = std::ptr::null_mut();
        if handle(0, &raw mut device) != 0 || device.is_null() {
            return None;
        }
        Some(Library { device, temperature, clock, power })
    }
}

/// The first NVIDIA card's figures now.
pub(crate) fn read() -> Reading {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    let Some(lib) = LIBRARY.get_or_init(open) else {
        return Reading::default();
    };
    let typed = |f: TypedFn, kind: u32| {
        let mut value = 0u32;
        // SAFETY: a live device handle and an output of the declared size.
        (unsafe { f(lib.device, kind, &raw mut value) } == 0 && value > 0).then_some(value)
    };
    let mut milliwatts = 0u32;
    // SAFETY: as above.
    let power = unsafe { (lib.power)(lib.device, &raw mut milliwatts) } == 0 && milliwatts > 0;
    Reading {
        temp_c: typed(lib.temperature, TEMPERATURE_GPU),
        power_w: power.then(|| (milliwatts + 500) / 1000),
        clock_mhz: typed(lib.clock, CLOCK_GRAPHICS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a computer without an NVIDIA card every figure is missing; with
    /// one they are plausible. Never a made-up number.
    #[test]
    fn a_reading_is_plausible_or_missing() {
        let r = read();
        println!("capteurs : {r:?}");
        assert!(r.temp_c.is_none_or(|t| (5..=120).contains(&t)), "{r:?}");
        assert!(r.power_w.is_none_or(|p| (1..=900).contains(&p)), "{r:?}");
        assert!(r.clock_mhz.is_none_or(|c| (50..=5000).contains(&c)), "{r:?}");
    }
}
