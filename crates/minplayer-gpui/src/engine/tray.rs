//! Native Windows System Tray Icon (`Shell_NotifyIconW`) + Localized Popup Menu
//! + Global Hotkey (`Alt+Shift+M` to toggle Mini-Player) + Minimize/Restore-to-Tray helpers.

use minstudio_gpui::gpui_kit::Window;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ShowWindow,
    TogglePlayPause,
    Next,
    Previous,
    ToggleMiniPlayer,
    Quit,
}

pub struct TrayController {
    rx: Receiver<TrayCommand>,
    is_vi: Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    hwnd_raw: Arc<std::sync::atomic::AtomicUsize>,
    #[cfg(target_os = "windows")]
    thread: Option<std::thread::JoinHandle<()>>,
}

impl TrayController {
    pub fn start(initial_is_vi: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let is_vi = Arc::new(AtomicBool::new(initial_is_vi));

        #[cfg(target_os = "windows")]
        {
            let hwnd_raw = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let hwnd_bg = hwnd_raw.clone();
            let vi_bg = is_vi.clone();
            let thread = std::thread::Builder::new()
                .name("minplayer-win32-tray".into())
                .spawn(move || {
                    win_impl::run_tray_thread(tx, vi_bg, hwnd_bg);
                })
                .ok();
            Self {
                rx,
                is_vi,
                hwnd_raw,
                thread,
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = tx;
            Self { rx, is_vi }
        }
    }

    pub fn set_language(&self, is_vi: bool) {
        self.is_vi.store(is_vi, Ordering::Relaxed);
    }

    pub fn drain_commands(&self) -> Vec<TrayCommand> {
        let mut out = Vec::new();
        while let Ok(c) = self.rx.try_recv() {
            out.push(c);
        }
        out
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        {
            let raw = self.hwnd_raw.load(Ordering::Relaxed);
            if raw != 0 {
                win_impl::post_quit_to_tray(raw);
            }
            if let Some(h) = self.thread.take() {
                let _ = h.join();
            }
        }
    }
}

/// Hides the main Win32 HWND into the Windows System Tray without quitting the app.
pub fn hide_window_to_tray(window: &Window) {
    #[cfg(target_os = "windows")]
    win_impl::set_window_visible(window, false);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

/// Restores and brings the main Win32 HWND to the foreground from the System Tray.
pub fn restore_window_from_tray(window: &Window) {
    #[cfg(target_os = "windows")]
    win_impl::set_window_visible(window, true);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::TrayCommand;
    use minstudio_gpui::gpui_kit::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::Sender,
    };
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
        DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, HICON, IDI_APPLICATION,
        IMAGE_ICON, LR_DEFAULTCOLOR, LoadIconW, LoadImageW, MF_SEPARATOR, MF_STRING, MSG,
        PostMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_RESTORE, SW_SHOW,
        SetForegroundWindow, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD,
        TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE,
        WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    const WM_TRAY_ICON: u32 = WM_APP + 42;
    const HOTKEY_TOGGLE_MINI: i32 = 1;
    const CMD_SHOW: usize = 1001;
    const CMD_PLAY_PAUSE: usize = 1002;
    const CMD_PREV: usize = 1003;
    const CMD_NEXT: usize = 1004;
    const CMD_MINI: usize = 1005;
    const CMD_QUIT: usize = 1006;

    struct TrayCtx {
        tx: Sender<TrayCommand>,
        is_vi: Arc<AtomicBool>,
    }

    static TRAY_CTX: OnceLock<std::sync::Mutex<Option<TrayCtx>>> = OnceLock::new();

    fn tray_ctx_slot() -> &'static std::sync::Mutex<Option<TrayCtx>> {
        TRAY_CTX.get_or_init(|| std::sync::Mutex::new(None))
    }

    pub fn set_window_visible(window: &Window, visible: bool) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let hwnd = match handle.as_raw() {
            RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut core::ffi::c_void),
            _ => return,
        };
        unsafe {
            if visible {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            } else {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    pub fn post_quit_to_tray(hwnd_raw: usize) {
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    pub fn run_tray_thread(
        tx: Sender<TrayCommand>,
        is_vi: Arc<AtomicBool>,
        hwnd_out: Arc<AtomicUsize>,
    ) {
        if let Ok(mut guard) = tray_ctx_slot().lock() {
            *guard = Some(TrayCtx { tx, is_vi });
        }

        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("MinPlayerTrayMsgWin_v4");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("MinPlayer Tray"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst.into()),
                None,
            ) else {
                return;
            };

            hwnd_out.store(hwnd.0 as usize, Ordering::Relaxed);

            // Load embedded app icon resource (#1 from winresource) with system icon fallback
            let icon = LoadImageW(
                Some(hinst.into()),
                PCWSTR(std::ptr::without_provenance::<u16>(1)),
                IMAGE_ICON,
                16,
                16,
                LR_DEFAULTCOLOR,
            )
            .ok()
            .map(|h| HICON(h.0))
            .or_else(|| LoadIconW(None, IDI_APPLICATION).ok())
            .unwrap_or_default();

            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY_ICON,
                hIcon: icon,
                ..Default::default()
            };
            let tip: Vec<u16> = "MinPlayer v4 — Music Pro & Cinema Pro"
                .encode_utf16()
                .collect();
            let copy_len = tip.len().min(nid.szTip.len().saturating_sub(1));
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);

            // Register global Alt+Shift+M hotkey for toggling Mini-Player
            let _ = RegisterHotKey(
                Some(hwnd),
                HOTKEY_TOGGLE_MINI,
                MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                b'M' as u32,
            );

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_TOGGLE_MINI);
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            hwnd_out.store(0, Ordering::Relaxed);
        }

        if let Ok(mut guard) = tray_ctx_slot().lock() {
            *guard = None;
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TRAY_ICON => {
                let mouse_msg = (lparam.0 & 0xFFFF) as u32;
                if mouse_msg == WM_LBUTTONUP || mouse_msg == WM_LBUTTONDBLCLK {
                    send_tray_cmd(TrayCommand::ShowWindow);
                } else if mouse_msg == WM_RBUTTONUP {
                    unsafe { show_tray_context_menu(hwnd) };
                }
                LRESULT(0)
            }
            WM_HOTKEY => {
                if wparam.0 as i32 == HOTKEY_TOGGLE_MINI {
                    send_tray_cmd(TrayCommand::ToggleMiniPlayer);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn send_tray_cmd(cmd: TrayCommand) {
        if let Ok(guard) = tray_ctx_slot().lock()
            && let Some(ctx) = guard.as_ref()
        {
            let _ = ctx.tx.send(cmd);
        }
    }

    unsafe fn show_tray_context_menu(hwnd: HWND) {
        let vi = tray_ctx_slot()
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|c| c.is_vi.load(Ordering::Relaxed)))
            .unwrap_or(true);

        let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };

        let add_item = |id: usize, text: &str| unsafe {
            let h = HSTRING::from(text);
            let _ = AppendMenuW(hmenu, MF_STRING, id, &h);
        };

        add_item(CMD_SHOW, if vi { "Mở MinPlayer" } else { "Open MinPlayer" });
        unsafe {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add_item(
            CMD_PLAY_PAUSE,
            if vi { "Phát / Tạm dừng" } else { "Play / Pause" },
        );
        add_item(CMD_PREV, if vi { "Bài trước" } else { "Previous Track" });
        add_item(CMD_NEXT, if vi { "Bài tiếp theo" } else { "Next Track" });
        unsafe {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add_item(
            CMD_MINI,
            if vi {
                "Bật / Tắt Mini-Player (Alt+Shift+M)"
            } else {
                "Toggle Mini-Player (Alt+Shift+M)"
            },
        );
        unsafe {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add_item(CMD_QUIT, if vi { "Thoát MinPlayer" } else { "Quit MinPlayer" });

        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        let _ = unsafe { SetForegroundWindow(hwnd) };

        let selected = unsafe {
            TrackPopupMenu(
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            )
        };
        let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
        let _ = unsafe { DestroyMenu(hmenu) };

        match selected.0 as usize {
            CMD_SHOW => send_tray_cmd(TrayCommand::ShowWindow),
            CMD_PLAY_PAUSE => send_tray_cmd(TrayCommand::TogglePlayPause),
            CMD_PREV => send_tray_cmd(TrayCommand::Previous),
            CMD_NEXT => send_tray_cmd(TrayCommand::Next),
            CMD_MINI => send_tray_cmd(TrayCommand::ToggleMiniPlayer),
            CMD_QUIT => send_tray_cmd(TrayCommand::Quit),
            _ => {}
        }
    }
}
