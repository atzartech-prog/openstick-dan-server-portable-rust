use chrono::{DateTime, Local};

use crate::fm::{default_home, FmListResult};
use crate::rss::is_safe_http_url;
use crate::store::{AuditEntry, MetricSample, Note, RssFeed, RssItem};
use crate::svg::{render_svg_chart, ChartSeries};
use crate::sysinfo::{SimPageData, SystemStatus};

pub fn h(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn safe_url(u: &str) -> String {
    if is_safe_http_url(u) {
        u.trim().to_string()
    } else {
        "#".into()
    }
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn fmt_size(b: u64) -> String {
    if b < 1024 {
        format!("{b} B")
    } else if b < 1_048_576 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else if b < 1_073_741_824 {
        format!("{:.2} MB", b as f64 / 1_048_576.0)
    } else {
        format!("{:.2} GB", b as f64 / 1_073_741_824.0)
    }
}

fn page_head(title: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{}</title>
<style>
*{{box-sizing:border-box}}
body{{margin:0;font-family:system-ui,-apple-system,sans-serif;background:#0f172a;color:#e2e8f0;font-size:14px;line-height:1.45}}
a{{color:#38bdf8;text-decoration:none}}
a:hover{{text-decoration:underline}}
.wrap{{max-width:960px;margin:0 auto;padding:14px}}
.top{{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:8px;margin-bottom:12px;padding-bottom:10px;border-bottom:1px solid #1e293b}}
h1{{font-size:18px;margin:0;color:#f8fafc}}
h2{{font-size:13px;margin:0 0 8px;color:#94a3b8;text-transform:uppercase;letter-spacing:.04em}}
.tabs{{display:flex;flex-wrap:wrap;gap:6px;margin-bottom:12px}}
.tab{{padding:6px 12px;border-radius:6px;background:#1e293b;border:1px solid #334155;color:#cbd5e1;font-size:13px;font-weight:600}}
.tab.act{{background:#0284c7;border-color:#0369a1;color:#fff}}
.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(270px,1fr));gap:12px}}
.card{{background:#1e293b;border:1px solid #334155;border-radius:8px;padding:12px}}
.row{{display:flex;justify-content:space-between;gap:8px;padding:4px 0;border-bottom:1px solid #263348}}
.row:last-child{{border-bottom:0}}
.k{{color:#94a3b8}}.v{{font-weight:600;text-align:right;word-break:break-word}}
.ok{{color:#4ade80}}.warn{{color:#fbbf24}}.bad{{color:#f87171}}
.btn{{display:inline-block;padding:5px 10px;border:1px solid #475569;border-radius:6px;background:#334155;color:#f8fafc;cursor:pointer;font-size:12px}}
.btn:hover{{background:#475569;text-decoration:none}}
.btn-p{{background:#0284c7;border-color:#0369a1}}
.btn-d{{background:#b91c1c;border-color:#991b1b}}
input,textarea{{width:100%;padding:7px 9px;margin:4px 0 8px;background:#0f172a;color:#f8fafc;border:1px solid #334155;border-radius:6px;font:inherit}}
.msg{{padding:8px 10px;border-radius:6px;margin-bottom:12px;font-size:13px}}
.msg-ok{{background:#064e3b;border:1px solid #047857;color:#a7f3d0}}
.msg-err{{background:#7f1d1d;border:1px solid #b91c1c;color:#fecaca}}
.login{{max-width:340px;margin:60px auto}}
.acts{{display:flex;flex-wrap:wrap;gap:6px;align-items:center}}
pre{{margin:6px 0 0;white-space:pre-wrap;font-size:12px;color:#cbd5e1;background:#0f172a;padding:8px;border-radius:6px;border:1px solid #334155}}
table{{width:100%;border-collapse:collapse;font-size:12px}}
th,td{{padding:5px 6px;border-bottom:1px solid #263348;text-align:left}}
th{{color:#94a3b8}}
.reader{{max-width:72ch;line-height:1.72;font-size:15px;color:#e2e8f0}}
.reader p{{margin:0 0 12px}}
.reader h1,.reader h2,.reader h3{{color:#f8fafc;margin:16px 0 8px}}
.reader blockquote{{border-left:3px solid #38bdf8;margin:10px 0;padding:4px 12px;color:#cbd5e1;background:#0f172a}}
.kpad{{display:grid;grid-template-columns:repeat(3,1fr);gap:6px;margin:6px 0 10px}}
.kbtn{{padding:10px 6px;font-size:15px;font-weight:700;text-align:center}}
</style>
</head>
<body>
<div class="wrap">"#,
        h(title)
    )
}

pub fn render_setup(error: &str) -> String {
    let mut s = page_head("OpenStick Hub · Setup Awal");
    s.push_str(r#"<div class="card login">
    <h1>OpenStick Setup Awal</h1>
    <p style="color:#94a3b8;margin:4px 0 12px">Buat akun admin pertama sebelum menggunakan OpenStick Hub Rust (disimpan terenkripsi bcrypt).</p>"#);
    if !error.is_empty() {
        s.push_str(&format!("<div class=\"msg msg-err\">{}</div>", h(error)));
    }
    s.push_str(r#"<form method="post" action="/">
      <input type="hidden" name="action" value="setup_admin">
      <label>Username Admin</label>
      <input type="text" name="username" placeholder="misal: admin" required autofocus>
      <label>Password (min 6 karakter)</label>
      <input type="password" name="password" minlength="6" required>
      <button class="btn btn-p" type="submit" style="width:100%;padding:8px">Buat Akun &amp; Masuk</button>
    </form>
    <div style="margin-top:10px;text-align:center;font-size:12px"><a href="/guide/">Buka Panduan OpenStick &rarr;</a></div>
  </div></div></body></html>"#);
    s
}

pub fn render_login(error: &str) -> String {
    let mut s = page_head("OpenStick Hub · Login");
    s.push_str(r#"<div class="card login">
    <h1>OpenStick Hub (Rust)</h1>
    <p style="color:#94a3b8;margin:4px 0 12px">Masuk untuk mengelola modem &amp; layanan</p>"#);
    if !error.is_empty() {
        s.push_str(&format!("<div class=\"msg msg-err\">{}</div>", h(error)));
    }
    s.push_str(r#"<form method="post" action="/">
      <input type="hidden" name="action" value="login">
      <label>Username</label>
      <input type="text" name="username" placeholder="Username" required autofocus>
      <label>Password</label>
      <input type="password" name="password" required>
      <button class="btn btn-p" type="submit" style="width:100%;padding:8px">Login</button>
    </form>
    <div style="margin-top:10px;text-align:center;font-size:12px"><a href="/guide/">Buka Panduan OpenStick &rarr;</a></div>
  </div></div></body></html>"#);
    s
}

pub struct LayoutCtx<'a> {
    pub uname: &'a str,
    pub host: &'a str,
    pub csrf: &'a str,
    pub tab: &'a str,
    pub unread_cnt: usize,
    pub flash: &'a str,
    pub error: &'a str,
    pub rss_kb: u64,
}

pub fn render_shell(ctx: &LayoutCtx<'_>, body: &str) -> String {
    let mut s = page_head("OpenStick Hub (Rust)");
    let unread_badge = if ctx.unread_cnt > 0 {
        format!(" ({})", ctx.unread_cnt)
    } else {
        String::new()
    };
    let rss_mb = ctx.rss_kb as f64 / 1024.0;

    s.push_str(&format!(
        r#"<div class="top">
    <div>
      <h1>OpenStick Hub</h1>
      <div style="color:#94a3b8;font-size:12px">User: {} · Rust Ultra-Light ({:.1} MB RAM)</div>
    </div>
    <div class="acts">
      <a class="btn" href="/?tab={}">Refresh</a>
      <a class="btn" href="/guide/" target="_blank">Panduan</a>
      <a class="btn btn-p" href="http://{}:3000" target="_blank">AdGuard (:3000)</a>
      <form method="post" action="/" style="display:inline" onsubmit="return confirm('Reboot OpenStick sekarang?')">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="reboot">
        <button class="btn btn-d" type="submit">Reboot</button>
      </form>
      <form method="post" action="/" style="display:inline">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="logout">
        <button class="btn" type="submit">Logout</button>
      </form>
    </div>
  </div>
  <div class="tabs">
    <a class="tab {}" href="/?tab=dash">Dashboard</a>
    <a class="tab {}" href="/?tab=sim">SIM, SMS &amp; Call</a>
    <a class="tab {}" href="/?tab=mon">Grafik Monitoring</a>
    <a class="tab {}" href="/?tab=rss">RSS Reader{}</a>
    <a class="tab {}" href="/?tab=files">File Manager</a>
    <a class="tab {}" href="/?tab=term">Terminal</a>
  </div>"#,
        h(ctx.uname),
        rss_mb,
        h(ctx.tab),
        h(ctx.host),
        h(ctx.csrf),
        h(ctx.csrf),
        if ctx.tab == "dash" { "act" } else { "" },
        if ctx.tab == "sim" { "act" } else { "" },
        if ctx.tab == "mon" { "act" } else { "" },
        if ctx.tab == "rss" { "act" } else { "" },
        h(&unread_badge),
        if ctx.tab == "files" { "act" } else { "" },
        if ctx.tab == "term" { "act" } else { "" },
    ));

    if !ctx.flash.is_empty() {
        s.push_str(&format!("<div class=\"msg msg-ok\">{}</div>", h(ctx.flash)));
    }
    if !ctx.error.is_empty() {
        s.push_str(&format!("<div class=\"msg msg-err\">{}</div>", h(ctx.error)));
    }

    s.push_str(body);
    s.push_str("</div></body></html>");
    s
}

pub fn render_dash(
    st: &SystemStatus,
    notes: &[Note],
    logs: &[AuditEntry],
    csrf: &str,
) -> String {
    let mut s = String::from("<div class=\"grid\">");

    // 1. Memori & Storage
    s.push_str(&format!(
        r#"<div class="card">
      <h2>Memori &amp; Storage</h2>
      <div class="row"><span class="k">Uptime / Load</span><span class="v">{} · {}</span></div>
      <div class="row"><span class="k">RAM Total / Used</span><span class="v">{} / {} MB</span></div>
      <div class="row"><span class="k">RAM Available</span><span class="v ok">{} MB</span></div>
      <div class="row"><span class="k">ZRAM + Swap Used</span><span class="v">{} / {} MB</span></div>"#,
        h(&st.uptime_str),
        h(&st.load_str),
        st.mem.total_mb,
        st.mem.used_mb,
        st.mem.avail_mb,
        st.mem.swap_used_mb,
        st.mem.swap_total_mb
    ));
    for d in &st.disks {
        s.push_str(&format!(
            "<div class=\"row\"><span class=\"k\">Disk {}</span><span class=\"v\">{} free / {} ({})</span></div>",
            h(&d.mount),
            h(&d.avail),
            h(&d.size),
            h(&d.pct)
        ));
    }
    s.push_str(&format!(
        "<div class=\"row\"><span class=\"k\">Suhu CPU / Modem</span><span class=\"v\">{:.1}°C / {:.1}°C</span></div></div>",
        st.cpu_temp, st.modem_temp
    ));

    // 2. Modem 4G & Jaringan
    let wifi_summary = if st.wifi.mode == "sta" {
        format!("Client: {}", st.wifi.sta_ssid)
    } else if st.wifi.mode == "ap" {
        format!("Hotspot: {}", st.wifi.ssid)
    } else {
        "Off".into()
    };
    s.push_str(&format!(
        r#"<div class="card">
      <h2>Modem 4G &amp; Jaringan</h2>
      <div class="row"><span class="k">Nomor SIM</span><span class="v ok">{}</span></div>
      <div class="row"><span class="k">Operator</span><span class="v">{}</span></div>
      <div class="row"><span class="k">Status / Teknologi</span><span class="v ok">{} ({})</span></div>
      <div class="row"><span class="k">Sinyal</span><span class="v">{}</span></div>
      <div class="row"><span class="k">Wi-Fi (wlan0)</span><span class="v">{}</span></div>"#,
        h(&st.modem.own),
        h(&st.modem.operator),
        h(&st.modem.state),
        h(&st.modem.access_tech),
        h(&st.modem.signal),
        h(&wifi_summary),
    ));
    for (iface, addr) in &st.net_ifaces {
        s.push_str(&format!(
            "<div class=\"row\"><span class=\"k\">{}</span><span class=\"v\">{}</span></div>",
            h(iface),
            h(addr)
        ));
    }
    s.push_str("<div class=\"acts\" style=\"margin-top:8px\"><a class=\"btn btn-p\" href=\"/?tab=sim\">SIM, SMS &amp; Call / Cek Saldo &rarr;</a></div></div>");

    // 3. Layanan
    s.push_str("<div class=\"card\"><h2>Layanan</h2>");
    for (sn, sv) in &st.services {
        let cls = if sv == "active" { "ok" } else { "bad" };
        s.push_str(&format!(
            "<div class=\"row\"><span class=\"k\">{} <span class=\"{}\">({})</span></span><span class=\"v\">",
            h(sn),
            cls,
            h(sv)
        ));
        if matches!(sn.as_str(), "AdGuardHome" | "tailscaled" | "ModemManager") {
            let toggle_btn = if sv == "active" {
                "<button class=\"btn\" name=\"op\" value=\"stop\" type=\"submit\">Stop</button>"
            } else {
                "<button class=\"btn btn-p\" name=\"op\" value=\"start\" type=\"submit\">Start</button>"
            };
            s.push_str(&format!(
                r#"<form method="post" action="/" style="display:inline">
                <input type="hidden" name="csrf" value="{}">
                <input type="hidden" name="action" value="svc">
                <input type="hidden" name="svc" value="{}">
                <button class="btn" name="op" value="restart" type="submit">Restart</button>
                {}
                </form>"#,
                h(csrf),
                h(sn),
                toggle_btn
            ));
        }
        s.push_str("</span></div>");
    }
    s.push_str(&format!(
        r#"<div class="acts" style="margin-top:8px">
        <form method="post" action="/">
          <input type="hidden" name="csrf" value="{}">
          <input type="hidden" name="action" value="ts_up">
          <button class="btn btn-p" type="submit">Tailscale Up / Cek Login URL</button>
        </form>
      </div>"#,
        h(csrf)
    ));
    if !st.tailscale_out.is_empty() {
        s.push_str(&format!("<pre>{}</pre>", h(&st.tailscale_out)));
    }
    s.push_str("</div>");

    // 4. LEDs & Password
    s.push_str("<div class=\"card\"><h2>Kontrol LED Board</h2>");
    if st.leds.is_empty() {
        s.push_str("<div class=\"k\" style=\"font-size:12px\">Tidak ada LED sysfs terdeteksi.</div>");
    }
    for (lk, lbl, lv) in &st.leds {
        s.push_str(&format!(
            r#"<div class="row">
        <span class="k">{} ({})</span>
        <span class="v">
          <form method="post" action="/" style="display:inline">
            <input type="hidden" name="csrf" value="{}">
            <input type="hidden" name="action" value="led">
            <input type="hidden" name="led" value="{}">
            <button class="btn {}" name="val" value="1" type="submit">ON</button>
            <button class="btn {}" name="val" value="0" type="submit">OFF</button>
          </form>
        </span>
      </div>"#,
            h(lbl),
            if *lv == 1 { "ON" } else { "OFF" },
            h(csrf),
            h(lk),
            if *lv == 1 { "btn-p" } else { "" },
            if *lv == 0 { "btn-p" } else { "" },
        ));
    }
    s.push_str(&format!(
        r#"<h2 style="margin-top:14px">Ganti Password Web</h2>
      <form method="post" action="/">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="passwd">
        <input type="password" name="new_password" placeholder="Password baru (min 4 karakter)" required>
        <button class="btn" type="submit">Simpan Password</button>
      </form></div>"#,
        h(csrf)
    ));

    // 5. Wi-Fi Hotspot (AP)
    s.push_str(&format!(
        r#"<div class="card">
      <h2>Wi-Fi Hotspot (wlan0)</h2>
      <div class="row"><span class="k">SSID Aktif</span><span class="v">{}</span></div>
      <div class="row" style="margin-bottom:8px"><span class="k">Keamanan</span><span class="v" style="font-weight:400;font-size:12px">WPA2-PSK</span></div>
      <form method="post" action="/" onsubmit="return confirm('Simpan &amp; terapkan SSID/Password Wi-Fi baru? Koneksi Wi-Fi akan terputus sebentar saat hotspot restart.')">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="wifi">
        <label style="font-size:12px;color:#94a3b8">SSID Wi-Fi (1-32 karakter)</label>
        <input type="text" name="ssid" value="{}" minlength="1" maxlength="32" required>
        <label style="font-size:12px;color:#94a3b8">Password Wi-Fi WPA2 (8-63 karakter)</label>
        <input type="password" id="wifi_psk" name="psk" value="{}" minlength="8" maxlength="63" required>
        <div class="acts" style="justify-content:space-between">
          <button class="btn btn-p" type="submit">Simpan &amp; Terapkan Wi-Fi</button>
          <button class="btn" type="button" onclick="var i=document.getElementById('wifi_psk');i.type=i.type==='password'?'text':'password';this.textContent=i.type==='password'?'Lihat Pass':'Sembunyikan'">Lihat Pass</button>
        </div>
      </form>
    </div>"#,
        h(&st.wifi.ssid),
        h(csrf),
        h(&st.wifi.ssid),
        h(&st.wifi.psk),
    ));

    // 6. Wi-Fi Client (STA)
    let sta_mode_str = if st.wifi.mode == "sta" {
        format!("Client (STA): {}", st.wifi.sta_ssid)
    } else if st.wifi.mode == "ap" {
        format!("Hotspot (AP): {}", st.wifi.ssid)
    } else {
        "Tidak aktif".into()
    };
    let route_str = if st.wifi.def_route.contains("wlan0") {
        "Wi-Fi Client (wlan0)".into()
    } else if st.wifi.def_route.contains("wwan0") {
        "4G LTE (wwan0)".into()
    } else if st.wifi.def_route.is_empty() {
        "-".into()
    } else {
        st.wifi.def_route.clone()
    };
    let ap_return_btn = if st.wifi.mode != "ap" {
        format!(
            r#"<form method="post" action="/" style="display:inline" onsubmit="return confirm('Matikan Wi-Fi Client dan aktifkan kembali Hotspot AP?')">
          <input type="hidden" name="csrf" value="{}">
          <input type="hidden" name="action" value="wifi_ap">
          <button class="btn btn-p" type="submit">Kembali ke Hotspot (AP)</button>
        </form>"#,
            h(csrf)
        )
    } else {
        String::new()
    };

    s.push_str(&format!(
        r#"<div class="card">
      <h2>Tangkap Wi-Fi (Client / Travel)</h2>
      <div class="row"><span class="k">Mode wlan0 Saat Ini</span><span class="v {}">{}</span></div>
      <div class="row" style="margin-bottom:8px"><span class="k">Rute Internet Utama</span><span class="v" style="font-size:12px">{}</span></div>
      <div style="color:#94a3b8;font-size:11px;margin-bottom:8px">Radio tunggal WCN3620: mode Client (STA) &amp; Hotspot (AP) bergantian. Saat mode Client aktif, akses lewat USB (192.168.5.1) atau Tailscale.</div>
      <div class="acts" style="margin-bottom:8px">
        <button class="btn" type="button" id="wscan-btn" onclick="wifiScan()">Scan Wi-Fi Sekitar</button>
        {}
      </div>
      <div id="wscan-res" style="display:none;margin-bottom:8px;max-height:150px;overflow-y:auto;background:#0f172a;border:1px solid #334155;border-radius:6px;padding:4px"></div>
      <form method="post" action="/" onsubmit="return confirm('Sambungkan wlan0 ke Wi-Fi ini sebagai Client? Hotspot akan dimatikan sementara.')">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="wifi_sta">
        <label style="font-size:12px;color:#94a3b8">SSID Wi-Fi Target (atau pilih dari hasil scan)</label>
        <input type="text" id="sta_ssid" name="sta_ssid" value="{}" placeholder="Nama Wi-Fi hotel / kafe" minlength="1" maxlength="32" required>
        <label style="font-size:12px;color:#94a3b8">Password Wi-Fi (kosongkan jika Open)</label>
        <input type="password" id="sta_psk" name="sta_psk" placeholder="Password Wi-Fi (opsional)" maxlength="63">
        <div class="acts" style="justify-content:space-between">
          <button class="btn btn-p" type="submit">Konek Wi-Fi (Client)</button>
          <button class="btn" type="button" onclick="var i=document.getElementById('sta_psk');i.type=i.type==='password'?'text':'password';this.textContent=i.type==='password'?'Lihat Pass':'Sembunyikan'">Lihat Pass</button>
        </div>
      </form>
      <script>
      async function wifiScan() {{
        const btn = document.getElementById('wscan-btn');
        const box = document.getElementById('wscan-res');
        btn.disabled = true; btn.textContent = 'Memindai (~3 dtk)...';
        box.style.display = 'block';
        box.innerHTML = '<div style="padding:6px;font-size:12px;color:#94a3b8">Memindai Wi-Fi sekitar...</div>';
        try {{
          const r = await fetch('/', {{method:'POST', body: new URLSearchParams({{csrf: {}, action: 'wifi_scan'}})}});
          const j = await r.json();
          if (!j.ok || !j.nets || !j.nets.length) {{
            box.innerHTML = '<div style="padding:6px;font-size:12px;color:#94a3b8">Tidak ada jaringan Wi-Fi ditemukan.</div>';
          }} else {{
            box.innerHTML = '';
            j.nets.forEach(n => {{
              const b = document.createElement('button');
              b.type = 'button'; b.className = 'btn';
              b.style.cssText = 'width:100%;display:flex;justify-content:space-between;margin:2px 0;text-align:left';
              b.innerHTML = '<span></span><span style="color:#94a3b8;font-size:11px"></span>';
              b.children[0].textContent = n.ssid;
              b.children[1].textContent = n.sig + '% · ' + n.sec;
              b.onclick = () => {{
                document.getElementById('sta_ssid').value = n.ssid;
                if (n.sec === 'Open') document.getElementById('sta_psk').value = '';
                document.getElementById('sta_psk').focus();
              }};
              box.appendChild(b);
            }});
          }}
        }} catch (e) {{
          box.innerHTML = '<div style="padding:6px;font-size:12px;color:#f87171">Scan gagal atau koneksi terjeda. Coba lagi.</div>';
        }}
        btn.disabled = false; btn.textContent = 'Scan Wi-Fi Sekitar';
      }}
      </script>
    </div>"#,
        if st.wifi.mode == "sta" { "ok" } else { "" },
        h(&sta_mode_str),
        h(&route_str),
        ap_return_btn,
        h(csrf),
        if st.wifi.mode == "sta" {
            h(&st.wifi.sta_ssid)
        } else {
            String::new()
        },
        json_str(csrf),
    ));

    // 7. Notes
    s.push_str(&format!(
        r#"<div class="card">
      <h2>Catatan Cepat</h2>
      <form method="post" action="/">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="add_note">
        <input type="text" name="title" placeholder="Judul catatan">
        <textarea name="content" rows="2" placeholder="Isi catatan..."></textarea>
        <button class="btn btn-p" type="submit">Simpan Catatan</button>
      </form>"#,
        h(csrf)
    ));
    for n in notes.iter().rev().take(12) {
        s.push_str(&format!(
            r#"<div class="row" style="align-items:flex-start;margin-top:6px">
        <div><strong>{}</strong><br><span style="color:#cbd5e1;font-size:12px">{}</span><br><span style="color:#64748b;font-size:11px">{}</span></div>
        <form method="post" action="/"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="action" value="del_note"><input type="hidden" name="id" value="{}"><button class="btn" type="submit">Hapus</button></form>
      </div>"#,
            h(&n.title),
            h(&n.content),
            h(&n.created_at),
            h(csrf),
            n.id
        ));
    }
    s.push_str("</div>");

    // 8. Audit Log
    s.push_str("<div class=\"card\"><h2>Log Aktivitas</h2>");
    for lg in logs.iter().rev().take(8) {
        s.push_str(&format!(
            "<div class=\"row\"><span class=\"k\">{}</span><span class=\"v\" style=\"font-weight:400;font-size:11px\">{}</span></div>",
            h(&lg.action),
            h(&lg.created_at)
        ));
    }
    s.push_str("</div></div>");
    s
}

pub fn render_sim(
    data: &SimPageData,
    ussd_output: &str,
    last_dial: &str,
    csrf: &str,
) -> String {
    let mg = data.modem_json.pointer("/modem/generic");
    let m3 = data.modem_json.pointer("/modem/3gpp");
    let sp = data.sim_json.pointer("/sim/properties");
    let ussd = data.ussd_json.pointer("/modem/3gpp/ussd");

    let own_num = mg
        .and_then(|v| v.get("own-numbers"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "-".into());

    let operator = m3
        .and_then(|v| v.get("operator-name"))
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let state = mg
        .and_then(|v| v.get("state"))
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let sig_val = mg
        .and_then(|v| v.pointer("/signal-quality/value"))
        .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
        .unwrap_or_else(|| "-".into());
    let techs = mg
        .and_then(|v| v.get("access-technologies"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "-".into());
    let iccid = sp
        .and_then(|v| v.get("iccid"))
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let imsi = sp
        .and_then(|v| v.get("imsi"))
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let imei = m3
        .and_then(|v| v.get("imei"))
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let cur_modes = mg
        .and_then(|v| v.get("current-modes"))
        .and_then(|v| v.as_str())
        .unwrap_or("-");

    let ussd_status = ussd
        .and_then(|v| v.get("status"))
        .and_then(|v| v.as_str())
        .unwrap_or("idle");
    let mut ussd_prompt = String::new();
    for uk in ["network-request", "network-notification"] {
        if let Some(uv) = ussd.and_then(|v| v.get(uk)).and_then(|v| v.as_str()) {
            if !uv.is_empty() && uv != "--" {
                if !ussd_prompt.is_empty() {
                    ussd_prompt.push('\n');
                }
                ussd_prompt.push_str(uv);
            }
        }
    }

    let mut s = format!(
        r#"<div class="grid">
    <div class="card">
      <h2>Info SIM Card &amp; Modem</h2>
      <div class="row"><span class="k">Nomor SIM</span><span class="v ok">{}</span></div>
      <div class="row"><span class="k">Operator</span><span class="v">{}</span></div>
      <div class="row"><span class="k">Status / Sinyal</span><span class="v">{} · {} · {}%</span></div>
      <div class="row"><span class="k">ICCID</span><span class="v" style="font-size:12px">{}</span></div>
      <div class="row"><span class="k">IMSI</span><span class="v" style="font-size:12px">{}</span></div>
      <div class="row"><span class="k">IMEI</span><span class="v" style="font-size:12px">{}</span></div>
      <div class="row"><span class="k">Mode Jaringan</span><span class="v" style="font-size:12px">{}</span></div>
      <div class="acts" style="margin-top:10px">
        <form method="post" action="/?tab=sim" style="display:inline">
          <input type="hidden" name="csrf" value="{}">
          <input type="hidden" name="action" value="modem_mode">
          <button class="btn {}" name="mode" value="4g" type="submit">4G Only</button>
          <button class="btn {}" name="mode" value="auto" type="submit">Auto 2G/3G/4G (4G Pref)</button>
        </form>
      </div>
      <div style="color:#94a3b8;font-size:11px;margin-top:6px">Catatan: USSD (*888#) &amp; Voice Call pada kartu non-VoLTE membutuhkan mode Auto 2G/3G/4G.</div>
    </div>

    <div class="card">
      <h2>Keypad Call &amp; USSD (Cek Saldo)</h2>
      <form method="post" action="/?tab=sim">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="dial_submit">
        <input type="text" id="dial_num" name="dial_num" placeholder="Ketik nomor atau USSD (misal *888#)" value="{}" style="font-size:16px;font-weight:600;letter-spacing:.04em" required>
        <div class="acts" style="margin-bottom:6px">
          <button class="btn" type="button" onclick="document.getElementById('dial_num').value='*888#'">*888# (Saldo)</button>
          <button class="btn" type="button" onclick="document.getElementById('dial_num').value='*808#'">*808# (Nomor)</button>
          <button class="btn" type="button" onclick="document.getElementById('dial_num').value='*363#'">*363# (Paket)</button>
        </div>
        <div class="kpad">"#,
        h(&own_num),
        h(operator),
        h(state),
        h(&techs),
        h(&sig_val),
        h(iccid),
        h(imsi),
        h(imei),
        h(cur_modes),
        h(csrf),
        if cur_modes.contains("allowed: 4g;") { "btn-p" } else { "" },
        if cur_modes.contains("2g, 3g, 4g") { "btn-p" } else { "" },
        h(csrf),
        h(last_dial),
    );

    for k in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"] {
        s.push_str(&format!(
            "<button class=\"btn kbtn\" type=\"button\" onclick=\"kp('{k}')\">{k}</button>"
        ));
    }

    s.push_str(
        r#"</div>
        <div class="acts" style="justify-content:space-between;margin-bottom:8px">
          <div class="acts">
            <button class="btn btn-p" type="submit" name="subact" value="ussd">USSD / Cek Saldo</button>
            <button class="btn" type="submit" name="subact" value="call">Voice Call</button>
          </div>
          <div class="acts">
            <button class="btn" type="button" onclick="kb()">&#9003;</button>
            <button class="btn" type="button" onclick="document.getElementById('dial_num').value=''">Clear</button>
          </div>
        </div>
      </form>
      <script>function kp(c){var i=document.getElementById('dial_num');i.value+=c;i.focus();}function kb(){var i=document.getElementById('dial_num');i.value=i.value.slice(0,-1);i.focus();}</script>"#,
    );

    if !ussd_output.is_empty() || !ussd_prompt.is_empty() || ussd_status == "active" {
        let combined = if !ussd_prompt.is_empty() {
            format!("{}\n{}", ussd_output, ussd_prompt)
        } else {
            ussd_output.to_string()
        };
        s.push_str(&format!(
            "<div style=\"margin-top:8px\"><div class=\"k\" style=\"font-size:12px\">Hasil / Sesi USSD ({}):</div><pre>{}</pre>",
            h(ussd_status),
            h(combined.trim())
        ));
        if ussd_status == "active" {
            s.push_str(&format!(
                r#"<form method="post" action="/?tab=sim" style="margin-top:6px">
          <input type="hidden" name="csrf" value="{}">
          <input type="hidden" name="action" value="ussd_resp">
          <div class="acts">
            <input type="text" name="ussd_reply" placeholder="Balas menu USSD (misal 1)" style="flex:1;margin:0" required>
            <button class="btn btn-p" type="submit">Balas</button>
          </div>
        </form>
        <form method="post" action="/?tab=sim" style="margin-top:4px">
          <input type="hidden" name="csrf" value="{}">
          <input type="hidden" name="action" value="ussd_cancel">
          <button class="btn btn-d" type="submit">Tutup Sesi USSD</button>
        </form>"#,
                h(csrf),
                h(csrf)
            ));
        }
        s.push_str("</div>");
    }

    if !data.call_items.is_empty() {
        s.push_str(&format!(
            "<h2 style=\"margin-top:12px\">Daftar Panggilan ({})</h2>",
            data.call_items.len()
        ));
        for c in &data.call_items {
            let cpath = c.get("dbus-path").and_then(|v| v.as_str()).unwrap_or("");
            let cid = cpath.rsplit('/').next().unwrap_or("");
            let cp = c.get("properties");
            let num = cp.and_then(|v| v.get("number")).and_then(|v| v.as_str()).unwrap_or("-");
            let dir = cp.and_then(|v| v.get("direction")).and_then(|v| v.as_str()).unwrap_or("-");
            let cstate = cp.and_then(|v| v.get("state")).and_then(|v| v.as_str()).unwrap_or("-");
            s.push_str(&format!(
                "<div class=\"row\" style=\"flex-direction:column;gap:4px\"><div style=\"display:flex;justify-content:space-between\"><span><b>{}</b> ({})</span><span class=\"v\">{}</span></div>",
                h(num), h(dir), h(cstate)
            ));
            if !cid.is_empty() && cid.chars().all(|ch| ch.is_ascii_digit()) {
                s.push_str("<div class=\"acts\">");
                if cstate == "ringing-in" {
                    s.push_str(&format!(
                        "<form method=\"post\" action=\"/?tab=sim\" style=\"display:inline\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"call_act\"><input type=\"hidden\" name=\"call_id\" value=\"{}\"><button class=\"btn btn-p\" name=\"op\" value=\"accept\" type=\"submit\">Angkat</button></form>",
                        h(csrf), h(cid)
                    ));
                }
                if cstate != "terminated" && cstate != "--" {
                    s.push_str(&format!(
                        "<form method=\"post\" action=\"/?tab=sim\" style=\"display:inline\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"call_act\"><input type=\"hidden\" name=\"call_id\" value=\"{}\"><button class=\"btn btn-d\" name=\"op\" value=\"hangup\" type=\"submit\">Tutup</button></form><form method=\"post\" action=\"/?tab=sim\" style=\"display:inline-flex;gap:4px;align-items:center\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"call_dtmf\"><input type=\"hidden\" name=\"call_id\" value=\"{}\"><input type=\"text\" name=\"dtmf\" placeholder=\"DTMF\" style=\"width:72px;margin:0;padding:3px 6px\"><button class=\"btn\" type=\"submit\">Kirim</button></form>",
                        h(csrf), h(cid), h(csrf), h(cid)
                    ));
                } else {
                    s.push_str(&format!(
                        "<form method=\"post\" action=\"/?tab=sim\" style=\"display:inline\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"call_act\"><input type=\"hidden\" name=\"call_id\" value=\"{}\"><button class=\"btn\" name=\"op\" value=\"del\" type=\"submit\">Hapus</button></form>",
                        h(csrf), h(cid)
                    ));
                }
                s.push_str("</div>");
            }
            s.push_str("</div>");
        }
    }
    s.push_str("</div>");

    // Card 3: SMS
    s.push_str(&format!(
        r#"<div class="card">
      <h2>Kirim SMS</h2>
      <form method="post" action="/?tab=sim">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="sms_send">
        <input type="text" name="sms_number" placeholder="Nomor tujuan (misal 0812... / 363)" required>
        <textarea name="sms_text" rows="3" maxlength="480" placeholder="Tulis pesan SMS..." required></textarea>
        <button class="btn btn-p" type="submit">Kirim SMS</button>
      </form>
      <div style="display:flex;justify-content:space-between;align-items:center;margin-top:14px;margin-bottom:6px">
        <h2 style="margin:0">Kotak SMS ({})</h2>
        <a class="btn" href="/?tab=sim">Refresh SMS</a>
      </div>"#,
        h(csrf),
        data.sms_items.len()
    ));

    if data.sms_items.is_empty() {
        s.push_str("<div class=\"k\">Belum ada SMS di memori modem/SIM.</div>");
    }
    for sm in &data.sms_items {
        let spath = sm.get("dbus-path").and_then(|v| v.as_str()).unwrap_or("");
        let sid = spath.rsplit('/').next().unwrap_or("");
        let sc = sm.get("content");
        let smp = sm.get("properties");
        let number = sc.and_then(|v| v.get("number")).and_then(|v| v.as_str()).unwrap_or("-");
        let stype = smp.and_then(|v| v.get("pdu-type")).and_then(|v| v.as_str()).unwrap_or("");
        let stype_lbl = match stype {
            "deliver" => "Masuk",
            "submit" => "Keluar",
            other => other,
        };
        let sstate = smp.and_then(|v| v.get("state")).and_then(|v| v.as_str()).unwrap_or("-");
        let ts = smp.and_then(|v| v.get("timestamp")).and_then(|v| v.as_str()).unwrap_or("");
        let text = sc.and_then(|v| v.get("text")).and_then(|v| v.as_str()).unwrap_or("--");
        let body = if text == "--" {
            if let Some(hex) = sc.and_then(|v| v.get("data")).and_then(|v| v.as_str()) {
                if !hex.is_empty() && hex != "--" {
                    format!("[Data hex: {hex}]")
                } else {
                    "--".into()
                }
            } else {
                "--".into()
            }
        } else {
            text.to_string()
        };

        s.push_str(&format!(
            "<div class=\"row\" style=\"align-items:flex-start;padding:7px 0\"><div style=\"flex:1;min-width:0\"><div><strong>{}</strong> <span style=\"font-size:11px;color:#94a3b8\">({} · {})</span></div><div style=\"color:#e2e8f0;font-size:13px;word-break:break-word;margin:2px 0\">{}</div>",
            h(number),
            h(stype_lbl),
            h(sstate),
            h(&body).replace('\n', "<br>")
        ));
        if !ts.is_empty() && ts != "--" {
            s.push_str(&format!(
                "<div style=\"color:#64748b;font-size:11px\">{}</div>",
                h(ts)
            ));
        }
        s.push_str("</div>");
        if !sid.is_empty() && sid.chars().all(|c| c.is_ascii_digit()) {
            s.push_str(&format!(
                "<form method=\"post\" action=\"/?tab=sim\" onsubmit=\"return confirm('Hapus SMS ini?')\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"sms_del\"><input type=\"hidden\" name=\"sms_id\" value=\"{}\"><button class=\"btn\" type=\"submit\">Hapus</button></form>",
                h(csrf), h(sid)
            ));
        }
        s.push_str("</div>");
    }
    s.push_str("</div></div>");
    s
}

pub fn render_mon(samples: &[MetricSample], csrf: &str) -> String {
    let take_start = samples.len().saturating_sub(144);
    let rows = &samples[take_start..];

    let mut labels = Vec::with_capacity(rows.len());
    let mut ram_u = Vec::with_capacity(rows.len());
    let mut swp_u = Vec::with_capacity(rows.len());
    let mut cpu_t = Vec::with_capacity(rows.len());
    let mut mdm_t = Vec::with_capacity(rows.len());
    let mut rx_d = Vec::with_capacity(rows.len());
    let mut tx_d = Vec::with_capacity(rows.len());

    let mut prev_rx: Option<u64> = None;
    let mut prev_tx: Option<u64> = None;
    let mut tot_rx = 0.0f64;
    let mut tot_tx = 0.0f64;
    let mut peak_ram = 0u64;
    let mut max_temp = 0.0f64;

    for r in rows {
        let lbl = DateTime::from_timestamp(r.ts, 0)
            .map(|d| d.with_timezone(&Local).format("%H:%M").to_string())
            .unwrap_or_else(|| "-".into());
        labels.push(lbl);
        ram_u.push(r.ram_used as f64);
        swp_u.push(r.swap_used as f64);
        cpu_t.push(r.cpu_temp);
        mdm_t.push(r.modem_temp);
        if r.ram_used > peak_ram {
            peak_ram = r.ram_used;
        }
        if r.modem_temp > max_temp {
            max_temp = r.modem_temp;
        }
        let (drx, dtx) = match (prev_rx, prev_tx) {
            (Some(pr), Some(pt)) if r.rx_bytes >= pr && r.tx_bytes >= pt => {
                let a = ((r.rx_bytes - pr) as f64 / 1_048_576.0 * 100.0).round() / 100.0;
                let b = ((r.tx_bytes - pt) as f64 / 1_048_576.0 * 100.0).round() / 100.0;
                tot_rx += a;
                tot_tx += b;
                (a, b)
            }
            _ => (0.0, 0.0),
        };
        rx_d.push(drx);
        tx_d.push(dtx);
        prev_rx = Some(r.rx_bytes);
        prev_tx = Some(r.tx_bytes);
    }

    let mut s = format!(
        r#"<div class="acts" style="margin-bottom:12px">
    <form method="post" action="/?tab=mon">
      <input type="hidden" name="csrf" value="{}">
      <input type="hidden" name="action" value="collect_now">
      <button class="btn btn-p" type="submit">Ambil Sampel Sekarang</button>
    </form>
    <span class="k" style="font-size:12px">Rekam otomatis tiap 5 menit (maks 288 sampel / 24 jam) · Sampel: <b>{}</b> · Peak RAM: <b>{} MB</b> · Max Modem Temp: <b>{:.1}°C</b> · Traffic Delta: <b>↓{:.1} / ↑{:.1} MB</b></span>
  </div>
  <div class="grid">"#,
        h(csrf),
        rows.len(),
        peak_ram,
        max_temp,
        tot_rx,
        tot_tx
    );

    s.push_str(&render_svg_chart(
        "Memori & Swap (MB)",
        &labels,
        &[
            ChartSeries { name: "RAM Used", color: "#38bdf8", data: &ram_u },
            ChartSeries { name: "Swap+ZRAM", color: "#fbbf24", data: &swp_u },
        ],
        "M",
    ));
    s.push_str(&render_svg_chart(
        "Suhu CPU & Modem (°C)",
        &labels,
        &[
            ChartSeries { name: "CPU", color: "#4ade80", data: &cpu_t },
            ChartSeries { name: "Modem", color: "#f87171", data: &mdm_t },
        ],
        "°",
    ));
    s.push_str(&render_svg_chart(
        "Traffic 4G wwan0 per Interval (MB)",
        &labels,
        &[
            ChartSeries { name: "Download RX", color: "#22d3ee", data: &rx_d },
            ChartSeries { name: "Upload TX", color: "#c084fc", data: &tx_d },
        ],
        "M",
    ));

    s.push_str("</div><div class=\"card\" style=\"margin-top:12px;overflow-x:auto\"><h2>10 Sampel Terakhir</h2><table><tr><th>Waktu</th><th>RAM Used</th><th>RAM Avail</th><th>Swap</th><th>CPU</th><th>Modem</th><th>Load</th></tr>");
    for r in rows.iter().rev().take(10) {
        let ts_s = DateTime::from_timestamp(r.ts, 0)
            .map(|d| d.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "-".into());
        s.push_str(&format!(
            "<tr><td>{}</td><td>{} MB</td><td>{} MB</td><td>{} MB</td><td>{:.1}°C</td><td>{:.1}°C</td><td>{:.2}</td></tr>",
            h(&ts_s), r.ram_used, r.ram_avail, r.swap_used, r.cpu_temp, r.modem_temp, r.load1
        ));
    }
    s.push_str("</table></div>");
    s
}

pub fn render_rss_reader(art: &RssItem, feed_title: &str, csrf: &str) -> String {
    let body_html = if !art.content_html.is_empty() {
        art.content_html.clone()
    } else if !art.summary.is_empty() {
        format!(
            "<p>{}</p><p style=\"color:#94a3b8;font-size:13px\"><em>Isi penuh belum tersedia dari web sumber (atau web sedang timeout).</em></p>",
            h(&art.summary)
        )
    } else {
        "<p style=\"color:#94a3b8\"><em>Artikel tidak memiliki konten teks di feed ini.</em></p>".into()
    };

    format!(
        r#"<div class="card">
    <div class="acts" style="justify-content:space-between;margin-bottom:10px">
      <a class="btn" href="/?tab=rss">&larr; Kembali ke Daftar RSS</a>
      <div class="acts">
        <form method="post" action="/?tab=rss">
          <input type="hidden" name="csrf" value="{}">
          <input type="hidden" name="action" value="rss_fetch_article">
          <input type="hidden" name="item_id" value="{}">
          <button class="btn" type="submit">Ambil Ulang Teks Penuh</button>
        </form>
        <a class="btn btn-p" href="{}" target="_blank" rel="noopener">Buka Web Asli &#8599;</a>
      </div>
    </div>
    <h1 style="margin-bottom:4px">{}</h1>
    <div style="font-size:12px;color:#94a3b8;margin-bottom:14px">{} · {} · Mode Baca Tanpa Gambar</div>
    <div class="reader">{}</div>
  </div>"#,
        h(csrf),
        art.id,
        h(&safe_url(&art.link)),
        h(&art.title),
        h(feed_title),
        h(&art.pub_date),
        body_html
    )
}

pub fn render_rss_list(
    feeds: &[RssFeed],
    items: &[RssItem],
    fid_filter: u64,
    only_unread: bool,
    csrf: &str,
) -> String {
    let mut s = format!(
        r#"<div class="grid" style="margin-bottom:12px">
    <div class="card">
      <h2>Tambah Feed RSS / Atom</h2>
      <form method="post" action="/?tab=rss">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="rss_add">
        <input type="url" name="url" placeholder="https://example.com/feed/" required>
        <input type="text" name="title" placeholder="Nama feed (opsional)">
        <button class="btn btn-p" type="submit">Tambah &amp; Ambil Feed</button>
      </form>
    </div>
    <div class="card">
      <h2>Daftar Feed (Auto-Fetch tiap 30m)</h2>
      <div class="acts" style="margin-bottom:8px">
        <form method="post" action="/?tab=rss"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="action" value="rss_refresh"><button class="btn btn-p" type="submit">Refresh Semua Feed</button></form>
        <form method="post" action="/?tab=rss"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="action" value="rss_read_all"><button class="btn" type="submit">Tandai Semua Dibaca</button></form>
        <a class="btn {}" href="/?tab=rss">Semua</a>
        <a class="btn {}" href="/?tab=rss&amp;unread=1">Belum Dibaca</a>
      </div>"#,
        h(csrf),
        h(csrf),
        h(csrf),
        if fid_filter == 0 && !only_unread { "btn-p" } else { "" },
        if only_unread { "btn-p" } else { "" },
    );

    for f in feeds {
        let unread = items
            .iter()
            .filter(|i| i.feed_id == f.id && !i.is_read)
            .count();
        let meta = if !f.last_error.is_empty() {
            format!("<span class=\"bad\"> · {}</span>", h(&f.last_error))
        } else if !f.last_fetch.is_empty() {
            format!("<span style=\"font-size:11px\"> · {}</span>", h(&f.last_fetch))
        } else {
            String::new()
        };
        s.push_str(&format!(
            "<div class=\"row\"><span class=\"k\"><a href=\"/?tab=rss&amp;fid={}\">{}</a> ({}){}</span><form method=\"post\" action=\"/?tab=rss\" onsubmit=\"return confirm('Hapus feed ini?')\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"rss_del\"><input type=\"hidden\" name=\"feed_id\" value=\"{}\"><button class=\"btn\" type=\"submit\">Hapus</button></form></div>",
            f.id, h(&f.title), unread, meta, h(csrf), f.id
        ));
    }
    s.push_str("</div></div>");

    let mut filtered: Vec<&RssItem> = items
        .iter()
        .filter(|i| (fid_filter == 0 || i.feed_id == fid_filter) && (!only_unread || !i.is_read))
        .collect();
    filtered.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    filtered.truncate(40);

    s.push_str(&format!(
        "<div class=\"card\"><h2>Artikel Terbaru ({}) — Klik judul untuk baca full</h2>",
        filtered.len()
    ));
    if filtered.is_empty() {
        s.push_str("<div class=\"k\">Belum ada artikel. Klik \"Refresh Semua Feed\" atau tambah URL feed.</div>");
    }
    for it in filtered {
        let ftitle = feeds
            .iter()
            .find(|f| f.id == it.feed_id)
            .map(|f| f.title.as_str())
            .unwrap_or("Feed");
        s.push_str(&format!(
            r#"<div class="row" style="align-items:flex-start;padding:8px 0">
      <div style="flex:1;min-width:0">
        <a href="/?tab=rss&amp;read={}" style="font-weight:{};color:{}">{}</a>
        <div style="font-size:11px;color:#64748b;margin:2px 0">{} · {} · <a href="{}" target="_blank" rel="noopener">web asli</a></div>
        {}
      </div>
      <form method="post" action="/?tab=rss">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="rss_toggle">
        <input type="hidden" name="item_id" value="{}">
        <button class="btn" type="submit">{}</button>
      </form>
    </div>"#,
            it.id,
            if it.is_read { "400" } else { "700" },
            if it.is_read { "#94a3b8" } else { "#38bdf8" },
            h(&it.title),
            h(ftitle),
            h(&it.pub_date),
            h(&safe_url(&it.link)),
            if it.summary.is_empty() {
                String::new()
            } else {
                format!("<div style=\"font-size:12px;color:#cbd5e1\">{}</div>", h(&it.summary))
            },
            h(csrf),
            it.id,
            if it.is_read { "Unread" } else { "Dibaca" },
        ));
    }
    s.push_str("</div>");
    s
}

pub fn render_files(fm: &FmListResult, show_hidden: bool, csrf: &str) -> String {
    let cur = &fm.path;
    let par = &fm.parent;
    let hid = if show_hidden { "1" } else { "0" };
    let next_hid = if show_hidden { "0" } else { "1" };
    let home = default_home();

    let mut s = format!(
        r#"<div class="card" style="margin-bottom:12px">
    <div class="acts" style="justify-content:space-between;margin-bottom:8px">
      <div class="acts">
        <a class="btn {}" href="/?tab=files&amp;dir={}&amp;hidden={}">Home ({})</a>
        <a class="btn {}" href="/?tab=files&amp;dir={}&amp;hidden={}">/etc</a>
        <a class="btn {}" href="/?tab=files&amp;dir={}&amp;hidden={}">/tmp</a>
        <a class="btn {}" href="/?tab=files&amp;dir={}&amp;hidden={}">/ (Root)</a>
        {}
      </div>
      <a class="btn {}" href="/?tab=files&amp;dir={}&amp;hidden={}">Hidden (.*)</a>
    </div>
    <form method="get" action="/" class="acts" style="margin-bottom:8px">
      <input type="hidden" name="tab" value="files">
      <input type="hidden" name="hidden" value="{}">
      <input type="text" name="dir" value="{}" style="flex:1;min-width:200px;margin:0" placeholder="{}">
      <button class="btn btn-p" type="submit">Buka Path</button>
    </form>
    <div class="grid">
      <div id="fm-drop" style="border:1px dashed #475569;border-radius:6px;padding:8px;background:#0f172a">
        <div style="font-size:12px;color:#94a3b8;margin-bottom:4px">Upload File ke <b>{}</b> (drag &amp; drop atau pilih file, chunk 512KB)</div>
        <div class="acts">
          <input type="file" id="fm-files" multiple style="flex:1;min-width:160px;margin:0;padding:4px">
          <button class="btn btn-p" type="button" onclick="fmUpload()">Upload</button>
        </div>
        <div id="fm-prog" style="font-size:12px;color:#38bdf8;margin-top:4px"></div>
      </div>
      <form method="post" action="/?tab=files" style="border:1px solid #334155;border-radius:6px;padding:8px;background:#0f172a">
        <input type="hidden" name="csrf" value="{}">
        <input type="hidden" name="action" value="fm_mkdir">
        <input type="hidden" name="dir" value="{}">
        <div style="font-size:12px;color:#94a3b8;margin-bottom:4px">Buat Folder Baru</div>
        <div class="acts">
          <input type="text" name="name" placeholder="Nama folder baru" style="flex:1;min-width:140px;margin:0" required>
          <button class="btn btn-p" type="submit">+ Folder</button>
        </div>
      </form>
    </div>
  </div>"#,
        if cur == &home { "btn-p" } else { "" },
        urlencode(&home),
        hid,
        h(&home),
        if cur == "/etc" { "btn-p" } else { "" },
        urlencode("/etc"),
        hid,
        if cur == "/tmp" { "btn-p" } else { "" },
        urlencode("/tmp"),
        hid,
        if cur == "/" { "btn-p" } else { "" },
        urlencode("/"),
        hid,
        if cur != "/" {
            format!(
                "<a class=\"btn\" href=\"/?tab=files&amp;dir={}&amp;hidden={}\">&uarr; Atas</a>",
                urlencode(par),
                hid
            )
        } else {
            String::new()
        },
        if show_hidden { "btn-p" } else { "" },
        urlencode(cur),
        next_hid,
        hid,
        h(cur),
        h(&home),
        h(cur),
        h(csrf),
        h(cur),
    );

    if !fm.ok {
        s.push_str(&format!(
            "<div class=\"msg msg-err\">{}</div>",
            h(fm.error.as_deref().unwrap_or("Gagal membuka direktori"))
        ));
    } else {
        s.push_str(&format!(
            "<div class=\"card\" style=\"overflow-x:auto\"><h2>Isi Direktori: {} ({} item)</h2><table><thead><tr><th>Nama</th><th>Ukuran</th><th>Izin / Owner</th><th>Diubah</th><th>Aksi</th></tr></thead><tbody>",
            h(cur),
            fm.entries.len()
        ));
        if fm.entries.is_empty() {
            s.push_str("<tr><td colspan=\"5\" style=\"color:#94a3b8\">Direktori kosong.</td></tr>");
        }
        for e in &fm.entries {
            let is_dir = e.entry_type == "dir";
            s.push_str("<tr><td style=\"word-break:break-all\">");
            if is_dir {
                s.push_str(&format!(
                    "<a href=\"/?tab=files&amp;dir={}&amp;hidden={}\" style=\"font-weight:600\">[DIR] {}</a>",
                    urlencode(&e.path), hid, h(&e.name)
                ));
            } else {
                s.push_str(&format!(
                    "<a href=\"/?tab=files&amp;fm_dl=1&amp;path={}\">{}</a>",
                    urlencode(&e.path), h(&e.name)
                ));
            }
            s.push_str(&format!(
                "</td><td>{}</td><td style=\"font-family:monospace;color:#94a3b8\">{} {}</td><td style=\"white-space:nowrap;color:#94a3b8\">{}</td><td style=\"white-space:nowrap\"><div class=\"acts\" style=\"gap:4px\">",
                if is_dir { "-".into() } else { fmt_size(e.size) },
                h(&e.perm),
                h(&e.owner),
                h(&e.mtime)
            ));
            if !is_dir {
                s.push_str(&format!(
                    "<a class=\"btn btn-p\" href=\"/?tab=files&amp;fm_dl=1&amp;path={}\">Download</a>",
                    urlencode(&e.path)
                ));
                if e.size <= 262_144 {
                    s.push_str(&format!(
                        "<button class=\"btn\" type=\"button\" onclick='fmEdit({})'>Edit</button>",
                        h(&json_str(&e.path))
                    ));
                }
            }
            s.push_str(&format!(
                "<button class=\"btn\" type=\"button\" onclick='fmRename({}, {})'>Rename</button>",
                h(&json_str(&e.path)),
                h(&json_str(&e.name))
            ));
            let escaped_js_name = e.name.replace('\\', "\\\\").replace('\'', "\\'");
            s.push_str(&format!(
                "<form method=\"post\" action=\"/?tab=files\" style=\"display:inline\" onsubmit=\"return confirm('Hapus {}?')\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"fm_delete\"><input type=\"hidden\" name=\"dir\" value=\"{}\"><input type=\"hidden\" name=\"path\" value=\"{}\"><button class=\"btn btn-d\" type=\"submit\">Hapus</button></form></div></td></tr>",
                h(&escaped_js_name), h(csrf), h(cur), h(&e.path)
            ));
        }
        s.push_str("</tbody></table></div>");
    }

    s.push_str(&format!(
        r#"<form id="fm-ren-form" method="post" action="/?tab=files" style="display:none">
    <input type="hidden" name="csrf" value="{}">
    <input type="hidden" name="action" value="fm_rename">
    <input type="hidden" name="dir" value="{}">
    <input type="hidden" name="path" id="fm-ren-path">
    <input type="hidden" name="new_name" id="fm-ren-new">
  </form>
  <div id="fm-ed-modal" style="display:none;position:fixed;inset:0;background:rgba(2,6,23,.82);z-index:50;padding:16px">
    <div class="card" style="max-width:860px;margin:20px auto">
      <div class="acts" style="justify-content:space-between;margin-bottom:6px">
        <b id="fm-ed-title" style="font-size:13px">Edit File</b>
        <button class="btn" type="button" onclick="document.getElementById('fm-ed-modal').style.display='none'">Tutup</button>
      </div>
      <textarea id="fm-ed-text" rows="18" style="font-family:monospace;font-size:12px"></textarea>
      <div class="acts" style="justify-content:space-between">
        <span id="fm-ed-msg" style="font-size:12px;color:#94a3b8"></span>
        <button class="btn btn-p" type="button" onclick="fmSave()">Simpan Perubahan</button>
      </div>
    </div>
  </div>
  <script>
  const FM_CSRF = {};
  const FM_DIR = {};
  let fmEditPath = '';
  async function fmUploadFiles(fileList) {{
    if (!fileList || !fileList.length) return;
    const prog = document.getElementById('fm-prog');
    const CHUNK = 524288;
    for (let fIdx = 0; fIdx < fileList.length; fIdx++) {{
      const file = fileList[fIdx];
      const uid = Date.now().toString(36) + '_' + Math.random().toString(36).slice(2, 8);
      const total = Math.max(1, file.size);
      let off = 0;
      if (file.size === 0) {{
        const fd = new FormData();
        fd.append('csrf', FM_CSRF); fd.append('action', 'fm_upload_chunk');
        fd.append('dir', FM_DIR); fd.append('name', file.name);
        fd.append('uid', uid); fd.append('offset', '0'); fd.append('final', '1');
        fd.append('chunk', new Blob([]));
        const r = await fetch('/?tab=files', {{method: 'POST', body: fd}});
        const j = await r.json();
        if (!j.ok) {{ prog.textContent = 'Gagal: ' + (j.error || 'error'); return; }}
      }} else {{
        while (off < file.size) {{
          const end = Math.min(file.size, off + CHUNK);
          const isFinal = end >= file.size ? '1' : '0';
          const fd = new FormData();
          fd.append('csrf', FM_CSRF); fd.append('action', 'fm_upload_chunk');
          fd.append('dir', FM_DIR); fd.append('name', file.name);
          fd.append('uid', uid); fd.append('offset', String(off)); fd.append('final', isFinal);
          fd.append('chunk', file.slice(off, end));
          prog.textContent = 'Mengupload (' + (fIdx + 1) + '/' + fileList.length + ') ' + file.name + ': ' + Math.round((end / total) * 100) + '%';
          const r = await fetch('/?tab=files', {{method: 'POST', body: fd}});
          const j = await r.json();
          if (!j.ok) {{ prog.textContent = 'Gagal: ' + (j.error || 'error'); return; }}
          off = end;
        }}
      }}
    }}
    prog.textContent = 'Upload selesai, memuat ulang...';
    location.href = '/?tab=files&dir=' + encodeURIComponent(FM_DIR) + '&hidden={}';
  }}
  function fmUpload() {{ fmUploadFiles(document.getElementById('fm-files').files); }}
  (function(){{
    const dz = document.getElementById('fm-drop');
    if (!dz) return;
    dz.addEventListener('dragover', e => {{ e.preventDefault(); dz.style.borderColor = '#38bdf8'; }});
    dz.addEventListener('dragleave', () => {{ dz.style.borderColor = '#475569'; }});
    dz.addEventListener('drop', e => {{ e.preventDefault(); dz.style.borderColor = '#475569'; fmUploadFiles(e.dataTransfer.files); }});
  }})();
  function fmRename(path, curName) {{
    const n = prompt('Nama baru untuk ' + curName + ':', curName);
    if (!n || n === curName) return;
    document.getElementById('fm-ren-path').value = path;
    document.getElementById('fm-ren-new').value = n;
    document.getElementById('fm-ren-form').submit();
  }}
  async function fmEdit(path) {{
    const fd = new URLSearchParams({{csrf: FM_CSRF, action: 'fm_read', path}});
    const r = await fetch('/?tab=files', {{method: 'POST', body: fd}});
    const j = await r.json();
    if (!j.ok) {{ alert(j.error || 'Gagal membuka file'); return; }}
    fmEditPath = path;
    document.getElementById('fm-ed-title').textContent = j.path;
    document.getElementById('fm-ed-text').value = j.content;
    document.getElementById('fm-ed-msg').textContent = j.size + ' bytes';
    document.getElementById('fm-ed-modal').style.display = 'block';
  }}
  async function fmSave() {{
    const msg = document.getElementById('fm-ed-msg');
    msg.textContent = 'Menyimpan...';
    const fd = new URLSearchParams({{csrf: FM_CSRF, action: 'fm_save', path: fmEditPath, content: document.getElementById('fm-ed-text').value}});
    const r = await fetch('/?tab=files', {{method: 'POST', body: fd}});
    const j = await r.json();
    msg.textContent = j.ok ? ('Tersimpan (' + j.size + ' bytes)') : ('Gagal: ' + (j.error || 'error'));
  }}
  </script>"#,
        h(csrf),
        h(cur),
        json_str(csrf),
        json_str(cur),
        hid
    ));

    s
}

pub fn render_term(csrf: &str) -> String {
    let tmpl = r#"<div class="card">
    <div class="acts" style="justify-content:space-between;margin-bottom:8px">
      <div class="acts">
        <h2 style="margin:0">Terminal Shell (Native Rust PTY)</h2>
        <span id="term-st" class="warn" style="font-size:12px;font-weight:700">Connecting...</span>
      </div>
      <div class="acts">
        <button class="btn btn-p" type="button" onclick="termConnect(true)">Connect / Reset</button>
        <button class="btn" type="button" onclick="termClear()">Clear</button>
        <button class="btn btn-d" type="button" onclick="termStop()">Disconnect</button>
      </div>
    </div>
    <div class="acts" style="margin-bottom:6px">
      <button class="btn" type="button" onclick="termSend('\x1b')">Esc</button>
      <button class="btn" type="button" onclick="termSend('\t')">Tab</button>
      <button class="btn" type="button" onclick="termSend('\x03')">Ctrl+C</button>
      <button class="btn" type="button" onclick="termSend('\x04')">Ctrl+D</button>
      <button class="btn" type="button" onclick="termSend('\x0c')">Ctrl+L</button>
      <button class="btn" type="button" onclick="termSend('\x1a')">Ctrl+Z</button>
      <button class="btn" type="button" onclick="termSendKey('ArrowUp')">&uarr;</button>
      <button class="btn" type="button" onclick="termSendKey('ArrowDown')">&darr;</button>
      <button class="btn" type="button" onclick="termSendKey('ArrowLeft')">&larr;</button>
      <button class="btn" type="button" onclick="termSendKey('ArrowRight')">&rarr;</button>
      <span id="term-dim" style="font-size:11px;color:#64748b;margin-left:auto">80x24</span>
    </div>
    <div id="term-box" tabindex="0" style="background:#020617;border:1px solid #334155;border-radius:6px;padding:8px;height:440px;overflow-y:auto;font-family:ui-monospace,SFMono-Regular,Menlo,Monaco,Consolas,monospace;font-size:13px;line-height:1.3;color:#e2e8f0;outline:none;white-space:pre;user-select:text;cursor:text"></div>
    <form class="acts" style="margin-top:8px" onsubmit="const i=document.getElementById('term-mob');termSend(i.value+'\r');i.value='';return false;">
      <input type="text" id="term-mob" placeholder="Klik terminal untuk mengetik langsung, atau ketik perintah di sini (HP) lalu Enter..." style="flex:1;margin:0;font-family:monospace;font-size:12px">
      <button class="btn btn-p" type="submit">Kirim</button>
    </form>
  </div>
  <script>
  (function(){
    const CSRF = __CSRF__;
    const box = document.getElementById('term-box');
    const stEl = document.getElementById('term-st');
    const dimEl = document.getElementById('term-dim');
    let cols = 90, rows = 26, cx = 0, cy = 0, savedX = 0, savedY = 0;
    let curFg = null, curBg = null, curFlags = 0;
    let appCursor = false, showCursor = true, altMode = false;
    let screen = [], altScreen = [], scrollback = [];
    let state = 0, escBuf = '', seq = 0, alive = false, busy = false, pollTimer = null, inQueue = '';
    const dec = new TextDecoder('utf-8', {fatal: false});
    const enc = new TextEncoder();
    const PAL16 = ['#0f172a','#ef4444','#22c55e','#eab308','#3b82f6','#a855f7','#06b6d4','#cbd5e1','#64748b','#f87171','#4ade80','#facc15','#60a5fa','#c084fc','#22d3ee','#f8fafc'];
    function color256(n){if(n<16)return PAL16[n];if(n<232){n-=16;const r=Math.floor(n/36),g=Math.floor((n%36)/6),b=n%6;const v=c=>c?(c*40+55):0;return `rgb(${v(r)},${v(g)},${v(b)})`;}const g=(n-232)*10+8;return `rgb(${g},${g},${g})`;}
    function blankRow(c){const r=new Array(c);for(let i=0;i<c;i++)r[i]=[' ',null,null,0];return r;}
    function initBuf(r,c){const b=new Array(r);for(let i=0;i<r;i++)b[i]=blankRow(c);return b;}
    screen=initBuf(rows,cols);altScreen=initBuf(rows,cols);
    function activeBuf(){return altMode?altScreen:screen;}
    function calcSize(){
      const probe=document.createElement('span');probe.textContent='WWWWWWWWWW';probe.style.visibility='hidden';box.appendChild(probe);
      const cw=probe.getBoundingClientRect().width/10||7.8;box.removeChild(probe);
      const w=Math.max(200,box.clientWidth-20),h=Math.max(180,box.clientHeight-16);
      const nc=Math.max(30,Math.min(180,Math.floor(w/cw))),nr=Math.max(12,Math.min(60,Math.floor(h/17)));
      if(nc!==cols||nr!==rows){
        cols=nc;rows=nr;
        const rz=buf=>{const nb=initBuf(rows,cols);for(let y=0;y<Math.min(buf.length,rows);y++)for(let x=0;x<Math.min(buf[y].length,cols);x++)nb[y][x]=buf[y][x];return nb;};
        screen=rz(screen);altScreen=rz(altScreen);cx=Math.min(cx,cols-1);cy=Math.min(cy,rows-1);dimEl.textContent=cols+'x'+rows;
      }
    }
    function scrollUp(){const b=activeBuf();const top=b.shift();if(!altMode){scrollback.push(top);if(scrollback.length>400)scrollback.shift();}b.push(blankRow(cols));}
    function lf(){if(cy>=rows-1)scrollUp();else cy++;}
    function putChar(ch){if(cx>=cols){cx=0;lf();}activeBuf()[cy][cx]=[ch,curFg,curBg,curFlags];cx++;}
    function applySgr(params){
      if(!params.length)params=[0];
      for(let i=0;i<params.length;i++){
        const p=params[i];
        if(p===0){curFg=null;curBg=null;curFlags=0;}else if(p===1)curFlags|=1;else if(p===2)curFlags|=2;else if(p===4)curFlags|=4;else if(p===7)curFlags|=8;
        else if(p===22)curFlags&=~3;else if(p===24)curFlags&=~4;else if(p===27)curFlags&=~8;
        else if(p>=30&&p<=37)curFg=PAL16[p-30];else if(p===39)curFg=null;else if(p>=40&&p<=47)curBg=PAL16[p-40];else if(p===49)curBg=null;
        else if(p>=90&&p<=97)curFg=PAL16[p-90+8];else if(p>=100&&p<=107)curBg=PAL16[p-100+8];
        else if(p===38||p===48){const isFg=p===38;if(params[i+1]===5&&i+2<params.length){const c=color256(params[i+2]);if(isFg)curFg=c;else curBg=c;i+=2;}else if(params[i+1]===2&&i+4<params.length){const c=`rgb(${params[i+2]},${params[i+3]},${params[i+4]})`;if(isFg)curFg=c;else curBg=c;i+=4;}}
      }
    }
    function handleCsi(seqStr,cmd){
      const priv=seqStr.startsWith('?'),raw=priv?seqStr.slice(1):seqStr,parts=raw===''?[]:raw.split(';').map(x=>parseInt(x,10)||0),p1=parts[0]||0,n1=p1||1,b=activeBuf();
      if(priv){if(cmd==='h'||cmd==='l'){const on=cmd==='h';for(const m of parts){if(m===1)appCursor=on;else if(m===25)showCursor=on;else if(m===1049||m===47){if(on&&!altMode){altMode=true;altScreen=initBuf(rows,cols);cx=0;cy=0;}else if(!on&&altMode)altMode=false;}}}return;}
      switch(cmd){
        case 'A':cy=Math.max(0,cy-n1);break;case 'B':cy=Math.min(rows-1,cy+n1);break;case 'C':cx=Math.min(cols-1,cx+n1);break;case 'D':cx=Math.max(0,cx-n1);break;
        case 'G':cx=Math.max(0,Math.min(cols-1,n1-1));break;case 'd':cy=Math.max(0,Math.min(rows-1,n1-1));break;
        case 'H':case 'f':cy=Math.max(0,Math.min(rows-1,(parts[0]||1)-1));cx=Math.max(0,Math.min(cols-1,(parts[1]||1)-1));break;
        case 'J':if(p1===2||p1===3){for(let y=0;y<rows;y++)b[y]=blankRow(cols);if(p1===3&&!altMode)scrollback=[];}else if(p1===0){for(let x=cx;x<cols;x++)b[cy][x]=[' ',null,null,0];for(let y=cy+1;y<rows;y++)b[y]=blankRow(cols);}else if(p1===1){for(let y=0;y<cy;y++)b[y]=blankRow(cols);for(let x=0;x<=cx;x++)b[cy][x]=[' ',null,null,0];}break;
        case 'K':if(p1===0){for(let x=cx;x<cols;x++)b[cy][x]=[' ',null,null,0];}else if(p1===1){for(let x=0;x<=cx;x++)b[cy][x]=[' ',null,null,0];}else if(p1===2)b[cy]=blankRow(cols);break;
        case 'P':b[cy].splice(cx,n1);while(b[cy].length<cols)b[cy].push([' ',null,null,0]);break;
        case '@':for(let k=0;k<n1;k++)b[cy].splice(cx,0,[' ',null,null,0]);b[cy].length=cols;break;
        case 'L':for(let k=0;k<n1;k++){b.splice(cy,0,blankRow(cols));b.pop();}break;
        case 'M':for(let k=0;k<n1;k++){b.splice(cy,1);b.push(blankRow(cols));}break;
        case 'S':for(let k=0;k<n1;k++)scrollUp();break;
        case 's':savedX=cx;savedY=cy;break;case 'u':cx=savedX;cy=savedY;break;case 'm':applySgr(parts);break;
      }
    }
    function feedText(txt){
      for(const ch of txt){
        const code=ch.codePointAt(0);
        if(state===0){if(code===27){state=1;escBuf='';}else if(code===13)cx=0;else if(code===10)lf();else if(code===8){if(cx>0)cx--;}else if(code===9){const nx=Math.min(cols-1,(Math.floor(cx/8)+1)*8);while(cx<nx)putChar(' ');}else if(code>=32)putChar(ch);}
        else if(state===1){if(ch==='['){state=2;escBuf='';}else if(ch===']'){state=3;escBuf='';}else if(ch==='('||ch===')')state=4;else if(ch==='M'){if(cy>0)cy--;state=0;}else state=0;}
        else if(state===2){if(code>=64&&code<=126){handleCsi(escBuf,ch);state=0;}else escBuf+=ch;}
        else if(state===3){if(code===7)state=0;else if(ch==='\\'&&escBuf.endsWith('\x1b'))state=0;else escBuf+=ch;}
        else if(state===4){state=0;}
      }
    }
    function escHtml(s){return s.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');}
    function render(){
      const b=activeBuf(),lines=altMode?b:scrollback.concat(b),curY=altMode?cy:(scrollback.length+cy);
      let html='';
      for(let y=0;y<lines.length;y++){
        const row=lines[y];let run='',rStyle='';
        for(let x=0;x<row.length;x++){
          const cell=row[x],isCur=showCursor&&(y===curY)&&(x===cx);
          let fg=cell[1],bg=cell[2],fl=cell[3];
          if((fl&8)||isCur){const t=fg||'#e2e8f0';fg=bg||'#020617';bg=t;}
          let st='';if(fg)st+='color:'+fg+';';if(bg)st+='background:'+bg+';';if(fl&1)st+='font-weight:700;';if(fl&2)st+='opacity:.7;';if(fl&4)st+='text-decoration:underline;';
          if(st!==rStyle){if(run)html+=rStyle?`<span style="${rStyle}">${escHtml(run)}</span>`:escHtml(run);run=cell[0];rStyle=st;}else run+=cell[0];
        }
        if(run)html+=rStyle?`<span style="${rStyle}">${escHtml(run)}</span>`:escHtml(run);
        if(y<lines.length-1)html+='\n';
      }
      const atBot=(box.scrollHeight-box.scrollTop-box.clientHeight)<36;
      box.innerHTML=html;if(atBot||altMode)box.scrollTop=box.scrollHeight;
    }
    function b64Enc(str){const bytes=enc.encode(str);let bin='';for(let i=0;i<bytes.length;i++)bin+=String.fromCharCode(bytes[i]);return btoa(bin);}
    function b64Dec(b64){if(!b64)return '';const bin=atob(b64);const bytes=new Uint8Array(bin.length);for(let i=0;i<bin.length;i++)bytes[i]=bin.charCodeAt(i);return dec.decode(bytes,{stream:true});}
    async function poll(forceSoon){
      if(pollTimer){clearTimeout(pollTimer);pollTimer=null;}
      if(busy){pollTimer=setTimeout(()=>poll(false),50);return;}
      if(document.hidden&&!inQueue){pollTimer=setTimeout(()=>poll(false),500);return;}
      busy=true;const sendData=inQueue;inQueue='';let delay=220;
      try{
        const body=new URLSearchParams({csrf:CSRF,action:'term_api',op:'io',since:String(seq),in:sendData?b64Enc(sendData):'',cols:String(cols),rows:String(rows)});
        const r=await fetch('/?tab=term',{method:'POST',body});const j=await r.json();
        if(!j.ok){alive=false;stEl.textContent='Disconnected';stEl.className='bad';busy=false;return;}
        alive=!!j.alive;stEl.textContent=alive?'Connected':'Exited';stEl.className=alive?'ok':'warn';
        if(j.out){feedText(b64Dec(j.out));render();delay=45;}else if(sendData||forceSoon)delay=60;
        seq=j.seq||seq;
      }catch(e){delay=500;}
      busy=false;if(alive||inQueue)pollTimer=setTimeout(()=>poll(false),inQueue?10:delay);
    }
    window.termConnect=async function(reset){
      if(pollTimer)clearTimeout(pollTimer);calcSize();stEl.textContent='Connecting...';stEl.className='warn';
      if(reset){await fetch('/?tab=term',{method:'POST',body:new URLSearchParams({csrf:CSRF,action:'term_api',op:'stop'})});screen=initBuf(rows,cols);altScreen=initBuf(rows,cols);scrollback=[];cx=0;cy=0;seq=0;altMode=false;state=0;render();}
      const r=await fetch('/?tab=term',{method:'POST',body:new URLSearchParams({csrf:CSRF,action:'term_api',op:'start',cols:String(cols),rows:String(rows)})});
      const j=await r.json();
      if(j.ok){alive=true;box.focus();poll(true);}else{stEl.textContent='Error: '+(j.msg||'failed');stEl.className='bad';}
    };
    window.termStop=async function(){if(pollTimer)clearTimeout(pollTimer);alive=false;await fetch('/?tab=term',{method:'POST',body:new URLSearchParams({csrf:CSRF,action:'term_api',op:'stop'})});stEl.textContent='Disconnected';stEl.className='bad';};
    window.termClear=function(){scrollback=[];const b=activeBuf();for(let y=0;y<rows;y++)if(y!==cy)b[y]=blankRow(cols);render();box.focus();};
    window.termSend=function(s){if(!s)return;inQueue+=s;if(!busy)poll(true);box.focus();};
    window.termSendKey=function(k){const m={ArrowUp:appCursor?'\x1bOA':'\x1b[A',ArrowDown:appCursor?'\x1bOB':'\x1b[B',ArrowRight:appCursor?'\x1bOC':'\x1b[C',ArrowLeft:appCursor?'\x1bOD':'\x1b[D',Home:'\x1b[H',End:'\x1b[F',PageUp:'\x1b[5~',PageDown:'\x1b[6~',Delete:'\x1b[3~',Insert:'\x1b[2~'};if(m[k])termSend(m[k]);};
    box.addEventListener('keydown',function(e){
      if(e.ctrlKey&&e.shiftKey&&(e.key==='C'||e.key==='V'))return;
      if(e.ctrlKey&&!e.altKey&&!e.metaKey&&e.key.length===1){const u=e.key.toUpperCase().charCodeAt(0);if(u>=65&&u<=90){e.preventDefault();termSend(String.fromCharCode(u-64));return;}}
      if(e.metaKey)return;
      const spec={Enter:'\r',Backspace:'\x7f',Tab:'\t',Escape:'\x1b',ArrowUp:appCursor?'\x1bOA':'\x1b[A',ArrowDown:appCursor?'\x1bOB':'\x1b[B',ArrowRight:appCursor?'\x1bOC':'\x1b[C',ArrowLeft:appCursor?'\x1bOD':'\x1b[D',Home:'\x1b[H',End:'\x1b[F',PageUp:'\x1b[5~',PageDown:'\x1b[6~',Delete:'\x1b[3~'};
      if(spec[e.key]){e.preventDefault();termSend(spec[e.key]);return;}
      if(e.key.length===1&&!e.ctrlKey&&!e.altKey){e.preventDefault();termSend(e.key);}
    });
    box.addEventListener('paste',function(e){const t=(e.clipboardData||window.clipboardData).getData('text');if(t){e.preventDefault();termSend(t);}});
    window.addEventListener('resize',()=>{calcSize();render();});
    termConnect(false);
  })();
  </script>"#;
    tmpl.replace("__CSRF__", &json_str(csrf))
}
