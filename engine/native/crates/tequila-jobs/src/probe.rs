//! PengVIn's profiler, which is not here: nobody is ever attached.

pub type Mutex<T> = std::sync::Mutex<T>;
pub type MutexGuard<'a, T> = std::sync::MutexGuard<'a, T>;

#[inline(always)]
pub fn attached() -> bool {
    false
}

pub fn code(_at: usize, _len: usize, _from: usize, _what: &str) {}

#[macro_export]
#[doc(hidden)]
macro_rules! total {
    ($name:expr, $count:expr) => {{
        let _ = $count;
    }};
}
