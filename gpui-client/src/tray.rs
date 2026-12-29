use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::core::GUID;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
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
static ICON_GOLD_ON: AtomicIsize = AtomicIsize::new(0);
static ICON_GOLD_OFF: AtomicIsize = AtomicIsize::new(0);
static ICON_OVERLAY_GOLD: AtomicIsize = AtomicIsize::new(0);

// CLSID_TaskbarList = {56FDF344-FD6D-11d0-958A-006097C9A090}
const CLSID_TASKBAR_LIST: GUID = GUID {
    data1: 0x56FDF344,
    data2: 0xFD6D,
    data3: 0x11D0,
    data4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90],
};

// IID_ITaskbarList3 = {EA1AFB91-9E28-4B86-90E9-9E9F8A5EEFAF}
const IID_ITASKBAR_LIST3: GUID = GUID {
    data1: 0xEA1AFB91,
    data2: 0x9E28,
    data3: 0x4B86,
    data4: [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF],
};

/// Creates a vivid 16x16 glowing gold badge icon for ITaskbarList3::SetOverlayIcon (works on pinned Windows 11 taskbar icons!)
fn create_overlay_gold_badge() -> HICON {
    const SIZE: i32 = 16;
    let mut pixels = vec![0u32; (SIZE * SIZE) as usize];
    let cx = 7.5f32;
    let cy = 7.5f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            let (a, red, grn, blu) = if r <= 7.5 {
                if r <= 5.4 {
                    // Bright radiant gold core
                    let t = (r / 5.4).clamp(0.0, 1.0);
                    (255u8, 255u8, (235.0 - t * 45.0) as u8, (90.0 - t * 70.0) as u8)
                } else if r <= 6.5 {
                    // Warm dark rim for crisp contrast against light/dark taskbar
                    (255u8, 120u8, 72u8, 10u8)
                } else {
                    // Soft golden outer glow
                    let alpha = ((7.5 - r) * 180.0).clamp(0.0, 180.0) as u8;
                    (alpha, 255u8, 200u8, 40u8)
                }
            } else {
                (0, 0, 0, 0)
            };
            let af = a as f32 / 255.0;
            let pr = (red as f32 * af) as u32;
            let pg = (grn as f32 * af) as u32;
            let pb = (blu as f32 * af) as u32;
            pixels[(y * SIZE + x) as usize] = ((a as u32) << 24) | (pr << 16) | (pg << 8) | pb;
        }
    }

    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = SIZE;
        bi.bmiHeader.biHeight = -SIZE;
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
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());
        let mask = vec![0u8; ((SIZE * SIZE) / 8) as usize];
        let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, mask.as_ptr() as *const _);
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

unsafe fn set_taskbar_overlay(hwnd: HWND, overlay: HICON) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut tbl: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_TASKBAR_LIST,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ITASKBAR_LIST3,
            &mut tbl,
        );
        if hr == 0 && !tbl.is_null() {
            let vtbl = *(tbl as *const *const usize);
            // vtable[3] = HrInit(this) -> HRESULT
            let hr_init: extern "system" fn(*mut std::ffi::c_void) -> i32 =
                std::mem::transmute(*vtbl.add(3));
            let _ = hr_init(tbl);
            // vtable[18] = SetOverlayIcon(this, hwnd, hicon, desc) -> HRESULT
            let set_overlay: extern "system" fn(
                *mut std::ffi::c_void,
                HWND,
                HICON,
                *const u16,
            ) -> i32 = std::mem::transmute(*vtbl.add(18));
            let desc = to_wide("VPN Active");
            let desc_ptr = if overlay.is_null() {
                std::ptr::null()
            } else {
                desc.as_ptr()
            };
            let _ = set_overlay(tbl, hwnd, overlay, desc_ptr);
            // vtable[2] = Release(this) -> u32
            let release: extern "system" fn(*mut std::ffi::c_void) -> u32 =
                std::mem::transmute(*vtbl.add(2));
            let _ = release(tbl);
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Renders a crisp 32x32 ARGB ring HICON: bright glowing gold when ON, dimmed muted gold when OFF.
fn create_ring_icon(glowing: bool) -> HICON {
    const SIZE: i32 = 32;
    let mut pixels = vec![0u32; (SIZE * SIZE) as usize];
    let cx = 15.5f32;
    let cy = 15.5f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();

            let (a, red, grn, blu) = if r <= 15.2 {
                // Dark obsidian circular backdrop
                let mut a = if r > 14.2 { ((15.2 - r) * 255.0).clamp(0.0, 255.0) } else { 255.0 };
                let mut red = 15.0f32;
                let mut grn = 17.0f32;
                let mut blu = 24.0f32;

                // Soft golden halo when connected
                if glowing && r < 14.5 {
                    let g = (1.0 - (r - 9.8).abs() / 6.5).clamp(0.0, 1.0);
                    red += g * 190.0;
                    grn += g * 135.0;
                    blu += g * 15.0;
                }

                // Ring band (r in 7.2..12.8)
                let ring_dist = (r - 10.0).abs();
                if ring_dist < 2.9 {
                    let t = (1.0 - (ring_dist - 1.6).max(0.0) / 1.3).clamp(0.0, 1.0);
                    let (rr, rg, rb) = if glowing {
                        (255.0, 215.0, 48.0) // vivid luminous gold
                    } else {
                        (96.0, 82.0, 46.0) // clearly dimmed gold when OFF
                    };
                    red = red * (1.0 - t) + rr * t;
                    grn = grn * (1.0 - t) + rg * t;
                    blu = blu * (1.0 - t) + rb * t;
                    a = 255.0;
                }

                (a as u8, red.min(255.0) as u8, grn.min(255.0) as u8, blu.min(255.0) as u8)
            } else {
                (0, 0, 0, 0)
            };

            // Premultiplied BGRA for 32-bit DIB
            let af = a as f32 / 255.0;
            let pr = (red as f32 * af) as u32;
            let pg = (grn as f32 * af) as u32;
            let pb = (blu as f32 * af) as u32;
            pixels[(y * SIZE + x) as usize] = ((a as u32) << 24) | (pr << 16) | (pg << 8) | pb;
        }
    }

    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = SIZE;
        bi.bmiHeader.biHeight = -SIZE; // top-down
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
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());

        let mask = vec![0u8; ((SIZE * SIZE) / 8) as usize];
        let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, mask.as_ptr() as *const _);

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
    if ICON_GOLD_ON.load(Ordering::Relaxed) == 0 {
        ICON_GOLD_ON.store(create_ring_icon(true) as isize, Ordering::Relaxed);
    }
    if ICON_GOLD_OFF.load(Ordering::Relaxed) == 0 {
        ICON_GOLD_OFF.store(create_ring_icon(false) as isize, Ordering::Relaxed);
    }
    if ICON_OVERLAY_GOLD.load(Ordering::Relaxed) == 0 {
        ICON_OVERLAY_GOLD.store(create_overlay_gold_badge() as isize, Ordering::Relaxed);
    }
}

/// Updates System Tray icon, Taskbar icon, AND Taskbar Overlay Badge (works even when pinned on Windows 11!).
pub fn update_status_icons(main_hwnd: HWND, connected: bool) {
    ensure_icons();
    let hicon = if connected {
        ICON_GOLD_ON.load(Ordering::Relaxed) as HICON
    } else {
        ICON_GOLD_OFF.load(Ordering::Relaxed) as HICON
    };
    let overlay = if connected {
        ICON_OVERLAY_GOLD.load(Ordering::Relaxed) as HICON
    } else {
        std::ptr::null_mut()
    };
    if hicon.is_null() {
        return;
    }

    unsafe {
        if !main_hwnd.is_null() {
            SetClassLongPtrW(main_hwnd, GCLP_HICON, hicon as isize);
            SetClassLongPtrW(main_hwnd, GCLP_HICONSM, hicon as isize);
            SendMessageW(main_hwnd, WM_SETICON, ICON_BIG as WPARAM, hicon as LPARAM);
            SendMessageW(main_hwnd, WM_SETICON, ICON_SMALL as WPARAM, hicon as LPARAM);
            set_taskbar_overlay(main_hwnd, overlay);
        }

        let tray_hwnd = TRAY_HWND.load(Ordering::Relaxed) as HWND;
        if !tray_hwnd.is_null() {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = tray_hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_TIP;
            nid.hIcon = hicon;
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
            ICON_GOLD_ON.load(Ordering::Relaxed) as HICON
        } else {
            ICON_GOLD_OFF.load(Ordering::Relaxed) as HICON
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
