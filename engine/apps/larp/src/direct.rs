//! Nebula: the engine as one program put beside the game. Started with nothing after its name (a double click), it is the game: the shaders are made
//! the first time, in the engine's own window, and the game follows. The idea is that of Darner's `bare_start.rs` (GPL-3.0-or-later).
//!
//! The Nebula launcher leaves its choices in `%LOCALAPPDATA%\NebulaLauncher\direct.ini` (`KEY=value`): with them such a start has the same saves,
//! settings, mods and prepared shaders as one from the launcher. Without that file it is on its own, and what it makes stays in one folder.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const GAME: &str = "game_scarlett_master.exe";
/// The folder of the engine whose `native`, `dlss` and other folders count.
const HOME: &str = "NEBULA_HOME";
/// Set in the process that a double click starts.
const DIRECT: &str = "NEBULA_DIRECT";

/// The folder where the engine's parts are looked for and what it makes is kept: that of the program, unless another one was named.
pub(crate) fn home() -> Option<PathBuf> {
    let named = std::env::var_os(HOME).map(PathBuf::from).filter(|home| home.is_absolute() && home.is_dir());
    named.or_else(|| std::env::current_exe().ok()?.parent().map(Path::to_owned))
}

/// A start by double click: the game in a process without a console window, and this one is done. `None`: somebody said what to do.
pub(crate) fn open() -> Option<i32> {
    if std::env::args_os().len() != 1 || std::env::var_os(crate::native::FROM_GAME).is_some() {
        return None;
    }
    Some(match begin() {
        Ok(()) => 0,
        Err(why) => {
            say(&why, false);
            1
        }
    })
}

fn begin() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let beside = program.parent().unwrap_or(Path::new("")).to_owned();
    let local = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from);
    let nebula = local.as_ref().map(|local| local.join("NebulaLauncher"));
    let kept = nebula.as_ref().and_then(|at| std::fs::read(at.join("direct.ini")).ok()).map(|text| choices(&String::from_utf8_lossy(&text))).unwrap_or_default();
    let (game, kept) = find(&beside, kept).ok_or_else(|| {
        words(
            &format!("Le jeu n'est pas ici.\n\nPose ce programme dans le dossier du jeu, à côté de {GAME}, puis relance-le.\n\nDossier regardé : {}", beside.display()),
            &format!("The game is not here.\n\nPut this program in the game's folder, beside {GAME}, and start it again.\n\nFolder: {}", beside.display()),
        )
    })?;
    let named = |key: &str| kept.iter().find(|(k, _)| k == key).map(|(_, value)| value.clone());
    let home = match named(HOME).map(PathBuf::from).filter(|home| home.is_dir()) {
        Some(home) => home,
        None => own_folder(&beside, local.as_deref()),
    };
    let logs = match nebula {
        Some(nebula) if !kept.is_empty() => nebula.join("logs"),
        _ => home.join("logs"),
    };
    std::fs::create_dir_all(&logs).map_err(|e| format!("{}: {e}", logs.display()))?;
    let mut run = Command::new(&program);
    let console = named("LARP_CONSOLE").filter(|c| c == "series-x").unwrap_or_else(|| "series-s".to_owned());
    run.arg("run").arg(&game).args(["--execute", "--console", &console]);
    for (key, value) in &kept {
        if std::env::var_os(key).is_none() {
            run.env(key, value);
        }
    }
    run.env(HOME, &home).env(DIRECT, "1").env("LARP_ENGINE", "native").env("LARP_CONSOLE", &console);
    run.env("LARP_GAME_DIR", game.parent().unwrap_or(&beside)).env("LARP_LOG_FILE", logs.join("direct.log")).current_dir(&home);
    let log = std::fs::File::create(logs.join("direct.stdout.log")).map_err(|e| e.to_string())?;
    let errors = log.try_clone().map_err(|e| e.to_string())?;
    run.stdin(Stdio::null()).stdout(log).stderr(errors);
    std::os::windows::process::CommandExt::creation_flags(&mut run, windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    run.spawn().map(|_| ()).map_err(|e| format!("{}: {e}", program.display()))
}

/// The game, and the launcher's choices where they are for it: beside the program first, then where the launcher has it.
fn find(beside: &Path, kept: Vec<(String, String)>) -> Option<(PathBuf, Vec<(String, String)>)> {
    let theirs = kept.iter().find(|(key, _)| key == "LARP_GAME_DIR").map(|(_, dir)| PathBuf::from(dir));
    let here = beside.join(GAME);
    if here.is_file() {
        let same = theirs.is_some_and(|dir| std::fs::canonicalize(dir).ok().is_some_and(|dir| std::fs::canonicalize(beside).is_ok_and(|b| b == dir)));
        return Some((here, if same { kept } else { Vec::new() }));
    }
    let there = theirs?.join(GAME);
    there.is_file().then_some((there, kept))
}

/// `KEY=value` lines; only the engine's own variables count.
fn choices(text: &str) -> Vec<(String, String)> {
    let lines = text.trim_start_matches('\u{feff}').lines().filter_map(|line| line.split_once('='));
    lines
        .map(|(key, value)| (key.trim(), value.trim()))
        .filter(|(key, value)| (key.starts_with("LARP_") || key.starts_with("NEBULA_")) && *key != DIRECT && !value.is_empty())
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

/// Several gigabytes are kept: beside the program, but not where OneDrive would send them away or nothing may be written.
fn own_folder(beside: &Path, local: Option<&Path>) -> PathBuf {
    let synced = beside.components().any(|part| part.as_os_str().to_string_lossy().to_ascii_lowercase().starts_with("onedrive"));
    let probe = beside.join(format!(".nebula-{}", std::process::id()));
    let writes = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    match local {
        Some(local) if synced || !writes => {
            let to = local.join("NebulaEngine");
            if std::fs::create_dir_all(&to).is_ok() { to } else { beside.to_owned() }
        }
        _ => beside.to_owned(),
    }
}

/// The native version did not start in a start by double click: says why. Whether the classic version should start.
pub(crate) fn refused(why: &str) -> bool {
    if std::env::var_os(DIRECT).is_none() {
        return true;
    }
    let shaders = std::env::var_os("LARP_SHADER_REPLACE").map(PathBuf::from).or_else(|| home().map(|home| home.join("shader-replace")));
    let classic = shaders.is_some_and(|folder| folder.is_dir());
    let text = words(&format!("Le moteur natif n'a pas pu démarrer.\n\nRaison : {why}"), &format!("The native engine could not start.\n\nReason: {why}"));
    let more = if classic { words("\n\nLancer avec le moteur classique ?", "\n\nStart with the classic engine?") } else { String::new() };
    say(&(text + &more), classic)
}

fn words(french: &str, english: &str) -> String {
    let english_asked = std::env::var("NEBULA_LANG").is_ok_and(|v| v.trim().eq_ignore_ascii_case("en"));
    if english_asked { english } else { french }.to_owned()
}

/// A message; with `ask`, whether the answer was yes.
fn say(text: &str, ask: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_YESNO, MessageBoxW};
    println!("{text}");
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("Nebula Engine"));
    let kind = MB_ICONWARNING | MB_SETFOREGROUND | if ask { MB_YESNO } else { MB_OK };
    // SAFETY: two texts with their ends, and no window.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), kind) == IDYES }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Folder {
            let at = std::env::temp_dir().join(format!("nebula-direct-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&at).unwrap();
            Folder(at)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_the_engines_own_variables_are_taken() {
        let kept = choices("\u{feff}LARP_DATA_DIR=C:\\a=b\r\nPATH=x\nNEBULA_LANG = en\nLARP_EMPTY=\nNEBULA_DIRECT=1\nnonsense");
        assert_eq!(kept, [("LARP_DATA_DIR".to_owned(), "C:\\a=b".to_owned()), ("NEBULA_LANG".to_owned(), "en".to_owned())]);
    }

    #[test]
    fn the_game_beside_the_program_goes_first_and_only_its_own_choices_count() {
        let at = Folder::new("find");
        let [here, there] = ["here", "there"].map(|name| at.0.join(name));
        [&here, &there].iter().for_each(|dir| std::fs::create_dir_all(dir).unwrap());
        let kept = |dir: &Path| vec![("LARP_GAME_DIR".to_owned(), dir.display().to_string())];
        assert!(find(&here, kept(&there)).is_none());
        std::fs::write(there.join(GAME), b"").unwrap();
        assert_eq!(find(&here, kept(&there)), Some((there.join(GAME), kept(&there))));
        std::fs::write(here.join(GAME), b"").unwrap();
        assert_eq!(find(&here, kept(&there)), Some((here.join(GAME), Vec::new())), "another copy's saves are left alone");
        assert_eq!(find(&here, kept(&here)), Some((here.join(GAME), kept(&here))));
    }

    #[test]
    fn what_is_made_stays_out_of_onedrive() {
        let at = Folder::new("own");
        let synced = at.0.join("OneDrive").join("game");
        std::fs::create_dir_all(&synced).unwrap();
        assert_eq!(own_folder(&at.0, Some(&at.0)), at.0);
        assert_eq!(own_folder(&synced, Some(&at.0)), at.0.join("NebulaEngine"));
        assert_eq!(std::fs::read_dir(&synced).unwrap().count(), 0);
    }
}
