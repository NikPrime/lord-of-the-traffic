#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mihomo;

use gpui::{
    div, point, prelude::*, px, rgb, rgba, size, App, Application, Bounds, BoxShadow, Context,
    FontWeight, MouseButton, Render, SharedString, Window, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions,
};
use mihomo::{
    fetch_proxies, format_speed, is_proxy_enabled, is_tun_enabled, read_active_profile_name,
    select_proxy, set_proxy_enabled, set_tun_enabled, spawn_traffic_stream, test_delay,
    ServerRow, TrafficStats,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnectionMode {
    Proxy,
    Tun,
}

struct SharedState {
    tun_on: AtomicBool,
    proxy_on: AtomicBool,
    connect_pending: AtomicBool,
    widget_visible: AtomicBool,
    preferred_mode: Mutex<ConnectionMode>,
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
    }
}

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetAncestor, GetCursorPos, GetWindowLongW, GetWindowRect, SetWindowLongW,
    SetWindowPos, WindowFromPoint, GA_ROOT, GWL_STYLE, HWND_TOPMOST, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_POPUP,
    WS_THICKFRAME,
};

unsafe extern "system" fn strip_widget_border_cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        // Match only the small floating widget window (not the 440x720 main window)
        if w > 0 && w <= 220 && h > 0 && h <= 240 {
            let color_none: u32 = 0xFFFFFFFE; // DWMWA_COLOR_NONE
            let corner_none: u32 = 1; // DWMWCP_DONOTROUND
            unsafe {
                // Remove any Win32 border/caption/thickframe that draws the 1px white top line
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                let clean_style =
                    (style & !(WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME)) | WS_POPUP;
                SetWindowLongW(hwnd, GWL_STYLE, clean_style as i32);

                DwmSetWindowAttribute(
                    hwnd,
                    34, // DWMWA_BORDER_COLOR
                    &color_none as *const u32 as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
                DwmSetWindowAttribute(
                    hwnd,
                    33, // DWMWA_WINDOW_CORNER_PREFERENCE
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

                // Clip window to exact 22px rounded rectangle (scaled by DPI) so no square corners show
                let mut r2 = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                if GetWindowRect(hwnd, &mut r2) != 0 {
                    let rw = r2.right - r2.left;
                    let rh = r2.bottom - r2.top;
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
                    let diam = (44.0 * scale).round() as i32; // 2 * 22px corner radius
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
}

impl FloatingWidgetView {
    fn new(shared: Arc<SharedState>) -> Self {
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
        self.drag.active = false;
        self.drag.moved = false;
        if was_active && !was_moved && was_power {
            self.toggle_vpn(cx);
        }
    }

    fn toggle_vpn(&mut self, cx: &mut Context<Self>) {
        if self.shared.connect_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = self.shared.clone();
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
                })
                .await;

            let _ = cx.update(|cx| cx.refresh_windows());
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

        let emerald = rgb(0x10b981);
        let gold = rgb(0xd4af37);
        let status_label = if pending {
            "..."
        } else if tun_on {
            "TUN ON"
        } else if proxy_on {
            "PROXY ON"
        } else {
            "VPN OFF"
        };

        let ring_glow = BoxShadow {
            color: if connected {
                rgba(0x10b98199).into()
            } else {
                rgba(0xd4af3755).into()
            },
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(14.0),
            spread_radius: px(1.0),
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
                    .bg(rgba(0x0f1118eb))
                    .border_1()
                    .border_color(if connected {
                        rgba(0x10b98199)
                    } else {
                        rgba(0xd4af3766)
                    })
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    // Drag anywhere on card (click-vs-drag)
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
                    // Subtle hide button in top-right corner
                    .child(
                        div()
                            .id("widget-hide")
                            .absolute()
                            .top(px(4.0))
                            .right(px(5.0))
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_full()
                            .bg(rgba(0x262a3acc))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xe2e8f0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|view, _, window, cx| {
                                    cx.stop_propagation();
                                    view.shared.widget_visible.store(false, Ordering::Relaxed);
                                    window.remove_window();
                                    cx.refresh_windows();
                                }),
                            )
                            .child("—"),
                    )
                    // Circular Power Button
                    .child(
                        div()
                            .id("widget-power")
                            .mt(px(4.0))
                            .w(px(56.0))
                            .h(px(56.0))
                            .rounded_full()
                            .bg(if connected { emerald } else { rgb(0x1a1e2b) })
                            .border_3()
                            .border_color(if connected {
                                rgb(0x34d399)
                            } else {
                                gold
                            })
                            .shadow(vec![ring_glow])
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_size(px(26.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if connected {
                                rgb(0xffffff)
                            } else {
                                rgb(0xeac660)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|view, _, _, cx| {
                                    cx.stop_propagation();
                                    view.begin_drag(true);
                                }),
                            )
                            .child("⏻"),
                    )
                    // Status Row
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(if connected {
                                        rgb(0x34d399)
                                    } else {
                                        rgb(0x94a3b8)
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if connected {
                                        rgb(0x34d399)
                                    } else {
                                        rgb(0x94a3b8)
                                    })
                                    .child(status_label),
                            ),
                    ),
            )
    }
}

fn open_floating_widget(
    shared: Arc<SharedState>,
    cx: &mut App,
) -> Option<WindowHandle<FloatingWidgetView>> {
    let origin = cx
        .primary_display()
        .map(|d| {
            let b = d.bounds();
            point(b.origin.x + b.size.width - px(114.0), b.origin.y + px(38.0))
        })
        .unwrap_or_else(|| point(px(1780.0), px(38.0)));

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
    group_name: String,
    current_server: String,
    servers: Vec<ServerRow>,
    shared: Arc<SharedState>,
    widget_handle: Option<WindowHandle<FloatingWidgetView>>,
    sort_by_ping: bool,
    auto_best: bool,
}

impl LordOfTheTrafficApp {
    fn new(
        shared: Arc<SharedState>,
        widget_handle: Option<WindowHandle<FloatingWidgetView>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let snapshot = fetch_proxies().unwrap_or_default();
        {
            let mut map = shared.delays.lock().unwrap();
            for s in &snapshot.servers {
                if s.delay > 0 {
                    map.insert(s.name.clone(), s.delay);
                }
            }
        }

        // Periodic UI refresh for live traffic & external state sync
        let poll_shared = shared.clone();
        cx.spawn(async move |this, cx| {
            let mut ticks: u32 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                ticks = ticks.wrapping_add(1);

                let tun = is_tun_enabled();
                let proxy = is_proxy_enabled();
                let maybe_snap = if ticks % 6 == 0 {
                    fetch_proxies()
                } else {
                    None
                };

                poll_shared.tun_on.store(tun, Ordering::Relaxed);
                poll_shared.proxy_on.store(proxy, Ordering::Relaxed);
                if tun && !proxy {
                    poll_shared.set_mode_pref(ConnectionMode::Tun);
                } else if proxy && !tun {
                    poll_shared.set_mode_pref(ConnectionMode::Proxy);
                }

                let ok = this.update(cx, |app, cx| {
                    if let Some(snap) = maybe_snap {
                        if !snap.group_name.is_empty() {
                            app.group_name = snap.group_name;
                            app.current_server = snap.current_server;
                            if !snap.servers.is_empty() {
                                app.servers = snap.servers;
                            }
                        }
                    }
                    cx.refresh_windows();
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            is_dark: true,
            profile_name: read_active_profile_name(),
            group_name: snapshot.group_name,
            current_server: snapshot.current_server,
            servers: snapshot.servers,
            shared,
            widget_handle,
            sort_by_ping: true,
            auto_best: true,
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
        } else {
            self.widget_handle = open_floating_widget(self.shared.clone(), cx);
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
                    best_server
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                if let Some(name) = picked {
                    app.current_server = name;
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }

    fn set_mode(&mut self, mode: ConnectionMode, cx: &mut Context<Self>) {
        self.shared.set_mode_pref(mode);
        if self.shared.is_connected() {
            let shared = self.shared.clone();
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
                let _ = cx.update(|cx| cx.refresh_windows());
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
                    }
                }));
            }
            for h in handles {
                let _ = h.join();
            }
            *shared.testing_all.lock().unwrap() = false;
        });
    }

    fn sorted_servers(&self) -> Vec<(ServerRow, i32)> {
        let map = self.shared.delays.lock().unwrap();
        let mut list: Vec<(ServerRow, i32)> = self
            .servers
            .iter()
            .map(|s| {
                let d = map.get(&s.name).copied().unwrap_or(s.delay);
                (s.clone(), d)
            })
            .collect();
        if self.sort_by_ping {
            list.sort_by_key(|(_, d)| if *d > 0 { *d } else { 999_999 });
        }
        list
    }
}

impl Render for LordOfTheTrafficApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.is_dark;
        let connected = self.shared.is_connected();
        let pending = self.shared.connect_pending.load(Ordering::Relaxed);
        let preferred_mode = self.shared.mode();
        let widget_on = self.shared.widget_visible.load(Ordering::Relaxed);

        let bg_color = if dark { rgb(0x0f1117) } else { rgb(0xf5f7fa) };
        let card_bg = if dark { rgba(0xffffff0a) } else { rgb(0xffffff) };
        let card_border = if dark { rgba(0xffffff14) } else { rgba(0x0f172a14) };
        let text_primary = if dark { rgb(0xe2e8f0) } else { rgb(0x0f172a) };
        let text_secondary = if dark { rgb(0x94a3b8) } else { rgb(0x64748b) };
        let emerald = rgb(0x10b981);
        let indigo = rgb(0x6366f1);

        let down_bps = self.shared.traffic.down.load(Ordering::Relaxed);
        let up_bps = self.shared.traffic.up.load(Ordering::Relaxed);
        let testing_all = *self.shared.testing_all.lock().unwrap();
        let servers = self.sorted_servers();

        let power_bg = if connected {
            emerald
        } else if dark {
            rgb(0x1a1e2a)
        } else {
            rgb(0xffffff)
        };
        let power_border = if connected {
            rgba(0x34d399cc)
        } else if dark {
            rgba(0xffffff24)
        } else {
            rgba(0x0f172a20)
        };
        let power_shadow = if connected {
            BoxShadow {
                color: rgba(0x10b98170).into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(36.0),
                spread_radius: px(4.0),
            }
        } else {
            BoxShadow {
                color: rgba(0x00000055).into(),
                offset: point(px(0.0), px(10.0)),
                blur_radius: px(24.0),
                spread_radius: px(0.0),
            }
        };

        let status_label = if pending {
            "ЖДЁМ..."
        } else if connected {
            "ПОДКЛЮЧЕНО"
        } else {
            "ПОДКЛЮЧИТЬ"
        };

        // Header
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(20.0))
            .pt(px(14.0))
            .pb(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(34.0))
                            .h(px(34.0))
                            .rounded(px(10.0))
                            .bg(if connected { emerald } else { indigo })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(0xffffff))
                            .text_size(px(17.0))
                            .font_weight(FontWeight::BOLD)
                            .child("⚡"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .text_color(text_primary)
                                    .child("Lord of the traffic"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(text_secondary)
                                    .child(SharedString::from(self.profile_name.clone())),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("widget-toggle")
                            .px(px(10.0))
                            .h(px(32.0))
                            .rounded(px(10.0))
                            .bg(if widget_on {
                                rgba(0x10b98124)
                            } else {
                                card_bg
                            })
                            .border_1()
                            .border_color(if widget_on {
                                rgba(0x10b98188)
                            } else {
                                card_border
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(if widget_on { emerald } else { text_secondary })
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| app.toggle_widget(cx)),
                            )
                            .child("Виджет"),
                    )
                    .child(
                        div()
                            .id("theme-toggle")
                            .w(px(32.0))
                            .h(px(32.0))
                            .rounded(px(10.0))
                            .bg(card_bg)
                            .border_1()
                            .border_color(card_border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(text_primary)
                            .text_size(px(14.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.is_dark = !app.is_dark;
                                    cx.notify();
                                }),
                            )
                            .child(if dark { "☀" } else { "☾" }),
                    ),
            );

        // Hero Connect Section
        let hero = div()
            .flex()
            .flex_col()
            .items_center()
            .px(px(20.0))
            .pt(px(10.0))
            .pb(px(14.0))
            .child(
                div()
                    .id("power-btn")
                    .w(px(148.0))
                    .h(px(148.0))
                    .rounded_full()
                    .bg(power_bg)
                    .border_3()
                    .border_color(power_border)
                    .shadow(vec![power_shadow])
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .cursor_pointer()
                    .mb(px(14.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _, _, cx| app.toggle_connection(cx)),
                    )
                    .child(
                        div()
                            .text_size(px(46.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if connected { rgb(0xffffff) } else { text_primary })
                            .child("⏻"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if connected {
                                rgba(0xffffffea)
                            } else {
                                text_secondary
                            })
                            .child(status_label),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if connected { emerald } else { text_secondary })
                    .mb(px(4.0))
                    .child(SharedString::from(if self.current_server.is_empty() {
                        "Выберите сервер ниже".to_string()
                    } else {
                        self.current_server.clone()
                    })),
            )
            .child(
                div()
                    .h(px(20.0))
                    .mb(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .when(connected, |el| {
                        el.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(text_secondary)
                                .child(SharedString::from(format!("↓ {}", format_speed(down_bps)))),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(text_secondary)
                                .child(SharedString::from(format!("↑ {}", format_speed(up_bps)))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .p(px(3.0))
                            .rounded(px(12.0))
                            .bg(card_bg)
                            .border_1()
                            .border_color(card_border)
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("mode-proxy")
                                    .px(px(14.0))
                                    .py(px(6.0))
                                    .rounded(px(9.0))
                                    .cursor_pointer()
                                    .bg(if preferred_mode == ConnectionMode::Proxy {
                                        rgba(0x10b98133)
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .text_color(if preferred_mode == ConnectionMode::Proxy {
                                        emerald
                                    } else {
                                        text_secondary
                                    })
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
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
                                    .px(px(14.0))
                                    .py(px(6.0))
                                    .rounded(px(9.0))
                                    .cursor_pointer()
                                    .bg(if preferred_mode == ConnectionMode::Tun {
                                        rgba(0x10b98133)
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .text_color(if preferred_mode == ConnectionMode::Tun {
                                        emerald
                                    } else {
                                        text_secondary
                                    })
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|app, _, _, cx| {
                                            app.set_mode(ConnectionMode::Tun, cx);
                                        }),
                                    )
                                    .child("TUN (весь ПК)"),
                            ),
                    )
                    .child(
                        div()
                            .id("auto-best")
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(12.0))
                            .cursor_pointer()
                            .bg(if self.auto_best {
                                rgba(0x10b98128)
                            } else {
                                card_bg
                            })
                            .border_1()
                            .border_color(if self.auto_best {
                                rgba(0x10b98188)
                            } else {
                                card_border
                            })
                            .text_color(if self.auto_best {
                                emerald
                            } else {
                                text_secondary
                            })
                            .text_size(px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.auto_best = !app.auto_best;
                                    cx.notify();
                                }),
                            )
                            .child("★ Авто: лучший"),
                    ),
            );

        // Servers Toolbar
        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(20.0))
            .mb(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text_secondary)
                    .child(SharedString::from(format!("Серверы ({})", servers.len()))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("ping-all")
                            .px(px(12.0))
                            .py(px(5.0))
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
                                cx.listener(|app, _, _, cx| app.test_all_delays(cx)),
                            )
                            .child(if testing_all { "Пинг..." } else { "Пинг" }),
                    )
                    .child(
                        div()
                            .id("sort-ping")
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(10.0))
                            .bg(if self.sort_by_ping {
                                rgba(0x10b98124)
                            } else {
                                card_bg
                            })
                            .border_1()
                            .border_color(if self.sort_by_ping {
                                emerald
                            } else {
                                card_border
                            })
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if self.sort_by_ping {
                                emerald
                            } else {
                                text_secondary
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.sort_by_ping = !app.sort_by_ping;
                                    cx.notify();
                                }),
                            )
                            .child("↕ Пинг"),
                    ),
            );

        // Scrollable Server List
        let mut list_el = div()
            .id("server-list")
            .flex_1()
            .overflow_y_scroll()
            .px(px(20.0))
            .pb(px(16.0))
            .flex()
            .flex_col()
            .gap(px(6.0));

        for (idx, (srv, delay)) in servers.into_iter().enumerate() {
            let is_selected = srv.name == self.current_server;
            let name_for_select = srv.name.clone();
            let name_for_ping = srv.name.clone();

            let (delay_text, delay_color) = if delay == -2 {
                ("...".to_string(), text_secondary)
            } else if delay == -1 {
                ("Пинг".to_string(), text_secondary)
            } else if delay == 0 || delay >= 100_000 {
                ("Таймаут".to_string(), rgb(0xef4444))
            } else if delay < 200 {
                (format!("{delay} мс"), rgb(0x22c55e))
            } else if delay < 450 {
                (format!("{delay} мс"), rgb(0xf59e0b))
            } else {
                (format!("{delay} мс"), rgb(0xef4444))
            };

            let row = div()
                .id(("srv", idx))
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(12.0))
                .bg(if is_selected {
                    rgba(0x10b98122)
                } else {
                    card_bg
                })
                .border_1()
                .border_color(if is_selected {
                    rgba(0x10b9818c)
                } else {
                    card_border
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
                        .child(
                            div()
                                .w(px(10.0))
                                .h(px(10.0))
                                .rounded_full()
                                .bg(if is_selected {
                                    emerald
                                } else if dark {
                                    rgba(0xffffff33)
                                } else {
                                    rgba(0x0f172a33)
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(if is_selected {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(if is_selected { emerald } else { text_primary })
                                        .child(SharedString::from(srv.name)),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(text_secondary)
                                        .child(SharedString::from(srv.kind)),
                                ),
                        ),
                )
                .child(
                    div()
                        .id(("ping", idx))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(8.0))
                        .bg(if dark {
                            rgba(0xffffff0c)
                        } else {
                            rgba(0x0f172a0a)
                        })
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
                );

            list_el = list_el.child(row);
        }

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
    Application::new().run(|cx: &mut App| {
        let traffic = TrafficStats::new();
        spawn_traffic_stream(traffic.clone());

        let tun_on = is_tun_enabled();
        let proxy_on = is_proxy_enabled();
        let preferred_mode = if tun_on {
            ConnectionMode::Tun
        } else {
            ConnectionMode::Proxy
        };

        let shared = Arc::new(SharedState {
            tun_on: AtomicBool::new(tun_on),
            proxy_on: AtomicBool::new(proxy_on),
            connect_pending: AtomicBool::new(false),
            widget_visible: AtomicBool::new(true),
            preferred_mode: Mutex::new(preferred_mode),
            delays: Mutex::new(HashMap::new()),
            testing_all: Mutex::new(false),
            traffic,
        });

        let widget_handle = open_floating_widget(shared.clone(), cx);

        let bounds = Bounds::centered(None, size(px(440.0), px(720.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Lord of the traffic".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| LordOfTheTrafficApp::new(shared, widget_handle, cx)),
        )
        .unwrap();
        cx.activate(true);
    });
}
