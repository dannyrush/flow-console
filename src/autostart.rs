//! Starting the program together with Windows, for the current user.

/// Given to the program by Windows: start in the tray, without a window.
pub const HIDDEN: &str = "--hidden";

#[cfg(windows)]
pub use windows_impl::{is_on, set};

#[cfg(not(windows))]
pub fn is_on() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set(_on: bool) -> Result<(), String> {
    Err("only available on Windows".into())
}

#[cfg(windows)]
mod windows_impl {
    use super::HIDDEN;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
    use windows::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    };

    /// The installer removes this value when the program is uninstalled.
    const NAME: PCWSTR = w!("FLOW Console");
    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    /// Where Windows notes that the user switched an entry off in Task Manager.
    const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");

    fn command() -> Option<String> {
        Some(format!("\"{}\" {}", std::env::current_exe().ok()?.display(), HIDDEN))
    }

    pub fn is_on() -> bool {
        command().is_some_and(|c| enabled(RUN, APPROVED, &c))
    }

    pub fn set(on: bool) -> Result<(), String> {
        let command = command().ok_or("the program does not know where it is")?;
        change(RUN, APPROVED, on.then_some(command.as_str()))
    }

    /// An entry for a copy of the program in another folder does not count.
    pub(super) fn enabled(run: PCWSTR, approved: PCWSTR, command: &str) -> bool {
        let mut text = [0u16; 1024];
        let mut size = std::mem::size_of_val(&text) as u32;
        let found = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, run, NAME, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size))
        };
        let length = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        if found != ERROR_SUCCESS || String::from_utf16_lossy(&text[..length]) != command {
            return false;
        }
        let mut state = [0u8; 12];
        let mut size = state.len() as u32;
        let noted = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER, approved, NAME, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr().cast()), Some(&mut size),
            )
        };
        // Odd: switched off.
        noted != ERROR_SUCCESS || state[0] & 1 == 0
    }

    pub(super) fn change(run: PCWSTR, approved: PCWSTR, command: Option<&str>) -> Result<(), String> {
        let done = |e: WIN32_ERROR| if e == ERROR_FILE_NOT_FOUND { Ok(()) } else { e.ok().map_err(|e| e.message()) };
        unsafe {
            done(RegDeleteKeyValueW(HKEY_CURRENT_USER, approved, NAME))?;
            match command {
                Some(command) => {
                    let text = HSTRING::from(command);
                    let bytes = (text.len() as u32 + 1) * 2;
                    done(RegSetKeyValueW(HKEY_CURRENT_USER, run, NAME, REG_SZ.0, Some(text.as_ptr().cast()), bytes))
                }
                None => done(RegDeleteKeyValueW(HKEY_CURRENT_USER, run, NAME)),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::System::Registry::{RegDeleteTreeW, REG_BINARY};

        /// In keys of its own, not in those Windows starts programs from.
        #[test]
        fn start_with_windows_can_be_switched() {
            let (root, run, approved) =
                (w!("Software\\FLOW Console test"), w!("Software\\FLOW Console test\\Run"), w!("Software\\FLOW Console test\\Ok"));
            let command = "\"C:\\Programy\\Żółty\\FLOW Console.exe\" --hidden";
            assert!(!enabled(run, approved, command));
            change(run, approved, None).unwrap();
            change(run, approved, Some(command)).unwrap();
            assert!(enabled(run, approved, command));
            assert!(!enabled(run, approved, "\"D:\\other.exe\" --hidden"));
            // Switched off in Task Manager, then on again in the program.
            let off = [3u8; 12];
            let noted = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, approved, NAME, REG_BINARY.0, Some(off.as_ptr().cast()), 12) };
            assert_eq!(noted, ERROR_SUCCESS);
            assert!(!enabled(run, approved, command));
            change(run, approved, Some(command)).unwrap();
            assert!(enabled(run, approved, command));
            change(run, approved, None).unwrap();
            assert!(!enabled(run, approved, command));
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, root) };
        }
    }
}
