use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    SetCurrentProcessExplicitAppUserModelID, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, PostQuitMessage, RegisterClassW,
    SendMessageW, SetClassLongPtrW, SetForegroundWindow, TrackPopupMenu, TranslateMessage,
    GCLP_HICON, GCLP_HICONSM, HICON, ICONINFO, ICON_BIG, ICON_SMALL, MF_SEPARATOR, MF_STRING, MSG,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_DESTROY,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WM_SETICON, WNDCLASSW,
};

const WM_TRAYICON: u32 = WM_APP + 1;
const ID_OPEN: usize = 1001;
const ID_WIDGET: usize = 1002;
const ID_TOGGLE_VPN: usize = 1003;
const ID_EXIT: usize = 1004;

#[derive(Debug, Clone, Copy)]
pub enum TrayCommand {
    ShowMain,
    ToggleWidget,
    ToggleVpn,
    ExitApp,
}

static TRAY_TX: OnceLock<Sender<TrayCommand>> = OnceLock::new();
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static ICON_BIG_ON: AtomicIsize = AtomicIsize::new(0);
static ICON_BIG_OFF: AtomicIsize = AtomicIsize::new(0);
static ICON_SMALL_ON: AtomicIsize = AtomicIsize::new(0);
static ICON_SMALL_OFF: AtomicIsize = AtomicIsize::new(0);

const ICON_ON_64: &[u8] = include_bytes!("../assets/icon_on_64.bgra");
const ICON_OFF_64: &[u8] = include_bytes!("../assets/icon_off_64.bgra");
const ICON_ON_32: &[u8] = include_bytes!("../assets/icon_on_32.bgra");
const ICON_OFF_32: &[u8] = include_bytes!("../assets/icon_off_32.bgra");

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn init_dynamic_taskbar_app_id() {
    unsafe {
        let id = to_wide("NikPrime.LordOfTheTraffic.Live");
        let _ = SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
}

/// Builds a crisp premultiplied-BGRA HICON directly from embedded high-res artwork.
fn create_hicon_from_bgra(bgra: &[u8], size: i32) -> HICON {
    let expected = (size * size * 4) as usize;
    if bgra.len() != expected {
        return std::ptr::null_mut();
    }

    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = size;
        bi.bmiHeader.biHeight = -size; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbm_color = CreateDIBSection(
            std::ptr::null_mut(),
            &bi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if hbm_color.is_null() || bits.is_null() {
            return std::ptr::null_mut();
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());

        let mask = vec![0u8; ((size * size) / 8) as usize];
        let hbm_mask = CreateBitmap(size, size, 1, 1, mask.as_ptr() as *const _);

        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = CreateIconIndirect(&ii);
        DeleteObject(hbm_color as _);
        DeleteObject(hbm_mask as _);
        hicon
    }
}

fn ensure_icons() {
    if ICON_BIG_ON.load(Ordering::Relaxed) == 0 {
        ICON_BIG_ON.store(create_hicon_from_bgra(ICON_ON_64, 64) as isize, Ordering::Relaxed);
    }
    if ICON_BIG_OFF.load(Ordering::Relaxed) == 0 {
        ICON_BIG_OFF.store(create_hicon_from_bgra(ICON_OFF_64, 64) as isize, Ordering::Relaxed);
    }
    if ICON_SMALL_ON.load(Ordering::Relaxed) == 0 {
        ICON_SMALL_ON.store(create_hicon_from_bgra(ICON_ON_32, 32) as isize, Ordering::Relaxed);
    }
    if ICON_SMALL_OFF.load(Ordering::Relaxed) == 0 {
        ICON_SMALL_OFF.store(create_hicon_from_bgra(ICON_OFF_32, 32) as isize, Ordering::Relaxed);
    }
}

/// Updates System Tray icon (32x32) and Taskbar icon (64x64 big / 32x32 small) to bright gold (ON) or dimmed bronze (OFF).
pub fn update_status_icons(main_hwnd: HWND, connected: bool) {
    ensure_icons();
    let hicon_big = if connected {
        ICON_BIG_ON.load(Ordering::Relaxed) as HICON
    } else {
        ICON_BIG_OFF.load(Ordering::Relaxed) as HICON
    };
    let hicon_small = if connected {
        ICON_SMALL_ON.load(Ordering::Relaxed) as HICON
    } else {
        ICON_SMALL_OFF.load(Ordering::Relaxed) as HICON
    };
    if hicon_big.is_null() || hicon_small.is_null() {
        return;
    }

    unsafe {
        if !main_hwnd.is_null() {
            SetClassLongPtrW(main_hwnd, GCLP_HICON, hicon_big as isize);
            SetClassLongPtrW(main_hwnd, GCLP_HICONSM, hicon_small as isize);
            SendMessageW(main_hwnd, WM_SETICON, ICON_BIG as WPARAM, hicon_big as LPARAM);
            SendMessageW(main_hwnd, WM_SETICON, ICON_SMALL as WPARAM, hicon_small as LPARAM);
        }

        let tray_hwnd = TRAY_HWND.load(Ordering::Relaxed) as HWND;
        if !tray_hwnd.is_null() {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = tray_hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_TIP;
            nid.hIcon = hicon_small;
            let tip = to_wide(if connected {
                "Lord of the traffic — Подключено"
            } else {
                "Lord of the traffic — Отключено"
            });
            let len = tip.len().min(nid.szTip.len());
            nid.szTip[..len].copy_from_slice(&tip[..len]);
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }
}

pub fn spawn_tray(tx: Sender<TrayCommand>, initial_connected: bool) {
    let _ = TRAY_TX.set(tx);
    ensure_icons();
    std::thread::spawn(move || unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = to_wide("LordOfTheTrafficTrayWindow");

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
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
            return;
        }
        TRAY_HWND.store(hwnd as isize, Ordering::Relaxed);

        let hicon = if initial_connected {
            ICON_SMALL_ON.load(Ordering::Relaxed) as HICON
        } else {
            ICON_SMALL_OFF.load(Ordering::Relaxed) as HICON
        };

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = hicon;

        let tip = to_wide("Lord of the traffic");
        let len = tip.len().min(nid.szTip.len());
        nid.szTip[..len].copy_from_slice(&tip[..len]);

        Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        Shell_NotifyIconW(NIM_DELETE, &nid);
    });
}

pub fn remove_tray_icon() {
    unsafe {
        let hwnd = TRAY_HWND.load(Ordering::Relaxed) as HWND;
        if !hwnd.is_null() {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            let ev = (lparam as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                if let Some(tx) = TRAY_TX.get() {
                    let _ = tx.send(TrayCommand::ShowMain);
                }
            } else if ev == WM_RBUTTONUP {
                unsafe {
                    let hmenu = CreatePopupMenu();
                    if !hmenu.is_null() {
                        let s_open = to_wide("Открыть Lord of the traffic");
                        let s_widget = to_wide("Показать / скрыть виджет");
                        let s_vpn = to_wide("Вкл / Выкл VPN");
                        let s_exit = to_wide("Выход");

                        AppendMenuW(hmenu, MF_STRING, ID_OPEN, s_open.as_ptr());
                        AppendMenuW(hmenu, MF_STRING, ID_WIDGET, s_widget.as_ptr());
                        AppendMenuW(hmenu, MF_STRING, ID_TOGGLE_VPN, s_vpn.as_ptr());
                        AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
                        AppendMenuW(hmenu, MF_STRING, ID_EXIT, s_exit.as_ptr());

                        let mut pt = POINT { x: 0, y: 0 };
                        GetCursorPos(&mut pt);
                        SetForegroundWindow(hwnd);
                        TrackPopupMenu(
                            hmenu,
                            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            std::ptr::null(),
                        );
                        DestroyMenu(hmenu);
                    }
                }
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            if let Some(tx) = TRAY_TX.get() {
                match id {
                    ID_OPEN => {
                        let _ = tx.send(TrayCommand::ShowMain);
                    }
                    ID_WIDGET => {
                        let _ = tx.send(TrayCommand::ToggleWidget);
                    }
                    ID_TOGGLE_VPN => {
                        let _ = tx.send(TrayCommand::ToggleVpn);
                    }
                    ID_EXIT => {
                        let _ = tx.send(TrayCommand::ExitApp);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
