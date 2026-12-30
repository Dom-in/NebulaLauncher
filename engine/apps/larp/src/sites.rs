//! The title's bytes at the places a hook is about to change or lean on.
//!
//! From Bedrock 0.9.1 (`apps/larp/src/sites.rs`, GPL-3.0-or-later), with the switch of ours.

use std::sync::OnceLock;

/// A change's environment variable, read once: `0`, `off`, `false` or `no` turns it off.
pub struct Switch {
    name: &'static str,
    normal: bool,
    on: OnceLock<bool>,
}

impl Switch {
    pub const fn new(name: &'static str, normal: bool) -> Self {
        Self { name, normal, on: OnceLock::new() }
    }

    pub fn on(&self) -> bool {
        *self.on.get_or_init(|| match std::env::var(self.name) {
            Ok(v) => !["0", "off", "false", "no"].iter().any(|off| v.trim().eq_ignore_ascii_case(off)),
            Err(_) => self.normal,
        })
    }
}

/// Bedrock can turn a switch on and off while the game runs; here none does.
pub fn alternates(_name: &str) -> bool {
    false
}

/// An address in the title's image and the bytes the hook was written for.
pub type Site = (usize, &'static [u8]);

/// The first site whose bytes are not the expected ones: with one, a hook leaves the title alone.
/// It is another build, or a mod was there first.
///
/// # Safety
/// An image of `size` bytes is mapped at `base`.
pub unsafe fn unlike<'a>(
    base: usize,
    size: usize,
    sites: impl IntoIterator<Item = (usize, &'a [u8])>,
) -> Option<usize> {
    // SAFETY: the caller's.
    sites.into_iter().find(|&(at, bytes)| unsafe { other(base, size, at, bytes) }).map(|(at, _)| at)
}

/// Whether there is anything but `bytes` at `at`, or no such place in the image.
///
/// # Safety
/// An image of `size` bytes is mapped at `base`.
pub unsafe fn other(base: usize, size: usize, at: usize, bytes: &[u8]) -> bool {
    at.checked_add(bytes.len()).is_none_or(|end| end > size)
        // SAFETY: inside the mapped image, checked just before.
        || unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) } != bytes
}

#[cfg(test)]
pub(crate) mod tests {
    /// The player's copy of the title, mapped as for a run, with nothing of it running.
    pub(crate) fn title() -> larp_loader::LoadedImage {
        let exe = std::env::var_os("LARP_TITLE_EXE").expect("LARP_TITLE_EXE");
        let prepared = larp_loader::prepare(&std::fs::read(exe).unwrap()).unwrap();
        let dir = std::env::temp_dir().join("nebula-title-test");
        std::fs::create_dir_all(&dir).unwrap();
        larp_loader::load(&prepared, &dir).unwrap()
    }

    /// Where the call or jump at `at` ends up, through the relay a far hook has.
    ///
    /// # Safety
    /// `at` is a direct call or jump of mapped code that a hook has taken over.
    pub(crate) unsafe fn lands(at: usize) -> usize {
        // SAFETY: the caller's; what it leads to is code too.
        unsafe {
            let to = (at + 5).wrapping_add_signed(((at + 1) as *const i32).read_unaligned() as isize);
            let relay = (to as *const [u8; 6]).read_unaligned() == [0xff, 0x25, 0, 0, 0, 0];
            if relay { ((to + 6) as *const usize).read_unaligned() } else { to }
        }
    }

    #[test]
    fn the_first_place_with_other_bytes_is_named() {
        let image = [0x90u8, 0xe8, 1, 2, 3, 4, 0xc3];
        // SAFETY: the array is the image.
        let unlike = |sites: &[super::Site]| unsafe {
            super::unlike(image.as_ptr() as usize, image.len(), sites.iter().copied())
        };
        assert_eq!(unlike(&[(0, &[0x90]), (1, &[0xe8, 1, 2, 3, 4])]), None);
        assert_eq!(unlike(&[(0, &[0x90]), (6, &[0xcc]), (1, &[0xe9])]), Some(6));
        assert_eq!(unlike(&[(6, &[0xc3, 0xcc])]), Some(6), "past the image's end");
        assert_eq!(unlike(&[(usize::MAX, &[0xc3])]), Some(usize::MAX));
    }
}
