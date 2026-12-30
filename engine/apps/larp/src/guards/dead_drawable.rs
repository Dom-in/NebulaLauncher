//! What an entity is drawn by, made from a model that is gone. `LARP_GAME_GUARDS=0` leaves the game's code as it is.
//!
//! When the game puts an entity in the world it works out how that one is drawn (title+0x82C970): it goes to the entity's own record, from there to the
//! model's description, and from there to a table (+18h of the description), one entry of 64 bytes for each level of detail (title+0x13F50F0). In a
//! player's session of 45 minutes, with cars and people from mods and the card's memory full, the description was no longer one: its table was at 15h,
//! and the game ended with a read of 49h (title+0x13F512F, 2026-12-30). Why it was gone is not known; the memory held something else by then.
//!
//! The way to the table: the record's +10h says the model, the model's +10h its description, and the description's +18h the table. The one call that
//! leads there asks first whether each of the three can be an address at all. If not, the game takes the way out it has itself for an entity
//! with nothing to draw (title+0x82CBC4: the answer is no), which its caller expects. The entity is not seen; the game goes on. With a table that can
//! be one nothing changes.
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::guards::title_code::{self, Site};

/// `call title+0x5516C80`, which reads the table.
const CALL: Site = Site { at: 0x82_CC0B, bytes: &[0xE8, 0x70, 0xA0, 0xCE, 0x04] };
/// `xor r13d, r13d; mov eax, r13d; lea rsp, [rbp+0FB8h]`: the way out, which sets the stack by itself.
const OUT: Site = Site { at: 0x82_CBC4, bytes: &[0x45, 0x31, 0xED, 0x44, 0x89, 0xE8, 0x48, 0x8D, 0xA5, 0xB8, 0x0F, 0, 0] };
/// `mov rcx, [rcx+10h]` in the function called: where the description comes from.
const READS: Site = Site { at: 0x551_6C9E, bytes: &[0x48, 0x8B, 0x49, 0x10] };
/// `mov r15, [rcx+10h]` in the one that one calls: the description, from the model.
const DESCRIPTION: Site = Site { at: 0x13F_5100, bytes: &[0x4C, 0x8B, 0x79, 0x10] };
/// `mov r12, [r15+18h]`: where its table does.
const TABLE: Site = Site { at: 0x13F_5128, bytes: &[0x4D, 0x8B, 0x67, 0x18] };
const SITES: [&Site; 5] = [&CALL, &OUT, &READS, &DESCRIPTION, &TABLE];
/// The function called.
const TITLE: usize = 0x551_6C80;

static GOES_ON: AtomicUsize = AtomicUsize::new(0);
static GOES_OUT: AtomicUsize = AtomicUsize::new(0);
static MET: AtomicU64 = AtomicU64::new(0);

/// In the place of the function. An address of the game lies between 64 KiB and 128 TiB; rax and r9 to r11 are free here. The way out sets the stack
/// itself, so the place to return to may stay on it; `sub rsp, 28h` has it even for the call.
#[unsafe(naked)]
unsafe extern "system" fn asks(record: usize, entity: usize, to: usize) {
    core::arch::naked_asm!(
        "mov r10, 0x7fffffff0000",
        "mov rax, [rcx+0x10]",
        "lea r9, [rax-0x10000]",
        "cmp r9, r10",
        "jae 2f",
        "mov rax, [rax+0x10]",
        "lea r9, [rax-0x10000]",
        "cmp r9, r10",
        "jae 2f",
        "mov rax, [rax+0x18]",
        "lea r9, [rax-0x10000]",
        "cmp r9, r10",
        "jae 2f",
        "jmp qword ptr [rip+{on}]",
        "2:",
        "sub rsp, 0x28",
        "mov rcx, rdx",
        "call {met}",
        "add rsp, 0x28",
        "jmp qword ptr [rip+{out}]",
        on = sym GOES_ON,
        out = sym GOES_OUT,
        met = sym met,
    )
}

/// `entity`'s +9Ch says which model it is of; the game has read it by now.
extern "system" fn met(entity: *const u8) {
    let n = MET.fetch_add(1, Relaxed) + 1;
    if title_code::to_say(n) {
        // SAFETY: the game's own entity, whose +30h it has looked at before the call; none is said for a null one.
        let model = if entity.is_null() { 0 } else { unsafe { entity.add(0x9C).cast::<u32>().read_unaligned() } };
        tracing::warn!("a model whose description is gone (index {model:#x}): the entity is not drawn, the game goes on ({n} so far)");
    }
}

/// # Safety
/// `base` is the mapped program of the build, of which nothing runs yet.
unsafe fn place(base: usize) -> Result<(), String> {
    // SAFETY: by contract.
    unsafe { title_code::compare(base, &SITES) }?;
    GOES_ON.store(base + TITLE, Relaxed);
    GOES_OUT.store(base + OUT.at, Relaxed);
    let old: &[u8; 5] = CALL.bytes.try_into().expect("a call of five bytes");
    // SAFETY: as above; the call has just been compared.
    unsafe { larp_loader::call_site(base + CALL.at, old, asks as *const () as usize) }.map_err(|e| e.to_string())
}

/// Puts it in the program mapped at `base`, of which nothing runs yet.
pub(super) fn install(base: usize) {
    // SAFETY: by contract.
    title_code::guard(title_code::GUARDS, "an entity whose model's description is gone", "it ends the game at +0x13f512f", || unsafe { place(base) });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the game's function does here: it answers through `to`.
    extern "system" fn title(_record: usize, _entity: usize, to: *mut u32) {
        // SAFETY: the test's own.
        unsafe { to.write(1) };
    }

    /// As in the game: rbp has the frame, the call is one of several, and the way out sets the stack by it.
    #[unsafe(naked)]
    unsafe extern "system" fn frame(_record: usize, _entity: usize, _to: *mut u32) -> u32 {
        core::arch::naked_asm!(
            "push rbp",
            "mov rbp, rsp",
            "sub rsp, 0x20",
            "call {asks}",
            "mov eax, 1",
            "mov rsp, rbp",
            "pop rbp",
            "ret",
            asks = sym asks,
        )
    }

    #[unsafe(naked)]
    unsafe extern "system" fn out() {
        core::arch::naked_asm!("xor eax, eax", "mov rsp, rbp", "pop rbp", "ret")
    }

    #[test]
    fn only_a_table_that_is_no_address_takes_the_way_out() {
        GOES_ON.store(title as *const () as usize, Relaxed);
        GOES_OUT.store(out as *const () as usize, Relaxed);
        let entity = [0u8; 0xA0];
        // As the game goes: the record's +10h, that one's +10h, and the table at +18h of what it says.
        let ask = |model: usize| {
            let (record, mut called) = ([0, 0, model], 0);
            // SAFETY: functions of our own, and memory of ours.
            let went_on = unsafe { frame(record.as_ptr() as usize, entity.as_ptr() as usize, &mut called) };
            assert_eq!(went_on, called);
            went_on == 1
        };
        let through = |description: usize| {
            // What lies at the model's own +18h is no table, and says nothing: the 1.12's first trial left out healthy cars by it.
            [0usize, 0x18_0000_0000, 0x7FFF_0000_0000].map(|other| ask([0, 0, description, other].as_ptr() as usize))
        };
        for (table, goes_on) in [
            (0, false), (0x15, false), (0xFFFF, false), (0x1_0000, true), (0x18_01A7_ADA0, true), (0x7FFF_FFFE_FFFF, true),
            (0x8000_0000_0000, false), (0x57D4_084F_3694_B400, false), (usize::MAX, false),
        ] {
            assert_eq!(through([0, 0, 0, table].as_ptr() as usize), [goes_on; 3], "{table:#x}");
        }
        assert_eq!(through(0), [false; 3], "no description at all");
        assert_eq!(through(0x15), [false; 3], "a description that is no address");
        assert!(!ask(0) && !ask(0x15), "no model");
        assert_eq!(MET.load(Relaxed), 6 * 3 + 2 * 3 + 2);
    }

    #[test]
    fn other_code_is_left_alone() {
        crate::guards::title_code::image::Image::new(&SITES).refuses_other_code(&SITES, place);
    }
}
