use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::fm;
use crate::html::{self, LayoutCtx};
use crate::pty::PtyManager;
use crate::rss;
use crate::store::{constant_time_eq, Session, Store};
use crate::sysinfo;

const GUIDE_HTML: &str = include_str!("../assets/guide.html");
const COOKIE_NAME: &str = "oshub_sid";

pub struct AppState {
    pub store: Store,
    pub pty: PtyManager,
}

pub fn run_server(bind: &str, store: Store) -> Result<(), String> {
    let server = Server::http(bind).map_err(|e| format!("Gagal bind {bind}: {e}"))?;
    let state = Arc::new(AppState {
        store,
        pty: PtyManager::new(),
    });

    // Background thread: collect metrics every 5 minutes (initial sample after 5s)
    {
        let st = state.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(5));
            loop {
                let sample = sysinfo::collect_metric_sample();
                st.store.push_metric(sample);
                thread::sleep(Duration::from_secs(300));
            }
        });
    }

    // Background thread: refresh RSS feeds every 30 minutes
    {
        let st = state.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(60));
            loop {
                let has_feeds = !st.store.data.lock().unwrap().rss_feeds.is_empty();
                if has_feeds {
                    let _ = rss::fetch_all_feeds(&st.store);
                }
                thread::sleep(Duration::from_secs(1800));
            }
        });
    }

    eprintln!("openstick-hub (Rust) listening on http://{bind}");

    // Lightweight 2-worker pool (minimal RAM on 317MB MSM8916, still supports concurrent PTY/FM)
    let server = Arc::new(server);
    let mut handles = Vec::new();
    for _ in 0..2 {
        let srv = server.clone();
        let st = state.clone();
        handles.push(thread::spawn(move || {
            for req in srv.incoming_requests() {
                handle_request(req, &st);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    Ok(())
}

fn header(name: &str, val: &str) -> Header {
    Header::from_bytes(name.as_bytes(), val.as_bytes()).unwrap()
}

fn respond_html(req: Request, status: u16, body: String) {
    let resp = Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", "text/html; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
        .with_header(header("X-Frame-Options", "DENY"));
    let _ = req.respond(resp);
}

fn respond_json(req: Request, status: u16, val: serde_json::Value) {
    let resp = Response::from_string(val.to_string())
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    let _ = req.respond(resp);
}

fn respond_redirect(req: Request, location: &str, set_cookie: Option<&str>) {
    let mut resp = Response::from_string("")
        .with_status_code(StatusCode(302))
        .with_header(header("Location", location));
    if let Some(c) = set_cookie {
        resp = resp.with_header(header("Set-Cookie", c));
    }
    let _ = req.respond(resp);
}

fn get_header(req: &Request, key: &str) -> String {
    for h in req.headers() {
        if h.field.as_str().as_str().eq_ignore_ascii_case(key) {
            return h.value.as_str().to_string();
        }
    }
    String::new()
}

fn get_cookie(req: &Request, name: &str) -> Option<String> {
    let raw = get_header(req, "Cookie");
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn split_url(url: &str) -> (&str, HashMap<String, String>) {
    match url.split_once('?') {
        Some((p, q)) => (p, parse_urlencoded(q)),
        None => (url, HashMap::new()),
    }
}

fn urldecode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(v) = u8::from_str_radix(hex, 16) {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_urlencoded(body: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in body.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(urldecode(k), urldecode(v));
    }
    map
}

fn read_body_bytes(req: &mut Request, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let reader = req.as_reader();
    loop {
        let n = reader.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if buf.len() + n > max_bytes {
            return Err("Body terlalu besar.".into());
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

struct MultipartData {
    fields: HashMap<String, String>,
    file_chunk: Vec<u8>,
}

fn parse_multipart(content_type: &str, body: &[u8]) -> Option<MultipartData> {
    let boundary = content_type
        .split(';')
        .find_map(|p| {
            let t = p.trim();
            t.strip_prefix("boundary=")
                .map(|b| b.trim_matches('"').to_string())
        })?;
    let sep = format!("--{boundary}").into_bytes();
    let mut fields = HashMap::new();
    let mut file_chunk = Vec::new();

    let mut pos = 0usize;
    while let Some(rel) = find_bytes(&body[pos..], &sep) {
        let part_start = pos + rel + sep.len();
        if part_start + 2 <= body.len() && &body[part_start..part_start + 2] == b"--" {
            break;
        }
        let header_start = if body[part_start..].starts_with(b"\r\n") {
            part_start + 2
        } else {
            part_start
        };
        let next_rel = find_bytes(&body[header_start..], &sep)?;
        let part = &body[header_start..header_start + next_rel];
        let part = part.strip_suffix(b"\r\n").unwrap_or(part);

        if let Some(hdr_end) = find_bytes(part, b"\r\n\r\n") {
            let hdr_str = String::from_utf8_lossy(&part[..hdr_end]);
            let val_bytes = &part[hdr_end + 4..];
            if let Some(name) = extract_disp_name(&hdr_str) {
                if name == "chunk" {
                    file_chunk = val_bytes.to_vec();
                } else {
                    fields.insert(name, String::from_utf8_lossy(val_bytes).into_owned());
                }
            }
        }
        pos = header_start + next_rel;
    }

    Some(MultipartData { fields, file_chunk })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn extract_disp_name(headers: &str) -> Option<String> {
    for line in headers.lines() {
        if line.to_ascii_lowercase().starts_with("content-disposition:") {
            if let Some(idx) = line.find("name=\"") {
                let rest = &line[idx + 6..];
                if let Some(end) = rest.find('"') {
                    return Some(rest[..end].to_string());
                }
            }
        }
    }
    None
}

fn handle_request(mut req: Request, state: &Arc<AppState>) {
    let url = req.url().to_string();
    let (path, query) = split_url(&url);

    // 1. Guide App & Live Telemetry (public, lightweight)
    if path == "/guide" {
        respond_redirect(req, "/guide/", None);
        return;
    }
    if path == "/guide/" || path == "/guide/index.html" {
        let resp = Response::from_string(GUIDE_HTML)
            .with_status_code(StatusCode(200))
            .with_header(header("Content-Type", "text/html; charset=utf-8"))
            .with_header(header("Cache-Control", "public, max-age=300"));
        let _ = req.respond(resp);
        return;
    }
    if path == "/guide/telemetry.php" || path == "/guide/telemetry" {
        let mem = sysinfo::read_meminfo();
        let (_, _, load1) = sysinfo::read_uptime_and_load();
        let (cpu_temp, _) = sysinfo::read_thermal_zones();
        let rss_kb = sysinfo::read_self_rss_kb();
        respond_json(
            req,
            200,
            json!({
                "live": true,
                "host": sysinfo::read_hostname(),
                "arch": std::env::consts::ARCH,
                "php": format!("Rust {}", env!("CARGO_PKG_VERSION")),
                "mem_total_mb": mem.total_mb,
                "mem_used_mb": mem.used_mb,
                "mem_avail_mb": mem.avail_mb,
                "swap_total_mb": mem.swap_total_mb,
                "swap_used_mb": mem.swap_used_mb,
                "load1": load1,
                "cpu_temp_c": cpu_temp,
                "php_mem_kb": rss_kb,
                "guide_size_kb": (GUIDE_HTML.len() as f64 / 1024.0 * 10.0).round() / 10.0
            }),
        );
        return;
    }

    if path == "/favicon.ico" {
        let _ = req.respond(Response::from_string("").with_status_code(StatusCode(204)));
        return;
    }

    if path != "/" {
        respond_redirect(req, "/", None);
        return;
    }

    let needs_setup = state.store.needs_initial_setup();
    let sid_opt = get_cookie(&req, COOKIE_NAME);
    let session: Option<Session> = sid_opt
        .as_deref()
        .and_then(|sid| state.store.get_session(sid));

    let mut tab = query
        .get("tab")
        .map(|s| s.as_str())
        .unwrap_or("dash")
        .to_string();
    if !matches!(
        tab.as_str(),
        "dash" | "mon" | "rss" | "sim" | "files" | "term"
    ) {
        tab = "dash".into();
    }

    // Streaming file download
    if session.is_some()
        && req.method() == &Method::Get
        && query.get("fm_dl").map(|s| s.as_str()) == Some("1")
    {
        let dl_path = query.get("path").map(|s| s.as_str()).unwrap_or("");
        match fm::stat_file(dl_path) {
            Ok((rp, fname, size)) => match File::open(&rp) {
                Ok(file) => {
                    let resp = Response::from_file(file)
                        .with_status_code(StatusCode(200))
                        .with_header(header("Content-Type", "application/octet-stream"))
                        .with_header(header(
                            "Content-Disposition",
                            &format!("attachment; filename=\"{fname}\""),
                        ))
                        .with_header(header("Content-Length", &size.to_string()))
                        .with_header(header("Cache-Control", "no-store"));
                    let _ = req.respond(resp);
                }
                Err(_) => {
                    let _ = req.respond(
                        Response::from_string("Gagal membuka file")
                            .with_status_code(StatusCode(404)),
                    );
                }
            },
            Err(e) => {
                let _ = req.respond(Response::from_string(e).with_status_code(StatusCode(404)));
            }
        }
        return;
    }

    let mut flash = String::new();
    let mut error = String::new();
    let mut ussd_output = String::new();
    let mut last_dial = String::new();
    let mut post_dir_override: Option<String> = None;

    if req.method() == &Method::Post {
        let ct = get_header(&req, "Content-Type");
        let (form, file_chunk) = if ct.to_ascii_lowercase().starts_with("multipart/form-data") {
            match read_body_bytes(&mut req, 1_200_000) {
                Ok(raw) => match parse_multipart(&ct, &raw) {
                    Some(mp) => (mp.fields, mp.file_chunk),
                    None => {
                        respond_json(
                            req,
                            400,
                            json!({"ok": false, "error": "Multipart tidak valid."}),
                        );
                        return;
                    }
                },
                Err(e) => {
                    respond_json(req, 413, json!({"ok": false, "error": e}));
                    return;
                }
            }
        } else {
            match read_body_bytes(&mut req, 600_000) {
                Ok(raw) => {
                    let body_str = String::from_utf8_lossy(&raw);
                    (parse_urlencoded(&body_str), Vec::new())
                }
                Err(e) => {
                    respond_html(req, 413, format!("Error: {e}"));
                    return;
                }
            }
        };

        let act = form.get("action").map(|s| s.as_str()).unwrap_or("");

        if act == "setup_admin" && needs_setup {
            let u = form.get("username").map(|s| s.trim()).unwrap_or("");
            let p = form.get("password").map(|s| s.as_str()).unwrap_or("");
            let valid_u = u.len() >= 3
                && u.len() <= 32
                && u.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
            if !valid_u {
                error = "Username harus 3-32 karakter (huruf, angka, _, ., -).".into();
            } else if p.len() < 6 {
                error = "Password minimal 6 karakter.".into();
            } else {
                match state.store.create_admin(u, p) {
                    Ok(user) => {
                        let (sid, _) = state.store.create_session(user.id, user.username);
                        let cookie = format!("{COOKIE_NAME}={sid}; Path=/; HttpOnly; SameSite=Lax");
                        respond_redirect(req, "/", Some(&cookie));
                        return;
                    }
                    Err(e) => error = e,
                }
            }
        } else if act == "login" && !needs_setup {
            let u = form.get("username").map(|s| s.trim()).unwrap_or("");
            let p = form.get("password").map(|s| s.as_str()).unwrap_or("");
            if let Some(user) = state.store.verify_login(u, p) {
                let (sid, _) = state.store.create_session(user.id, user.username);
                let cookie = format!("{COOKIE_NAME}={sid}; Path=/; HttpOnly; SameSite=Lax");
                respond_redirect(req, "/", Some(&cookie));
                return;
            } else {
                error = "Username atau password salah.".into();
            }
        } else if let Some(sess) = session.as_ref() {
            let post_csrf = form.get("csrf").map(|s| s.as_str()).unwrap_or("");
            if !constant_time_eq(&sess.csrf, post_csrf) {
                let _ = req.respond(
                    Response::from_string("CSRF verification failed")
                        .with_status_code(StatusCode(403)),
                );
                return;
            }

            match act {
                "logout" => {
                    state.pty.stop(&sess.term_tok);
                    if let Some(sid) = sid_opt.as_deref() {
                        state.store.remove_session(sid);
                    }
                    let clear =
                        format!("{COOKIE_NAME}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax");
                    respond_redirect(req, "/", Some(&clear));
                    return;
                }
                "fm_upload_chunk" => {
                    let dir = form.get("dir").map(|s| s.as_str()).unwrap_or("");
                    let name = form.get("name").map(|s| s.as_str()).unwrap_or("");
                    let uid = form.get("uid").map(|s| s.as_str()).unwrap_or("");
                    let offset = form
                        .get("offset")
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0);
                    let is_final = form.get("final").map(|s| s.as_str()) == Some("1");
                    match fm::upload_chunk(dir, name, uid, offset, is_final, &file_chunk) {
                        Ok((true, dest, sz)) => respond_json(
                            req,
                            200,
                            json!({"ok": true, "done": true, "path": dest, "size": sz}),
                        ),
                        Ok((false, _, written)) => respond_json(
                            req,
                            200,
                            json!({"ok": true, "done": false, "written": written}),
                        ),
                        Err(e) => respond_json(req, 200, json!({"ok": false, "error": e})),
                    }
                    return;
                }
                "fm_read" => {
                    let p = form.get("path").map(|s| s.as_str()).unwrap_or("");
                    match fm::read_text(p) {
                        Ok((rp, name, sz, content)) => respond_json(
                            req,
                            200,
                            json!({"ok": true, "path": rp, "name": name, "size": sz, "content": content}),
                        ),
                        Err(e) => respond_json(req, 200, json!({"ok": false, "error": e})),
                    }
                    return;
                }
                "fm_save" => {
                    let p = form.get("path").map(|s| s.as_str()).unwrap_or("");
                    let content = form.get("content").map(|s| s.as_str()).unwrap_or("");
                    match fm::write_text(p, content) {
                        Ok((rp, sz)) => {
                            respond_json(req, 200, json!({"ok": true, "path": rp, "size": sz}))
                        }
                        Err(e) => respond_json(req, 200, json!({"ok": false, "error": e})),
                    }
                    return;
                }
                "fm_mkdir" => {
                    tab = "files".into();
                    let dir = form.get("dir").cloned().unwrap_or_default();
                    post_dir_override = Some(dir.clone());
                    let name = form.get("name").map(|s| s.as_str()).unwrap_or("");
                    match fm::mkdir(&dir, name) {
                        Ok(_) => flash = format!("Folder dibuat: {name}"),
                        Err(e) => error = e,
                    }
                }
                "fm_rename" => {
                    tab = "files".into();
                    if let Some(d) = form.get("dir") {
                        post_dir_override = Some(d.clone());
                    }
                    let path_p = form.get("path").map(|s| s.as_str()).unwrap_or("");
                    let new_name = form.get("new_name").map(|s| s.as_str()).unwrap_or("");
                    match fm::rename_item(path_p, new_name) {
                        Ok(_) => flash = format!("Nama diubah menjadi: {new_name}"),
                        Err(e) => error = e,
                    }
                }
                "fm_delete" => {
                    tab = "files".into();
                    if let Some(d) = form.get("dir") {
                        post_dir_override = Some(d.clone());
                    }
                    let path_p = form.get("path").map(|s| s.as_str()).unwrap_or("");
                    match fm::delete_item(path_p) {
                        Ok(_) => flash = "Target berhasil dihapus.".into(),
                        Err(e) => error = e,
                    }
                }
                "term_api" => {
                    let op = form.get("op").map(|s| s.as_str()).unwrap_or("io");
                    let cols = form
                        .get("cols")
                        .and_then(|s| s.parse::<u16>().ok())
                        .unwrap_or(80)
                        .clamp(20, 240);
                    let rows = form
                        .get("rows")
                        .and_then(|s| s.parse::<u16>().ok())
                        .unwrap_or(24)
                        .clamp(8, 80);
                    match op {
                        "start" => match state.pty.start(&sess.term_tok, cols, rows) {
                            Ok(_) => respond_json(req, 200, json!({"ok": true, "msg": "READY"})),
                            Err(e) => respond_json(req, 200, json!({"ok": false, "msg": e})),
                        },
                        "stop" => {
                            state.pty.stop(&sess.term_tok);
                            respond_json(req, 200, json!({"ok": true}));
                        }
                        _ => {
                            let since = form
                                .get("since")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(0);
                            let inp = form.get("in").map(|s| s.as_str()).unwrap_or("");
                            let resp = state.pty.io(&sess.term_tok, since, inp, cols, rows);
                            respond_json(
                                req,
                                200,
                                serde_json::to_value(resp).unwrap_or_else(|_| json!({"ok": false})),
                            );
                        }
                    }
                    return;
                }
                "svc" => {
                    let op = form.get("op").map(|s| s.as_str()).unwrap_or("");
                    let svc = form.get("svc").map(|s| s.as_str()).unwrap_or("");
                    match sysinfo::control_service(op, svc) {
                        Ok(msg) => {
                            state.store.log_action(&format!("Service {svc} -> {op}"));
                            flash = msg;
                        }
                        Err(e) => error = e,
                    }
                }
                "led" => {
                    let led = form.get("led").map(|s| s.as_str()).unwrap_or("");
                    let val = form.get("val").map(|s| s.as_str()).unwrap_or("");
                    match sysinfo::set_led(led, val) {
                        Ok(_) => flash = format!("LED {led} diset ke {val}."),
                        Err(e) => error = e,
                    }
                }
                "ts_up" => {
                    let out = sysinfo::tailscale_up();
                    state.store.log_action("Tailscale up triggered");
                    flash = out;
                }
                "add_note" => {
                    let title = form.get("title").map(|s| s.trim()).unwrap_or("");
                    let content = form.get("content").map(|s| s.trim()).unwrap_or("");
                    if !title.is_empty() || !content.is_empty() {
                        state.store.add_note(title, content);
                        flash = "Catatan disimpan.".into();
                    }
                }
                "del_note" => {
                    if let Some(id) = form.get("id").and_then(|s| s.parse::<u64>().ok()) {
                        state.store.delete_note(id);
                        flash = "Catatan dihapus.".into();
                    }
                }
                "passwd" => {
                    let newp = form.get("new_password").map(|s| s.as_str()).unwrap_or("");
                    if newp.len() >= 4 {
                        match state.store.change_password(sess.uid, newp) {
                            Ok(_) => flash = "Password berhasil diubah.".into(),
                            Err(e) => error = e,
                        }
                    } else {
                        error = "Password minimal 4 karakter.".into();
                    }
                }
                "wifi" => {
                    let ssid = form.get("ssid").map(|s| s.trim()).unwrap_or("");
                    let psk = form.get("psk").map(|s| s.as_str()).unwrap_or("");
                    if has_ctrl(ssid) || has_ctrl(psk) {
                        error = "SSID dan password Wi-Fi tidak boleh mengandung karakter kontrol.".into();
                    } else if ssid.is_empty() || ssid.len() > 32 {
                        error = "SSID Wi-Fi harus 1-32 karakter.".into();
                    } else if psk.len() < 8 || psk.len() > 63 {
                        error = "Password Wi-Fi (WPA2) harus 8-63 karakter.".into();
                    } else {
                        match sysinfo::wifi_set_ap(ssid, psk) {
                            Ok(_) => {
                                state.store.log_action(&format!("Wi-Fi SSID diubah -> {ssid}"));
                                flash = format!("Wi-Fi diubah ke SSID \"{ssid}\". Hotspot restart dalam 1 detik.");
                            }
                            Err(e) => error = format!("Gagal mengubah Wi-Fi: {e}"),
                        }
                    }
                }
                "wifi_scan" => {
                    let nets = sysinfo::wifi_scan();
                    respond_json(req, 200, json!({"ok": true, "nets": nets}));
                    return;
                }
                "wifi_sta" => {
                    let ssid = form.get("sta_ssid").map(|s| s.trim()).unwrap_or("");
                    let psk = form.get("sta_psk").map(|s| s.as_str()).unwrap_or("");
                    if has_ctrl(ssid) || has_ctrl(psk) {
                        error = "SSID/password tidak valid.".into();
                    } else if ssid.is_empty() || ssid.len() > 32 {
                        error = "SSID Wi-Fi harus 1-32 karakter.".into();
                    } else if !psk.is_empty() && (psk.len() < 8 || psk.len() > 63) {
                        error = "Password Wi-Fi harus 8-63 karakter (atau kosongkan jika Open).".into();
                    } else {
                        match sysinfo::wifi_connect_sta(ssid, psk) {
                            Ok(_) => {
                                state.store.log_action(&format!("Wi-Fi Client konek -> {ssid}"));
                                flash = format!("Terhubung ke Wi-Fi \"{ssid}\" (Client/STA).");
                            }
                            Err(e) => {
                                error = format!("Gagal konek ke \"{ssid}\" ({e}). Kembali ke Hotspot (AP).");
                            }
                        }
                    }
                }
                "wifi_ap" => match sysinfo::wifi_return_ap() {
                    Ok(_) => {
                        state.store.log_action("Wi-Fi kembali ke mode Hotspot (AP)");
                        flash = "Wi-Fi dikembalikan ke mode Hotspot (AP).".into();
                    }
                    Err(e) => error = format!("Gagal kembali ke Hotspot: {e}"),
                },
                "collect_now" => {
                    tab = "mon".into();
                    let sample = sysinfo::collect_metric_sample();
                    state.store.push_metric(sample);
                    flash = "Sampel metrik terbaru berhasil direkam.".into();
                }
                "rss_add" => {
                    tab = "rss".into();
                    let url_str = form.get("url").map(|s| s.trim()).unwrap_or("");
                    let title_in = form.get("title").map(|s| s.trim()).unwrap_or("");
                    if rss::is_safe_http_url(url_str) {
                        let title = if title_in.is_empty() {
                            url_str
                                .split("://")
                                .nth(1)
                                .unwrap_or(url_str)
                                .split('/')
                                .next()
                                .unwrap_or("Feed")
                                .to_string()
                        } else {
                            title_in.to_string()
                        };
                        let new_feed = {
                            let mut d = state.store.data.lock().unwrap();
                            if d.rss_feeds.iter().any(|f| f.url == url_str) {
                                None
                            } else {
                                d.next_feed_id += 1;
                                let feed = crate::store::RssFeed {
                                    id: d.next_feed_id,
                                    title,
                                    url: url_str.to_string(),
                                    last_fetch: String::new(),
                                    last_error: String::new(),
                                };
                                d.rss_feeds.push(feed.clone());
                                state.store.save_state(&d);
                                Some(feed)
                            }
                        };
                        if let Some(feed) = new_feed {
                            let res = rss::fetch_feed(&state.store, &feed);
                            flash = format!("Feed ditambahkan ({res}).");
                        } else {
                            error = "URL feed sudah ada.".into();
                        }
                    } else {
                        error = "URL RSS harus diawali http:// atau https://".into();
                    }
                }
                "rss_del" => {
                    tab = "rss".into();
                    if let Some(fid) = form.get("feed_id").and_then(|s| s.parse::<u64>().ok()) {
                        let mut d = state.store.data.lock().unwrap();
                        d.rss_items.retain(|i| i.feed_id != fid);
                        d.rss_feeds.retain(|f| f.id != fid);
                        state.store.save_state(&d);
                        flash = "Feed RSS dihapus.".into();
                    }
                }
                "rss_refresh" => {
                    tab = "rss".into();
                    let res = rss::fetch_all_feeds(&state.store);
                    flash = format!("Feed diperbarui: {res}");
                }
                "rss_toggle" => {
                    tab = "rss".into();
                    if let Some(iid) = form.get("item_id").and_then(|s| s.parse::<u64>().ok()) {
                        let mut d = state.store.data.lock().unwrap();
                        if let Some(it) = d.rss_items.iter_mut().find(|i| i.id == iid) {
                            it.is_read = !it.is_read;
                        }
                        state.store.save_state(&d);
                    }
                }
                "rss_read_all" => {
                    tab = "rss".into();
                    let mut d = state.store.data.lock().unwrap();
                    for it in &mut d.rss_items {
                        it.is_read = true;
                    }
                    state.store.save_state(&d);
                    flash = "Semua artikel ditandai sudah dibaca.".into();
                }
                "rss_fetch_article" => {
                    if let Some(iid) = form.get("item_id").and_then(|s| s.parse::<u64>().ok()) {
                        let _ = rss::fetch_single_article(&state.store, iid);
                        respond_redirect(req, &format!("/?tab=rss&read={iid}"), None);
                        return;
                    }
                }
                "reboot" => {
                    state.store.log_action("System reboot");
                    sysinfo::system_reboot();
                    flash = "Modem sedang reboot... tunggu ~35 detik lalu muat ulang halaman.".into();
                }
                "sms_send" => {
                    tab = "sim".into();
                    let num: String = form
                        .get("sms_number")
                        .map(|s| s.chars().filter(|c| !c.is_whitespace() && *c != '-').collect())
                        .unwrap_or_default();
                    let msg = form.get("sms_text").map(|s| s.trim()).unwrap_or("");
                    let valid_num = !num.is_empty()
                        && num.len() <= 24
                        && num
                            .chars()
                            .enumerate()
                            .all(|(i, c)| c.is_ascii_digit() || (i == 0 && c == '+'));
                    if !valid_num {
                        error = "Nomor tujuan SMS tidak valid.".into();
                    } else if msg.is_empty() || msg.len() > 480 {
                        error = "Isi SMS harus 1-480 karakter.".into();
                    } else {
                        match sysinfo::sms_send(&num, msg) {
                            Ok(_) => {
                                state.store.log_action(&format!("SMS dikirim ke {num}"));
                                flash = format!("SMS terkirim ke {num}.");
                            }
                            Err(e) => error = format!("Gagal kirim SMS: {e}"),
                        }
                    }
                }
                "sms_del" => {
                    tab = "sim".into();
                    let sid = form.get("sms_id").map(|s| s.trim()).unwrap_or("");
                    if !sid.is_empty() && sid.chars().all(|c| c.is_ascii_digit()) {
                        match sysinfo::sms_delete(sid) {
                            Ok(_) => flash = format!("SMS #{sid} dihapus."),
                            Err(e) => error = format!("Gagal hapus SMS: {e}"),
                        }
                    }
                }
                "dial_submit" => {
                    tab = "sim".into();
                    let num: String = form
                        .get("dial_num")
                        .map(|s| s.chars().filter(|c| !c.is_whitespace()).collect())
                        .unwrap_or_default();
                    last_dial = num.clone();
                    let sub_raw = form.get("subact").map(|s| s.as_str()).unwrap_or("");
                    let sub = if sub_raw == "ussd" || sub_raw == "call" {
                        sub_raw
                    } else if num.starts_with('*') || num.starts_with('#') || num.ends_with('#') {
                        "ussd"
                    } else {
                        "call"
                    };
                    if sub == "ussd" {
                        let valid = !num.is_empty()
                            && num.len() <= 32
                            && num.chars().all(|c| c.is_ascii_digit() || c == '*' || c == '#');
                        if !valid {
                            error = "Kode USSD tidak valid (contoh: *888#).".into();
                        } else {
                            let (rc, out) = sysinfo::ussd_init(&num);
                            ussd_output = out.clone();
                            if rc == 0 {
                                state.store.log_action(&format!("USSD {num}"));
                                flash = format!("USSD {num} selesai.");
                            } else {
                                let hint = if out.contains("NoNetworkFound") {
                                    " (Aktifkan Auto 2G/3G/4G untuk USSD non-VoLTE.)"
                                } else {
                                    ""
                                };
                                error = format!("Gagal USSD: {out}{hint}");
                            }
                        }
                    } else {
                        let valid = !num.is_empty()
                            && num.len() <= 24
                            && num.chars().enumerate().all(|(i, c)| {
                                c.is_ascii_digit() || c == '*' || c == '#' || (i == 0 && c == '+')
                            });
                        if !valid {
                            error = "Nomor panggilan tidak valid.".into();
                        } else {
                            match sysinfo::call_dial(&num) {
                                Ok(_) => {
                                    state.store.log_action(&format!("Call ke {num}"));
                                    flash = format!("Memanggil {num}...");
                                }
                                Err(e) => error = format!("Gagal memulai panggilan: {e}"),
                            }
                        }
                    }
                }
                "ussd_resp" => {
                    tab = "sim".into();
                    let rep = form.get("ussd_reply").map(|s| s.trim()).unwrap_or("");
                    if rep.is_empty() || rep.len() > 160 || has_ctrl(rep) {
                        error = "Balasan USSD tidak valid.".into();
                    } else {
                        let (rc, out) = sysinfo::ussd_respond(rep);
                        ussd_output = out.clone();
                        if rc == 0 {
                            flash = "Balasan USSD dikirim.".into();
                        } else {
                            error = format!("Gagal balas USSD: {out}");
                        }
                    }
                }
                "ussd_cancel" => {
                    tab = "sim".into();
                    match sysinfo::ussd_cancel() {
                        Ok(_) => flash = "Sesi USSD ditutup.".into(),
                        Err(e) => error = format!("Gagal tutup USSD: {e}"),
                    }
                }
                "call_act" => {
                    tab = "sim".into();
                    let op = form.get("op").map(|s| s.as_str()).unwrap_or("");
                    let cid = form.get("call_id").map(|s| s.trim()).unwrap_or("");
                    if !cid.is_empty() && cid.chars().all(|c| c.is_ascii_digit()) {
                        match sysinfo::call_action(op, cid) {
                            Ok(_) => flash = format!("Perintah call ({op} #{cid}) dijalankan."),
                            Err(e) => error = format!("Gagal call: {e}"),
                        }
                    }
                }
                "call_dtmf" => {
                    tab = "sim".into();
                    let cid = form.get("call_id").map(|s| s.trim()).unwrap_or("");
                    let dig = form.get("dtmf").map(|s| s.trim()).unwrap_or("");
                    let valid = !cid.is_empty()
                        && cid.chars().all(|c| c.is_ascii_digit())
                        && !dig.is_empty()
                        && dig.len() <= 32
                        && dig.chars().all(|c| {
                            c.is_ascii_digit()
                                || matches!(c, 'A'..='D' | 'a'..='d' | '*' | '#')
                        });
                    if valid {
                        match sysinfo::call_dtmf(cid, dig) {
                            Ok(_) => flash = format!("DTMF dikirim: {dig}"),
                            Err(e) => error = format!("Gagal kirim DTMF: {e}"),
                        }
                    } else {
                        error = "Digit DTMF tidak valid.".into();
                    }
                }
                "modem_mode" => {
                    tab = "sim".into();
                    let mode = form.get("mode").map(|s| s.as_str()).unwrap_or("");
                    match sysinfo::modem_set_mode(mode) {
                        Ok(_) => {
                            state.store.log_action(&format!("Mode modem -> {mode}"));
                            flash = format!(
                                "Mode jaringan diubah ke {}.",
                                if mode == "4g" {
                                    "4G Only"
                                } else {
                                    "Auto 2G/3G/4G (4G Preferred)"
                                }
                            );
                        }
                        Err(e) => error = format!("Gagal ubah mode jaringan: {e}"),
                    }
                }
                _ => {}
            }
        }
    }

    // Render page
    if needs_setup {
        respond_html(req, 200, html::render_setup(&error));
        return;
    }

    let Some(sess) = session else {
        respond_html(req, 200, html::render_login(&error));
        return;
    };

    let host_hdr = get_header(&req, "Host");
    let host = host_hdr
        .split(':')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("192.168.5.1");

    let body = match tab.as_str() {
        "dash" => {
            let st = sysinfo::read_system_status();
            let d = state.store.data.lock().unwrap();
            html::render_dash(&st, &d.notes, &d.audit_log, &sess.csrf)
        }
        "sim" => {
            let sim_data = sysinfo::read_sim_page();
            html::render_sim(&sim_data, &ussd_output, &last_dial, &sess.csrf)
        }
        "mon" => {
            let m = state.store.metrics.lock().unwrap();
            html::render_mon(&m.samples, &sess.csrf)
        }
        "rss" => {
            let read_id = query
                .get("read")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            if read_id > 0 {
                let mut need_fetch = false;
                {
                    let mut d = state.store.data.lock().unwrap();
                    if let Some(it) = d.rss_items.iter_mut().find(|i| i.id == read_id) {
                        if !it.is_read {
                            it.is_read = true;
                        }
                        if rss::strip_tags(&it.content_html).len() < 350 && !it.link.is_empty() {
                            need_fetch = true;
                        }
                        state.store.save_state(&d);
                    }
                }
                if need_fetch {
                    let _ = rss::fetch_single_article(&state.store, read_id);
                }
                let d = state.store.data.lock().unwrap();
                if let Some(art) = d.rss_items.iter().find(|i| i.id == read_id) {
                    let ftitle = d
                        .rss_feeds
                        .iter()
                        .find(|f| f.id == art.feed_id)
                        .map(|f| f.title.as_str())
                        .unwrap_or("Feed");
                    html::render_rss_reader(art, ftitle, &sess.csrf)
                } else {
                    "<div class=\"card\"><p>Artikel tidak ditemukan.</p><a class=\"btn\" href=\"/?tab=rss\">Kembali</a></div>".into()
                }
            } else {
                let fid = query
                    .get("fid")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let only_unread = query.get("unread").map(|s| s.as_str()) == Some("1");
                let d = state.store.data.lock().unwrap();
                html::render_rss_list(&d.rss_feeds, &d.rss_items, fid, only_unread, &sess.csrf)
            }
        }
        "files" => {
            let dir = post_dir_override
                .or_else(|| query.get("dir").cloned())
                .unwrap_or_else(fm::default_home);
            let show_hidden = query.get("hidden").map(|s| s.as_str()) == Some("1");
            let list = fm::list_dir(&dir, show_hidden);
            html::render_files(&list, show_hidden, &sess.csrf)
        }
        "term" => html::render_term(&sess.csrf),
        _ => String::new(),
    };

    let ctx = LayoutCtx {
        uname: &sess.uname,
        host,
        csrf: &sess.csrf,
        tab: &tab,
        unread_cnt: state.store.unread_rss_count(),
        flash: &flash,
        error: &error,
        rss_kb: sysinfo::read_self_rss_kb(),
    };
    respond_html(req, 200, html::render_shell(&ctx, &body));
}

fn has_ctrl(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 || b == 0x7f)
}
