use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::store::{now_unix, MetricSample};

#[derive(Debug, Clone, Default)]
pub struct MemInfo {
    pub total_mb: u64,
    pub used_mb: u64,
    pub avail_mb: u64,
    pub swap_total_mb: u64,
    pub swap_used_mb: u64,
    pub zram_used_mb: u64,
}

#[derive(Debug, Clone)]
pub struct DiskEntry {
    pub size: String,
    pub avail: String,
    pub pct: String,
    pub mount: String,
}

#[derive(Debug, Clone, Default)]
pub struct WifiInfo {
    pub ssid: String,
    pub psk: String,
    pub mode: String, // "ap" | "sta" | "off"
    pub sta_ssid: String,
    pub def_route: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WifiNet {
    pub inuse: bool,
    pub ssid: String,
    pub sig: i32,
    pub sec: String,
}

#[derive(Debug, Clone, Default)]
pub struct ModemSummary {
    pub own: String,
    pub operator: String,
    pub state: String,
    pub access_tech: String,
    pub signal: String,
}

#[derive(Debug, Clone)]
pub struct SystemStatus {
    pub mem: MemInfo,
    pub disks: Vec<DiskEntry>,
    pub uptime_str: String,
    pub load_str: String,
    pub cpu_temp: f64,
    pub modem_temp: f64,
    pub net_ifaces: Vec<(String, String)>,
    pub modem: ModemSummary,
    pub services: Vec<(String, String)>,
    pub leds: Vec<(String, String, u8)>, // (sysfs_name, label, val)
    pub tailscale_out: String,
    pub wifi: WifiInfo,
}

#[derive(Debug, Clone, Default)]
pub struct SimPageData {
    pub modem_json: Value,
    pub sim_json: Value,
    pub ussd_json: Value,
    pub sms_items: Vec<Value>,
    pub call_items: Vec<Value>,
}

fn run_cmd(bin: &str, args: &[&str]) -> (i32, String) {
    match Command::new(bin)
        .args(args)
        .env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin")
        .output()
    {
        Ok(o) => {
            let rc = o.status.code().unwrap_or(1);
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            let err = String::from_utf8_lossy(&o.stderr);
            if !err.trim().is_empty() {
                if !s.is_empty() && !s.ends_with('\n') {
                    s.push('\n');
                }
                s.push_str(&err);
            }
            (rc, s.trim().to_string())
        }
        Err(e) => (127, format!("Command error ({bin}): {e}")),
    }
}

fn run_cmd_stdout(bin: &str, args: &[&str]) -> (i32, String) {
    match Command::new(bin)
        .args(args)
        .env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin")
        .output()
    {
        Ok(o) => (
            o.status.code().unwrap_or(1),
            String::from_utf8_lossy(&o.stdout).trim().to_string(),
        ),
        Err(_) => (127, String::new()),
    }
}

pub fn read_meminfo() -> MemInfo {
    let raw = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut kv: BTreeMap<&str, u64> = BTreeMap::new();
    for line in raw.lines() {
        if let Some((k, rest)) = line.split_once(':') {
            if let Some(num) = rest.split_whitespace().next() {
                if let Ok(v) = num.parse::<u64>() {
                    kv.insert(k.trim(), v);
                }
            }
        }
    }
    let total_kb = *kv.get("MemTotal").unwrap_or(&0);
    let avail_kb = *kv
        .get("MemAvailable")
        .or_else(|| kv.get("MemFree"))
        .unwrap_or(&0);
    let swap_total_kb = *kv.get("SwapTotal").unwrap_or(&0);
    let swap_free_kb = *kv.get("SwapFree").unwrap_or(&0);

    let total_mb = (total_kb + 512) / 1024;
    let avail_mb = (avail_kb + 512) / 1024;
    let used_mb = total_mb.saturating_sub(avail_mb);
    let swap_total_mb = (swap_total_kb + 512) / 1024;
    let swap_used_mb = (swap_total_kb.saturating_sub(swap_free_kb) + 512) / 1024;

    let mut zram_used_mb = 0u64;
    if let Ok(swaps) = fs::read_to_string("/proc/swaps") {
        for line in swaps.lines() {
            if line.contains("zram") {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 4 {
                    if let Ok(used_kb) = cols[3].parse::<u64>() {
                        zram_used_mb += (used_kb + 512) / 1024;
                    }
                }
            }
        }
    }

    MemInfo {
        total_mb,
        used_mb,
        avail_mb,
        swap_total_mb,
        swap_used_mb,
        zram_used_mb,
    }
}

pub fn read_self_rss_kb() -> u64 {
    if let Ok(s) = fs::read_to_string("/proc/self/status") {
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                if let Some(num) = rest.split_whitespace().next() {
                    if let Ok(kb) = num.parse::<u64>() {
                        return kb;
                    }
                }
            }
        }
    }
    0
}

pub fn read_hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .or_else(|_| fs::read_to_string("/proc/sys/kernel/hostname"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "openstick".into())
}

pub fn read_model() -> String {
    fs::read_to_string("/proc/device-tree/model")
        .ok()
        .map(|s| s.trim_matches('\0').trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "OpenStick MSM8916".into())
}

pub fn read_os_pretty_name() -> String {
    if let Ok(s) = fs::read_to_string("/etc/os-release") {
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim().trim_matches('"').to_string();
            }
        }
    }
    "Debian GNU/Linux".into()
}

pub fn read_uptime_and_load() -> (String, String, f64) {
    let up_raw = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let up_secs = up_raw
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    let hours = up_secs / 3600;
    let mins = (up_secs % 3600) / 60;
    let up_str = format!("{}j {}m", hours, mins);

    let load_raw = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let parts: Vec<&str> = load_raw.split_whitespace().take(3).collect();
    let load1 = parts
        .first()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let load_str = if parts.is_empty() {
        "-".into()
    } else {
        parts.join(" ")
    };
    (up_str, load_str, (load1 * 100.0).round() / 100.0)
}

pub fn read_thermal_zones() -> (f64, f64) {
    let mut by_name: BTreeMap<String, f64> = BTreeMap::new();
    let mut by_idx: BTreeMap<usize, f64> = BTreeMap::new();

    if let Ok(rd) = fs::read_dir("/sys/class/thermal") {
        for entry in rd.flatten() {
            let fname = entry.file_name().to_string_lossy().into_owned();
            if let Some(idx_s) = fname.strip_prefix("thermal_zone") {
                if let Ok(idx) = idx_s.parse::<usize>() {
                    let p = entry.path();
                    let tname = fs::read_to_string(p.join("type"))
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let tval = fs::read_to_string(p.join("temp"))
                        .unwrap_or_default()
                        .trim()
                        .parse::<i64>()
                        .unwrap_or(0);
                    let deg = ((tval as f64) / 1000.0 * 10.0).round() / 10.0;
                    by_idx.insert(idx, deg);
                    if !tname.is_empty() {
                        by_name.insert(tname, deg);
                    }
                }
            }
        }
    }

    let cpu_temp = by_name
        .get("cpu0-1-thermal")
        .or_else(|| by_name.get("cpu-thermal"))
        .or_else(|| by_name.get("x86_pkg_temp"))
        .or_else(|| {
            by_name
                .iter()
                .find(|(k, _)| k.to_lowercase().contains("cpu"))
                .map(|(_, v)| v)
        })
        .or_else(|| by_idx.get(&4))
        .or_else(|| by_idx.get(&0))
        .copied()
        .unwrap_or(0.0);

    let modem_temp = by_name
        .get("modem-thermal")
        .or_else(|| {
            by_name
                .iter()
                .find(|(k, _)| k.to_lowercase().contains("modem"))
                .map(|(_, v)| v)
        })
        .or_else(|| by_idx.get(&0))
        .copied()
        .unwrap_or(cpu_temp);

    (cpu_temp, modem_temp)
}

pub fn read_wwan_traffic() -> (u64, u64) {
    for iface in ["wwan0", "rmnet0", "usb0"] {
        let base = format!("/sys/class/net/{iface}/statistics");
        if Path::new(&base).exists() {
            let rx = fs::read_to_string(format!("{base}/rx_bytes"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let tx = fs::read_to_string(format!("{base}/tx_bytes"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            return (rx, tx);
        }
    }
    (0, 0)
}

pub fn collect_metric_sample() -> MetricSample {
    let mem = read_meminfo();
    let (cpu_temp, modem_temp) = read_thermal_zones();
    let (_, _, load1) = read_uptime_and_load();
    let (rx_bytes, tx_bytes) = read_wwan_traffic();
    MetricSample {
        ts: now_unix() as i64,
        ram_used: mem.used_mb,
        ram_avail: mem.avail_mb,
        swap_used: mem.swap_used_mb,
        cpu_temp,
        modem_temp,
        load1,
        rx_bytes,
        tx_bytes,
    }
}

pub fn read_disks() -> Vec<DiskEntry> {
    let (_, mut out) = run_cmd_stdout("df", &["-h", "/", "/boot"]);
    if out.is_empty() {
        let (_, o2) = run_cmd_stdout("df", &["-h", "/"]);
        out = o2;
    }
    let mut res = Vec::new();
    let mut seen_mounts = Vec::new();
    for line in out.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 6 && cols[0].starts_with('/') {
            let mnt = cols[5].to_string();
            if seen_mounts.contains(&mnt) {
                continue;
            }
            seen_mounts.push(mnt.clone());
            res.push(DiskEntry {
                size: cols[1].to_string(),
                avail: cols[3].to_string(),
                pct: cols[4].to_string(),
                mount: mnt,
            });
        }
    }
    res
}

pub fn read_net_ifaces() -> Vec<(String, String)> {
    let (_, out) = run_cmd_stdout("ip", &["-brief", "addr"]);
    let mut list = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 && parts[0] != "lo" && !parts[0].starts_with("wwan1") {
            let val = if parts.len() >= 3 {
                parts[2..].join(" ")
            } else {
                parts[1].to_string()
            };
            list.push((parts[0].to_string(), val));
        }
    }
    list
}

pub fn read_ipv4_of(iface: &str) -> String {
    let (_, out) = run_cmd_stdout("ip", &["-4", "-brief", "addr", "show", iface]);
    out.split_whitespace()
        .nth(2)
        .unwrap_or("-")
        .to_string()
}

pub fn detect_modem_id() -> String {
    let (_, out) = run_cmd_stdout("mmcli", &["-L"]);
    for token in out.split_whitespace() {
        if let Some(idx) = token.strip_prefix("/org/freedesktop/ModemManager1/Modem/") {
            let digits: String = idx.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                return digits;
            }
        }
    }
    "0".into()
}

pub fn read_modem_summary() -> ModemSummary {
    let mid = detect_modem_id();
    let (_, out) = run_cmd_stdout("mmcli", &["-m", &mid]);
    let mut m = ModemSummary {
        own: "-".into(),
        operator: "-".into(),
        state: "-".into(),
        access_tech: "-".into(),
        signal: "-".into(),
    };
    for line in out.lines() {
        if let Some((_, rhs)) = line.split_once('|') {
            if let Some((k, v)) = rhs.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if val.is_empty() {
                    continue;
                }
                match key {
                    "own" => m.own = val.to_string(),
                    "operator name" => m.operator = val.to_string(),
                    "state" => m.state = val.to_string(),
                    "access tech" => m.access_tech = val.to_string(),
                    "signal quality" => m.signal = val.to_string(),
                    _ => {}
                }
            }
        }
    }
    m
}

pub fn read_services() -> Vec<(String, String)> {
    let names = [
        "AdGuardHome",
        "tailscaled",
        "ModemManager",
        "openstick-hub",
        "zram-swap",
    ];
    names
        .iter()
        .map(|&sn| {
            let (_, out) = run_cmd_stdout("systemctl", &["is-active", sn]);
            let st = if out.is_empty() {
                "inactive".into()
            } else {
                out
            };
            (sn.to_string(), st)
        })
        .collect()
}

pub fn control_service(op: &str, svc: &str) -> Result<String, String> {
    if !matches!(op, "start" | "stop" | "restart") {
        return Err("Operasi service tidak valid.".into());
    }
    if !matches!(svc, "AdGuardHome" | "tailscaled" | "ModemManager") {
        return Err("Service tidak diizinkan.".into());
    }
    let (rc, out) = run_cmd("systemctl", &[op, svc]);
    if rc == 0 {
        Ok(format!("Perintah {op} {svc} dijalankan."))
    } else {
        Err(format!("Gagal {op} {svc}: {out}"))
    }
}

pub fn read_leds() -> Vec<(String, String, u8)> {
    let defaults = [
        ("red:power", "Merah (Power)"),
        ("green:wlan", "Hijau (Wi-Fi)"),
        ("blue:wan", "Biru (WAN)"),
    ];
    let mut found = Vec::new();
    for (name, label) in defaults {
        let p = format!("/sys/class/leds/{name}/brightness");
        if Path::new(&p).exists() {
            let v = fs::read_to_string(&p)
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .map(|n| if n > 0 { 1 } else { 0 })
                .unwrap_or(0);
            found.push((name.to_string(), label.to_string(), v));
        }
    }
    if found.is_empty() {
        // Fallback: discover up to 4 LEDs present on this OpenStick board
        if let Ok(rd) = fs::read_dir("/sys/class/leds") {
            let mut entries: Vec<String> = rd
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.contains("mmc") && !n.contains("capslock") && !n.contains("numlock"))
                .collect();
            entries.sort();
            for name in entries.into_iter().take(4) {
                let p = format!("/sys/class/leds/{name}/brightness");
                let v = fs::read_to_string(&p)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .map(|n| if n > 0 { 1 } else { 0 })
                    .unwrap_or(0);
                found.push((name.clone(), name, v));
            }
        }
    }
    found
}

pub fn set_led(led: &str, val: &str) -> Result<(), String> {
    if !matches!(val, "0" | "1") {
        return Err("Nilai LED harus 0 atau 1.".into());
    }
    if led.is_empty() || led.contains('/') || led.contains("..") {
        return Err("Nama LED tidak valid.".into());
    }
    let dir = Path::new("/sys/class/leds").join(led);
    let bright = dir.join("brightness");
    if !bright.exists() {
        return Err(format!("LED {led} tidak ditemukan."));
    }
    let _ = fs::write(dir.join("trigger"), "none");
    fs::write(&bright, val).map_err(|e| format!("Gagal mengatur LED {led}: {e}"))
}

pub fn tailscale_status() -> String {
    let (_, out) = run_cmd("tailscale", &["status", "--self=true", "--peers=false"]);
    if out.contains("Command error") {
        String::new()
    } else {
        out
    }
}

pub fn tailscale_up() -> String {
    let (_, out) = run_cmd("timeout", &["8", "tailscale", "up", "--timeout=5s"]);
    if out.is_empty() {
        "Tailscale login dicek.".into()
    } else {
        out
    }
}

fn find_ap_conn_name() -> String {
    let (_, out) = run_cmd_stdout("nmcli", &["-t", "-f", "NAME,TYPE", "con", "show"]);
    let mut fallback = "hotspot".to_string();
    for line in out.lines() {
        if let Some((name, typ)) = line.rsplit_once(':') {
            if name == "hotspot" {
                return "hotspot".into();
            }
            if typ == "802-11-wireless" {
                let (_, mode) = run_cmd_stdout(
                    "nmcli",
                    &["-g", "802-11-wireless.mode", "con", "show", name],
                );
                if mode == "ap" {
                    fallback = name.to_string();
                }
            }
        }
    }
    fallback
}

pub fn read_wifi_info() -> WifiInfo {
    let ap_conn = find_ap_conn_name();
    let (_, ssid_raw) = run_cmd_stdout(
        "nmcli",
        &["-s", "-g", "802-11-wireless.ssid", "con", "show", &ap_conn],
    );
    let (_, psk_raw) = run_cmd_stdout(
        "nmcli",
        &[
            "-s",
            "-g",
            "802-11-wireless-security.psk",
            "con",
            "show",
            &ap_conn,
        ],
    );
    let ssid = unescape_nmcli(&ssid_raw);
    let psk = unescape_nmcli(&psk_raw);

    let (_, active_cons) = run_cmd_stdout("nmcli", &["-t", "-f", "NAME", "con", "show", "--active"]);
    let mut mode = "off".to_string();
    let mut sta_ssid = String::new();

    if active_cons.lines().any(|l| l.trim() == ap_conn) {
        mode = "ap".into();
    } else {
        let (_, dev_st) = run_cmd_stdout("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "dev", "status"]);
        if dev_st
            .lines()
            .any(|l| l.starts_with("wlan0:wifi:connected"))
        {
            mode = "sta".into();
            let (_, gcon) =
                run_cmd_stdout("nmcli", &["-t", "-f", "GENERAL.CONNECTION", "dev", "show", "wlan0"]);
            let conn = gcon
                .lines()
                .find_map(|l| l.strip_prefix("GENERAL.CONNECTION:"))
                .unwrap_or("")
                .trim()
                .to_string();
            if conn == "wifi-sta" {
                let (_, s) = run_cmd_stdout(
                    "nmcli",
                    &["-s", "-g", "802-11-wireless.ssid", "con", "show", "wifi-sta"],
                );
                sta_ssid = if s.is_empty() {
                    "wifi-sta".into()
                } else {
                    unescape_nmcli(&s)
                };
            } else {
                sta_ssid = conn;
            }
        }
    }

    let (_, route) = run_cmd_stdout("ip", &["-4", "route", "show", "default"]);
    let def_route = route.lines().next().unwrap_or("").to_string();

    WifiInfo {
        ssid: if ssid.is_empty() {
            "Openstick".into()
        } else {
            ssid
        },
        psk,
        mode,
        sta_ssid,
        def_route,
    }
}

fn unescape_nmcli(s: &str) -> String {
    s.replace("\\:", ":").replace("\\\\", "\\")
}

pub fn wifi_set_ap(ssid: &str, psk: &str) -> Result<(), String> {
    let ap_conn = find_ap_conn_name();
    let (rc, out) = run_cmd(
        "nmcli",
        &[
            "con",
            "modify",
            &ap_conn,
            "connection.autoconnect",
            "yes",
            "802-11-wireless.ssid",
            ssid,
            "802-11-wireless-security.key-mgmt",
            "wpa-psk",
            "802-11-wireless-security.psk",
            psk,
        ],
    );
    if rc != 0 {
        return Err(out);
    }
    let ap_bg = ap_conn.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(1));
        let _ = run_cmd("nmcli", &["con", "down", "wifi-sta"]);
        let _ = run_cmd("nmcli", &["con", "down", &ap_bg]);
        let _ = run_cmd("nmcli", &["con", "up", &ap_bg]);
    });
    Ok(())
}

pub fn wifi_scan() -> Vec<WifiNet> {
    let ap_conn = find_ap_conn_name();
    let (_, active_cons) = run_cmd_stdout("nmcli", &["-t", "-f", "NAME", "con", "show", "--active"]);
    let was_ap = active_cons.lines().any(|l| l.trim() == ap_conn);
    if was_ap {
        let _ = run_cmd("nmcli", &["con", "down", &ap_conn]);
        thread::sleep(Duration::from_secs(1));
    }
    let _ = run_cmd("nmcli", &["dev", "wifi", "rescan", "ifname", "wlan0"]);
    thread::sleep(Duration::from_secs(2));
    let (_, out) = run_cmd_stdout(
        "nmcli",
        &[
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "dev",
            "wifi",
            "list",
            "ifname",
            "wlan0",
        ],
    );
    if was_ap {
        let _ = run_cmd("nmcli", &["con", "up", &ap_conn]);
    }

    let mut by_ssid: BTreeMap<String, WifiNet> = BTreeMap::new();
    for line in out.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let cols = split_unescaped_colons(line);
        if cols.len() < 4 {
            continue;
        }
        let inuse = cols[0].trim() == "*";
        let ssid = unescape_nmcli(&cols[1]);
        let sig = cols[2].trim().parse::<i32>().unwrap_or(0);
        let sec_raw = unescape_nmcli(cols[3].trim());
        if ssid.is_empty() || (inuse && sig == 0) {
            continue;
        }
        let sec = if sec_raw.is_empty() {
            "Open".into()
        } else {
            sec_raw
        };
        match by_ssid.get(&ssid) {
            Some(prev) if prev.sig >= sig => {}
            _ => {
                by_ssid.insert(
                    ssid.clone(),
                    WifiNet {
                        inuse,
                        ssid,
                        sig,
                        sec,
                    },
                );
            }
        }
    }
    let mut nets: Vec<WifiNet> = by_ssid.into_values().collect();
    nets.sort_by(|a, b| b.sig.cmp(&a.sig));
    nets
}

fn split_unescaped_colons(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut esc = false;
    for ch in line.chars() {
        if esc {
            cur.push('\\');
            cur.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == ':' {
            cols.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    if esc {
        cur.push('\\');
    }
    cols.push(cur);
    cols
}

pub fn wifi_connect_sta(ssid: &str, psk: &str) -> Result<(), String> {
    let ap_conn = find_ap_conn_name();
    let _ = run_cmd("nmcli", &["con", "modify", &ap_conn, "connection.autoconnect", "no"]);
    let _ = run_cmd("nmcli", &["con", "down", &ap_conn]);
    let _ = run_cmd("nmcli", &["con", "delete", "wifi-sta"]);
    thread::sleep(Duration::from_secs(1));
    let _ = run_cmd("nmcli", &["dev", "wifi", "rescan", "ifname", "wlan0"]);

    let (rc, out) = if !psk.is_empty() {
        run_cmd(
            "nmcli",
            &[
                "--wait", "20", "dev", "wifi", "connect", ssid, "password", psk, "ifname", "wlan0",
                "name", "wifi-sta",
            ],
        )
    } else {
        run_cmd(
            "nmcli",
            &[
                "--wait", "20", "dev", "wifi", "connect", ssid, "ifname", "wlan0", "name",
                "wifi-sta",
            ],
        )
    };

    if rc == 0 {
        let _ = run_cmd(
            "nmcli",
            &[
                "con",
                "modify",
                "wifi-sta",
                "ipv4.route-metric",
                "500",
                "connection.autoconnect",
                "yes",
                "connection.autoconnect-priority",
                "10",
            ],
        );
        let _ = run_cmd("nmcli", &["con", "up", "wifi-sta"]);
        return Ok(());
    }

    let _ = run_cmd("nmcli", &["con", "delete", "wifi-sta"]);
    let _ = run_cmd("nmcli", &["con", "modify", &ap_conn, "connection.autoconnect", "yes"]);
    let _ = run_cmd("nmcli", &["con", "up", &ap_conn]);
    Err(out)
}

pub fn wifi_return_ap() -> Result<(), String> {
    let ap_conn = find_ap_conn_name();
    let _ = run_cmd("nmcli", &["con", "modify", "wifi-sta", "connection.autoconnect", "no"]);
    let _ = run_cmd("nmcli", &["con", "down", "wifi-sta"]);
    let _ = run_cmd("nmcli", &["con", "modify", &ap_conn, "connection.autoconnect", "yes"]);
    let (rc, out) = run_cmd("nmcli", &["con", "up", &ap_conn]);
    if rc == 0 {
        Ok(())
    } else {
        Err(out)
    }
}

pub fn read_sim_page() -> SimPageData {
    let mid = detect_modem_id();
    let (_, mj) = run_cmd_stdout("mmcli", &["-m", &mid, "-J"]);
    let modem_json: Value = serde_json::from_str(&mj).unwrap_or(Value::Object(Default::default()));

    // Detect SIM path from modem JSON, fallback to 0
    let sim_id = modem_json
        .pointer("/modem/generic/sim")
        .and_then(|v| v.as_str())
        .and_then(|p| p.rsplit('/').next())
        .filter(|s| s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty())
        .unwrap_or("0");
    let (_, sj) = run_cmd_stdout("mmcli", &["-i", sim_id, "-J"]);
    let sim_json: Value = serde_json::from_str(&sj).unwrap_or(Value::Object(Default::default()));

    let (_, uj) = run_cmd_stdout("mmcli", &["-m", &mid, "--3gpp-ussd-status", "-J"]);
    let ussd_json: Value = serde_json::from_str(&uj).unwrap_or(Value::Object(Default::default()));

    let (_, sms_list) = run_cmd_stdout("mmcli", &["-m", &mid, "--messaging-list-sms"]);
    let mut sms_paths: Vec<String> = sms_list
        .split_whitespace()
        .filter(|t| t.starts_with("/org/freedesktop/ModemManager1/SMS/"))
        .map(|s| s.to_string())
        .collect();
    if sms_paths.len() > 15 {
        let drop_n = sms_paths.len() - 15;
        sms_paths.drain(0..drop_n);
    }
    let mut sms_items = Vec::new();
    for p in sms_paths {
        let (_, sj_item) = run_cmd_stdout("mmcli", &["-s", &p, "-J"]);
        if let Ok(v) = serde_json::from_str::<Value>(&sj_item) {
            if let Some(sms) = v.get("sms") {
                sms_items.push(sms.clone());
            }
        }
    }
    sms_items.reverse();

    let (_, call_list) = run_cmd_stdout("mmcli", &["-m", &mid, "--voice-list-calls"]);
    let mut call_items = Vec::new();
    for t in call_list
        .split_whitespace()
        .filter(|t| t.starts_with("/org/freedesktop/ModemManager1/Call/"))
    {
        let (_, cj_item) = run_cmd_stdout("mmcli", &["-o", t, "-J"]);
        if let Ok(v) = serde_json::from_str::<Value>(&cj_item) {
            if let Some(c) = v.get("call") {
                call_items.push(c.clone());
            }
        }
    }

    SimPageData {
        modem_json,
        sim_json,
        ussd_json,
        sms_items,
        call_items,
    }
}

pub fn sms_send(num: &str, msg: &str) -> Result<(), String> {
    let mid = detect_modem_id();
    let safe_msg = msg
        .replace(['\r', '\n'], " ")
        .replace('\'', "’");
    let arg = format!("text='{safe_msg}',number='{num}'");
    let (rc, out) = run_cmd("mmcli", &["-m", &mid, &format!("--messaging-create-sms={arg}")]);
    if rc != 0 {
        return Err(out);
    }
    let sid = out
        .split_whitespace()
        .find_map(|t| t.rsplit_once("/SMS/").map(|(_, d)| d))
        .map(|d| d.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Gagal membuat SMS: {out}"))?;
    let (rc2, out2) = run_cmd("mmcli", &["-s", &sid, "--send"]);
    if rc2 == 0 {
        Ok(())
    } else {
        Err(out2)
    }
}

pub fn sms_delete(sid: &str) -> Result<(), String> {
    let mid = detect_modem_id();
    let (rc, out) = run_cmd("mmcli", &["-m", &mid, &format!("--messaging-delete-sms={sid}")]);
    if rc == 0 {
        Ok(())
    } else {
        Err(out)
    }
}

pub fn ussd_init(code: &str) -> (i32, String) {
    let mid = detect_modem_id();
    let (_, st) = run_cmd_stdout("mmcli", &["-m", &mid, "--3gpp-ussd-status", "-J"]);
    if st.contains("\"status\":\"active\"") {
        let _ = run_cmd("mmcli", &["-m", &mid, "--3gpp-ussd-cancel"]);
    }
    let (mut rc, mut out) = run_cmd(
        "timeout",
        &["18", "mmcli", "-m", &mid, &format!("--3gpp-ussd-initiate={code}")],
    );
    if rc != 0 {
        let _ = run_cmd("mmcli", &["-m", &mid, "--3gpp-ussd-cancel"]);
        if rc == 124 {
            out = "Timeout: jaringan/modem tidak merespons USSD dalam 18 detik.".into();
            rc = 1;
        }
    }
    (rc, out)
}

pub fn ussd_respond(rep: &str) -> (i32, String) {
    let mid = detect_modem_id();
    let safe_rep = rep.replace(['\r', '\n'], " ");
    let (mut rc, mut out) = run_cmd(
        "timeout",
        &[
            "18",
            "mmcli",
            "-m",
            &mid,
            &format!("--3gpp-ussd-respond={safe_rep}"),
        ],
    );
    if rc != 0 {
        let _ = run_cmd("mmcli", &["-m", &mid, "--3gpp-ussd-cancel"]);
        if rc == 124 {
            out = "Timeout: jaringan/modem tidak merespons balasan USSD dalam 18 detik.".into();
            rc = 1;
        }
    }
    (rc, out)
}

pub fn ussd_cancel() -> Result<(), String> {
    let mid = detect_modem_id();
    let (rc, out) = run_cmd("mmcli", &["-m", &mid, "--3gpp-ussd-cancel"]);
    if rc == 0 {
        return Ok(());
    }
    let (_, st) = run_cmd_stdout("mmcli", &["-m", &mid, "--3gpp-ussd-status", "-J"]);
    if st.contains("\"status\":\"idle\"") {
        return Ok(());
    }
    Err(out)
}

pub fn call_dial(num: &str) -> Result<(), String> {
    let mid = detect_modem_id();
    let (rc, out) = run_cmd(
        "mmcli",
        &["-m", &mid, &format!("--voice-create-call=number='{num}'")],
    );
    if rc != 0 {
        return Err(out);
    }
    let cid = out
        .split_whitespace()
        .find_map(|t| t.rsplit_once("/Call/").map(|(_, d)| d))
        .map(|d| d.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Gagal membuat panggilan: {out}"))?;
    let (rc2, out2) = run_cmd("mmcli", &["-o", &cid, "--start"]);
    if rc2 == 0 {
        Ok(())
    } else {
        Err(out2)
    }
}

pub fn call_action(op: &str, cid: &str) -> Result<(), String> {
    let mid = detect_modem_id();
    let (rc, out) = match op {
        "accept" => run_cmd("mmcli", &["-o", cid, "--accept"]),
        "hangup" => run_cmd("mmcli", &["-o", cid, "--hangup"]),
        "del" => run_cmd("mmcli", &["-m", &mid, &format!("--voice-delete-call={cid}")]),
        _ => return Err("Operasi call tidak valid.".into()),
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(out)
    }
}

pub fn call_dtmf(cid: &str, dig: &str) -> Result<(), String> {
    let (rc, out) = run_cmd("mmcli", &["-o", cid, &format!("--send-dtmf={dig}")]);
    if rc == 0 {
        Ok(())
    } else {
        Err(out)
    }
}

pub fn modem_set_mode(mode: &str) -> Result<(), String> {
    let mid = detect_modem_id();
    let (rc, out) = match mode {
        "4g" => run_cmd("mmcli", &["-m", &mid, "--set-allowed-modes=4g"]),
        "auto" => run_cmd(
            "mmcli",
            &[
                "-m",
                &mid,
                "--set-allowed-modes=2g|3g|4g",
                "--set-preferred-mode=4g",
            ],
        ),
        _ => return Err("Mode modem tidak valid.".into()),
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(out)
    }
}

pub fn system_reboot() {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(1));
        let _ = Command::new("systemctl")
            .arg("reboot")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

pub fn read_system_status() -> SystemStatus {
    let mem = read_meminfo();
    let disks = read_disks();
    let (uptime_str, load_str, _) = read_uptime_and_load();
    let (cpu_temp, modem_temp) = read_thermal_zones();
    let net_ifaces = read_net_ifaces();
    let modem = read_modem_summary();
    let services = read_services();
    let leds = read_leds();
    let tailscale_out = tailscale_status();
    let wifi = read_wifi_info();

    SystemStatus {
        mem,
        disks,
        uptime_str,
        load_str,
        cpu_temp,
        modem_temp,
        net_ifaces,
        modem,
        services,
        leds,
        tailscale_out,
        wifi,
    }
}
