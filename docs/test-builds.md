# Test Builds

Every push to `dev` runs the [Test builds](https://github.com/akash-panda-dev/appa/actions/workflows/test-builds.yml)
workflow (`.github/workflows/test-builds.yml`; run it by hand with **Run
workflow**). Open the latest green run: its summary links each download.
Artifacts are kept 14 days, and downloading one requires a GitHub login with
access to the repository.

```ts
appa-test-<commit>-macos-arm64         // appa-test-<commit>-arm64.dmg
appa-test-<commit>-windows-installers  // appa-setup-<version>-windows-<x64|arm64>.exe
appa-test-<commit>-windows-x86_64      // bare appa-<version>-windows-x64.exe
appa-test-<commit>-windows-aarch64     // bare appa-<version>-windows-arm64.exe
appa-test-<commit>-linux-x86_64        // appa-<version>-linux-x64 + .deb + .rpm
appa-test-<commit>-linux-aarch64       // appa-<version>-linux-arm64 + .deb + .rpm
```

None of these are code-signed, notarized, or published.
GitHub wraps each artifact in a zip; unzip it first.

## macOS (Apple silicon, macOS 15 or later)

The test app is **Appa Test.app** (bundle ID `io.github.akashpandadev.appa.test`),
ad-hoc signed. Its own name and bundle ID let it sit
beside an installed `Appa.app` without touching that app's permissions or login
item. It also keeps its own data: settings, models, History, and
meetings live in `~/Library/Application Support/appa-test`, personal commands in
`~/.config/appa-test`, and meeting Markdown in `~/Documents/Appa Test Meetings`,
so it starts with onboarding and never reads or changes the installed Appa's
data. Both apps listen to the same shortcut and microphone, so run one at a
time.

1. Quit Appa from its menu-bar icon.
2. Open the DMG and drag **Appa Test** to Applications.
3. Clear the download quarantine, which macOS otherwise reports as an app that
   cannot be opened or is damaged:

   ```sh
   xattr -dr com.apple.quarantine "/Applications/Appa Test.app"
   ```

   Alternatively, open it once, then choose **Open Anyway** in System Settings →
   Privacy & Security.
4. Open Appa Test and grant Microphone and Accessibility again. Ad-hoc
   signatures change with every build, so each new test build needs these
   grants again: remove the old **Appa Test** entries in System Settings and
   add the new app.

To go back, quit Appa Test, delete it, and open Appa.

## Windows (10 or 11, x64 or ARM64)

The installer and executable are unsigned, so SmartScreen warns: choose **More
info**, then **Run anyway**. Smart App Control is stricter: it blocks an
unsigned setup engine, and turning it off cannot be fully undone without
resetting Windows. Use a VM, or a machine where it is already off; release
installers carry the signed engine and work with it on.

1. Quit Appa from its tray icon.
2. Run `appa-setup-<version>-windows-<x64|arm64>.exe`. It replaces an installed Appa of
   the same or an older version in the usual per-user layout, and refuses to
   replace a newer one: uninstall that first from Apps & Features (settings are
   kept). Or skip the installer and run the bare `appa-<version>-windows-<arch>.exe` from any folder.
3. To return to your own build, run its installer again.

## Linux (x86_64 or ARM64)

Each Linux artifact includes the bare executable plus `.deb` and `.rpm` packages.
An installed Appa starts through its systemd user unit, so launching the test
binary normally would just start the installed one. Run the test binary as the
instance directly instead:

```sh
appa quit
chmod +x appa-*-linux-<x64|arm64>
./appa-*-linux-<x64|arm64> service   # runs Appa in the foreground; Ctrl-C quits
./appa-*-linux-<x64|arm64>           # in another terminal: opens the window
```

After Ctrl-C, `appa` starts the installed Appa again.

## Reporting

Include the commit from the artifact name, the OS and architecture, and the
logs: `~/Library/Application Support/appa/logs/` on macOS,
`%LOCALAPPDATA%\appa\logs\` on Windows, and
`~/.local/share/appa/logs/` on Linux.
