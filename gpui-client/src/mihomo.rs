use serde::Deserialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use windows_sys::Win32::Networking::WinInet::{
    InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ,
};

const API_BASE: &str = "http://127.0.0.1:9097";
const API_SECRET: &str = "set-your-secret";
const PROXY_ADDR: &str = "127.0.0.1:7897";
const DELAY_URL: &str = "https://www.gstatic.com/generate_204";
const DEFAULT_BYPASS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";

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

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(800))
        .timeout_read(Duration::from_millis(3000))
        .build()
}

pub fn spawn_traffic_stream(stats: Arc<TrafficStats>) {
    std::thread::spawn(move || {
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
                    std::thread::sleep(Duration::from_millis(1200));
                }
            }
        }
    });
}

pub fn fetch_proxies() -> Option<ProxiesSnapshot> {
    let resp: ProxiesResponse = agent()
        .get(&format!("{API_BASE}/proxies"))
        .set("Authorization", &format!("Bearer {API_SECRET}"))
        .call()
        .ok()?
        .into_json()
        .ok()?;

    // Pick first non-GLOBAL Selector group with members, or fall back to GLOBAL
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
    agent()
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
    match agent()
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
    agent()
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
    let ok = agent()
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
        RegCloseKey(hkey);
        res == 0 && data == 1
    }
}

pub fn set_proxy_enabled(enable: bool) {
    unsafe {
        let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) == 0 {
            let val_enable = to_wide("ProxyEnable");
            let dword: u32 = if enable { 1 } else { 0 };
            RegSetValueExW(
                hkey,
                val_enable.as_ptr(),
                0,
                REG_DWORD,
                &dword as *const u32 as *const u8,
                std::mem::size_of::<u32>() as u32,
            );
            if enable {
                let val_srv = to_wide("ProxyServer");
                let srv = to_wide(PROXY_ADDR);
                RegSetValueExW(
                    hkey,
                    val_srv.as_ptr(),
                    0,
                    REG_SZ,
                    srv.as_ptr() as *const u8,
                    (srv.len() * 2) as u32,
                );
                let val_ovr = to_wide("ProxyOverride");
                let ovr = to_wide(DEFAULT_BYPASS);
                RegSetValueExW(
                    hkey,
                    val_ovr.as_ptr(),
                    0,
                    REG_SZ,
                    ovr.as_ptr() as *const u8,
                    (ovr.len() * 2) as u32,
                );
            }
            RegCloseKey(hkey);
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

fn verge_dir() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(PathBuf::from(appdata).join("io.github.clash-verge-rev.clash-verge-rev"))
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

pub fn read_active_profile_name() -> String {
    let Some(dir) = verge_dir() else {
        return "Hiddify.yaml".to_string();
    };
    let path = dir.join("profiles.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return "Hiddify.yaml".to_string();
    };
    let mut current_uid = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("current:") {
            current_uid = rest.trim().to_string();
            break;
        }
    }
    if current_uid.is_empty() {
        return "Hiddify.yaml".to_string();
    }
    let mut in_item = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == format!("- uid: {current_uid}") {
            in_item = true;
        } else if in_item && trimmed.starts_with("- uid:") {
            break;
        } else if in_item {
            if let Some(name) = trimmed.strip_prefix("name:") {
                let clean = name.trim().trim_matches('\'').trim_matches('"');
                if !clean.is_empty() && clean != "null" {
                    return clean.to_string();
                }
            }
        }
    }
    "Hiddify.yaml".to_string()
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
