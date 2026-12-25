use std::process::Command;

use crate::sysinfo;

const C_RST: &str = "\x1b[0m";
const C_BLD: &str = "\x1b[1m";
const C_CYN: &str = "\x1b[1;36m";
const C_BLU: &str = "\x1b[1;34m";
const C_GRN: &str = "\x1b[1;32m";
const C_YLW: &str = "\x1b[1;33m";
const C_RED: &str = "\x1b[1;31m";
const C_DIM: &str = "\x1b[0;37m";

fn svc_badge(active: bool) -> String {
    if active {
        format!("{C_GRN}[ON]{C_RST}")
    } else {
        format!("{C_RED}[OFF]{C_RST}")
    }
}

fn led_badge(v: u8) -> String {
    if v > 0 {
        format!("{C_GRN}ON{C_RST}")
    } else {
        format!("{C_DIM}OFF{C_RST}")
    }
}

pub fn print_hud() {
    let model = sysinfo::read_model();
    let arch = std::env::consts::ARCH;
    let os_name = sysinfo::read_os_pretty_name();
    let kernel = Command::new("uname")
        .arg("-r")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "-".into());

    let mem = sysinfo::read_meminfo();
    let (up_str, load_str, _) = sysinfo::read_uptime_and_load();
    let (cpu_t, mdm_t) = sysinfo::read_thermal_zones();
    let disks = sysinfo::read_disks();
    let disk_root = disks
        .iter()
        .find(|d| d.mount == "/")
        .map(|d| format!("{} free / {} ({})", d.avail, d.size, d.pct))
        .unwrap_or_else(|| "-".into());

    let leds = sysinfo::read_leds();
    let svcs = sysinfo::read_services();
    let modem = sysinfo::read_modem_summary();
    let wifi = sysinfo::read_wifi_info();

    let ip_usb = sysinfo::read_ipv4_of("usb0");
    let ip_wifi = sysinfo::read_ipv4_of("wlan0");
    let ip_wwan = sysinfo::read_ipv4_of("wwan0");
    let ip_ts = sysinfo::read_ipv4_of("tailscale0");

    let header = format!("OPENSTICK HUD (RUST) :: {} ({})", model, arch);
    println!("{C_CYN}+----------------------------------------------------------------------------+{C_RST}");
    println!("{C_CYN}|{C_RST} {C_BLD}{:<74}{C_RST} {C_CYN}|{C_RST}", header);
    println!("{C_CYN}+----------------------------------------------------------------------------+{C_RST}");

    println!("{C_BLU}[HARDWARE]{C_RST}");
    println!(
        "  SoC / CPU : Qualcomm MSM8916 (4x Cortex-A53) · CPU {:.1}°C · Modem {:.1}°C",
        cpu_t, mdm_t
    );
    println!(
        "  Memory    : {}/{} MB used ({} MB avail) · ZRAM {}M used · Swap {}/{} MB",
        mem.used_mb, mem.total_mb, mem.avail_mb, mem.zram_used_mb, mem.swap_used_mb, mem.swap_total_mb
    );
    println!("  Storage   : eMMC 4GB · Root {}", disk_root);
    print!("  Radio/LED : WCN3620 Wi-Fi · QCOM LTE · LEDs:");
    for (name, _, val) in &leds {
        print!(" {}={}", name, led_badge(*val));
    }
    println!();

    println!("{C_BLU}[SOFTWARE & LAYANAN]{C_RST}");
    println!(
        "  OS/Kernel : {} · Linux {} · Up {} (Load {})",
        os_name, kernel, up_str, load_str
    );
    println!(
        "  Stack     : openstick-hub v{} (Rust Static, 0 PHP/Lighttpd)",
        env!("CARGO_PKG_VERSION")
    );
    print!("  Services  :");
    for (name, st) in &svcs {
        print!(" {}={}", name, svc_badge(st == "active"));
    }
    println!();

    println!("{C_BLU}[JARINGAN & FITUR AKTIF]{C_RST}");
    println!(
        "  4G LTE    : {} · {} ({}) · Sinyal {} · IP {}",
        modem.operator, modem.state, modem.access_tech, modem.signal, ip_wwan
    );
    println!(
        "  LAN / VPN : USB {} · Wi-Fi {} ({}) · TS {}",
        ip_usb,
        ip_wifi,
        if wifi.mode == "sta" {
            format!("STA:{}", wifi.sta_ssid)
        } else {
            wifi.ssid
        },
        if ip_ts == "-" { "logged-out" } else { &ip_ts }
    );
    println!(
        "  Web GUI   : {C_YLW}http://192.168.5.1/{C_RST} | {C_YLW}http://192.168.4.1/{C_RST} | Guide: {C_YLW}/guide/{C_RST}"
    );
    println!("  Commands  : {C_GRN}hud{C_RST} · {C_GRN}mmcli -m 0{C_RST} · {C_GRN}systemctl status openstick-hub{C_RST}");
    println!("{C_CYN}+----------------------------------------------------------------------------+{C_RST}");
}
