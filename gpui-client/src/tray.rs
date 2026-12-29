use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, LoadIconW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    TrackPopupMenu, TranslateMessage, MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP,
    WNDCLASSW,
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
static mut TRAY_HWND: HWND = std::ptr::null_mut();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn spawn_tray(tx: Sender<TrayCommand>) {
    let _ = TRAY_TX.set(tx);
    std::thread::spawn(|| unsafe {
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
        TRAY_HWND = hwnd;

        // Resource ID 1 is our embedded app.ico from app.rc
        let hicon = LoadIconW(hinstance, 1usize as *const u16);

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
        if !TRAY_HWND.is_null() {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = TRAY_HWND;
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
