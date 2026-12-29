#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mihomo;
mod tray;

use gpui::{
    div, img, percentage, point, prelude::*, px, rgb, rgba, size, svg, Animation, AnimationExt,
    AnyElement, App, Application, AssetSource, Bounds, Context, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, Render, Result as GpuiResult, SharedString, Transformation, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
};
use std::borrow::Cow;

const REFRESH_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M21 21v-5h-5"/></svg>"#;
const CHECK_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="m9 12 2 2 4-4"/></svg>"#;
const RING_ON_PNG: &[u8] = include_bytes!("../assets/ring_on.png");
const RING_OFF_PNG: &[u8] = include_bytes!("../assets/ring_off.png");
const RING_LIGHT_ON_PNG: &[u8] = include_bytes!("../assets/ring_light_on.png");
const RING_LIGHT_OFF_PNG: &[u8] = include_bytes!("../assets/ring_light_off.png");
const RING_WIDGET_ON_PNG: &[u8] = include_bytes!("../assets/ring_widget_on.png");
const RING_WIDGET_OFF_PNG: &[u8] = include_bytes!("../assets/ring_widget_off.png");

struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> GpuiResult<Option<Cow<'static, [u8]>>> {
        match path {
            "icons/refresh.svg" => Ok(Some(Cow::Borrowed(REFRESH_SVG))),
            "icons/check.svg" => Ok(Some(Cow::Borrowed(CHECK_SVG))),
            "icons/ring_on.png" => Ok(Some(Cow::Borrowed(RING_ON_PNG))),
            "icons/ring_off.png" => Ok(Some(Cow::Borrowed(RING_OFF_PNG))),
            "icons/ring_light_on.png" => Ok(Some(Cow::Borrowed(RING_LIGHT_ON_PNG))),
            "icons/ring_light_off.png" => Ok(Some(Cow::Borrowed(RING_LIGHT_OFF_PNG))),
            "icons/ring_widget_on.png" => Ok(Some(Cow::Borrowed(RING_WIDGET_ON_PNG))),
            "icons/ring_widget_off.png" => Ok(Some(Cow::Borrowed(RING_WIDGET_OFF_PNG))),
            _ => Ok(None),
        }
    }

    fn list(&self, _path: &str) -> GpuiResult<Vec<SharedString>> {
        Ok(vec![
            "icons/refresh.svg".into(),
            "icons/check.svg".into(),
            "icons/ring_on.png".into(),
            "icons/ring_off.png".into(),
            "icons/ring_light_on.png".into(),
            "icons/ring_light_off.png".into(),
            "icons/ring_widget_on.png".into(),
            "icons/ring_widget_off.png".into(),
        ])
    }
}

/// Extracts a 2-letter ISO country code from Unicode Regional Indicator flag pairs (e.g. 🇳🇱 -> "NL")
/// and returns (Some("NL"), cleaned_name) so Windows doesn't render broken/empty flag glyphs.
fn extract_flag(raw: &str) -> (Option<String>, String) {
    let chars: Vec<char> = raw.chars().collect();
    let mut iso: Option<String> = None;
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
            && i + 1 < chars.len()
            && ('\u{1F1E6}'..='\u{1F1FF}').contains(&chars[i + 1])
        {
            if iso.is_none() {
                let a = (b'A' + (c as u32 - 0x1F1E6) as u8) as char;
                let b = (b'A' + (chars[i + 1] as u32 - 0x1F1E6) as u8) as char;
                iso = Some(format!("{a}{b}"));
            }
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    (iso, out.trim().to_string())
}

/// Renders a crisp 22x15 GPU-drawn country flag for common VPN countries, or a clean ISO badge fallback.
fn render_flag(iso: &str) -> AnyElement {
    let frame = || {
        div()
            .w(px(22.0))
            .h(px(15.0))
            .rounded(px(3.0))
            .overflow_hidden()
            .border_1()
            .border_color(rgba(0xffffff24))
            .flex_shrink_0()
    };

    match iso {
        // 🇳🇱 Netherlands (Red / White / Blue horizontal)
        "NL" => frame()
            .flex()
            .flex_col()
            .child(div().flex_1().bg(rgb(0xae1c28)))
            .child(div().flex_1().bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0x21468b)))
            .into_any_element(),
        // 🇱🇻 Latvia (Maroon / thin White / Maroon)
        "LV" => frame()
            .flex()
            .flex_col()
            .child(div().h(px(5.0)).bg(rgb(0x9e3039)))
            .child(div().h(px(2.0)).bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0x9e3039)))
            .into_any_element(),
        // 🇪🇸 Spain (Red / Yellow / Red)
        "ES" => frame()
            .flex()
            .flex_col()
            .child(div().h(px(3.0)).bg(rgb(0xaa151b)))
            .child(div().flex_1().bg(rgb(0xf1bf00)))
            .child(div().h(px(3.0)).bg(rgb(0xaa151b)))
            .into_any_element(),
        // 🇩🇪 Germany (Black / Red / Gold)
        "DE" => frame()
            .flex()
            .flex_col()
            .child(div().flex_1().bg(rgb(0x111111)))
            .child(div().flex_1().bg(rgb(0xdd0000)))
            .child(div().flex_1().bg(rgb(0xffce00)))
            .into_any_element(),
        // 🇫🇷 France (Blue / White / Red vertical)
        "FR" => frame()
            .flex()
            .flex_row()
            .child(div().flex_1().bg(rgb(0x0055a4)))
            .child(div().flex_1().bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0xef4135)))
            .into_any_element(),
        // 🇮🇹 Italy (Green / White / Red vertical)
        "IT" => frame()
            .flex()
            .flex_row()
            .child(div().flex_1().bg(rgb(0x009246)))
            .child(div().flex_1().bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0xce2b37)))
            .into_any_element(),
        // 🇵🇱 Poland (White / Red)
        "PL" => frame()
            .flex()
            .flex_col()
            .child(div().flex_1().bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0xdc143c)))
            .into_any_element(),
        // 🇸🇬 Singapore (Red / White)
        "SG" => frame()
            .flex()
            .flex_col()
            .child(div().flex_1().bg(rgb(0xef3340)))
            .child(div().flex_1().bg(rgb(0xffffff)))
            .into_any_element(),
        // 🇹🇷 Turkey (Red with white crescent dot)
        "TR" => frame()
            .bg(rgb(0xe30a17))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(9.0))
            .text_color(rgb(0xffffff))
            .font_weight(FontWeight::BOLD)
            .child("☾")
            .into_any_element(),
        // 🇰🇿 Kazakhstan (Sky blue with gold center)
        "KZ" => frame()
            .bg(rgb(0x00afca))
            .flex()
            .items_center()
            .justify_center()
            .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(rgb(0xfec50c)))
            .into_any_element(),
        // 🇫🇮 Finland (White with blue cross)
        "FI" => frame()
            .relative()
            .bg(rgb(0xffffff))
            .child(div().absolute().left(px(5.0)).top(px(0.0)).w(px(3.0)).h_full().bg(rgb(0x003580)))
            .child(div().absolute().left(px(0.0)).top(px(5.0)).w_full().h(px(3.0)).bg(rgb(0x003580)))
            .into_any_element(),
        // 🇸🇪 Sweden (Blue with yellow cross)
        "SE" => frame()
            .relative()
            .bg(rgb(0x006aa7))
            .child(div().absolute().left(px(5.0)).top(px(0.0)).w(px(3.0)).h_full().bg(rgb(0xfecc00)))
            .child(div().absolute().left(px(0.0)).top(px(5.0)).w_full().h(px(3.0)).bg(rgb(0xfecc00)))
            .into_any_element(),
        // 🇺🇦 Ukraine (Blue / Yellow)
        "UA" => frame()
            .flex()
            .flex_col()
            .child(div().flex_1().bg(rgb(0x005bbb)))
            .child(div().flex_1().bg(rgb(0xffd500)))
            .into_any_element(),
        // 🇷🇺 Russia (White / Blue / Red)
        "RU" => frame()
            .flex()
            .flex_col()
            .child(div().flex_1().bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0x0039a6)))
            .child(div().flex_1().bg(rgb(0xd52b1e)))
            .into_any_element(),
        // 🇯🇵 Japan (White with red circle)
        "JP" => frame()
            .bg(rgb(0xffffff))
            .flex()
            .items_center()
            .justify_center()
            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(rgb(0xbc002d)))
            .into_any_element(),
        // 🇺🇸 USA (Red/white stripes + blue canton)
        "US" => frame()
            .relative()
            .flex()
            .flex_col()
            .child(div().flex_1().bg(rgb(0xb22234)))
            .child(div().flex_1().bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0xb22234)))
            .child(div().flex_1().bg(rgb(0xffffff)))
            .child(div().flex_1().bg(rgb(0xb22234)))
            .child(div().absolute().left(px(0.0)).top(px(0.0)).w(px(9.0)).h(px(7.0)).bg(rgb(0x3c3b6e)))
            .into_any_element(),
        // 🇬🇧 UK (Blue with red cross)
        "GB" => frame()
            .relative()
            .bg(rgb(0x012169))
            .child(div().absolute().left(px(8.0)).top(px(0.0)).w(px(3.0)).h_full().bg(rgb(0xc8102e)))
            .child(div().absolute().left(px(0.0)).top(px(5.0)).w_full().h(px(3.0)).bg(rgb(0xc8102e)))
            .into_any_element(),
        // Fallback: crisp colored ISO code badge
        other => frame()
            .bg(rgba(0x6366f144))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(8.5))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0xe2e8f0))
            .child(SharedString::from(other.to_string()))
            .into_any_element(),
    }
}
use mihomo::{
    activate_profile, delete_profile, fetch_proxies, format_speed, import_profile_from_file,
    import_profile_from_url, is_proxy_enabled, is_tun_enabled, list_profiles, load_settings,
    open_config_folder, pick_yaml_file_dialog, read_active_profile_name, save_settings,
    select_proxy, set_proxy_enabled, set_tun_enabled, spawn_traffic_stream, test_delay,
    AppSettings, ProfileEntry, ServerRow, TrafficStats,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tray::{
    init_dynamic_taskbar_app_id, remove_tray_icon, spawn_tray, update_status_icons, TrayCommand,
};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetAncestor, GetCursorPos, GetWindowLongW, GetWindowRect,
    SetForegroundWindow, SetWindowLongW, SetWindowPos, ShowWindow, WindowFromPoint, GA_ROOT,
    GWL_STYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_RESTORE, SW_SHOW, WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_POPUP, WS_THICKFRAME,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectionMode {
    Proxy,
    Tun,
}

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn capture_main_hwnd_cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w > 300 && h > 400 {
            MAIN_HWND.store(hwnd as isize, Ordering::Relaxed);
        }
    }
    1
}

fn capture_main_hwnd() {
    unsafe {
        let tid = GetCurrentThreadId();
        EnumThreadWindows(tid, Some(capture_main_hwnd_cb), 0);
    }
}

fn apply_main_window_chrome(dark: bool) {
    let raw = MAIN_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    let hwnd = raw as HWND;
    let use_dark: u32 = if dark { 1 } else { 0 };
    // COLORREF is 0x00BBGGRR: #0b0b0e -> 0x000e0b0b, #f6f4ee -> 0x00eef4f6
    let caption_color: u32 = if dark { 0x000e0b0b } else { 0x00eef4f6 };
    let text_color: u32 = if dark { 0x00e6eff3 } else { 0x0017191a };
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            20, // DWMWA_USE_IMMERSIVE_DARK_MODE
            &use_dark as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            35, // DWMWA_CAPTION_COLOR
            &caption_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            36, // DWMWA_TEXT_COLOR
            &text_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn hide_main_window() {
    let raw = MAIN_HWND.load(Ordering::Relaxed);
    if raw != 0 {
        unsafe {
            ShowWindow(raw as HWND, SW_HIDE);
        }
    }
}

fn show_main_window() {
    let raw = MAIN_HWND.load(Ordering::Relaxed);
    if raw != 0 {
        unsafe {
            let hwnd = raw as HWND;
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

unsafe extern "system" fn strip_widget_border_cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w > 0 && w <= 220 && h > 0 && h <= 240 {
            let color_none: u32 = 0xFFFFFFFE;
            let corner_none: u32 = 1;
            unsafe {
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                let clean_style =
                    (style & !(WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME)) | WS_POPUP;
                SetWindowLongW(hwnd, GWL_STYLE, clean_style as i32);

                DwmSetWindowAttribute(
                    hwnd,
                    34,
                    &color_none as *const u32 as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
                DwmSetWindowAttribute(
                    hwnd,
                    33,
                    &corner_none as *const u32 as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );

                let mut r2 = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                if GetWindowRect(hwnd, &mut r2) != 0 {
                    let rw = r2.right - r2.left;
                    let rh = r2.bottom - r2.top;
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
                    let diam = (44.0 * scale).round() as i32;
                    let rgn = CreateRoundRectRgn(0, 0, rw + 1, rh + 1, diam, diam);
                    if !rgn.is_null() {
                        SetWindowRgn(hwnd, rgn, 1);
                    }
                }
            }
        }
    }
    1
}

fn strip_widget_dwm_border() {
    unsafe {
        let tid = GetCurrentThreadId();
        EnumThreadWindows(tid, Some(strip_widget_border_cb), 0);
    }
}

struct SharedState {
    tun_on: AtomicBool,
    proxy_on: AtomicBool,
    connect_pending: AtomicBool,
    widget_visible: AtomicBool,
    delays_dirty: AtomicBool,
    preferred_mode: Mutex<ConnectionMode>,
    settings: Mutex<AppSettings>,
    delays: Mutex<HashMap<String, i32>>,
    testing_all: Mutex<bool>,
    traffic: Arc<TrafficStats>,
}

impl SharedState {
    fn is_connected(&self) -> bool {
        self.tun_on.load(Ordering::Relaxed) || self.proxy_on.load(Ordering::Relaxed)
    }

    fn mode(&self) -> ConnectionMode {
        *self.preferred_mode.lock().unwrap()
    }

    fn set_mode_pref(&self, m: ConnectionMode) {
        *self.preferred_mode.lock().unwrap() = m;
        let mut s = self.settings.lock().unwrap();
        s.preferred_mode = match m {
            ConnectionMode::Tun => "tun".to_string(),
            ConnectionMode::Proxy => "proxy".to_string(),
        };
        save_settings(&s);
    }

    fn persist_settings(&self, f: impl FnOnce(&mut AppSettings)) {
        let mut s = self.settings.lock().unwrap();
        f(&mut s);
        save_settings(&s);
    }
}

struct DragState {
    active: bool,
    moved: bool,
    on_power: bool,
    hwnd: HWND,
    start_cursor: (i32, i32),
    start_win: (i32, i32),
}

struct FloatingWidgetView {
    shared: Arc<SharedState>,
    drag: DragState,
    last_visual_on: bool,
    ring_anim_id: usize,
}

impl FloatingWidgetView {
    fn new(shared: Arc<SharedState>) -> Self {
        let initial_on = shared.is_connected();
        Self {
            shared,
            drag: DragState {
                active: false,
                moved: false,
                on_power: false,
                hwnd: std::ptr::null_mut(),
                start_cursor: (0, 0),
                start_win: (0, 0),
            },
            last_visual_on: initial_on,
            ring_anim_id: 0,
        }
    }

    fn begin_drag(&mut self, on_power: bool) {
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) != 0 {
                let raw_hwnd = WindowFromPoint(pt);
                let hwnd = if !raw_hwnd.is_null() {
                    let root = GetAncestor(raw_hwnd, GA_ROOT);
                    if !root.is_null() { root } else { raw_hwnd }
                } else {
                    std::ptr::null_mut()
                };
                if !hwnd.is_null() {
                    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    if GetWindowRect(hwnd, &mut rect) != 0 {
                        self.drag = DragState {
                            active: true,
                            moved: false,
                            on_power,
                            hwnd,
                            start_cursor: (pt.x, pt.y),
                            start_win: (rect.left, rect.top),
                        };
                        return;
                    }
                }
            }
        }
        self.drag.active = false;
    }

    fn update_drag(&mut self) {
        if !self.drag.active || self.drag.hwnd.is_null() {
            return;
        }
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) != 0 {
                let dx = pt.x - self.drag.start_cursor.0;
                let dy = pt.y - self.drag.start_cursor.1;
                if !self.drag.moved && (dx.abs() > 4 || dy.abs() > 4) {
                    self.drag.moved = true;
                }
                if self.drag.moved {
                    SetWindowPos(
                        self.drag.hwnd,
                        HWND_TOPMOST,
                        self.drag.start_win.0 + dx,
                        self.drag.start_win.1 + dy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        let was_active = self.drag.active;
        let was_moved = self.drag.moved;
        let was_power = self.drag.on_power;
        let hwnd = self.drag.hwnd;
        self.drag.active = false;
        self.drag.moved = false;

        if was_moved && !hwnd.is_null() {
            unsafe {
                let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                if GetWindowRect(hwnd, &mut rect) != 0 {
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
                    let lx = (rect.left as f32 / scale).round() as i32;
                    let ly = (rect.top as f32 / scale).round() as i32;
                    self.shared.persist_settings(|s| {
                        s.widget_x = Some(lx);
                        s.widget_y = Some(ly);
                    });
                }
            }
        } else if was_active && !was_moved && was_power {
            self.toggle_vpn(cx);
        }
    }

    fn toggle_vpn(&mut self, cx: &mut Context<Self>) {
        if self.shared.connect_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = self.shared.clone();
        let shared_ui = self.shared.clone();
        let disconnect = shared.is_connected();
        let mode = shared.mode();
        cx.refresh_windows();

        cx.spawn(async move |_this, cx| {
            cx.background_executor()
                .spawn(async move {
                    if disconnect {
                        set_tun_enabled(false);
                        set_proxy_enabled(false);
                    } else {
                        match mode {
                            ConnectionMode::Tun => {
                                set_proxy_enabled(false);
                                set_tun_enabled(true);
                            }
                            ConnectionMode::Proxy => {
                                set_tun_enabled(false);
                                set_proxy_enabled(true);
                            }
                        }
                    }
                    shared.tun_on.store(is_tun_enabled(), Ordering::Relaxed);
                    shared.proxy_on.store(is_proxy_enabled(), Ordering::Relaxed);
                    shared.connect_pending.store(false, Ordering::SeqCst);
                    update_status_icons(
                        MAIN_HWND.load(Ordering::Relaxed) as HWND,
                        shared.is_connected(),
                    );
                })
                .await;

            let _ = cx.update(|cx| {
                capture_main_hwnd();
                update_status_icons(
                    MAIN_HWND.load(Ordering::Relaxed) as HWND,
                    shared_ui.is_connected(),
                );
                cx.refresh_windows();
            });
        })
        .detach();
    }
}

impl Render for FloatingWidgetView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tun_on = self.shared.tun_on.load(Ordering::Relaxed);
        let proxy_on = self.shared.proxy_on.load(Ordering::Relaxed);
        let connected = tun_on || proxy_on;
        let pending = self.shared.connect_pending.load(Ordering::Relaxed);
        let visual_on = if pending { !connected } else { connected };
        if visual_on != self.last_visual_on {
            self.last_visual_on = visual_on;
            self.ring_anim_id = self.ring_anim_id.wrapping_add(1).max(1);
        }
        let anim_id = self.ring_anim_id;

        let gold_muted = rgb(0xb89c58);
        let text_secondary = rgb(0x8a8780);
        let mode = self.shared.mode();
        let status_label = if visual_on {
            if tun_on || (!connected && mode == ConnectionMode::Tun) {
                "TUN ON"
            } else {
                "PROXY ON"
            }
        } else {
            "VPN OFF"
        };

        let on_overlay = div()
            .absolute()
            .inset_0()
            .child(img("icons/ring_widget_on.png").w(px(68.0)).h(px(68.0)));
        let on_layer: AnyElement = if anim_id == 0 {
            on_overlay
                .opacity(if visual_on { 1.0 } else { 0.0 })
                .into_any_element()
        } else {
            on_overlay
                .with_animation(
                    ("widget-ring-fade", anim_id),
                    Animation::new(Duration::from_millis(180)),
                    move |el, delta| {
                        let eased = if delta < 0.5 {
                            4.0 * delta * delta * delta
                        } else {
                            1.0 - (-2.0 * delta + 2.0).powi(3) / 2.0
                        };
                        let op = if visual_on { eased } else { 1.0 - eased };
                        el.opacity(op)
                    },
                )
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("widget-card")
                    .relative()
                    .size_full()
                    .rounded(px(22.0))
                    .bg(rgb(0x0b0b0e))
                    .border_1()
                    .border_color(if visual_on {
                        rgba(0xf5c84c26)
                    } else {
                        rgba(0xffffff12)
                    })
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(2.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _, _, _| view.begin_drag(false)),
                    )
                    .on_mouse_move(cx.listener(|view, _, _, _| view.update_drag()))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|view, _, _, cx| view.end_drag(cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|view, _, _, cx| view.end_drag(cx)),
                    )
                    .child(
                        div()
                            .id("widget-hide")
                            .absolute()
                            .top(px(4.0))
                            .right(px(5.0))
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded_full()
                            .bg(rgba(0xffffff12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(9.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(text_secondary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|view, _, window, cx| {
                                    cx.stop_propagation();
                                    view.shared.widget_visible.store(false, Ordering::Relaxed);
                                    view.shared.persist_settings(|s| s.widget_visible = false);
                                    window.remove_window();
                                    cx.refresh_windows();
                                }),
                            )
                            .child("—"),
                    )
                    .child(
                        div()
                            .id("widget-power")
                            .relative()
                            .mt(px(7.0))
                            .w(px(68.0))
                            .h(px(68.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|view, _, _, cx| {
                                    cx.stop_propagation();
                                    view.begin_drag(true);
                                }),
                            )
                            .child(img("icons/ring_widget_off.png").w(px(68.0)).h(px(68.0)))
                            .child(on_layer),
                    )
                    .child(
                        div()
                            .pb(px(3.0))
                            .text_size(px(9.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if visual_on { gold_muted } else { text_secondary })
                            .child(status_label),
                    ),
            )
    }
}

fn open_floating_widget(
    shared: Arc<SharedState>,
    cx: &mut App,
) -> Option<WindowHandle<FloatingWidgetView>> {
    let saved_pos = {
        let s = shared.settings.lock().unwrap();
        s.widget_x.zip(s.widget_y)
    };

    let origin = if let Some((x, y)) = saved_pos {
        point(px(x as f32), px(y as f32))
    } else {
        cx.primary_display()
            .map(|d| {
                let b = d.bounds();
                point(b.origin.x + b.size.width - px(114.0), b.origin.y + px(38.0))
            })
            .unwrap_or_else(|| point(px(1780.0), px(38.0)))
    };

    let bounds = Bounds {
        origin,
        size: size(px(88.0), px(102.0)),
    };

    shared.widget_visible.store(true, Ordering::Relaxed);
    let handle = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                window_background: WindowBackgroundAppearance::Transparent,
                kind: WindowKind::PopUp,
                is_resizable: false,
                is_minimizable: false,
                focus: false,
                ..Default::default()
            },
            |_, cx| cx.new(|_| FloatingWidgetView::new(shared)),
        )
        .ok();
    strip_widget_dwm_border();
    handle
}

struct LordOfTheTrafficApp {
    is_dark: bool,
    profile_name: String,
    profiles: Vec<ProfileEntry>,
    configs_open: bool,
    config_notice: Option<String>,
    group_name: String,
    current_server: String,
    last_visual_on: bool,
    ring_anim_id: usize,
    servers: Vec<ServerRow>,
    search_query: String,
    search_focus: FocusHandle,
    shared: Arc<SharedState>,
    widget_handle: Option<WindowHandle<FloatingWidgetView>>,
    auto_best: bool,
}

impl LordOfTheTrafficApp {
    fn new(
        shared: Arc<SharedState>,
        widget_handle: Option<WindowHandle<FloatingWidgetView>>,
        tray_rx: mpsc::Receiver<TrayCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_settings = shared.settings.lock().unwrap().clone();
        let snapshot = fetch_proxies().unwrap_or_default();
        {
            let mut map = shared.delays.lock().unwrap();
            for s in &snapshot.servers {
                if s.delay > 0 {
                    map.insert(s.name.clone(), s.delay);
                }
            }
        }

        // Hide to tray instead of quitting when clicking X on main window
        window.on_window_should_close(cx, |_window, _cx| {
            capture_main_hwnd();
            hide_main_window();
            false
        });

        let search_focus = cx.focus_handle();

        // Low-overhead background loop: handles tray commands + zero-CPU idle refresh
        let poll_shared = shared.clone();
        cx.spawn(async move |this, cx| {
            let mut ticks: u32 = 0;
            let mut last_tun = poll_shared.tun_on.load(Ordering::Relaxed);
            let mut last_proxy = poll_shared.proxy_on.load(Ordering::Relaxed);
            let mut last_down: u64 = 0;
            let mut last_up: u64 = 0;
            let mut last_testing = false;

            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                ticks = ticks.wrapping_add(1);

                // Drain tray commands immediately
                while let Ok(cmd) = tray_rx.try_recv() {
                    match cmd {
                        TrayCommand::ShowMain => show_main_window(),
                        TrayCommand::ToggleWidget => {
                            let _ = this.update(cx, |app, cx| app.toggle_widget(cx));
                        }
                        TrayCommand::ToggleVpn => {
                            let _ = this.update(cx, |app, cx| app.toggle_connection(cx));
                        }
                        TrayCommand::ExitApp => {
                            remove_tray_icon();
                            let _ = cx.update(|cx| cx.quit());
                            return;
                        }
                    }
                }

                // Every 500ms check state/traffic; repaint ONLY when something actually changed
                if ticks % 2 == 0 {
                    let tun = is_tun_enabled();
                    let proxy = is_proxy_enabled();
                    let down = poll_shared.traffic.down.load(Ordering::Relaxed);
                    let up = poll_shared.traffic.up.load(Ordering::Relaxed);
                    let testing = *poll_shared.testing_all.lock().unwrap();
                    let delays_dirty = poll_shared.delays_dirty.swap(false, Ordering::Relaxed);

                    let maybe_snap = if ticks % 12 == 0 {
                        fetch_proxies()
                    } else {
                        None
                    };

                    let state_changed = tun != last_tun || proxy != last_proxy;
                    let traffic_changed = (tun || proxy) && (down != last_down || up != last_up);
                    let testing_changed = testing != last_testing || delays_dirty;

                    last_tun = tun;
                    last_proxy = proxy;
                    last_down = down;
                    last_up = up;
                    last_testing = testing;

                    if state_changed {
                        poll_shared.tun_on.store(tun, Ordering::Relaxed);
                        poll_shared.proxy_on.store(proxy, Ordering::Relaxed);
                        update_status_icons(
                            MAIN_HWND.load(Ordering::Relaxed) as HWND,
                            tun || proxy,
                        );
                        if tun && !proxy {
                            poll_shared.set_mode_pref(ConnectionMode::Tun);
                        } else if proxy && !tun {
                            poll_shared.set_mode_pref(ConnectionMode::Proxy);
                        }
                    }

                    if state_changed || traffic_changed || testing_changed || maybe_snap.is_some() {
                        let ok = this.update(cx, |app, cx| {
                            if state_changed {
                                capture_main_hwnd();
                                update_status_icons(
                                    MAIN_HWND.load(Ordering::Relaxed) as HWND,
                                    app.shared.is_connected(),
                                );
                            }
                            let mut snap_changed = false;
                            if let Some(snap) = maybe_snap {
                                if !snap.group_name.is_empty()
                                    && (snap.current_server != app.current_server
                                        || snap.servers.len() != app.servers.len())
                                {
                                    app.group_name = snap.group_name;
                                    app.current_server = snap.current_server;
                                    if !snap.servers.is_empty() {
                                        app.servers = snap.servers;
                                    }
                                    snap_changed = true;
                                }
                            }
                            if state_changed || traffic_changed || testing_changed || snap_changed {
                                cx.refresh_windows();
                            }
                        });
                        if ok.is_err() {
                            break;
                        }
                    }
                }
            }
        })
        .detach();

        let initial_visual_on = shared.is_connected();
        Self {
            is_dark: initial_settings.is_dark,
            profile_name: read_active_profile_name(),
            profiles: list_profiles(),
            configs_open: false,
            config_notice: None,
            group_name: snapshot.group_name,
            current_server: snapshot.current_server,
            last_visual_on: initial_visual_on,
            ring_anim_id: 0,
            servers: snapshot.servers,
            search_query: String::new(),
            search_focus,
            shared,
            widget_handle,
            auto_best: initial_settings.auto_best,
        }
    }

    fn toggle_widget(&mut self, cx: &mut Context<Self>) {
        let visible = self.shared.widget_visible.load(Ordering::Relaxed);
        if visible {
            if let Some(handle) = self.widget_handle.take() {
                let _ = handle.update(cx, |_, window, _| {
                    window.remove_window();
                });
            }
            self.shared.widget_visible.store(false, Ordering::Relaxed);
            self.shared.persist_settings(|s| s.widget_visible = false);
        } else {
            self.widget_handle = open_floating_widget(self.shared.clone(), cx);
            self.shared.persist_settings(|s| s.widget_visible = true);
        }
        cx.notify();
    }

    fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        if self.shared.connect_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        cx.refresh_windows();

        let shared = self.shared.clone();
        let disconnect = shared.is_connected();
        let mode = shared.mode();
        let auto_best = self.auto_best;
        let group = self.group_name.clone();
        let servers: Vec<String> = self.servers.iter().map(|s| s.name.clone()).collect();

        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    let mut best_server: Option<String> = None;
                    if disconnect {
                        set_tun_enabled(false);
                        set_proxy_enabled(false);
                    } else {
                        if auto_best && !group.is_empty() && !servers.is_empty() {
                            let cached = shared.delays.lock().unwrap().clone();
                            let mut best: Option<(String, i32)> = None;
                            for name in &servers {
                                if let Some(&d) = cached.get(name) {
                                    if d > 0 && best.as_ref().map(|b| d < b.1).unwrap_or(true) {
                                        best = Some((name.clone(), d));
                                    }
                                }
                            }
                            if let Some((bname, _)) = best {
                                select_proxy(&group, &bname);
                                best_server = Some(bname);
                            }
                        }
                        match mode {
                            ConnectionMode::Tun => {
                                set_proxy_enabled(false);
                                set_tun_enabled(true);
                            }
                            ConnectionMode::Proxy => {
                                set_tun_enabled(false);
                                set_proxy_enabled(true);
                            }
                        }
                    }
                    shared.tun_on.store(is_tun_enabled(), Ordering::Relaxed);
                    shared.proxy_on.store(is_proxy_enabled(), Ordering::Relaxed);
                    shared.connect_pending.store(false, Ordering::SeqCst);
                    update_status_icons(
                        MAIN_HWND.load(Ordering::Relaxed) as HWND,
                        shared.is_connected(),
                    );
                    best_server
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                if let Some(name) = picked {
                    app.current_server = name;
                }
                capture_main_hwnd();
                update_status_icons(
                    MAIN_HWND.load(Ordering::Relaxed) as HWND,
                    app.shared.is_connected(),
                );
                cx.refresh_windows();
            });
        })
        .detach();
    }

    fn set_mode(&mut self, mode: ConnectionMode, cx: &mut Context<Self>) {
        self.shared.set_mode_pref(mode);
        if self.shared.is_connected() {
            let shared = self.shared.clone();
            let shared_ui = self.shared.clone();
            cx.spawn(async move |_this, cx| {
                cx.background_executor()
                    .spawn(async move {
                        match mode {
                            ConnectionMode::Tun => {
                                set_proxy_enabled(false);
                                set_tun_enabled(true);
                            }
                            ConnectionMode::Proxy => {
                                set_tun_enabled(false);
                                set_proxy_enabled(true);
                            }
                        }
                        shared.tun_on.store(is_tun_enabled(), Ordering::Relaxed);
                        shared.proxy_on.store(is_proxy_enabled(), Ordering::Relaxed);
                    })
                    .await;
                let _ = cx.update(|cx| {
                capture_main_hwnd();
                update_status_icons(
                    MAIN_HWND.load(Ordering::Relaxed) as HWND,
                    shared_ui.is_connected(),
                );
                cx.refresh_windows();
            });
            })
            .detach();
        }
        cx.refresh_windows();
    }

    fn select_server(&mut self, server_name: String, cx: &mut Context<Self>) {
        let group = self.group_name.clone();
        if group.is_empty() {
            return;
        }
        self.current_server = server_name.clone();
        cx.notify();

        std::thread::spawn(move || {
            select_proxy(&group, &server_name);
        });
    }

    fn test_single_delay(&mut self, server_name: String, cx: &mut Context<Self>) {
        let shared = self.shared.clone();
        {
            shared.delays.lock().unwrap().insert(server_name.clone(), -2);
        }
        cx.notify();

        std::thread::spawn(move || {
            let ms = test_delay(&server_name);
            shared.delays.lock().unwrap().insert(server_name, ms);
            shared.delays_dirty.store(true, Ordering::Relaxed);
        });
    }

    fn test_all_delays(&mut self, cx: &mut Context<Self>) {
        {
            let mut flag = self.shared.testing_all.lock().unwrap();
            if *flag {
                return;
            }
            *flag = true;
        }
        let servers: Vec<String> = self.servers.iter().map(|s| s.name.clone()).collect();
        let shared = self.shared.clone();
        {
            let mut map = shared.delays.lock().unwrap();
            for s in &servers {
                map.insert(s.clone(), -2);
            }
        }
        cx.notify();

        std::thread::spawn(move || {
            let mut handles = Vec::new();
            for chunk in servers.chunks(6) {
                let batch = chunk.to_vec();
                let s = shared.clone();
                handles.push(std::thread::spawn(move || {
                    for name in batch {
                        let ms = test_delay(&name);
                        s.delays.lock().unwrap().insert(name, ms);
                        s.delays_dirty.store(true, Ordering::Relaxed);
                    }
                }));
            }
            for h in handles {
                let _ = h.join();
            }
            *shared.testing_all.lock().unwrap() = false;
            shared.delays_dirty.store(true, Ordering::Relaxed);
        });
    }

    fn remove_profile(&mut self, profile: ProfileEntry, cx: &mut Context<Self>) {
        match delete_profile(&profile.uid, &profile.file) {
            Ok(cleared_core) => {
                self.profiles = list_profiles();
                self.profile_name = read_active_profile_name();
                if cleared_core || self.profiles.is_empty() {
                    self.servers.clear();
                    self.current_server.clear();
                    self.group_name.clear();
                    self.shared.delays.lock().unwrap().clear();
                    if self.shared.is_connected() {
                        set_tun_enabled(false);
                        set_proxy_enabled(false);
                        self.shared.tun_on.store(false, Ordering::Relaxed);
                        self.shared.proxy_on.store(false, Ordering::Relaxed);
                        update_status_icons(MAIN_HWND.load(Ordering::Relaxed) as HWND, false);
                    }
                }
                self.config_notice = Some(format!("Удалён конфиг: {}", profile.name));
            }
            Err(e) => {
                self.config_notice = Some(e);
            }
        }
        cx.refresh_windows();
    }

    fn switch_profile(&mut self, profile: ProfileEntry, cx: &mut Context<Self>) {
        self.config_notice = Some("Применяю конфиг...".to_string());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    activate_profile(&profile)?;
                    std::thread::sleep(Duration::from_millis(350));
                    Ok::<_, String>((profile.name, fetch_proxies()))
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok((name, snap)) => {
                        app.profile_name = name;
                        app.profiles = list_profiles();
                        if let Some(s) = snap {
                            app.group_name = s.group_name;
                            app.current_server = s.current_server;
                            app.servers = s.servers;
                        }
                        app.config_notice = Some("Конфиг активирован".to_string());
                    }
                    Err(e) => app.config_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn import_from_clipboard(&mut self, cx: &mut Context<Self>) {
        let clip_text = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        self.config_notice = Some("Скачиваю подписку...".to_string());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let entry = import_profile_from_url(&clip_text)?;
                    std::thread::sleep(Duration::from_millis(350));
                    Ok::<_, String>((entry.name, fetch_proxies()))
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok((name, snap)) => {
                        app.profile_name = name;
                        app.profiles = list_profiles();
                        if let Some(s) = snap {
                            app.group_name = s.group_name;
                            app.current_server = s.current_server;
                            app.servers = s.servers;
                        }
                        app.config_notice = Some("Подписка импортирована!".to_string());
                    }
                    Err(e) => app.config_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn import_from_file(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let Some(path) = pick_yaml_file_dialog() else {
                        return Ok(None);
                    };
                    let entry = import_profile_from_file(&path)?;
                    std::thread::sleep(Duration::from_millis(350));
                    Ok::<_, String>(Some((entry.name, fetch_proxies())))
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Some((name, snap))) => {
                        app.profile_name = name;
                        app.profiles = list_profiles();
                        if let Some(s) = snap {
                            app.group_name = s.group_name;
                            app.current_server = s.current_server;
                            app.servers = s.servers;
                        }
                        app.config_notice = Some("YAML-файл импортирован!".to_string());
                    }
                    Ok(None) => {}
                    Err(e) => app.config_notice = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn handle_search_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if key == "backspace" {
            self.search_query.pop();
            cx.notify();
        } else if key == "escape" {
            self.search_query.clear();
            cx.notify();
        } else if let Some(ref ch) = ev.keystroke.key_char {
            if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt && !ch.is_empty() {
                if ch.chars().all(|c| !c.is_control()) {
                    self.search_query.push_str(ch);
                    cx.notify();
                }
            }
        }
    }

    fn filtered_sorted_servers(&self) -> Vec<(ServerRow, i32)> {
        let map = self.shared.delays.lock().unwrap();
        let q = self.search_query.trim().to_lowercase();
        let mut list: Vec<(ServerRow, i32)> = self
            .servers
            .iter()
            .filter(|s| {
                q.is_empty()
                    || s.name.to_lowercase().contains(&q)
                    || s.kind.to_lowercase().contains(&q)
            })
            .map(|s| {
                let d = map.get(&s.name).copied().unwrap_or(s.delay);
                (s.clone(), d)
            })
            .collect();
        list.sort_by_key(|(s, d)| {
            let is_current = if s.name == self.current_server { 0u8 } else { 1u8 };
            let rank = if *d > 0 && *d < 100_000 {
                (0u8, *d)
            } else if *d < 0 {
                (1u8, 0)
            } else {
                (2u8, 0)
            };
            (is_current, rank)
        });
        list
    }
}

impl Render for LordOfTheTrafficApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.is_dark;
        let connected = self.shared.is_connected();
        let pending = self.shared.connect_pending.load(Ordering::Relaxed);
        let visual_on = if pending { !connected } else { connected };
        if visual_on != self.last_visual_on {
            self.last_visual_on = visual_on;
            self.ring_anim_id = self.ring_anim_id.wrapping_add(1).max(1);
        }
        let anim_id = self.ring_anim_id;
        let preferred_mode = self.shared.mode();
        let widget_on = self.shared.widget_visible.load(Ordering::Relaxed);
        let search_focused = self.search_focus.is_focused(window);

        // Mordor / One Ring (dark) & Minas Tirith / Marble & Gold (light)
        let bg_color = if dark { rgb(0x0b0b0e) } else { rgb(0xf6f4ee) };
        let card_bg = if dark { rgb(0x131317) } else { rgb(0xffffff) };
        let card_elevated = if dark { rgb(0x232329) } else { rgb(0xffffff) };
        let seg_track_bg = if dark { rgb(0x131317) } else { rgb(0xe6e1d4) };
        let card_border = if dark { rgba(0xffffff12) } else { rgba(0x1a191714) };
        let divider_color = if dark { rgba(0xffffff0c) } else { rgba(0x1a191710) };
        let text_primary = if dark { rgb(0xf2efe9) } else { rgb(0x1f1d1a) };
        let text_secondary = if dark { rgb(0x8a8780) } else { rgb(0x756f63) };
        let gold = if dark { rgb(0xf5c84c) } else { rgb(0xb8861e) };
        let gold_muted = if dark { rgb(0xb89c58) } else { rgb(0x9a7524) };
        let gold_soft_bg = if dark { rgba(0xf5c84c18) } else { rgba(0xc9972c18) };
        let gold_soft_border = if dark { rgba(0xf5c84c55) } else { rgba(0xb8861e55) };

        let down_bps = self.shared.traffic.down.load(Ordering::Relaxed);
        let up_bps = self.shared.traffic.up.load(Ordering::Relaxed);
        let testing_all = *self.shared.testing_all.lock().unwrap();
        let servers = self.filtered_sorted_servers();

        // Header — ultra-clean minimal bar with hairline divider
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(20.0))
            .pt(px(12.0))
            .pb(px(12.0))
            .border_b_1()
            .border_color(divider_color)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(text_primary)
                            .child("Lord of the traffic"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("configs-toggle")
                            .px(px(10.0))
                            .h(px(28.0))
                            .rounded(px(8.0))
                            .bg(if self.configs_open {
                                card_elevated
                            } else {
                                rgba(0x00000000)
                            })
                            .border_1()
                            .border_color(if self.configs_open {
                                card_border
                            } else {
                                rgba(0x00000000)
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(if self.configs_open {
                                text_primary
                            } else {
                                text_secondary
                            })
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.configs_open = !app.configs_open;
                                    if app.configs_open {
                                        app.profiles = list_profiles();
                                        app.config_notice = None;
                                    }
                                    cx.notify();
                                }),
                            )
                            .child("Конфиги"),
                    )
                    .child(
                        div()
                            .id("widget-toggle")
                            .px(px(10.0))
                            .h(px(28.0))
                            .rounded(px(8.0))
                            .bg(if widget_on {
                                card_elevated
                            } else {
                                rgba(0x00000000)
                            })
                            .border_1()
                            .border_color(if widget_on {
                                card_border
                            } else {
                                rgba(0x00000000)
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(if widget_on { text_primary } else { text_secondary })
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| app.toggle_widget(cx)),
                            )
                            .child("Виджет"),
                    )
                    .child(
                        div()
                            .id("theme-toggle")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(text_secondary)
                            .text_size(px(14.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.is_dark = !app.is_dark;
                                    let d = app.is_dark;
                                    apply_main_window_chrome(d);
                                    app.shared.persist_settings(|s| s.is_dark = d);
                                    cx.notify();
                                }),
                            )
                            .child(if dark { "☀" } else { "☾" }),
                    ),
            );

        // Configs Drawer (when open)
        if self.configs_open {
            let mut panel = div()
                .flex_1()
                .flex()
                .flex_col()
                .px(px(20.0))
                .pb(px(16.0))
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("import-clip")
                                .flex_1()
                                .py(px(9.0))
                                .rounded(px(10.0))
                                .bg(gold_soft_bg)
                                .border_1()
                                .border_color(gold_soft_border)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(gold)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| app.import_from_clipboard(cx)),
                                )
                                .child("📋 Из буфера (URL)"),
                        )
                        .child(
                            div()
                                .id("import-file")
                                .px(px(12.0))
                                .py(px(9.0))
                                .rounded(px(10.0))
                                .bg(card_bg)
                                .border_1()
                                .border_color(card_border)
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(text_primary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| app.import_from_file(cx)),
                                )
                                .child("Файл .yaml"),
                        )
                        .child(
                            div()
                                .id("open-dir")
                                .px(px(10.0))
                                .py(px(9.0))
                                .rounded(px(10.0))
                                .bg(card_bg)
                                .border_1()
                                .border_color(card_border)
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(text_secondary)
                                .on_mouse_down(MouseButton::Left, |_, _, _| open_config_folder())
                                .child("📁"),
                        ),
                );

            if let Some(ref msg) = self.config_notice {
                panel = panel.child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(10.0))
                        .bg(gold_soft_bg)
                        .text_size(px(12.0))
                        .text_color(text_primary)
                        .child(SharedString::from(msg.clone())),
                );
            }

            let mut plist = div()
                .id("profiles-list")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(6.0));

            for (idx, p) in self.profiles.clone().into_iter().enumerate() {
                let active = p.is_current;
                let p_clone = p.clone();
                let p_del = p.clone();
                plist = plist.child(
                    div()
                        .id(("prof", idx))
                        .px(px(14.0))
                        .py(px(11.0))
                        .rounded(px(12.0))
                        .bg(if active { gold_soft_bg } else { card_bg })
                        .border_1()
                        .border_color(if active { gold_soft_border } else { card_border })
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |app, _, _, cx| {
                                app.switch_profile(p_clone.clone(), cx);
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(if active { gold } else { text_primary })
                                        .child(SharedString::from(p.name)),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(text_secondary)
                                        .child(SharedString::from(p.file)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(if active { gold } else { text_secondary })
                                        .child(if active { "Активен" } else { "Выбрать" }),
                                )
                                .child(
                                    div()
                                        .id(("prof-del", idx))
                                        .w(px(24.0))
                                        .h(px(24.0))
                                        .rounded(px(7.0))
                                        .bg(rgba(0xef444420))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0xef4444))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |app, _, _, cx| {
                                                cx.stop_propagation();
                                                app.remove_profile(p_del.clone(), cx);
                                            }),
                                        )
                                        .child("×"),
                                ),
                        ),
                );
            }

            return div()
                .flex()
                .flex_col()
                .size_full()
                .bg(bg_color)
                .child(header)
                .child(panel.child(plist));
        }

        // Hero Connect Section — Solar Eclipse #6 (dark) / Minas Tirith #1 (light) with smooth 180ms crossfade
        let ring_off_path = if dark {
            "icons/ring_off.png"
        } else {
            "icons/ring_light_off.png"
        };
        let ring_on_path = if dark {
            "icons/ring_on.png"
        } else {
            "icons/ring_light_on.png"
        };
        let on_overlay = div()
            .absolute()
            .inset_0()
            .child(img(ring_on_path).w(px(184.0)).h(px(184.0)));
        let on_layer: AnyElement = if anim_id == 0 {
            on_overlay
                .opacity(if visual_on { 1.0 } else { 0.0 })
                .into_any_element()
        } else {
            on_overlay
                .with_animation(
                    ("ring-fade", anim_id),
                    Animation::new(Duration::from_millis(180)),
                    move |el, delta| {
                        let eased = if delta < 0.5 {
                            4.0 * delta * delta * delta
                        } else {
                            1.0 - (-2.0 * delta + 2.0).powi(3) / 2.0
                        };
                        let op = if visual_on { eased } else { 1.0 - eased };
                        el.opacity(op)
                    },
                )
                .into_any_element()
        };

        let hero = div()
            .flex()
            .flex_col()
            .items_center()
            .px(px(20.0))
            .pt(px(14.0))
            .pb(px(12.0))
            .child(
                div()
                    .id("power-btn")
                    .relative()
                    .w(px(184.0))
                    .h(px(184.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .mb(px(8.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _, _, cx| app.toggle_connection(cx)),
                    )
                    .child(img(ring_off_path).w(px(184.0)).h(px(184.0)))
                    .child(on_layer),
            )
            .child(
                // Clean speed counters right below the ring
                div()
                    .h(px(20.0))
                    .mb(px(18.0))
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if connected { gold_muted } else { text_secondary })
                            .child(SharedString::from(format!("↑ {}", format_speed(up_bps)))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if connected { gold_muted } else { text_secondary })
                            .child(SharedString::from(format!("↓ {}", format_speed(down_bps)))),
                    ),
            )
            .child(
                // Full-width segmented Proxy / TUN pill (Proxy left, TUN right)
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .p(px(3.0))
                    .rounded(px(11.0))
                    .bg(seg_track_bg)
                    .border_1()
                    .border_color(card_border)
                    .gap(px(3.0))
                    .child(
                        div()
                            .id("mode-proxy")
                            .flex_1()
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if preferred_mode == ConnectionMode::Proxy {
                                card_elevated
                            } else {
                                rgba(0x00000000)
                            })
                            .text_color(if preferred_mode == ConnectionMode::Proxy {
                                text_primary
                            } else {
                                text_secondary
                            })
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.set_mode(ConnectionMode::Proxy, cx);
                                }),
                            )
                            .child("Proxy"),
                    )
                    .child(
                        div()
                            .id("mode-tun")
                            .flex_1()
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if preferred_mode == ConnectionMode::Tun {
                                card_elevated
                            } else {
                                rgba(0x00000000)
                            })
                            .text_color(if preferred_mode == ConnectionMode::Tun {
                                text_primary
                            } else {
                                text_secondary
                            })
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.set_mode(ConnectionMode::Tun, cx);
                                }),
                            )
                            .child("TUN (весь ПК)"),
                    ),
            );

        // Search + Auto-best + Refresh Toolbar
        let search_placeholder = format!("Поиск серверов ({})...", self.servers.len());
        let toolbar = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(20.0))
            .mb(px(10.0))
            .child(
                div()
                    .id("search-box")
                    .track_focus(&self.search_focus)
                    .flex_1()
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(9.0))
                    .bg(card_bg)
                    .border_1()
                    .border_color(if search_focused {
                        gold_soft_border
                    } else {
                        card_border
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _, window, cx| {
                            app.search_focus.focus(window);
                            cx.notify();
                        }),
                    )
                    .on_key_down(cx.listener(|app, ev: &KeyDownEvent, _, cx| {
                        app.handle_search_key(ev, cx);
                    }))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(if self.search_query.is_empty() {
                                text_secondary
                            } else {
                                text_primary
                            })
                            .child(SharedString::from(if self.search_query.is_empty() {
                                search_placeholder
                            } else if search_focused {
                                format!("{}|", self.search_query)
                            } else {
                                self.search_query.clone()
                            })),
                    )
                    .when(!self.search_query.is_empty(), |el| {
                        el.child(
                            div()
                                .id("search-clear")
                                .px(px(4.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.search_query.clear();
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        )
                    }),
            )
            .child(
                div()
                    .id("auto-best")
                    .px(px(10.0))
                    .h(px(32.0))
                    .rounded(px(9.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(if self.auto_best { card_elevated } else { card_bg })
                    .border_1()
                    .border_color(card_border)
                    .text_color(if self.auto_best { gold } else { text_secondary })
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _, _, cx| {
                            app.auto_best = !app.auto_best;
                            let ab = app.auto_best;
                            app.shared.persist_settings(|s| s.auto_best = ab);
                            cx.notify();
                        }),
                    )
                    .child("★ Авто"),
            )
            .child(
                div()
                    .id("ping-all")
                    .w(px(32.0))
                    .h(px(32.0))
                    .rounded(px(9.0))
                    .bg(card_bg)
                    .border_1()
                    .border_color(if testing_all {
                        gold_soft_border
                    } else {
                        card_border
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _, _, cx| app.test_all_delays(cx)),
                    )
                    .child(if testing_all {
                        svg()
                            .path("icons/refresh.svg")
                            .size(px(15.0))
                            .text_color(gold)
                            .with_animation(
                                "ping-spin",
                                Animation::new(Duration::from_millis(850)).repeat(),
                                |el, delta| {
                                    el.with_transformation(Transformation::rotate(percentage(
                                        delta,
                                    )))
                                },
                            )
                            .into_any_element()
                    } else {
                        svg()
                            .path("icons/refresh.svg")
                            .size(px(15.0))
                            .text_color(text_secondary)
                            .into_any_element()
                    }),
            );

        // Unified Single-Card Scrollable Server List (exact Mordor mockup style)
        let mut list_inner = div()
            .id("server-list")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col();

        let total_servers = servers.len();
        for (idx, (srv, delay)) in servers.into_iter().enumerate() {
            let is_selected = srv.name == self.current_server;
            let name_for_select = srv.name.clone();
            let name_for_ping = srv.name.clone();
            let (srv_flag, srv_clean_name) = extract_flag(&srv.name);

            let (delay_text, delay_color, delay_bg) = if delay == -2 {
                ("...".to_string(), text_secondary, rgba(0xffffff0a))
            } else if delay == -1 {
                ("—".to_string(), text_secondary, rgba(0xffffff0a))
            } else if delay == 0 || delay >= 100_000 {
                ("Таймаут".to_string(), rgb(0xf87171), rgba(0xef44441f))
            } else if delay < 200 {
                (format!("{delay} ms"), rgb(0x34d399), rgba(0x10b9811f))
            } else if delay < 450 {
                (format!("{delay} ms"), rgb(0xfbbf24), rgba(0xf59e0b1f))
            } else {
                (format!("{delay} ms"), rgb(0xf87171), rgba(0xef44441f))
            };

            let row = div()
                .id(("srv", idx))
                .relative()
                .px(px(14.0))
                .py(px(11.0))
                .bg(if is_selected {
                    if dark { rgb(0x202027) } else { rgb(0xe8e2d2) }
                } else {
                    rgba(0x00000000)
                })
                .when(idx + 1 < total_servers, |el| {
                    el.border_b_1().border_color(divider_color)
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |app, _, _, cx| {
                        app.select_server(name_for_select.clone(), cx);
                    }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .min_w_0()
                        .flex_1()
                        .when_some(srv_flag, |el, iso| el.child(render_flag(&iso)))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(if is_selected {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_selected {
                                    if dark { rgb(0xffffff) } else { rgb(0x1a1814) }
                                } else {
                                    text_primary
                                })
                                .child(SharedString::from(srv_clean_name)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .when(is_selected, |el| {
                            el.child(
                                svg()
                                    .path("icons/check.svg")
                                    .size(px(16.0))
                                    .text_color(if dark { rgb(0xd8d5ce) } else { gold }),
                            )
                        })
                        .child(
                            div()
                                .id(("ping", idx))
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(6.0))
                                .bg(delay_bg)
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(delay_color)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.test_single_delay(name_for_ping.clone(), cx);
                                    }),
                                )
                                .child(SharedString::from(delay_text)),
                        ),
                );

            list_inner = list_inner.child(row);
        }

        let list_el = div()
            .flex_1()
            .min_h_0()
            .px(px(20.0))
            .pb(px(18.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(14.0))
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(list_inner),
            );

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(bg_color)
            .child(header)
            .child(hero)
            .child(toolbar)
            .child(list_el)
    }
}

fn main() {
    init_dynamic_taskbar_app_id();
    Application::new().with_assets(EmbeddedAssets).run(|cx: &mut App| {
        let settings = load_settings();
        let initial_is_dark = settings.is_dark;
        let traffic = TrafficStats::new();
        spawn_traffic_stream(traffic.clone());

        let tun_on = is_tun_enabled();
        let proxy_on = is_proxy_enabled();
        let initial_connected = tun_on || proxy_on;

        let (tray_tx, tray_rx) = mpsc::channel();
        spawn_tray(tray_tx, initial_connected);
        let preferred_mode = if tun_on {
            ConnectionMode::Tun
        } else if proxy_on {
            ConnectionMode::Proxy
        } else if settings.preferred_mode == "tun" {
            ConnectionMode::Tun
        } else {
            ConnectionMode::Proxy
        };

        let show_widget = settings.widget_visible;
        let shared = Arc::new(SharedState {
            tun_on: AtomicBool::new(tun_on),
            proxy_on: AtomicBool::new(proxy_on),
            connect_pending: AtomicBool::new(false),
            widget_visible: AtomicBool::new(show_widget),
            delays_dirty: AtomicBool::new(false),
            preferred_mode: Mutex::new(preferred_mode),
            settings: Mutex::new(settings),
            delays: Mutex::new(HashMap::new()),
            testing_all: Mutex::new(false),
            traffic,
        });

        let widget_handle = if show_widget {
            open_floating_widget(shared.clone(), cx)
        } else {
            None
        };

        let bounds = Bounds::centered(None, size(px(440.0), px(720.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(390.0), px(560.0))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Lord of the traffic".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| LordOfTheTrafficApp::new(shared, widget_handle, tray_rx, window, cx))
            },
        )
        .unwrap();
        capture_main_hwnd();
        apply_main_window_chrome(initial_is_dark);
        update_status_icons(
            MAIN_HWND.load(Ordering::Relaxed) as HWND,
            initial_connected,
        );
        cx.activate(true);
    });
}
