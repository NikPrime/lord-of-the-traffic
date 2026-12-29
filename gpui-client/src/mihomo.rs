use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Networking::WinInet::{
    InternetSetOptionW, INTERNET_OPTION_PER_CONNECTION_OPTION, INTERNET_OPTION_REFRESH,
    INTERNET_OPTION_SETTINGS_CHANGED, INTERNET_PER_CONN_FLAGS, INTERNET_PER_CONN_OPTIONW,
    INTERNET_PER_CONN_OPTIONW_0, INTERNET_PER_CONN_OPTION_LISTW, INTERNET_PER_CONN_PROXY_BYPASS,
    INTERNET_PER_CONN_PROXY_SERVER, PROXY_TYPE_DIRECT, PROXY_TYPE_PROXY,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};

const API_BASE: &str = "http://127.0.0.1:9097";
const API_SECRET: &str = "set-your-secret";
const PROXY_ADDR: &str = "127.0.0.1:7897";
const DELAY_URL: &str = "https://www.gstatic.com/generate_204";
const CREATE_NO_WINDOW: u32 = 0x08000000;
const DEFAULT_BYPASS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub is_dark: bool,
    pub auto_best: bool,
    pub sort_by_ping: bool,
    pub widget_visible: bool,
    pub preferred_mode: String, // "proxy" or "tun"
    pub widget_x: Option<i32>,
    pub widget_y: Option<i32>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            is_dark: true,
            auto_best: true,
            sort_by_ping: true,
            widget_visible: true,
            preferred_mode: "proxy".to_string(),
            widget_x: None,
            widget_y: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProfileEntry {
    pub uid: String,
    pub name: String,
    pub file: String,
    pub url: Option<String>,
    pub is_current: bool,
}

#[derive(Clone, Debug)]
pub struct ServerRow {
    pub name: String,
    pub kind: String,
    pub delay: i32, // -1 = unknown, -2 = testing, 0 = timeout, >0 = ms
}

#[derive(Clone, Debug, Default)]
pub struct ProxiesSnapshot {
    pub group_name: String,
    pub current_server: String,
    pub servers: Vec<ServerRow>,
}

#[derive(Deserialize)]
struct ProxiesResponse {
    proxies: HashMap<String, ProxyEntry>,
}

#[derive(Deserialize)]
struct ProxyEntry {
    #[serde(rename = "type")]
    kind: String,
    now: Option<String>,
    all: Option<Vec<String>>,
    history: Option<Vec<DelayHistory>>,
}

#[derive(Deserialize)]
struct DelayHistory {
    delay: u32,
}

#[derive(Deserialize)]
struct DelayResponse {
    delay: u32,
}

#[derive(Deserialize)]
struct ConfigsResponse {
    tun: Option<TunConfig>,
}

#[derive(Deserialize)]
struct TunConfig {
    enable: Option<bool>,
}

#[derive(Deserialize)]
struct TrafficFrame {
    up: u64,
    down: u64,
}

pub struct TrafficStats {
    pub up: AtomicU64,
    pub down: AtomicU64,
    pub alive: AtomicBool,
}

impl TrafficStats {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            up: AtomicU64::new(0),
            down: AtomicU64::new(0),
            alive: AtomicBool::new(false),
        })
    }
}

fn shared_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(800))
            .timeout_read(Duration::from_millis(3000))
            .build()
    })
}

pub fn verge_dir() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(PathBuf::from(appdata).join("io.github.clash-verge-rev.clash-verge-rev"))
}

pub fn load_settings() -> AppSettings {
    let Some(dir) = verge_dir() else {
        return AppSettings::default();
    };
    let path = dir.join("lott_gpui_settings.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(s: &AppSettings) {
    let Some(dir) = verge_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("lott_gpui_settings.json");
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(path, json);
    }
}

pub fn is_core_alive() -> bool {
    shared_agent()
        .get(&format!("{API_BASE}/version"))
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .call()
        .is_ok()
}

/// Ensures verge-mihomo.exe is running (e.g. after a Windows reboot)
pub fn ensure_core_running() {
    if is_core_alive() {
        return;
    }
    let Some(cfg_dir) = verge_dir() else { return };
    let _ = std::fs::create_dir_all(&cfg_dir);
    let cfg_file = cfg_dir.join("clash-verge.yaml");
    if !cfg_file.exists() {
        let starter = format!(
            "mode: rule\nmixed-port: 7897\nallow-lan: false\nlog-level: warning\nipv6: false\nexternal-controller: 127.0.0.1:9097\nsecret: {API_SECRET}\nproxies: []\nrules:\n- MATCH,DIRECT\n"
        );
        let _ = std::fs::write(&cfg_file, starter);
    }

    // Look for verge-mihomo.exe next to our exe, or in %LOCALAPPDATA%\Lord of the traffic
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("verge-mihomo.exe"));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("Lord of the traffic")
                .join("verge-mihomo.exe"),
        );
    }

    for bin in candidates {
        if bin.exists() {
            let _ = Command::new(&bin)
                .arg("-d")
                .arg(&cfg_dir)
                .arg("-f")
                .arg(&cfg_file)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
            // Wait briefly for controller to come up
            for _ in 0..12 {
                std::thread::sleep(Duration::from_millis(250));
                if is_core_alive() {
                    break;
                }
            }
            return;
        }
    }
}

pub fn spawn_traffic_stream(stats: Arc<TrafficStats>) {
    std::thread::spawn(move || {
        ensure_core_running();
        let stream_agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(1000))
            .timeout_read(Duration::from_secs(5))
            .build();
        loop {
            let res = stream_agent
                .get(&format!("{API_BASE}/traffic"))
                .set("Authorization", &format!("Bearer {API_SECRET}"))
                .call();
            match res {
                Ok(resp) => {
                    stats.alive.store(true, Ordering::Relaxed);
                    let reader = BufReader::new(resp.into_reader());
                    for line in reader.lines() {
                        match line {
                            Ok(l) => {
                                if let Ok(frame) = serde_json::from_str::<TrafficFrame>(&l) {
                                    stats.up.store(frame.up, Ordering::Relaxed);
                                    stats.down.store(frame.down, Ordering::Relaxed);
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                Err(_) => {
                    stats.alive.store(false, Ordering::Relaxed);
                    stats.up.store(0, Ordering::Relaxed);
                    stats.down.store(0, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(1500));
                }
            }
        }
    });
}

pub fn fetch_proxies() -> Option<ProxiesSnapshot> {
    let resp: ProxiesResponse = shared_agent()
        .get(&format!("{API_BASE}/proxies"))
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .call()
        .ok()?
        .into_json()
        .ok()?;

    let mut group_name = String::new();
    let mut group_entry: Option<&ProxyEntry> = None;

    for (name, entry) in &resp.proxies {
        if name != "GLOBAL"
            && entry.kind.eq_ignore_ascii_case("Selector")
            && entry.all.as_ref().map(|a| !a.is_empty()).unwrap_or(false)
        {
            group_name = name.clone();
            group_entry = Some(entry);
            break;
        }
    }
    if group_entry.is_none() {
        if let Some(g) = resp.proxies.get("GLOBAL") {
            group_name = "GLOBAL".to_string();
            group_entry = Some(g);
        }
    }

    let entry = group_entry?;
    let current_server = entry.now.clone().unwrap_or_default();
    let mut servers = Vec::new();
    if let Some(all) = &entry.all {
        for name in all {
            if name == "DIRECT" || name == "REJECT" {
                continue;
            }
            if let Some(node) = resp.proxies.get(name) {
                let last_delay = node
                    .history
                    .as_ref()
                    .and_then(|h| h.last())
                    .map(|d| if d.delay > 0 { d.delay as i32 } else { -1 })
                    .unwrap_or(-1);
                servers.push(ServerRow {
                    name: name.clone(),
                    kind: node.kind.clone(),
                    delay: last_delay,
                });
            }
        }
    }

    Some(ProxiesSnapshot {
        group_name,
        current_server,
        servers,
    })
}

pub fn select_proxy(group: &str, server: &str) -> bool {
    let url = format!("{API_BASE}/proxies/{}", urlencoding::encode(group));
    shared_agent()
        .put(&url)
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .send_json(serde_json::json!({ "name": server }))
        .is_ok()
}

pub fn test_delay(server: &str) -> i32 {
    let url = format!(
        "{API_BASE}/proxies/{}/delay?url={}&timeout=2500",
        urlencoding::encode(server),
        urlencoding::encode(DELAY_URL)
    );
    match shared_agent()
        .get(&url)
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .call()
    {
        Ok(resp) => resp
            .into_json::<DelayResponse>()
            .map(|d| d.delay as i32)
            .unwrap_or(0),
        Err(_) => 0,
    }
}

pub fn is_tun_enabled() -> bool {
    shared_agent()
        .get(&format!("{API_BASE}/configs"))
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .call()
        .ok()
        .and_then(|r| r.into_json::<ConfigsResponse>().ok())
        .and_then(|c| c.tun)
        .and_then(|t| t.enable)
        .unwrap_or(false)
}

pub fn set_tun_enabled(enable: bool) -> bool {
    let ok = shared_agent()
        .patch(&format!("{API_BASE}/configs"))
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .send_json(serde_json::json!({ "tun": { "enable": enable } }))
        .is_ok();
    sync_verge_yaml_bool("enable_tun_mode", enable);
    ok
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn is_proxy_enabled() -> bool {
    unsafe {
        let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let val_name = to_wide("ProxyEnable");
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let mut kind: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            &mut data as *mut u32 as *mut u8,
            &mut size,
        );
        if res != 0 || data != 1 {
            RegCloseKey(hkey);
            return false;
        }
        // Verify ProxyServer actually points to our Mihomo mixed-port (7897), not another app (e.g. Hiddify 12334)
        let srv_name = to_wide("ProxyServer");
        let mut buf = [0u16; 256];
        let mut buf_bytes = (buf.len() * 2) as u32;
        let mut srv_kind: u32 = 0;
        let srv_res = RegQueryValueExW(
            hkey,
            srv_name.as_ptr(),
            std::ptr::null_mut(),
            &mut srv_kind,
            buf.as_mut_ptr() as *mut u8,
            &mut buf_bytes,
        );
        RegCloseKey(hkey);
        if srv_res != 0 {
            return false;
        }
        let u16_len = (buf_bytes as usize / 2).min(buf.len());
        let end = buf[..u16_len].iter().position(|&c| c == 0).unwrap_or(u16_len);
        let srv = String::from_utf16_lossy(&buf[..end]);
        srv.contains("7897")
    }
}

pub fn set_proxy_enabled(enable: bool) {
    unsafe {
        // Use official WinINet INTERNET_OPTION_PER_CONNECTION_OPTION so Windows 11 updates
        // BOTH the legacy registry keys AND Connections\DefaultConnectionSettings (used by Chrome/Edge/apps).
        let mut srv = to_wide(PROXY_ADDR);
        let mut bypass = to_wide(DEFAULT_BYPASS);

        if enable {
            let mut options = [
                INTERNET_PER_CONN_OPTIONW {
                    dwOption: INTERNET_PER_CONN_FLAGS,
                    Value: INTERNET_PER_CONN_OPTIONW_0 {
                        dwValue: PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY,
                    },
                },
                INTERNET_PER_CONN_OPTIONW {
                    dwOption: INTERNET_PER_CONN_PROXY_SERVER,
                    Value: INTERNET_PER_CONN_OPTIONW_0 {
                        pszValue: srv.as_mut_ptr(),
                    },
                },
                INTERNET_PER_CONN_OPTIONW {
                    dwOption: INTERNET_PER_CONN_PROXY_BYPASS,
                    Value: INTERNET_PER_CONN_OPTIONW_0 {
                        pszValue: bypass.as_mut_ptr(),
                    },
                },
            ];
            let mut list = INTERNET_PER_CONN_OPTION_LISTW {
                dwSize: std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
                pszConnection: std::ptr::null_mut(),
                dwOptionCount: options.len() as u32,
                dwOptionError: 0,
                pOptions: options.as_mut_ptr(),
            };
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                &mut list as *mut _ as *mut _,
                std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
            );
        } else {
            let mut options = [INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_FLAGS,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    dwValue: PROXY_TYPE_DIRECT,
                },
            }];
            let mut list = INTERNET_PER_CONN_OPTION_LISTW {
                dwSize: std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
                pszConnection: std::ptr::null_mut(),
                dwOptionCount: options.len() as u32,
                dwOptionError: 0,
                pOptions: options.as_mut_ptr(),
            };
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                &mut list as *mut _ as *mut _,
                std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
            );
        }

        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_SETTINGS_CHANGED,
            std::ptr::null_mut(),
            0,
        );
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_REFRESH,
            std::ptr::null_mut(),
            0,
        );
    }
    sync_verge_yaml_bool("enable_system_proxy", enable);
}

fn sync_verge_yaml_bool(key: &str, value: bool) {
    let Some(dir) = verge_dir() else { return };
    let path = dir.join("verge.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let prefix = format!("{key}:");
    let mut changed = false;
    let updated: Vec<String> = text
        .lines()
        .map(|line| {
            if line.starts_with(&prefix) {
                changed = true;
                format!("{key}: {}", if value { "true" } else { "false" })
            } else {
                line.to_string()
            }
        })
        .collect();
    if changed {
        let _ = std::fs::write(&path, updated.join("\n"));
    }
}

pub fn list_profiles() -> Vec<ProfileEntry> {
    let Some(dir) = verge_dir() else {
        return Vec::new();
    };
    let path = dir.join("profiles.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };

    let mut current_uid = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("current:") {
            current_uid = rest.trim().to_string();
            break;
        }
    }

    let mut items = Vec::new();
    let mut uid = String::new();
    let mut kind = String::new();
    let mut name = String::new();
    let mut file = String::new();
    let mut url: Option<String> = None;

    let flush = |items: &mut Vec<ProfileEntry>,
                 uid: &str,
                 kind: &str,
                 name: &str,
                 file: &str,
                 url: &Option<String>,
                 current_uid: &str| {
        if !uid.is_empty() && (kind == "local" || kind == "remote") && !file.is_empty() {
            items.push(ProfileEntry {
                uid: uid.to_string(),
                name: if name.is_empty() || name == "null" {
                    file.to_string()
                } else {
                    name.to_string()
                },
                file: file.to_string(),
                url: url.clone(),
                is_current: uid == current_uid,
            });
        }
    };

    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("- uid:") {
            flush(&mut items, &uid, &kind, &name, &file, &url, &current_uid);
            uid = rest.trim().to_string();
            kind.clear();
            name.clear();
            file.clear();
            url = None;
        } else if !uid.is_empty() {
            if let Some(r) = t.strip_prefix("type:") {
                kind = r.trim().to_string();
            } else if let Some(r) = t.strip_prefix("name:") {
                name = r.trim().trim_matches('\'').trim_matches('"').to_string();
            } else if let Some(r) = t.strip_prefix("file:") {
                file = r.trim().trim_matches('\'').trim_matches('"').to_string();
            } else if let Some(r) = t.strip_prefix("url:") {
                let u = r.trim().trim_matches('\'').trim_matches('"');
                if !u.is_empty() && u != "null" {
                    url = Some(u.to_string());
                }
            }
        }
    }
    flush(&mut items, &uid, &kind, &name, &file, &url, &current_uid);
    items
}

pub fn read_active_profile_name() -> String {
    list_profiles()
        .into_iter()
        .find(|p| p.is_current)
        .map(|p| p.name)
        .unwrap_or_else(|| "Нет активного конфига".to_string())
}

/// Finds the first `type: select` proxy-group name in a Clash YAML body, if any.
fn find_first_selector_group(body: &str) -> Option<String> {
    let mut current_name: Option<String> = None;
    let mut in_groups = false;
    for line in body.lines() {
        let trimmed = line.trim();
        if line.starts_with("proxy-groups:") {
            in_groups = true;
            continue;
        }
        if in_groups && !line.starts_with(' ') && !line.starts_with('\t') && !line.starts_with('-') && !trimmed.is_empty() {
            break;
        }
        if in_groups {
            if let Some(rest) = trimmed.strip_prefix("- name:") {
                current_name = Some(rest.trim().trim_matches('\'').trim_matches('"').to_string());
            } else if let Some(rest) = trimmed.strip_prefix("name:") {
                current_name = Some(rest.trim().trim_matches('\'').trim_matches('"').to_string());
            } else if let Some(rest) = trimmed.strip_prefix("type:") {
                if rest.trim().eq_ignore_ascii_case("select") {
                    if let Some(ref name) = current_name {
                        if !name.is_empty() {
                            return Some(name.clone());
                        }
                    }
                }
            }
        }
    }
    None
}

/// Builds a runtime clash-verge.yaml from a profile file + tuned TUN/DNS/sniffer header and hot-reloads Mihomo
pub fn activate_profile(profile: &ProfileEntry) -> Result<(), String> {
    let dir = verge_dir().ok_or("APPDATA not found")?;
    let src_path = dir.join("profiles").join(&profile.file);
    let raw = std::fs::read_to_string(&src_path).map_err(|e| e.to_string())?;
    let tun_on = is_tun_enabled();

    // Keep from `proxies:` onward and prepend our tuned base + DNS + sniffer.
    let body = if let Some(pos) = raw.find("\nproxies:") {
        &raw[pos + 1..]
    } else if raw.starts_with("proxies:") {
        &raw[..]
    } else {
        return Err("В конфиге не найдена секция proxies:".to_string());
    };

    let has_non_empty_rules = body.contains("\nrules:\n") && body.contains("MATCH,");
    let selector_group = find_first_selector_group(body);
    // If subscription has empty `rules: []` or no MATCH rule and no `type: select` group,
    // use `mode: global` so traffic actually routes through the selected server in GLOBAL!
    let mode = if !has_non_empty_rules && selector_group.is_none() {
        "global"
    } else {
        "rule"
    };

    let header = format!(
        r#"# Generated by Lord of the Traffic (GPUI)
mode: {mode}
mixed-port: 7897
allow-lan: false
log-level: warning
ipv6: false
external-controller: 127.0.0.1:9097
secret: {API_SECRET}
unified-delay: true
tcp-concurrent: true
find-process-mode: off
keep-alive-idle: 15
keep-alive-interval: 15
tun:
  enable: {tun_on}
  stack: system
  auto-route: true
  strict-route: true
  auto-detect-interface: true
  dns-hijack:
  - any:53
  - tcp://any:53
  mtu: 1400
dns:
  enable: true
  ipv6: false
  listen: 127.0.0.1:1053
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  fake-ip-filter-mode: blacklist
  use-system-hosts: true
  fake-ip-filter:
  - '*.lan'
  - '*.local'
  - '*.arpa'
  - '+.msftncsi.com'
  - '+.msftconnecttest.com'
  - 'time.*.com'
  - 'ntp.*.com'
  - '+.ntp.org'
  - 'stun.*.*'
  - '+.stun.*.*'
  default-nameserver:
  - 1.1.1.1
  - 8.8.8.8
  - 77.88.8.8
  proxy-server-nameserver:
  - https://dns.google/dns-query
  - https://1.1.1.1/dns-query
  - 77.88.8.8
  - 1.1.1.1
  direct-nameserver:
  - 77.88.8.8
  - 1.1.1.1
  nameserver:
  - https://1.1.1.1/dns-query
  - https://dns.google/dns-query
  - tls://1.1.1.1:853
  - tls://8.8.8.8:853
  - 77.88.8.8
profile:
  store-selected: true
sniffer:
  enable: true
  force-dns-mapping: true
  parse-pure-ip: true
  override-destination: false
  sniff:
    HTTP:
      ports: [80, 8080-8880]
      override-destination: true
    TLS:
      ports: [443, 8443]
    QUIC:
      ports: [443, 8443]
"#
    );

    let lan_and_quic = "- IP-CIDR,192.168.0.0/16,DIRECT,no-resolve\n- IP-CIDR,10.0.0.0/8,DIRECT,no-resolve\n- IP-CIDR,172.16.0.0/12,DIRECT,no-resolve\n- IP-CIDR,127.0.0.0/8,DIRECT,no-resolve\n- AND,((NETWORK,UDP),(DST-PORT,443)),REJECT\n";

    // Handle `rules:\n`, `rules: []`, or missing `rules:` cleanly
    let final_body = if let Some(rpos) = body.find("\nrules:\n") {
        let (before, after) = body.split_at(rpos + "\nrules:\n".len());
        if after.contains("MATCH,") {
            format!("{before}{lan_and_quic}{after}")
        } else if let Some(ref grp) = selector_group {
            format!("{before}{lan_and_quic}{after}\n- MATCH,{grp}\n")
        } else {
            format!("{before}{lan_and_quic}{after}")
        }
    } else if body.contains("\nrules: []") {
        if let Some(ref grp) = selector_group {
            body.replacen(
                "\nrules: []",
                &format!("\nrules:\n{lan_and_quic}- MATCH,{grp}"),
                1,
            )
        } else {
            body.to_string()
        }
    } else if let Some(ref grp) = selector_group {
        format!("{body}\nrules:\n{lan_and_quic}- MATCH,{grp}\n")
    } else {
        body.to_string()
    };

    let full_yaml = format!("{header}{final_body}");
    let runtime_path = dir.join("clash-verge.yaml");
    std::fs::write(&runtime_path, &full_yaml).map_err(|e| e.to_string())?;

    // Update current: in profiles.yaml
    let p_yaml = dir.join("profiles.yaml");
    if let Ok(ptxt) = std::fs::read_to_string(&p_yaml) {
        let updated: Vec<String> = ptxt
            .lines()
            .map(|l| {
                if l.starts_with("current:") {
                    format!("current: {}", profile.uid)
                } else {
                    l.to_string()
                }
            })
            .collect();
        let _ = std::fs::write(&p_yaml, updated.join("\n"));
    }

    // Ensure Mihomo is running (important on a fresh PC), then hot-reload via payload (bypasses SAFE_PATHS)
    if !is_core_alive() {
        ensure_core_running();
    }
    shared_agent()
        .put(&format!("{API_BASE}/configs?force=true"))
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .send_json(serde_json::json!({ "payload": full_yaml }))
        .map_err(|e| format!("Ошибка перезагрузки ядра: {e}"))?;

    Ok(())
}

/// Resets Mihomo to a clean empty config (used when the active or last profile is deleted)
pub fn reset_core_empty() {
    let Some(dir) = verge_dir() else { return };
    let starter = format!(
        "mode: rule\nmixed-port: 7897\nallow-lan: false\nlog-level: warning\nipv6: false\nexternal-controller: 127.0.0.1:9097\nsecret: {API_SECRET}\nproxies: []\nrules:\n- MATCH,DIRECT\n"
    );
    let _ = std::fs::write(dir.join("clash-verge.yaml"), &starter);
    let _ = shared_agent()
        .put(&format!("{API_BASE}/configs?force=true"))
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .send_json(serde_json::json!({ "payload": starter }));
}

pub fn delete_profile(uid: &str, file: &str) -> Result<bool, String> {
    let dir = verge_dir().ok_or("APPDATA not found")?;
    let _ = std::fs::remove_file(dir.join("profiles").join(file));
    let mut was_current = false;

    let p_yaml = dir.join("profiles.yaml");
    if let Ok(text) = std::fs::read_to_string(&p_yaml) {
        let mut out_lines = Vec::new();
        let mut skipping = false;
        let target_marker = format!("- uid: {uid}");
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed == target_marker {
                skipping = true;
                continue;
            }
            if skipping {
                if trimmed.starts_with("- uid:") {
                    skipping = false;
                    out_lines.push(line.to_string());
                }
                continue;
            }
            if line.starts_with("current:") && line.trim() == format!("current: {uid}") {
                was_current = true;
                out_lines.push("current: ''".to_string());
            } else {
                out_lines.push(line.to_string());
            }
        }
        std::fs::write(&p_yaml, out_lines.join("\n")).map_err(|e| e.to_string())?;
    }
    let remaining = list_profiles();
    if was_current || remaining.is_empty() {
        reset_core_empty();
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn import_profile_from_url(url: &str) -> Result<ProfileEntry, String> {
    let url = url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("В буфере обмена нет ссылки http(s)://".to_string());
    }
    let dl_agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(12))
        .build();
    let content = dl_agent
        .get(url)
        .set("User-Agent", "clash-verge/v2.6.0")
        .call()
        .map_err(|e| format!("Не удалось скачать: {e}"))?
        .into_string()
        .map_err(|e| e.to_string())?;

    if !content.contains("proxies:") {
        return Err("Ссылка не вернула Clash YAML (нет секции proxies:)".to_string());
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let uid = format!("sub_{ts}");
    let file = format!("{uid}.yaml");
    let name = url
        .split('/')
        .last()
        .filter(|s| !s.is_empty() && s.len() < 36)
        .unwrap_or("Подписка")
        .split('?')
        .next()
        .unwrap_or("Подписка")
        .to_string();

    save_and_register_profile(&uid, "remote", &name, &file, Some(url.to_string()), &content)
}

pub fn import_profile_from_file(path: &std::path::Path) -> Result<ProfileEntry, String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if !content.contains("proxies:") {
        return Err("В файле нет секции proxies:".to_string());
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let uid = format!("loc_{ts}");
    let file = format!("{uid}.yaml");
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Config.yaml")
        .to_string();

    save_and_register_profile(&uid, "local", &name, &file, None, &content)
}

fn save_and_register_profile(
    uid: &str,
    kind: &str,
    name: &str,
    file: &str,
    url: Option<String>,
    content: &str,
) -> Result<ProfileEntry, String> {
    let dir = verge_dir().ok_or("APPDATA not found")?;
    let profiles_dir = dir.join("profiles");
    let _ = std::fs::create_dir_all(&profiles_dir);
    std::fs::write(profiles_dir.join(file), content).map_err(|e| e.to_string())?;

    let p_yaml = dir.join("profiles.yaml");
    let mut existing = std::fs::read_to_string(&p_yaml).unwrap_or_else(|_| {
        format!("# Profiles Config\ncurrent: {uid}\nitems:\n")
    });
    let mut block = format!("\n- uid: {uid}\n  type: {kind}\n  name: {name}\n  file: {file}\n");
    if let Some(ref u) = url {
        block.push_str(&format!("  url: {u}\n"));
    }
    existing.push_str(&block);
    let _ = std::fs::write(&p_yaml, existing);

    let entry = ProfileEntry {
        uid: uid.to_string(),
        name: name.to_string(),
        file: file.to_string(),
        url,
        is_current: true,
    };
    activate_profile(&entry)?;
    Ok(entry)
}

pub fn open_config_folder() {
    if let Some(dir) = verge_dir() {
        let _ = Command::new("explorer.exe").arg(dir).spawn();
    }
}

pub fn pick_yaml_file_dialog() -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut buf = vec![0u16; 512];
    let filter: Vec<u16> = "YAML Config (*.yaml;*.yml)\0*.yaml;*.yml\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
    if unsafe { GetOpenFileNameW(&mut ofn) } != 0 {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

pub fn format_speed(bytes_per_sec: u64) -> String {
    if bytes_per_sec == 0 {
        return "0 B/s".to_string();
    }
    let b = bytes_per_sec as f64;
    if b < 1024.0 {
        format!("{bytes_per_sec} B/s")
    } else if b < 1024.0 * 1024.0 {
        format!("{:.1} KB/s", b / 1024.0)
    } else {
        format!("{:.2} MB/s", b / (1024.0 * 1024.0))
    }
}
