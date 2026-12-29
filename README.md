# Lord of the Traffic

Ultra-lightweight native **Rust + GPUI** VPN client for Windows (powered by [Mihomo](https://github.com/MetaCubeX/mihomo)) with an embedded borderless floating widget, system tray integration, and pre-tuned TUN/DNS configs.

> **No servers or VPN keys are included.** Import your own subscription URL or `.yaml` profile after installation.

## Download & 1-Click Install (Windows x64)

1. Go to [**Releases**](https://github.com/NikPrime/lord-of-the-traffic/releases/latest) and download **`Lord-of-the-Traffic-Setup-v1.2.0.exe`**.
2. Run it and click **«Установить»** — it unpacks the app, Mihomo core, TUN service, tuned DNS/TUN configs, and creates Desktop & Start Menu shortcuts.
3. Open **«Конфиги»** inside the app and import your subscription URL or `.yaml` file.

## Features

- **Native Rust + GPUI (`gpui-client/`):**
  - ~9 MB executable, **1 process**, ~21 MB RAM (zero Electron / WebView2 / Chromium).
  - Pure GPU rendering (DirectX 11 / DirectWrite) with dark & light themes and native GPU-drawn country flags.
- **Embedded Floating Widget:**
  - Borderless, drag-anywhere floating power button with 0 ms in-process sync, saved screen position, and hide/show toggle.
- **System Tray & Auto-Start Core:**
  - Closing the window hides it to the system tray while keeping the widget active.
  - Automatically starts `verge-mihomo.exe` on launch if the core isn't running yet.
- **Stable TUN Mode (Whole-PC VPN):**
  - Built-in `fake-ip` DNS with DoH/DoT (`1.1.1.1`, `dns.google`) and `proxy-server-nameserver`.
  - `stack: system`, `strict-route: true`, `mtu: 1400`, `ipv6: false`, `sniffer`, LAN bypass, and QUIC fallback to TCP.
- **Built-in Config Manager & Server Search:**
  - Import subscriptions from clipboard URL or local `.yaml` files, live server search, concurrent ping testing, and active-pinned ping sorting.

## Structure

```text
lord-of-the-traffic/
├── assets/
│   └── lord-of-the-traffic.ico
├── config/                     # Tuned TUN, DNS, sniffer, and rule templates
├── gpui-client/                # Native Rust + GPUI client (app + embedded widget + tray)
│   ├── Cargo.toml
│   ├── build.rs
│   ├── app.rc
│   └── src/
│       ├── main.rs
│       ├── mihomo.rs
│       └── tray.rs
├── installer/
│   └── Setup.cs                # 1-click Windows GUI installer
└── scripts/
    ├── build-installer.ps1
    └── apply-configs.ps1
```

## Credits & License

- Powered by [Mihomo](https://github.com/MetaCubeX/mihomo) and [GPUI](https://www.gpui.rs/).
- Distributed under the GNU General Public License v3.0 (GPL-3.0).
