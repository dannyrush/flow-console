//! Icon next to the clock (Windows). It lives in a thread of its own with a
//! hidden window; what the user picks arrives through [`Tray::events`].

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Open,
    /// One click on the icon; `Open` follows when it was the first of two.
    Click(Anchor),
    Exit,
}

/// Where the icon is, in pixels of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub icon: (i32, i32),
    /// Left, top, right and bottom of the screen without the taskbar.
    pub area: [i32; 4],
    pub dpi: u32,
}

/// Between the fader and the edges of the screen.
const GAP: f32 = 12.0;

impl Anchor {
    /// The largest window that fits.
    pub fn room(&self) -> (f32, f32) {
        let [left, top, right, bottom] = self.area;
        let size = |pixels: i32| pixels as f32 * 96.0 / self.dpi.max(96) as f32 - 2.0 * GAP;
        (size(right - left), size(bottom - top))
    }

    /// Place for a window of this size next to the icon, inside the screen.
    /// All in units that do not depend on the resolution, like the size.
    pub fn place(&self, (w, h): (f32, f32)) -> (f32, f32) {
        let scale = self.dpi.max(96) as f32 / 96.0;
        let [left, top, right, bottom] = self.area.map(|v| v as f32 / scale);
        let (x, y) = (self.icon.0 as f32 / scale, self.icon.1 as f32 / scale);
        let at = |wanted: f32, low: f32, high: f32| wanted.min(high - GAP).max(low + GAP);
        // The taskbar can also be at the top.
        let y = if y > (top + bottom) / 2.0 { bottom } else { top };
        (at(x - w / 2.0, left, right - w), at(y, top, bottom - h))
    }
}

#[cfg(windows)]
pub use win::{in_front, only_copy, set_window_icons, Tray};

#[cfg(windows)]
mod win {
    use super::{Anchor, TrayEvent};
    use std::cell::{Cell, RefCell};
    use std::sync::mpsc;
    use std::thread::JoinHandle;
    use std::time::Duration;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconGetRect, Shell_NotifyIconW, NOTIFYICONIDENTIFIER, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    fn window_class(demo: bool) -> PCWSTR {
        if demo { w!("Flow8ControllerTrayDemo") } else { w!("Flow8ControllerTray") }
    }
    /// Mouse events on the icon; the event is in `lparam`.
    const ICON_MESSAGE: u32 = WM_APP + 1;
    /// Sent by a second copy of the program.
    const SHOW_MESSAGE: u32 = WM_APP + 2;
    const MENU_OPEN: usize = 1;
    const MENU_EXIT: usize = 2;
    /// The program icon, as embedded by build.rs.
    const ICON_RESOURCE: PCWSTR = PCWSTR(std::ptr::without_provenance(1));

    struct Shared {
        events: mpsc::Sender<TrayEvent>,
        icon: HICON,
        /// Broadcast when the taskbar has been restarted and forgot its icons.
        taskbar_created: u32,
    }

    thread_local! {
        static SHARED: RefCell<Option<Shared>> = const { RefCell::new(None) };
        static SECOND_CLICK: Cell<bool> = const { Cell::new(false) };
    }

    pub struct Tray {
        events: mpsc::Receiver<TrayEvent>,
        window: isize,
        thread: Option<JoinHandle<()>>,
    }

    impl Tray {
        /// Shows the icon. None when Windows does not accept it.
        pub fn new(demo: bool) -> Option<Self> {
            let (events_tx, events) = mpsc::channel();
            let (ready_tx, ready) = mpsc::channel();
            let thread = std::thread::Builder::new()
                .name("tray".into())
                .spawn(move || run(events_tx, ready_tx, demo))
                .ok()?;
            let window = ready.recv().ok().flatten()?;
            Some(Self { events, window, thread: Some(thread) })
        }

        pub fn events(&self) -> Vec<TrayEvent> {
            self.events.try_iter().collect()
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            let window = HWND(self.window as *mut _);
            if unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok() {
                if let Some(thread) = self.thread.take() {
                    let _ = thread.join();
                }
            }
        }
    }

    /// Gives the window the icons drawn for exactly the sizes it shows, instead
    /// of one big icon made smaller. False while there is no window yet.
    pub fn set_window_icons(title: &str) -> bool {
        use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        unsafe {
            let mut found = None;
            let window = loop {
                let Ok(window) = FindWindowExW(None, found, PCWSTR::null(), PCWSTR(title.as_ptr())) else { return false };
                let mut process = 0;
                GetWindowThreadProcessId(window, Some(&mut process));
                if process == std::process::id() {
                    break window;
                }
                found = Some(window);
            };
            let Ok(module) = GetModuleHandleW(None) else { return true };
            let dpi = GetDpiForWindow(window);
            for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                let size = GetSystemMetricsForDpi(metric, dpi);
                if let Ok(icon) = LoadImageW(Some(module.into()), ICON_RESOURCE, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) {
                    SendMessageW(window, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
                }
            }
        }
        true
    }

    /// Held for as long as the program runs; Windows lets go of it even after
    /// a crash.
    pub struct OnlyCopy(#[allow(dead_code)] Option<HANDLE>);

    /// None when another copy is running; its window has then been brought up.
    /// The demo counts separately.
    pub fn only_copy(title: &str, demo: bool) -> Option<OnlyCopy> {
        let name = if demo { w!("Local\\Flow8ControllerDemo") } else { w!("Local\\Flow8Controller") };
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        // The other copy may still be opening its window, or just ending.
        for _ in 0..30 {
            unsafe {
                let Ok(mutex) = CreateMutexW(None, false, name) else { return Some(OnlyCopy(None)) };
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    return Some(OnlyCopy(Some(mutex)));
                }
                let _ = CloseHandle(mutex);
                if show_running_copy(&title, demo) {
                    return None;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }

    /// Through the tray icon when there is one, else the window itself.
    unsafe fn show_running_copy(title: &[u16], demo: bool) -> bool {
        let tray = FindWindowW(window_class(demo), PCWSTR::null());
        let Some(window) = tray.clone().or_else(|_| FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr()))).ok() else {
            return false;
        };
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let _ = AllowSetForegroundWindow(process);
        if tray.is_ok() {
            return PostMessageW(Some(window), SHOW_MESSAGE, WPARAM(0), LPARAM(0)).is_ok();
        }
        if !IsWindowVisible(window).as_bool() {
            return false;
        }
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
        true
    }

    fn icon_data(window: HWND, icon: HICON) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: ICON_MESSAGE,
            hIcon: icon,
            ..Default::default()
        };
        for (to, from) in data.szTip.iter_mut().zip("FLOW Console".encode_utf16()) {
            *to = from;
        }
        data
    }

    fn run(events: mpsc::Sender<TrayEvent>, ready: mpsc::Sender<Option<isize>>, demo: bool) {
        unsafe {
            let window = create(events, window_class(demo));
            let _ = ready.send(window.map(|w| w.0 as isize));
            if window.is_none() {
                return;
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    unsafe fn create(events: mpsc::Sender<TrayEvent>, class: PCWSTR) -> Option<HWND> {
        let instance = GetModuleHandleW(None).ok()?.into();
        // Fails harmlessly when the class is still there from the last time.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let size = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let icon = LoadImageW(Some(instance), ICON_RESOURCE, IMAGE_ICON, size.0, size.1, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .ok()?;
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        SHARED.with_borrow_mut(|s| *s = Some(Shared { events, icon, taskbar_created }));
        // An ordinary window that is never shown: message-only windows do not
        // get the TaskbarCreated broadcast.
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW, class, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None,
        )
        .ok()?;
        if !Shell_NotifyIconW(NIM_ADD, &icon_data(window, icon)).as_bool() {
            let _ = DestroyWindow(window);
            return None;
        }
        Some(window)
    }

    /// Whether the user is in a window of this program.
    pub fn in_front() -> bool {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process)) };
        process == std::process::id()
    }

    unsafe fn anchor(window: HWND) -> Anchor {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
        let id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: window,
            uID: 1,
            ..Default::default()
        };
        let mut at = POINT::default();
        match Shell_NotifyIconGetRect(&id) {
            Ok(r) => at = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 },
            Err(_) => {
                let _ = GetCursorPos(&mut at);
            }
        }
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut same) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        let r = info.rcWork;
        Anchor { icon: (at.x, at.y), area: [r.left, r.top, r.right, r.bottom], dpi }
    }

    fn report(event: TrayEvent) {
        SHARED.with_borrow(|s| {
            if let Some(shared) = s {
                let _ = shared.events.send(event);
            }
        });
    }

    unsafe fn show_menu(window: HWND) {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, &HSTRING::from(crate::lang::t("Open FLOW Console")));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, &HSTRING::from(crate::lang::t("Exit")));
        let _ = SetMenuDefaultItem(menu, MENU_OPEN as u32, 0);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Without this the menu would stay open after a click elsewhere.
        let _ = SetForegroundWindow(window);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }

    unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            ICON_MESSAGE => match lparam.0 as u32 {
                WM_LBUTTONUP => {
                    // The second click of two also ends with this.
                    if !SECOND_CLICK.replace(false) {
                        // Only now may the program take the focus, which
                        // the fader needs to notice a click elsewhere.
                        let _ = SetForegroundWindow(window);
                        report(TrayEvent::Click(anchor(window)));
                    }
                }
                WM_LBUTTONDBLCLK => {
                    SECOND_CLICK.set(true);
                    report(TrayEvent::Open);
                }
                WM_RBUTTONUP => show_menu(window),
                _ => {}
            },
            SHOW_MESSAGE => report(TrayEvent::Open),
            WM_COMMAND => match wparam.0 & 0xFFFF {
                MENU_OPEN => report(TrayEvent::Open),
                MENU_EXIT => report(TrayEvent::Exit),
                _ => {}
            },
            WM_DESTROY => {
                let _ = Shell_NotifyIconW(NIM_DELETE, &icon_data(window, HICON::default()));
                PostQuitMessage(0);
            }
            _ => {
                let icon = SHARED.with_borrow(|s| s.as_ref().filter(|s| s.taskbar_created == message).map(|s| s.icon));
                let Some(icon) = icon else { return DefWindowProcW(window, message, wparam, lparam) };
                let _ = Shell_NotifyIconW(NIM_ADD, &icon_data(window, icon));
            }
        }
        LRESULT(0)
    }
}

/// Other systems: there is no icon, so closing the window ends the program.
#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn new(_demo: bool) -> Option<Self> {
        None
    }
    pub fn events(&self) -> Vec<TrayEvent> {
        Vec::new()
    }
}

#[cfg(not(windows))]
pub fn in_front() -> bool {
    true
}

#[cfg(not(windows))]
pub fn set_window_icons(_title: &str) -> bool {
    true
}

#[cfg(not(windows))]
pub fn only_copy(_title: &str, _demo: bool) -> Option<()> {
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fader_stays_on_the_screen_next_to_the_icon() {
        let size = (150.0, 380.0);
        let screen = |icon, dpi| Anchor { icon, area: [0, 0, 1920, 1040], dpi }.place(size);
        assert_eq!(screen((1600, 1060), 96), (1525.0, 648.0));
        // At the edge, and with a taskbar at the top.
        assert_eq!(screen((1910, 1060), 96), (1758.0, 648.0));
        assert_eq!(screen((1600, 10), 96).1, 12.0);
        let small = Anchor { icon: (1600, 750), area: [0, 0, 1366, 728], dpi: 96 };
        assert_eq!((small.room(), small.place(small.room())), ((1342.0, 704.0), (12.0, 12.0)));
        // Everything is twice as large.
        assert_eq!(screen((1600, 1060), 192), (725.0, 128.0));
        let left = Anchor { icon: (-100, 1060), area: [-1920, 0, 0, 1040], dpi: 96 };
        assert_eq!(left.place(size).0, -175.0);
    }
}
