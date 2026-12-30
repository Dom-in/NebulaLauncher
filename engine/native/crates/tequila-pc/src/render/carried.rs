//! What Windows keeps of the pipelines goes along to a new version of this program (`docs/PC_RENDER.md`, "Pipelines before play").
//!
//! The second half of the compiler's work, the code the card runs well, the driver makes on threads of its own while a pipeline *lives*, and Windows keeps
//! it in a folder that belongs to the path of the program. Preparation lets each pipeline go at once, so with the driver of now next to nothing gets there
//! (0.5 MiB for 120,202 pipelines, RTX 4060, 621.47, 12-29). And a new version lies in another folder: its first hours of play began with nothing, 74 ms
//! for a pipeline in place of 10, and the driver's threads took a core and a half all the while. So what an older version has for the same card and
//! driver is copied before the game's own process has a device, for with that Windows opens it ([`before_the_card`]); and where there is none, what is drawn with first is held until the driver is
//! through with it ([`hold`]). `LARP_PC_CARRY_SHADERS=0`: neither.
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::ahead::Wanted;
use super::compiled::HEAD;
use super::driver::{self, Place};
use super::pipelines::Pipelines;

/// Below this Windows has as good as nothing; one with less is not worth it.
const LITTLE: u64 = 32 << 20;
/// As long at the most, and so many at the most: what the game shows first.
const LONGEST: Duration = Duration::from_secs(45);
const MOST: usize = 800;

fn wanted() -> bool {
    super::dlss_inputs::says("LARP_PC_CARRY_SHADERS")
}

/// The files Windows has for the card in `folder`, the largest first: the database, and its journal (`-wal`) if there is one.
fn of_card(folder: &Path) -> Option<(PathBuf, u64)> {
    let all = std::fs::read_dir(folder).ok()?.flatten().map(|file| file.path());
    let ours = all.filter(|path| {
        path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
            let n = n.to_ascii_uppercase();
            n.contains("_VEN_") && n.ends_with(".DXCACHE")
        })
    });
    ours.filter_map(|path| Some((path.clone(), std::fs::metadata(&path).ok()?.len()))).max_by_key(|(_, len)| *len)
}

fn beside(file: &Path, ends: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(ends);
    name.into()
}

/// The largest store another version has: one that wrote into `kept` for this card and driver (`finished-<number>.bin` begins with `head`).
fn donor(windows: &Path, kept: &Path, head: &[u8; HEAD], own: &str) -> Option<PathBuf> {
    use std::io::Read;
    let (ours, _) = of_card(&windows.join(own))?;
    let of = |entry: std::fs::DirEntry| {
        let name = entry.file_name().into_string().ok()?;
        let number = name.strip_prefix("finished-")?.strip_suffix(".bin")?.to_owned();
        if number.eq_ignore_ascii_case(own) || !driver::number(&number) {
            return None;
        }
        let mut begins = [0; 8 + HEAD];
        std::fs::File::open(entry.path()).ok()?.read_exact(&mut begins).ok()?;
        let (file, len) = of_card(&windows.join(number))?;
        (begins[8..] == head[..] && file.file_name() == ours.file_name() && len >= LITTLE).then_some((len, file))
    };
    std::fs::read_dir(kept).ok()?.flatten().filter_map(of).max_by_key(|(len, _)| *len).map(|(_, file)| file)
}

fn needs(windows: &Path, own: &str) -> bool {
    of_card(&windows.join(own)).is_some_and(|(_, len)| len < LITTLE)
}

fn windows() -> Option<PathBuf> {
    Some(driver::local()?.join("D3DSCache"))
}

/// Copies it to where `own` lies. Nothing of either is open any more; if it is, nothing is done. How many bytes.
fn copy(from: &Path, to: &Path) -> std::io::Result<u64> {
    // (Windows holds this one mapped for as long as somebody has the store open. It is made anew.)
    for file in [beside(from, "-shm"), beside(to, "-shm")] {
        match std::fs::OpenOptions::new().write(true).open(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    match std::fs::remove_file(beside(to, "-shm")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    // The journal first: without its database it is empty for Windows, never wrong.
    let journal = beside(to, "-wal");
    let _ = std::fs::remove_file(&journal);
    // (Over the file that is there: when it was made is what `finished.rs` goes by.)
    let bytes = std::fs::copy(from, to)?;
    let of_from = beside(from, "-wal");
    Ok(bytes + if of_from.exists() { std::fs::copy(of_from, journal)? } else { 0 })
}

/// Set for a process that only says where Windows keeps this program's ([`says_where`]): the file it writes that to.
const WHERE: &str = "LARP_PC_RENDER_WHERE";
/// That process makes a device and one small program. If it takes longer than this, the game begins without.
const PATIENCE: Duration = Duration::from_secs(20);

/// Whether this process only says where that is.
pub fn only_says_where() -> bool {
    std::env::var_os(WHERE).is_some()
}

/// All such a process does, behind [`super::card`]: the number Windows gave this program, and what the card and its driver are.
pub fn says_where() -> Result<(), String> {
    let to = std::env::var_os(WHERE).ok_or("nobody asked")?;
    let super::card::Card { device, .. } = super::card::get().ok_or("PC renderer: there is no device")?;
    driver::wake(device)?;
    let place = Place::among(&driver::files()).ok_or("Windows keeps nothing for this driver")?;
    let said = [&super::compiled::card(device)?[..], place.name.as_bytes()].concat();
    std::fs::write(&to, said).map_err(|e| format!("{}: {e}", Path::new(&to).display()))
}

/// Once for each place this program lies in: the file that says it was looked at.
fn mark(kept: &Path, program: &Path) -> PathBuf {
    // (FNV-1a: it has to be the same with every version.)
    let sum = program.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |sum, b| (sum ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    kept.join(format!("carried-{sum:016x}.txt"))
}

/// In the game's process, before it has a device: at the first start from this place, what an older version's driver finished goes along.
/// Also where the player has the pipelines prepared without the game; the process a game starts for that comes behind the game's own look.
pub fn before_the_card(places: &super::Places) {
    if std::env::var_os(super::prepare::SHARED).is_some() {
        return;
    }
    let (Some(kept), Some(windows), Ok(program)) = (super::start::folder(places), windows(), std::env::current_exe()) else { return };
    let mark = mark(&kept, &program);
    // (Without any older version's there is nothing to ask for.)
    if !wanted() || mark.exists() || !somebody_was_here(&kept) {
        return;
    }
    let began = Instant::now();
    match ask(&program, &kept).and_then(|(head, own)| bring(&windows, &kept, &head, &own)) {
        Ok(Some(bytes)) => tracing::info!("PC renderer: {} MiB the driver finished for the version before go along to this one, in {:.1} s", bytes >> 20, began.elapsed().as_secs_f64()),
        Ok(None) => tracing::info!("PC renderer: no older version has more finished for this driver ({:.1} s)", began.elapsed().as_secs_f64()),
        Err(why) => tracing::warn!(why, "PC renderer: what the driver finished for the version before stays there"),
    }
    // (Whatever came of it: a start must not take longer each time.)
    if let Err(why) = std::fs::write(&mark, program.to_string_lossy().as_bytes()) {
        tracing::warn!(%why, "PC renderer: {}", mark.display());
    }
}

fn somebody_was_here(kept: &Path) -> bool {
    std::fs::read_dir(kept).is_ok_and(|all| all.flatten().any(|f| f.file_name().to_str().is_some_and(|n| n.starts_with("finished-"))))
}

/// Another process says it: this one's Windows would hold the store open from then on.
fn ask(program: &Path, kept: &Path) -> Result<([u8; HEAD], String), String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let to = kept.join(format!("where-{}.tmp", std::process::id()));
    let mut other = Command::new(program).env(WHERE, &to).creation_flags(NO_WINDOW).spawn().map_err(|e| format!("another process: {e}"))?;
    let began = Instant::now();
    let ended = loop {
        match other.try_wait() {
            Ok(Some(ended)) => break Ok(ended),
            Ok(None) if began.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(10)),
            other_wise => {
                let _ = other.kill();
                let _ = other.wait();
                break Err(other_wise.err().map_or_else(|| "it took too long".to_owned(), |e| e.to_string()));
            }
        }
    };
    let said = std::fs::read(&to);
    let _ = std::fs::remove_file(&to);
    let ended = ended?;
    heard(&said.map_err(|e| format!("it said nothing ({ended}): {e}"))?).ok_or_else(|| "it said something else".to_owned())
}

fn heard(said: &[u8]) -> Option<([u8; HEAD], String)> {
    let (head, name) = said.split_first_chunk::<HEAD>()?;
    let name = std::str::from_utf8(name).ok().filter(|n| driver::number(n))?;
    Some((*head, name.to_owned()))
}

fn bring(windows: &Path, kept: &Path, head: &[u8; HEAD], own: &str) -> Result<Option<u64>, String> {
    if !needs(windows, own) {
        return Ok(None);
    }
    let Some((from, (to, _))) = donor(windows, kept, head, own).zip(of_card(&windows.join(own))) else { return Ok(None) };
    copy(&from, &to).map(Some).map_err(|e| e.to_string())
}

/// In the process that prepares, at its end: without an older version's, the driver gets the time to finish what is drawn with first.
pub(super) fn hold(pipelines: &Pipelines, drawn: &[Wanted], kept: &Path, head: &[u8; HEAD], own: &Place, goes_on: &dyn Fn() -> bool) {
    let Some(windows) = windows().filter(|_| wanted()) else { return };
    if drawn.is_empty() || !needs(&windows, &own.name) || donor(&windows, kept, head, &own.name).is_some() {
        return;
    }
    let (began, before) = (Instant::now(), driver::behind());
    let goes_on = || began.elapsed() < LONGEST && goes_on();
    let held: Vec<_> = drawn.iter().take(MOST).take_while(|_| goes_on()).filter_map(|(of, quad)| pipelines.trial(of, *quad, None, None).ok()).collect();
    driver::quiet(&mut |_| goes_on());
    tracing::info!(
        "PC renderer: the driver finished {} pipelines that are drawn with first: {:.1} s of its threads, in {:.1} s",
        held.len(),
        driver::behind().saturating_sub(before).as_secs_f64(),
        began.elapsed().as_secs_f64()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str = "6F75_VEN_10DE&DEV_2882.dxcache";

    fn store(windows: &Path, number: &str, len: u64, journal: &[u8]) -> PathBuf {
        let folder = windows.join(number);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(CARD);
        std::fs::File::create(&file).unwrap().set_len(len).unwrap();
        std::fs::write(beside(&file, "-wal"), journal).unwrap();
        std::fs::write(beside(&file, "-shm"), b"map").unwrap();
        std::fs::write(folder.join("F4EB.dxcache"), b"other").unwrap();
        file
    }

    fn says(kept: &Path, number: &str, head: u8) {
        let begins = [&b"HPCDONE2"[..], &[head; HEAD], &7u64.to_le_bytes()].concat();
        std::fs::write(kept.join(format!("finished-{number}.bin")), begins).unwrap();
    }

    #[test]
    fn the_largest_of_the_same_card_and_driver_goes_along() {
        let at = super::super::compiled::tests::folder("carried");
        let (windows, kept) = (at.join("windows"), at.join("kept"));
        std::fs::create_dir_all(&kept).unwrap();
        let own = store(&windows, "aa", 4096, b"new");
        [("aa", 1), ("b1", 1), ("b2", 1), ("cc", 2), ("dd", 1), ("ee", 1)].into_iter().for_each(|(n, head)| says(&kept, n, head));
        store(&windows, "b1", LITTLE, b"");
        let best = store(&windows, "b2", LITTLE + 5, b"journal");
        // Another driver's, one with next to nothing, and one whose folder is gone.
        store(&windows, "cc", LITTLE * 2, b"");
        store(&windows, "dd", LITTLE - 1, b"");
        assert!(needs(&windows, "aa") && !needs(&windows, "b2"));
        assert_eq!(donor(&windows, &kept, &[1; HEAD], "aa"), Some(best.clone()));
        assert_eq!(donor(&windows, &kept, &[3; HEAD], "aa"), None);
        let made = std::fs::metadata(&own).unwrap().created().unwrap();
        assert_eq!(copy(&best, &own).unwrap(), LITTLE + 5 + 7);
        assert_eq!(std::fs::read(beside(&own, "-wal")).unwrap(), b"journal");
        assert!(!beside(&own, "-shm").exists() && beside(&best, "-shm").exists());
        assert_eq!(std::fs::metadata(&own).unwrap().created().unwrap(), made, "it counts as the same file");
        assert!(!needs(&windows, "aa"));
        std::fs::remove_dir_all(at).unwrap();
    }

    #[test]
    fn a_store_somebody_has_open_is_left_alone() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = super::super::compiled::tests::folder("carried-open");
        let (own, from) = (store(&at, "aa", 4096, b"new"), store(&at, "bb", LITTLE, b"old"));
        let open = std::fs::OpenOptions::new().read(true).share_mode(0).open(beside(&own, "-shm")).unwrap();
        assert!(copy(&from, &own).is_err());
        assert_eq!((std::fs::metadata(&own).unwrap().len(), std::fs::read(beside(&own, "-wal")).unwrap()), (4096, b"new".to_vec()));
        drop(open);
        std::fs::remove_dir_all(at).unwrap();
    }

    #[test]
    fn a_new_version_gets_what_the_one_before_had_and_only_then() {
        let at = super::super::compiled::tests::folder("carried-bring");
        let (windows, kept) = (at.join("windows"), at.join("kept"));
        std::fs::create_dir_all(&kept).unwrap();
        assert!(!somebody_was_here(&kept));
        store(&windows, "aa", 4096, b"");
        store(&windows, "bb", LITTLE, b"");
        says(&kept, "bb", 1);
        assert!(somebody_was_here(&kept));
        assert_eq!(bring(&windows, &kept, &[2; HEAD], "aa"), Ok(None), "another driver");
        assert_eq!(bring(&windows, &kept, &[1; HEAD], "aa"), Ok(Some(LITTLE)));
        assert_eq!(bring(&windows, &kept, &[1; HEAD], "aa"), Ok(None), "it has its own now");
        let said = [&[7; HEAD][..], b"829ef0ac344d8deb"].concat();
        assert_eq!(heard(&said), Some(([7; HEAD], "829ef0ac344d8deb".to_owned())));
        assert!(heard(&said[..HEAD - 1]).is_none() && heard(&[&[7; HEAD][..], b"..\\up"].concat()).is_none());
        let of = |p: &str| mark(&kept, Path::new(p));
        assert!(of("C:\\A\\x.exe") == of("c:\\a\\X.EXE") && of("C:\\A\\x.exe") != of("C:\\B\\x.exe"));
        std::fs::remove_dir_all(at).unwrap();
    }
}
