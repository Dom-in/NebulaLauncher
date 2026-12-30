//! The four functions `native_jobs` asks PengVIn's table for (`crates/pengvin-game/src/hooks/table.rs`).

#[derive(Debug, Clone, Copy)]
pub struct Function {
    pub rva: usize,
    /// Its first whole instructions, five bytes or more.
    pub entry: &'static [u8],
}

#[derive(Debug, Clone, Copy)]
pub struct Hooks {
    pub blake3: &'static str,
    pub index_lookup: Option<Function>,
    pub release_dependencies: Option<Function>,
    pub recycle_buckets: Option<Function>,
    pub sphere_select: Option<Function>,
}

const fn function(rva: usize, entry: &'static [u8]) -> Option<Function> {
    Some(Function { rva, entry })
}

pub static RETAIL: Hooks = Hooks {
    blake3: crate::RETAIL_BLAKE3,
    index_lookup: function(0x4_7DC0, &[0x56, 0x83, 0x79, 0x1C, 0x00]),
    release_dependencies: function(0x4E5_3AD0, &[0x48, 0x0F, 0xBF, 0xC2, 0x48, 0xC7, 0xC2, 0xE0, 0xFD, 0xFF, 0xFF]),
    recycle_buckets: function(0x55A_E100, &[0x56, 0x48, 0x8B, 0x81, 0x10, 0x00, 0x0F, 0x00]),
    sphere_select: function(0x54C_03E0, &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x48]),
};
