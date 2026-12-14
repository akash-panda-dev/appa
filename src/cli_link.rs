//! `appa` on PATH: an Appa.app links its own executable into /opt/homebrew/bin,
//! /usr/local/bin, or ~/.local/bin at launch (macOS), so the command-line
//! tool works from a terminal. An appa another program owns is never touched.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What a status reads: the home folder, this process's executable, the
/// PATH variable, and the two system folders to try first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Environment {
    pub(crate) home: PathBuf,
    pub(crate) exe: PathBuf,
    pub(crate) path: Option<OsString>,
    /// /opt/homebrew/bin and /usr/local/bin, in the order tried.
    pub(crate) system_dirs: [PathBuf; 2],
}

impl Environment {
    #[cfg(target_os = "macos")]
    pub(crate) fn current() -> Self {
        Self {
            home: crate::app_paths::home_dir().unwrap_or_default(),
            exe: std::env::current_exe().unwrap_or_default(),
            path: std::env::var_os("PATH"),
            system_dirs: [
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin"),
            ],
        }
    }

    fn local_bin(&self) -> PathBuf {
        self.home.join(".local/bin")
    }

    fn candidates(&self) -> [PathBuf; 3] {
        [
            self.system_dirs[0].clone(),
            self.system_dirs[1].clone(),
            self.local_bin(),
        ]
    }
}

/// What the Command-line tool row says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum State {
    NotInstalled,
    Installed,
    /// A regular file, or a link to anything but Appa.
    OwnedByAnother,
}

/// The appa link and the folder it is (or would be) in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Status {
    pub(crate) state: State,
    /// The link path, folder/appa.
    pub(crate) path: PathBuf,
    /// The folder is ~/.local/bin and $PATH doesn't name it.
    pub(crate) off_path: bool,
}

/// Why an install didn't happen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum LinkError {
    /// macOS runs Appa from a temporary App Translocation folder; a link
    /// to it would stop working when that folder goes.
    Translocation,
    Io(String),
}

/// The link as this computer has it: an existing appa in any candidate
/// folder wins, else the folder an install would use is named. A link
/// whose target is gone is Appa's own only when it names an Appa app; one
/// to anything else stays another program's.
pub(crate) fn status(env: &Environment) -> Status {
    for folder in env.candidates() {
        let found = status_in(env, &folder);
        if found.state != State::NotInstalled {
            return found;
        }
    }
    status_in(env, &target(env))
}

/// Links appa into the first folder that takes it. A folder holding
/// another program's appa is left alone, and the status returned says so.
/// A system folder that exists but refuses the link (a root-owned
/// /usr/local/bin) falls through to ~/.local/bin. A dangling link to a
/// Appa that was deleted is replaced; one to anything else is not.
pub(crate) fn install(env: &Environment) -> Result<Status, LinkError> {
    if env.exe.to_string_lossy().contains("/AppTranslocation/") {
        return Err(LinkError::Translocation);
    }
    for folder in &env.system_dirs {
        let current = status_in(env, folder);
        match current.state {
            State::Installed | State::OwnedByAnother => return Ok(current),
            State::NotInstalled if !folder.is_dir() => {}
            State::NotInstalled => match link(env, folder) {
                Ok(()) => return Ok(status_in(env, folder)),
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {}
                Err(error) => {
                    return Err(LinkError::Io(format!(
                        "{}: {}",
                        folder.join("appa").display(),
                        error
                    )));
                }
            },
        }
    }
    let folder = env.local_bin();
    let current = status_in(env, &folder);
    if current.state == State::NotInstalled {
        std::fs::create_dir_all(&folder)
            .map_err(|error| LinkError::Io(format!("{}: {}", folder.display(), error)))?;
        link(env, &folder).map_err(|error| {
            LinkError::Io(format!("{}: {}", folder.join("appa").display(), error))
        })?;
    }
    Ok(status_in(env, &folder))
}

/// The folder an install starts with: the first system folder that exists
/// and reads as writable, else ~/.local/bin.
fn target(env: &Environment) -> PathBuf {
    env.system_dirs
        .iter()
        .find(|folder| writable(folder))
        .cloned()
        .unwrap_or_else(|| env.local_bin())
}

/// A cheap read: the folder exists and its own permission bits allow a
/// write. A folder that passes but still refuses the link falls through
/// at install.
fn writable(folder: &Path) -> bool {
    std::fs::metadata(folder).is_ok_and(|meta| meta.is_dir() && !meta.permissions().readonly())
}

fn status_in(env: &Environment, folder: &Path) -> Status {
    let path = folder.join("appa");
    let state = match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_symlink() => match std::fs::read_link(&path) {
            Ok(target) => {
                let target = resolve(folder, &target);
                if !is_appa(&target, env) {
                    State::OwnedByAnother
                } else if target.exists() {
                    State::Installed
                } else {
                    // A link to an Appa that is gone is ours to replace.
                    State::NotInstalled
                }
            }
            Err(_) => State::OwnedByAnother,
        },
        Ok(_) => State::OwnedByAnother,
        Err(_) => State::NotInstalled,
    };
    Status {
        state,
        path,
        off_path: folder == env.local_bin()
            && env
                .path
                .as_deref()
                .is_some_and(|path| !on_path(path, folder)),
    }
}

fn resolve(folder: &Path, target: &Path) -> PathBuf {
    if target.is_absolute() {
        target.to_path_buf()
    } else {
        folder.join(target)
    }
}

/// This Appa's own executable, or any Appa.app's: a link to another build's
/// app still is Appa.
fn is_appa(target: &Path, env: &Environment) -> bool {
    target == env.exe || is_bundle_appa(target)
}

fn is_bundle_appa(target: &Path) -> bool {
    target.file_name().is_some_and(|name| name == "appa")
        && target
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == "MacOS")
        && target
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|name| name == "Contents")
}

fn on_path(path: &std::ffi::OsStr, folder: &Path) -> bool {
    std::env::split_paths(path).any(|entry| entry == folder)
}

/// What a launch's quiet link came to ([`auto_install`]).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum AutoLink {
    /// Not an Appa.app's own executable: cargo run, a test, a bare binary.
    NotAnApp,
    /// The app runs from App Translocation or a mounted disk image, which
    /// a link would outlive.
    Temporary,
    /// Another program's appa is on this computer; it is left alone.
    Foreign(PathBuf),
    /// Appa's link was already there.
    Present(PathBuf),
    /// An earlier launch linked appa and the link is gone since: someone
    /// removed it, so it stays removed.
    Removed,
    Linked(Status),
    Failed(String),
}

/// The file in Appa's data folder that says a launch linked appa once.
#[cfg(target_os = "macos")]
pub(crate) const LINKED_MARKER: &str = "cli-linked";

/// Folders under the home where another program's appa may live without
/// being on a Finder launch's short PATH.
const USER_BIN_FOLDERS: [&str; 4] = [".cargo/bin", "bin", "go/bin", ".bun/bin"];

/// Links appa onto PATH for an Appa.app nobody has linked yet, without
/// asking: what [`auto_install_for_app_bundle`] runs at launch. It links
/// only when `env.exe` is an Appa.app's own executable in a lasting place,
/// no other program's appa is in any folder it can see (the three it
/// links into, `$PATH`, and the home's usual bin folders), and there is
/// no link yet or only one to an Appa that is gone. `marker` remembers that
/// a launch linked appa, so a link someone removed since is not made
/// again; Install in the window still makes it.
pub(crate) fn auto_install(env: &Environment, marker: &Path) -> AutoLink {
    if !is_app_bundle_appa(&env.exe) || env.home.as_os_str().is_empty() {
        return AutoLink::NotAnApp;
    }
    if temporary(&env.exe) {
        return AutoLink::Temporary;
    }
    if let Some(foreign) = foreign_appa(env) {
        return AutoLink::Foreign(foreign);
    }
    let current = status(env);
    match current.state {
        State::Installed => {
            remember(marker);
            return AutoLink::Present(current.path);
        }
        State::OwnedByAnother => return AutoLink::Foreign(current.path),
        State::NotInstalled => {}
    }
    if marker.exists() && !stale_link(env) {
        return AutoLink::Removed;
    }
    match install(env) {
        Ok(linked) if linked.state == State::Installed => {
            remember(marker);
            AutoLink::Linked(linked)
        }
        Ok(other) => AutoLink::Foreign(other.path),
        Err(LinkError::Translocation) => AutoLink::Temporary,
        Err(LinkError::Io(error)) => AutoLink::Failed(error),
    }
}

/// Runs [`auto_install`] for this launch on a thread of its own, so the
/// window never waits on it, and logs what it did. Only an Appa.app's own
/// executable gets as far as the thread: cargo run, tests, and headless
/// renders stop at the first line. An Appa Test.app and a launch with its
/// own data folder (`APPA_APPLICATION_SUPPORT_DIR`: a benchmark, a
/// rehearsal) leave PATH alone too.
#[cfg(target_os = "macos")]
pub(crate) fn auto_install_for_app_bundle() {
    let env = Environment::current();
    if !is_app_bundle_appa(&env.exe)
        || crate::app_paths::is_macos_test_build()
        || std::env::var_os("APPA_APPLICATION_SUPPORT_DIR").is_some()
    {
        return;
    }
    let Ok(support) = crate::app_paths::support_dir() else {
        return;
    };
    let marker = support.join(LINKED_MARKER);
    let spawned = std::thread::Builder::new()
        .name("appa-cli-link".into())
        .spawn(move || match auto_install(&env, &marker) {
            AutoLink::Linked(linked) => tracing::info!(
                path = %linked.path.display(),
                off_path = linked.off_path,
                "linked the appa command-line tool"
            ),
            AutoLink::Present(path) => {
                tracing::debug!(path = %path.display(), "appa is already linked");
            }
            AutoLink::Foreign(path) => tracing::debug!(
                path = %path.display(),
                "another program's appa is here, so appa was not linked"
            ),
            AutoLink::Failed(error) => {
                tracing::debug!(%error, "could not link the appa command-line tool");
            }
            outcome => tracing::debug!(?outcome, "left the appa command-line tool as it is"),
        });
    if let Err(error) = spawned {
        tracing::debug!(%error, "could not start the command-line link thread");
    }
}

/// `…/<name>.app/Contents/MacOS/appa`: an app bundle's own executable.
fn is_app_bundle_appa(exe: &Path) -> bool {
    is_bundle_appa(exe)
        && exe
            .ancestors()
            .nth(3)
            .and_then(Path::extension)
            .is_some_and(|extension| extension == "app")
}

/// App Translocation's folder and a mounted disk image both go away
/// while a link to them would stay.
fn temporary(exe: &Path) -> bool {
    exe.to_string_lossy().contains("/AppTranslocation/") || exe.starts_with("/Volumes")
}

/// The first appa that isn't Appa's, in any folder a shell may find it.
fn foreign_appa(env: &Environment) -> Option<PathBuf> {
    let listed = env
        .path
        .as_deref()
        .map(|path| std::env::split_paths(path).collect::<Vec<_>>())
        .unwrap_or_default();
    let usual = USER_BIN_FOLDERS.map(|folder| env.home.join(folder));
    env.candidates()
        .into_iter()
        .chain(listed)
        .chain(usual)
        .filter(|folder| folder.is_absolute())
        .map(|folder| status_in(env, &folder))
        .find(|found| found.state == State::OwnedByAnother)
        .map(|found| found.path)
}

/// Whether a folder Appa links into holds a link to an Appa that is gone.
fn stale_link(env: &Environment) -> bool {
    env.candidates().iter().any(|folder| {
        std::fs::symlink_metadata(folder.join("appa")).is_ok()
            && status_in(env, folder).state == State::NotInstalled
    })
}

/// Writes the marker; a failure only means a removed link is made once
/// more.
fn remember(marker: &Path) {
    if marker.exists() {
        return;
    }
    if let Some(folder) = marker.parent() {
        let _ = crate::app_paths::create_private_dir(folder);
    }
    let _ = std::fs::write(marker, b"");
}

#[cfg(unix)]
pub(super) fn link(env: &Environment, folder: &Path) -> std::io::Result<()> {
    let path = folder.join("appa");
    // Only a dangling link to an Appa that is gone is ours to replace. A
    // live link, a link to anything else, or a regular file is never
    // removed, even if a caller reaches this directly.
    match std::fs::symlink_metadata(&path) {
        Ok(meta) => {
            let replaceable = meta.file_type().is_symlink()
                && std::fs::read_link(&path).is_ok_and(|target| {
                    let target = resolve(folder, &target);
                    is_appa(&target, env) && !target.exists()
                });
            if !replaceable {
                return Err(std::io::Error::other(format!(
                    "{} is not a dangling Appa link",
                    path.display()
                )));
            }
            std::fs::remove_file(&path)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    std::os::unix::fs::symlink(&env.exe, path)
}

#[cfg(not(unix))]
fn link(_: &Environment, folder: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!("linking appa is not supported here: {}", folder.display()),
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use super::{AutoLink, Environment, LinkError, State, auto_install, install, link, status};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A fresh folder under the temp directory, removed with everything in it
    /// when the test ends, panic or not.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            static SEQUENCE: AtomicU32 = AtomicU32::new(0);
            let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "appa-cli-link-{}-{tag}-{sequence}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn environment(root: &TempDir, name: &str) -> (Environment, PathBuf, PathBuf) {
        let base = root.path().join(name);
        let (home, homebrew, usr_local) = (
            base.join("home"),
            base.join("homebrew"),
            base.join("usr-local"),
        );
        std::fs::create_dir_all(&home).unwrap();
        // A real file, as the running app's executable is.
        let exe = base.join("Applications/Appa.app/Contents/MacOS/appa");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "appa").unwrap();
        let env = Environment {
            home,
            exe,
            path: Some(std::ffi::OsString::from("/usr/bin:/bin")),
            system_dirs: [homebrew.clone(), usr_local.clone()],
        };
        (env, homebrew, usr_local)
    }

    fn link_to(target: &Path, folder: &Path) {
        std::fs::create_dir_all(folder).unwrap();
        std::os::unix::fs::symlink(target, folder.join("appa")).unwrap();
    }

    /// A real file a link can point at, so it isn't dangling.
    fn fake_appa(root: &TempDir, name: &str) -> PathBuf {
        let path = root.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "appa").unwrap();
        path
    }

    #[test]
    fn the_link_tries_homebrew_then_usr_local_then_the_local_bin() {
        let root = TempDir::new("choose");
        let (env, homebrew, usr_local) = environment(&root, "env");
        assert_eq!(status(&env).state, State::NotInstalled);
        assert_eq!(status(&env).path, env.home.join(".local/bin/appa"));

        std::fs::create_dir_all(&usr_local).unwrap();
        assert_eq!(
            status(&env).path,
            usr_local.join("appa"),
            "the first existing writable system folder"
        );
        std::fs::create_dir_all(&homebrew).unwrap();
        assert_eq!(status(&env).path, homebrew.join("appa"));
    }

    #[test]
    fn installing_links_this_appa_into_the_first_folder() {
        let root = TempDir::new("install");
        let (env, homebrew, _) = environment(&root, "env");
        std::fs::create_dir_all(&homebrew).unwrap();
        let installed = install(&env).unwrap();
        assert_eq!(installed.state, State::Installed);
        assert_eq!(installed.path, homebrew.join("appa"));
        assert_eq!(std::fs::read_link(homebrew.join("appa")).unwrap(), env.exe);
        assert_eq!(status(&env).state, State::Installed);
    }

    #[test]
    fn a_appa_another_program_owns_is_never_replaced() {
        let root = TempDir::new("foreign");
        let (env, homebrew, _) = environment(&root, "file");
        std::fs::create_dir_all(&homebrew).unwrap();
        std::fs::write(homebrew.join("appa"), "another program").unwrap();
        let installed = install(&env).unwrap();
        assert_eq!(installed.state, State::OwnedByAnother);
        assert_eq!(
            std::fs::read_to_string(homebrew.join("appa")).unwrap(),
            "another program"
        );

        // A link to something that isn't Appa is foreign too.
        let (env, homebrew, _) = environment(&root, "link");
        let other = fake_appa(&root, "other-bin/appa");
        link_to(&other, &homebrew);
        assert_eq!(status(&env).state, State::OwnedByAnother);
        assert_eq!(install(&env).unwrap().state, State::OwnedByAnother);
    }

    #[test]
    fn link_never_removes_a_live_foreign_link_or_a_regular_file() {
        let root = TempDir::new("no-clobber");
        let (env, homebrew, _) = environment(&root, "env");

        // A live link to something that isn't Appa.
        let other = fake_appa(&root, "other-bin/appa");
        link_to(&other, &homebrew);
        assert!(link(&env, &homebrew).is_err());
        assert_eq!(
            std::fs::read_link(homebrew.join("appa")).unwrap(),
            other,
            "the live foreign link is still there"
        );

        // A regular file.
        let regular = root.path().join("regular");
        std::fs::create_dir_all(&regular).unwrap();
        std::fs::write(regular.join("appa"), "another program").unwrap();
        assert!(link(&env, &regular).is_err());
        assert_eq!(
            std::fs::read_to_string(regular.join("appa")).unwrap(),
            "another program",
            "the regular file is still there"
        );
    }

    #[test]
    fn a_link_to_another_appa_build_is_appa_s_own() {
        let root = TempDir::new("other-build");
        let (env, homebrew, _) = environment(&root, "env");
        let other = fake_appa(&root, "Appa 2.app/Contents/MacOS/appa");
        link_to(&other, &homebrew);
        assert_eq!(status(&env).state, State::Installed);
        assert_eq!(install(&env).unwrap().state, State::Installed);
        assert_eq!(
            std::fs::read_link(homebrew.join("appa")).unwrap(),
            other,
            "another build's link is kept"
        );
    }

    #[test]
    fn a_dangling_link_to_a_appa_app_is_ours_to_replace() {
        let root = TempDir::new("dangling-appa");
        let (env, homebrew, _) = environment(&root, "env");
        link_to(
            Path::new("/Applications/Gone.app/Contents/MacOS/appa"),
            &homebrew,
        );
        assert_eq!(status(&env).state, State::NotInstalled);
        let installed = install(&env).unwrap();
        assert_eq!(installed.state, State::Installed);
        assert_eq!(std::fs::read_link(homebrew.join("appa")).unwrap(), env.exe);
    }

    #[test]
    fn a_dangling_link_elsewhere_stays_foreign() {
        let root = TempDir::new("dangling-other");
        let (env, homebrew, _) = environment(&root, "env");
        let gone = root.path().join("gone/appa");
        link_to(&gone, &homebrew);
        assert_eq!(status(&env).state, State::OwnedByAnother);
        assert_eq!(install(&env).unwrap().state, State::OwnedByAnother);
        assert_eq!(
            std::fs::read_link(homebrew.join("appa")).unwrap(),
            gone,
            "the foreign link was left alone"
        );
    }

    #[test]
    fn a_translocated_appa_is_never_linked() {
        let root = TempDir::new("translocation");
        let (mut env, homebrew, _) = environment(&root, "env");
        env.exe = PathBuf::from(
            "/private/var/folders/x/AppTranslocation/ABC/d/Appa.app/Contents/MacOS/appa",
        );
        std::fs::create_dir_all(&homebrew).unwrap();
        assert_eq!(install(&env), Err(LinkError::Translocation));
        assert!(
            !homebrew.join("appa").exists(),
            "nothing was linked to a temporary folder"
        );
    }

    /// Where a test's launches keep their marker.
    fn marker(env: &Environment) -> PathBuf {
        env.home.join("Library/Application Support/appa/cli-linked")
    }

    /// Every appa under `root`, so a test can say nothing was linked.
    fn every_appa(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(folder) = pending.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                let meta = std::fs::symlink_metadata(&path).unwrap();
                if meta.is_dir() {
                    pending.push(path);
                } else if path.file_name().is_some_and(|name| name == "appa") {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn a_launch_outside_an_app_bundle_links_nothing() {
        let root = TempDir::new("auto-not-app");
        let (mut env, homebrew, _) = environment(&root, "env");
        std::fs::create_dir_all(&homebrew).unwrap();
        let bundled = env.exe.clone();
        for exe in [
            "/Users/you/code/appa/target/debug/appa",
            "/Users/you/code/appa/target/release/appa",
            "/Users/you/code/appa/target/debug/deps/appa-0123456789abcdef",
            "/usr/local/bin/appa",
            "/opt/appa/Contents/MacOS/appa",
            "/Applications/Appa.app/Contents/MacOS/appa-service",
            "/Applications/Appa.app/Contents/Helpers/appa",
        ] {
            env.exe = PathBuf::from(exe);
            assert_eq!(
                auto_install(&env, &marker(&env)),
                AutoLink::NotAnApp,
                "{exe}"
            );
        }
        assert_eq!(
            every_appa(root.path()),
            [bundled],
            "only the app's own executable is here: nothing was linked"
        );
        assert!(!marker(&env).exists());
    }

    #[test]
    fn an_app_s_first_launch_links_appa_and_later_launches_keep_it() {
        let root = TempDir::new("auto-first");
        let (env, homebrew, _) = environment(&root, "env");
        std::fs::create_dir_all(&homebrew).unwrap();
        let AutoLink::Linked(linked) = auto_install(&env, &marker(&env)) else {
            panic!("the first launch links appa");
        };
        assert_eq!(linked.state, State::Installed);
        assert_eq!(linked.path, homebrew.join("appa"));
        assert_eq!(std::fs::read_link(homebrew.join("appa")).unwrap(), env.exe);
        assert!(marker(&env).is_file(), "the launch remembers it linked");
        assert_eq!(
            auto_install(&env, &marker(&env)),
            AutoLink::Present(homebrew.join("appa"))
        );
    }

    #[test]
    fn a_launch_never_touches_another_program_s_appa() {
        let root = TempDir::new("auto-foreign");

        // A regular file in a folder Appa links into.
        let (env, homebrew, usr_local) = environment(&root, "file");
        std::fs::create_dir_all(&homebrew).unwrap();
        std::fs::create_dir_all(&usr_local).unwrap();
        std::fs::write(usr_local.join("appa"), "another program").unwrap();
        assert_eq!(
            auto_install(&env, &marker(&env)),
            AutoLink::Foreign(usr_local.join("appa"))
        );
        assert_eq!(
            std::fs::read_to_string(usr_local.join("appa")).unwrap(),
            "another program"
        );
        assert!(
            !homebrew.join("appa").exists() && !env.home.join(".local/bin/appa").exists(),
            "no second appa was put in front of it"
        );
        assert!(!marker(&env).exists());

        // A live link to something that isn't Appa.
        let (env, homebrew, _) = environment(&root, "link");
        let other = fake_appa(&root, "other-bin/appa");
        link_to(&other, &homebrew);
        assert_eq!(
            auto_install(&env, &marker(&env)),
            AutoLink::Foreign(homebrew.join("appa"))
        );
        assert_eq!(std::fs::read_link(homebrew.join("appa")).unwrap(), other);

        // A dangling link to something that isn't Appa.
        let (env, homebrew, _) = environment(&root, "dangling");
        let gone = root.path().join("gone/appa");
        link_to(&gone, &homebrew);
        assert_eq!(
            auto_install(&env, &marker(&env)),
            AutoLink::Foreign(homebrew.join("appa"))
        );
        assert_eq!(std::fs::read_link(homebrew.join("appa")).unwrap(), gone);
    }

    #[test]
    fn a_launch_links_nothing_when_another_appa_is_elsewhere_on_path() {
        let root = TempDir::new("auto-path");

        // In a folder $PATH names.
        let (mut env, homebrew, _) = environment(&root, "listed");
        std::fs::create_dir_all(&homebrew).unwrap();
        let tools = root.path().join("listed/tools");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(tools.join("appa"), "another program").unwrap();
        env.path = Some(std::ffi::OsString::from(format!(
            "/usr/bin:{}",
            tools.display()
        )));
        assert_eq!(
            auto_install(&env, &marker(&env)),
            AutoLink::Foreign(tools.join("appa"))
        );
        assert!(!homebrew.join("appa").exists());

        // In a bin folder under the home that a Finder launch's PATH
        // doesn't name.
        let (env, homebrew, _) = environment(&root, "cargo");
        std::fs::create_dir_all(&homebrew).unwrap();
        let cargo = env.home.join(".cargo/bin");
        std::fs::create_dir_all(&cargo).unwrap();
        std::fs::write(cargo.join("appa"), "an appa dump tool").unwrap();
        assert_eq!(
            auto_install(&env, &marker(&env)),
            AutoLink::Foreign(cargo.join("appa"))
        );
        assert!(!homebrew.join("appa").exists());
        assert_eq!(
            std::fs::read_to_string(cargo.join("appa")).unwrap(),
            "an appa dump tool"
        );
    }

    #[test]
    fn a_link_someone_removed_stays_removed_until_they_install_it() {
        let root = TempDir::new("auto-removed");
        let (env, homebrew, _) = environment(&root, "env");
        std::fs::create_dir_all(&homebrew).unwrap();
        assert!(matches!(
            auto_install(&env, &marker(&env)),
            AutoLink::Linked(_)
        ));
        std::fs::remove_file(homebrew.join("appa")).unwrap();
        assert_eq!(auto_install(&env, &marker(&env)), AutoLink::Removed);
        assert!(!homebrew.join("appa").exists());
        // Install in the window still makes it.
        assert_eq!(install(&env).unwrap().state, State::Installed);
    }

    #[test]
    fn a_launch_repairs_a_link_to_a_appa_that_is_gone() {
        let root = TempDir::new("auto-stale");
        let (env, homebrew, _) = environment(&root, "env");
        link_to(
            Path::new("/Applications/Gone.app/Contents/MacOS/appa"),
            &homebrew,
        );
        // Even after an earlier launch linked appa: the app moved, and
        // nobody removed the link.
        std::fs::create_dir_all(marker(&env).parent().unwrap()).unwrap();
        std::fs::write(marker(&env), "").unwrap();
        assert!(matches!(
            auto_install(&env, &marker(&env)),
            AutoLink::Linked(_)
        ));
        assert_eq!(std::fs::read_link(homebrew.join("appa")).unwrap(), env.exe);
    }

    #[test]
    fn a_launch_keeps_a_link_to_another_appa_build() {
        let root = TempDir::new("auto-other-build");
        let (env, homebrew, _) = environment(&root, "env");
        let other = fake_appa(&root, "Appa Dev.app/Contents/MacOS/appa");
        link_to(&other, &homebrew);
        assert_eq!(
            auto_install(&env, &marker(&env)),
            AutoLink::Present(homebrew.join("appa"))
        );
        assert_eq!(std::fs::read_link(homebrew.join("appa")).unwrap(), other);
    }

    #[test]
    fn a_launch_from_a_temporary_place_links_nothing() {
        let root = TempDir::new("auto-temporary");
        let (mut env, homebrew, _) = environment(&root, "env");
        std::fs::create_dir_all(&homebrew).unwrap();
        for exe in [
            "/private/var/folders/x/AppTranslocation/ABC/d/Appa.app/Contents/MacOS/appa",
            "/Volumes/Appa/Appa.app/Contents/MacOS/appa",
        ] {
            env.exe = PathBuf::from(exe);
            assert_eq!(
                auto_install(&env, &marker(&env)),
                AutoLink::Temporary,
                "{exe}"
            );
        }
        assert!(!homebrew.join("appa").exists());
        assert!(!env.home.join(".local/bin").exists());
    }

    #[test]
    fn a_launch_falls_back_to_the_local_bin_and_says_it_is_off_path() {
        let root = TempDir::new("auto-local");
        let (env, _, _) = environment(&root, "env");
        // Neither system folder exists on this computer.
        let AutoLink::Linked(linked) = auto_install(&env, &marker(&env)) else {
            panic!("the launch links into ~/.local/bin");
        };
        assert_eq!(linked.path, env.home.join(".local/bin/appa"));
        assert!(linked.off_path);
    }

    #[test]
    fn a_read_only_system_folder_falls_through_to_the_local_bin() {
        let root = TempDir::new("read-only");
        let (env, homebrew, _) = environment(&root, "env");
        std::fs::create_dir_all(&homebrew).unwrap();
        let original = std::fs::metadata(&homebrew).unwrap().permissions();
        let mut readonly = original.clone();
        readonly.set_readonly(true);
        std::fs::set_permissions(&homebrew, readonly).unwrap();
        let installed = install(&env);
        std::fs::set_permissions(&homebrew, original).unwrap();
        let installed = installed.unwrap();
        assert_eq!(installed.state, State::Installed);
        assert_eq!(installed.path, env.home.join(".local/bin/appa"));
        assert!(installed.off_path, "~/.local/bin is not on this PATH");
    }

    #[test]
    fn the_local_bin_hint_needs_the_folder_off_path() {
        let root = TempDir::new("path");
        let (mut env, _, _) = environment(&root, "env");
        let local = env.home.join(".local/bin");
        std::fs::create_dir_all(&local).unwrap();
        let appa = fake_appa(&root, "Appa.app/Contents/MacOS/appa");
        link_to(&appa, &local);
        assert!(status(&env).off_path);
        env.path = Some(std::ffi::OsString::from(format!(
            "/usr/bin:{}",
            local.display()
        )));
        assert!(!status(&env).off_path, "the folder is on PATH");
        let installed = status(&env);
        assert_eq!(installed.state, State::Installed);
        assert_eq!(installed.path, local.join("appa"));
    }
}
