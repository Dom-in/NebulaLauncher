//! What of an earlier release's shaders and pipelines this one keeps.
//!
//! A translation and a pipeline are known by what made them, so another translator would make all of them again: more than 100,000 pipelines, up to an
//! hour at the first start (Nebula Engine 1.9.0 was taken back for that). This release's translator makes the same bytes as 1.11's for every program
//! but those in [`CHANGED`]. Found by translating each of the 19,091 programs the game had made on the author's computer with both, and by comparing
//! both packs of shaders written by hand. So those go under this translator's own name, and all others still under 1.11's.
//!
//! A program nobody compared stays under 1.11's name too. That is no mistake: what is kept there draws the same picture, it only lacks what is new.
//!
//! [`FILES`] ties all this to the translator that was compared. With any other nothing is taken over, and a test says so.

/// `LARP_TRANSLATOR_FILES` (`build.rs`) of the translator compared.
const FILES: &str = "36383d00e9e63ed8";
/// `shader_cache::sources_digest` of 1.8.0, 1.10.0 and 1.11.0.
const SOURCES: &str = "7f0fdd4a8897250bc544b9e731443b1f262cf91f6a8a8f143a465c40ec6db364";
/// `shader_replace::identity` of 1.10.0's and 1.11.0's pack: the same for every kind of card, with and without the options that choose among its shaders.
pub(crate) const REPLACEMENTS: &[&str] = &["71e0a99173564931c0b8acc52d2685a8e39c64dc52e3d02390fdac2a12b155cb"];
/// The programs that are made otherwise, in order.
const CHANGED: &[u64] = include!("earlier/changed.rs");

/// Whether this program has the translator compared.
pub(crate) fn same() -> bool {
    FILES == env!("LARP_TRANSLATOR_FILES")
}

/// Whether program `hash` (16 hex digits) is made otherwise than by the release before, or may be.
pub(crate) fn changed(hash: &str) -> bool {
    u64::from_str_radix(hash, 16).map_or(true, changed_number)
}

fn changed_number(hash: u64) -> bool {
    CHANGED.binary_search(&hash).is_ok() || larp_shader::emit::hdr_join::needs_layer_constants(hash)
}

/// The sources' digest the translation of `container` goes under, if not this translator's own.
pub(crate) fn sources_of(container: &[u8]) -> Option<&'static [u8; 32]> {
    static EARLIER: std::sync::OnceLock<Option<[u8; 32]>> = std::sync::OnceLock::new();
    let sources = EARLIER.get_or_init(|| same().then(|| blake3::Hash::from_hex(SOURCES).ok().map(|h| *h.as_bytes())).flatten()).as_ref()?;
    let hash = blake3::hash(container);
    let hash = u64::from_be_bytes(hash.as_bytes()[..8].try_into().expect("eight bytes"));
    (!changed_number(hash)).then_some(sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fails when the translator changes: players would wait for every shader and pipeline again. Compare the two, then write down what changed.
    #[test]
    fn the_translator_is_the_one_compared() {
        assert_eq!(FILES, env!("LARP_TRANSLATOR_FILES"));
        assert!(blake3::Hash::from_hex(SOURCES).is_ok());
        assert!(!REPLACEMENTS.is_empty() && REPLACEMENTS.iter().all(|r| blake3::Hash::from_hex(r).is_ok()));
    }

    #[test]
    fn the_changed_ones_are_in_order_and_go_under_their_own_name() {
        assert!(CHANGED.is_sorted_by(|a, b| a < b));
        assert!(CHANGED.first().is_none_or(|h| changed(&format!("{h:016x}"))));
        assert!(changed("no hash"));
        assert_eq!(sources_of(b"another program").is_some(), same());
    }
}
