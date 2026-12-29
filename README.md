# Lord of the Traffic

Desktop proxy & TUN client for Windows (based on [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) + [Mihomo](https://github.com/MetaCubeX/mihomo)) bundled with a lightweight WPF desktop widget and pre-tuned TUN/DNS configurations.

> **No servers or VPN keys are included.** Import your own subscription / YAML profile after installation.

## Features

- **Native Rust + GPUI Client (`gpui-client/` → `lord-of-the-traffic-gpui.exe`)**:
  - Ultra-lightweight **8.8 MB** single executable, **1 process**, ~78 MB RAM (vs ~180–270 MB across 7 WebView2 processes).
  - Pure GPU rendering (DirectX 11 / DirectWrite, zero Chromium/WebView2).
  - Dark & light themes, live `↓`/`↑` traffic speeds, Proxy / TUN mode switcher, Auto-Best node selection, concurrent server ping & sorting.
- **Stable TUN mode (Whole-PC VPN)** out of the box:
  - Built-in `fake-ip` DNS with DoH/DoT (`1.1.1.1`, `dns.google`) and dedicated `proxy-server-nameserver` so proxy node domains stay resolved when TUN is active.
  - `stack: system`, `strict-route: true`, `mtu: 1400`, `ipv6: false`.
  - Built-in TLS/HTTP `sniffer`, private LAN bypass (`192.168.0.0/16`, `10.0.0.0/8`, `172.16.0.0/12`), and QUIC (`UDP/443`) rejection for stable browser TCP fallback.
- **Lightweight Desktop Widget (`LordOfTheTrafficWidget.exe`)**:
  - Two-way sync with the main app for both **TUN** and **System Proxy** modes (`TUN ON` / `PROXY ON` / `VPN OFF`).
  - Left-click to toggle VPN, drag to reposition, right-click for mode & window controls.
  - Hover hide button (`—`) + System Tray icon to hide/show the widget anytime with one click.
- **Live Traffic Stats**:
  - Local Mihomo controller enabled on `127.0.0.1:9097` for real-time upload/download monitoring.

## Structure

```text
lord-of-the-traffic/
├── assets/
│   └── lord-of-the-traffic.ico
├── config/
│   ├── dns_config.yaml         # Optimized fake-ip + DoH/DoT DNS config
│   ├── tun_config.yaml         # Base TUN & controller settings
│   ├── sniffer_merge.yaml      # Profile merge template with sniffer
│   └── rules_prepend.yaml      # LAN bypass + QUIC reject rules
├── gpui-client/                # Native Rust + GPUI desktop client (8.8 MB, zero WebView2)
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       └── mihomo.rs
├── scripts/
│   ├── build-widget.ps1        # Builds LordOfTheTrafficWidget.exe via .NET Framework csc.exe
│   └── apply-configs.ps1       # Applies optimized TUN/DNS configs to %APPDATA%
└── widget/
    └── LordOfTheTrafficWidget.cs
```

## Quick Start (Windows)

1. Download the portable archive from **Releases** and extract it to `%LOCALAPPDATA%\Lord of the traffic` (or build the widget from source via `scripts/build-widget.ps1`).
2. Run `scripts/apply-configs.ps1` to apply the tuned DNS/TUN/hotkey defaults (backs up existing configs automatically).
3. Launch `Lord of the traffic.exe`, import your own profile/subscription, and optionally start `LordOfTheTrafficWidget.exe`.

## Building the Widget from Source

Requires Windows with .NET Framework 4.x (`csc.exe` is built into Windows):

```powershell
.\scripts\build-widget.ps1
```

## Credits & License

- Built on top of [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) and [Mihomo](https://github.com/MetaCubeX/mihomo).
- Distributed under the GNU General Public License v3.0 (GPL-3.0).
