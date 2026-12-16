//! `appa.com`, the console entry point of Appa on Windows. `appa.exe` is a GUI
//! program so launching Appa opens no console window (#850), but shells don't
//! wait for a GUI program or capture its output. A terminal resolves `appa` to
//! `appa.com` first (PATHEXT lists .COM before .EXE), and this runs `appa.exe`
//! with the same arguments, standard handles, and console, waits for it, and
//! exits with its code. Opening the app (`appa`, `appa app [--hidden]`) doesn't
//! wait: the app stays resident, so the terminal returns once it starts, as
//! it would for a GUI program.
//!
//! It finds `appa.exe` beside itself (`versions\<version>\appa.com`), or, as
//! the copy in `%APPDATA%\appa\bin` that PATH names, the version
//! `current-version` points at.

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::Foundation::{FALSE, TRUE};
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler,
    };

    // Ctrl+C reaches every process on the console: appa.exe handles it, and
    // this stays to report its exit code. Closing the console still ends it.
    unsafe extern "system" fn wait_for_appa(event: u32) -> i32 {
        if event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT {
            TRUE
        } else {
            FALSE
        }
    }
    // SAFETY: registers a handler that lives for the whole process.
    unsafe { SetConsoleCtrlHandler(Some(wait_for_appa), TRUE) };

    let appa = match std::env::current_exe().map(|path| locate(&path)) {
        Ok(Some(appa)) => appa,
        _ => {
            eprintln!("appa: couldn't find appa.exe; reinstall Appa");
            std::process::exit(1);
        }
    };
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let mut command = std::process::Command::new(&appa);
    command.args(&arguments);
    keep_standard_handles_to_appa_exe();
    let result = if opens_app(&arguments) {
        command.spawn().map(|_| 0)
    } else {
        command.status().map(|status| status.code().unwrap_or(1))
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("appa: couldn't start {}: {error}", appa.display());
            std::process::exit(1);
        }
    }
}

/// Windows hands a child every inheritable handle its parent holds. std
/// gives `appa.exe` inheritable copies of these standard handles as its own,
/// but the originals (inheritable when a shell passed in a pipe) would reach
/// `appa.exe` too, under values it never sees as standard handles, and from
/// there the resident Appa that `appa start` and `appa restart` open: the
/// caller's pipe would stay open, and the shell reading it waiting, for as
/// long as Appa runs. So only the copies cross into `appa.exe`.
#[cfg(windows)]
fn keep_standard_handles_to_appa_exe() {
    use windows_sys::Win32::Foundation::{
        HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
    };
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: reads this process's standard handle and clears only its
        // inherit flag; the handle stays open and usable here.
        unsafe {
            let handle = GetStdHandle(id);
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// `appa`, `appa app`, or `appa app --hidden`: the resident app, not a command
/// that finishes. A headless render (`appa app -- --snap …`) or `--help` does.
#[cfg_attr(not(windows), allow(dead_code))]
fn opens_app(arguments: &[std::ffi::OsString]) -> bool {
    match arguments.split_first() {
        None => true,
        Some((first, rest)) => first == "app" && rest.iter().all(|argument| argument == "--hidden"),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("appa-console is Appa's Windows console entry point");
    std::process::exit(2);
}

/// `appa.exe` beside `console`, or in the version `current-version` beside
/// its folder names.
#[cfg_attr(not(windows), allow(dead_code))]
fn locate(console: &std::path::Path) -> Option<std::path::PathBuf> {
    let folder = console.parent()?;
    let beside = folder.join("appa.exe");
    if beside.is_file() {
        return Some(beside);
    }
    let support = folder.parent()?;
    let version = std::fs::read_to_string(support.join("current-version")).ok()?;
    let version = version.trim();
    let named = !version.is_empty()
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".+_-".contains(&byte));
    let current = support.join("versions").join(version).join("appa.exe");
    (named && current.is_file()).then_some(current)
}

#[cfg(test)]
mod tests {
    use super::{locate, opens_app};

    #[test]
    fn only_opening_the_app_returns_without_waiting() {
        let opens =
            |arguments: &[&str]| opens_app(&arguments.iter().map(Into::into).collect::<Vec<_>>());
        assert!(opens(&[]));
        assert!(opens(&["app"]));
        assert!(opens(&["app", "--hidden"]));
        assert!(!opens(&["app", "--", "--snap", "out.png"]));
        assert!(!opens(&["app", "--help"]));
        assert!(!opens(&["status", "--json"]));
        assert!(!opens(&["listen"]));
        assert!(!opens(&["--version"]));
    }

    #[test]
    fn finds_appa_beside_it_or_through_current_version() {
        let root = std::env::temp_dir().join(format!("appa-console-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let version = root.join("versions").join("3.4.0");
        std::fs::create_dir_all(&version).unwrap();
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(version.join("appa.exe"), b"").unwrap();

        assert_eq!(
            locate(&version.join("appa.com")),
            Some(version.join("appa.exe"))
        );
        let bin = root.join("bin").join("appa.com");
        assert_eq!(locate(&bin), None, "no current-version yet");
        std::fs::write(root.join("current-version"), "3.4.0\n").unwrap();
        assert_eq!(locate(&bin), Some(version.join("appa.exe")));
        std::fs::write(root.join("current-version"), "..\\..\\elsewhere").unwrap();
        assert_eq!(
            locate(&bin),
            None,
            "a pointer that leaves versions is ignored"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
