//! Opening a link or file in the system's default handler.

/// Opens `url` (a web address, a file path, or a settings URI) with the
/// system's default handler.
pub(crate) fn open_url(url: &str) -> color_eyre::eyre::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
        let target: Vec<u16> = url.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated UTF-16 verb and URL outlive the ShellExecuteW call.
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if rc <= 32 {
            return Err(color_eyre::eyre::eyre!(
                "open failed for {url}: ShellExecuteW {rc}"
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("open").arg(url).status()?;
        #[cfg(target_os = "linux")]
        let status = std::process::Command::new("xdg-open").arg(url).status()?;
        if !status.success() {
            return Err(color_eyre::eyre::eyre!("open failed for {url}: {status}"));
        }
        Ok(())
    }
}
