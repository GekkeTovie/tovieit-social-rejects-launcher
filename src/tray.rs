//! Notification-area (tray) icon for the launcher.
//!
//! The icon lives on a small hidden window that has its own message loop on a
//! background thread. A left click brings the launcher window back; a right
//! click opens a menu with "Open launcher" and "Quit". `Quit` asks the main
//! loop to stop through [`quit_requested`], so the launcher still saves its
//! state and removes the icon before it exits.

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, IsIconic, LoadIconW,
        PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, ShowWindow,
        TrackPopupMenu, TranslateMessage, MSG, MF_STRING, SW_RESTORE, TPM_BOTTOMALIGN,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY,
        WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
    };

    const TRAY_ICON_ID: u32 = 1;
    const TRAY_CALLBACK: u32 = WM_APP + 1;
    const CMD_OPEN: usize = 1;
    const CMD_QUIT: usize = 2;
    const CLASS_NAME: &str = "TovieITLauncherTray";

    static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

    /// True once the user picked "Quit" in the tray menu. Clears the flag.
    pub fn quit_requested() -> bool {
        QUIT_REQUESTED.swap(false, Ordering::SeqCst)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = TRAY_ICON_ID;
        data
    }

    fn fill_tip(data: &mut NOTIFYICONDATAW) {
        let tip = wide(crate::WINDOW_TITLE);
        let len = tip.len().min(data.szTip.len());
        data.szTip[..len].copy_from_slice(&tip[..len]);
    }

    unsafe fn show_main_window() {
        let title = wide(crate::WINDOW_TITLE);
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }

    unsafe fn show_menu(hwnd: HWND) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open = wide(crate::i18n::t("tray_open"));
        let quit = wide(crate::i18n::t("tray_quit"));
        AppendMenuW(menu, MF_STRING, CMD_OPEN, open.as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_QUIT, quit.as_ptr());
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        ) as usize;
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match cmd {
            CMD_OPEN => show_main_window(),
            CMD_QUIT => QUIT_REQUESTED.store(true, Ordering::SeqCst),
            _ => {}
        }
    }

    unsafe extern "system" fn tray_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            TRAY_CALLBACK => {
                let mouse = lparam as u32;
                if mouse == WM_LBUTTONUP {
                    show_main_window();
                } else if mouse == WM_RBUTTONUP || mouse == WM_CONTEXTMENU {
                    show_menu(hwnd);
                }
                0
            }
            WM_CLOSE => {
                let data = notify_data(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &data);
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    /// A running tray icon. Dropping it removes the icon and ends its thread.
    pub struct Tray {
        hwnd: HWND,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Tray {
        pub fn start() -> Option<Tray> {
            QUIT_REQUESTED.store(false, Ordering::SeqCst);
            let (tx, rx) = std::sync::mpsc::channel::<isize>();
            let thread = std::thread::spawn(move || unsafe {
                let hinstance = GetModuleHandleW(std::ptr::null());
                let class = wide(CLASS_NAME);
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(tray_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class.as_ptr(),
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinstance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    let _ = tx.send(0);
                    return;
                }
                // Icon resource id 1 in the executable, written by build.rs.
                let icon = LoadIconW(hinstance, 1 as *const u16);
                let mut data = notify_data(hwnd);
                data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                data.uCallbackMessage = TRAY_CALLBACK;
                data.hIcon = icon;
                fill_tip(&mut data);
                if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
                    DestroyWindow(hwnd);
                    let _ = tx.send(0);
                    return;
                }
                let _ = tx.send(hwnd as isize);
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
            match rx.recv() {
                Ok(hwnd) if hwnd != 0 => Some(Tray {
                    hwnd: hwnd as HWND,
                    thread: Some(thread),
                }),
                _ => {
                    let _ = thread.join();
                    None
                }
            }
        }

        /// Removes the icon and waits until the tray thread has stopped.
        pub fn stop(&mut self) {
            if !self.hwnd.is_null() {
                unsafe {
                    PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                }
                self.hwnd = std::ptr::null_mut();
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Tray;

    impl Tray {
        pub fn start() -> Option<Tray> {
            None
        }

        pub fn stop(&mut self) {}
    }

    pub fn quit_requested() -> bool {
        false
    }
}

pub use imp::{quit_requested, Tray};
