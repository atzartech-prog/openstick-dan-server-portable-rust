use chrono::{DateTime, Local};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::process::Command;

use crate::html::h;
use crate::store::{now_str, now_unix, RssFeed, RssItem, Store};

const UA: &str = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36";

fn curl_fetch(url: &str, max_bytes: usize) -> Result<String, String> {
    if !is_safe_http_url(url) {
        return Err("URL tidak valid".into());
    }
    let out = Command::new("curl")
        .args([
            "-sSL",
            "--http1.1",
            "--max-time",
            "12",
            "--max-filesize",
            &max_bytes.to_string(),
            "-w",
            "\n__HTTP_CODE:%{http_code}__",
            "-A",
            UA,
            url,
        ])
        .output()
        .map_err(|e| format!("Gagal menjalankan curl: {e}"))?;

    let raw = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();

    if let Some(idx) = raw.rfind("\n__HTTP_CODE:") {
        let code_str = raw[idx + 13..].trim().trim_end_matches("__");
        let code: u16 = code_str.parse().unwrap_or(0);
        let body = &raw[..idx];
        if code == 0 {
            return Err(if err.is_empty() {
                "Koneksi gagal / timeout".into()
            } else {
                err.chars().take(60).collect()
            });
        }
        if code >= 400 {
            return Err(format!("Server error HTTP {code}"));
        }
        if body.trim().is_empty() {
            return Err(format!("Respons kosong (HTTP {code})"));
        }
        Ok(body.to_string())
    } else if raw.trim().is_empty() {
        Err(if err.is_empty() {
            "Koneksi gagal / timeout".into()
        } else {
            err.chars().take(60).collect()
        })
    } else {
        Ok(raw)
    }
}

pub fn is_safe_http_url(u: &str) -> bool {
    let t = u.trim();
    t.starts_with("http://") || t.starts_with("https://")
}

struct ParsedEntry {
    guid: String,
    title: String,
    link: String,
    pub_date: String,
    desc: String,
    content_html: String,
}

fn parse_feed_xml(xml_str: &str) -> Result<Vec<ParsedEntry>, String> {
    let mut reader = Reader::from_str(xml_str);
    reader.config_mut().trim_text(false);

    let mut entries = Vec::new();
    let mut in_item = false;
    let mut in_entry = false;
    let mut cur_tag = String::new();

    let mut guid = String::new();
    let mut title = String::new();
    let mut link = String::new();
    let mut pub_date = String::new();
    let mut desc = String::new();
    let mut content = String::new();

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = local_name_lower(e.name().as_ref());
                if name == "item" && !in_item {
                    in_item = true;
                    guid.clear();
                    title.clear();
                    link.clear();
                    pub_date.clear();
                    desc.clear();
                    content.clear();
                } else if name == "entry" && !in_entry {
                    in_entry = true;
                    guid.clear();
                    title.clear();
                    link.clear();
                    pub_date.clear();
                    desc.clear();
                    content.clear();
                } else if in_item || in_entry {
                    if in_entry && name == "link" {
                        extract_atom_link(&e, &mut link);
                    }
                    cur_tag = full_name_lower(e.name().as_ref());
                }
            }
            Ok(Event::Empty(e)) => {
                if in_entry && local_name_lower(e.name().as_ref()) == "link" {
                    extract_atom_link(&e, &mut link);
                }
            }
            Ok(Event::Text(e)) => {
                if in_item || in_entry {
                    let txt = e.unescape().map(|c| c.into_owned()).unwrap_or_default();
                    assign_field(
                        &cur_tag,
                        &txt,
                        &mut guid,
                        &mut title,
                        &mut link,
                        &mut pub_date,
                        &mut desc,
                        &mut content,
                    );
                }
            }
            Ok(Event::CData(e)) => {
                if in_item || in_entry {
                    let txt = String::from_utf8_lossy(e.as_ref()).into_owned();
                    assign_field(
                        &cur_tag,
                        &txt,
                        &mut guid,
                        &mut title,
                        &mut link,
                        &mut pub_date,
                        &mut desc,
                        &mut content,
                    );
                }
            }
            Ok(Event::End(e)) => {
                let name = local_name_lower(e.name().as_ref());
                if (in_item && name == "item") || (in_entry && name == "entry") {
                    let t = title.trim().to_string();
                    let l = link.trim().to_string();
                    let g = if !guid.trim().is_empty() {
                        guid.trim().to_string()
                    } else if !l.is_empty() {
                        l.clone()
                    } else {
                        t.clone()
                    };
                    let raw_html = if !content.trim().is_empty() {
                        content.clone()
                    } else if in_entry && !desc.trim().is_empty() {
                        desc.clone()
                    } else {
                        String::new()
                    };
                    let content_html = if !raw_html.is_empty() {
                        sanitize_reader_html(&raw_html)
                    } else {
                        String::new()
                    };
                    let summary_src = if !desc.trim().is_empty() {
                        &desc
                    } else {
                        &content
                    };
                    let summary_clean = strip_tags(summary_src);
                    entries.push(ParsedEntry {
                        guid: g,
                        title: t,
                        link: l,
                        pub_date: pub_date.trim().to_string(),
                        desc: summary_clean,
                        content_html,
                    });
                    in_item = false;
                    in_entry = false;
                    cur_tag.clear();
                } else {
                    cur_tag.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => {
                if entries.is_empty() {
                    return Err("Format XML tidak valid / diblokir".into());
                }
                break;
            }
            _ => {}
        }
        buf.clear();
    }

    if entries.is_empty() {
        return Err("Struktur RSS/Atom tidak dikenali atau kosong".into());
    }
    Ok(entries)
}

fn local_name_lower(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    s.rsplit(':').next().unwrap_or(&s).to_ascii_lowercase()
}

fn full_name_lower(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).to_ascii_lowercase()
}

fn extract_atom_link(e: &quick_xml::events::BytesStart<'_>, link: &mut String) {
    let mut href = String::new();
    let mut rel = String::new();
    for attr in e.attributes().flatten() {
        let k = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
        let v = String::from_utf8_lossy(&attr.value).into_owned();
        if k == "href" {
            href = v;
        } else if k == "rel" {
            rel = v;
        }
    }
    if !href.is_empty() && (rel.is_empty() || rel == "alternate" || link.is_empty()) {
        *link = href;
    }
}

#[allow(clippy::too_many_arguments)]
fn assign_field(
    tag: &str,
    txt: &str,
    guid: &mut String,
    title: &mut String,
    link: &mut String,
    pub_date: &mut String,
    desc: &mut String,
    content: &mut String,
) {
    match tag {
        "title" => title.push_str(txt),
        "link" => {
            if link.is_empty() || !txt.trim().is_empty() {
                link.push_str(txt);
            }
        }
        "guid" | "id" => guid.push_str(txt),
        "pubdate" | "dc:date" | "updated" | "published" => {
            if pub_date.is_empty() {
                pub_date.push_str(txt);
            }
        }
        "description" | "summary" => desc.push_str(txt),
        "content:encoded" | "content" => content.push_str(txt),
        _ => {}
    }
}

fn format_pub_date(raw: &str, fallback_ts: i64) -> String {
    let s = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc2822(s) {
        return dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string();
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string();
    }
    DateTime::from_timestamp(fallback_ts, 0)
        .map(|d| d.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| now_str("%Y-%m-%d %H:%M"))
}

pub fn strip_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
            out.push(' ');
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(ch);
        }
    }
    decode_basic_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_basic_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&#8217;", "'")
        .replace("&#8220;", "\"")
        .replace("&#8221;", "\"")
}

/// Pure-Rust zero-dependency HTML sanitizer for image-free reader mode.
pub fn sanitize_reader_html(raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    let skip_blocks = [
        "script", "style", "noscript", "svg", "iframe", "video", "audio", "canvas", "form",
        "button", "nav", "aside", "header", "footer", "figure", "figcaption", "object", "embed",
    ];
    let allowed = [
        "p", "h1", "h2", "h3", "h4", "blockquote", "ul", "ol", "li", "pre", "code", "strong",
        "b", "em", "i", "br", "a",
    ];

    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = String::with_capacity(raw.len() / 2);
    let mut skip_depth: usize = 0;
    let mut skip_tag = String::new();
    let mut open_a_stack: Vec<bool> = Vec::new();

    while i < len {
        if bytes[i] == b'<' {
            // Comment <!-- ... -->
            if raw[i..].starts_with("<!--") {
                if let Some(end) = raw[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                } else {
                    break;
                }
            }
            if let Some(gt_rel) = raw[i + 1..].find('>') {
                let tag_inner = raw[i + 1..i + 1 + gt_rel].trim();
                i += 1 + gt_rel + 1;

                if tag_inner.is_empty() || tag_inner.starts_with('!') || tag_inner.starts_with('?') {
                    continue;
                }
                let is_close = tag_inner.starts_with('/');
                let rest = if is_close {
                    tag_inner[1..].trim()
                } else {
                    tag_inner
                };
                let is_self_close = rest.ends_with('/');
                let rest = rest.trim_end_matches('/').trim();
                let tag_name = rest
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();

                if skip_depth > 0 {
                    if !is_close && !is_self_close && tag_name == skip_tag {
                        skip_depth += 1;
                    } else if is_close && tag_name == skip_tag {
                        skip_depth -= 1;
                    }
                    continue;
                }

                if skip_blocks.contains(&tag_name.as_str()) {
                    if !is_close && !is_self_close {
                        skip_depth = 1;
                        skip_tag = tag_name;
                    }
                    continue;
                }

                if matches!(tag_name.as_str(), "img" | "picture" | "source") {
                    continue;
                }

                if allowed.contains(&tag_name.as_str()) {
                    if tag_name == "br" {
                        out.push_str("<br>");
                    } else if tag_name == "a" {
                        if !is_close {
                            if let Some(href) = extract_href(rest) {
                                if is_safe_http_url(&href) {
                                    out.push_str(&format!(
                                        "<a href=\"{}\" target=\"_blank\" rel=\"noopener\">",
                                        h(&href)
                                    ));
                                    open_a_stack.push(true);
                                } else {
                                    open_a_stack.push(false);
                                }
                            } else {
                                open_a_stack.push(false);
                            }
                        } else if open_a_stack.pop().unwrap_or(false) {
                            out.push_str("</a>");
                        }
                    } else if is_close {
                        out.push_str(&format!("</{tag_name}>"));
                    } else if !is_self_close {
                        out.push_str(&format!("<{tag_name}>"));
                    }
                } else if matches!(tag_name.as_str(), "div" | "section" | "article") {
                    out.push('\n');
                }
                continue;
            }
        }

        // Plain text run
        let start = i;
        while i < len && bytes[i] != b'<' {
            i += 1;
        }
        if skip_depth == 0 {
            let chunk = decode_basic_entities(&raw[start..i]);
            out.push_str(&h(&chunk));
        }
    }

    // Remove empty <p></p>
    let cleaned = out.replace("<p></p>", "").replace("<p> </p>", "");
    cleaned.trim().to_string()
}

fn extract_href(tag_body: &str) -> Option<String> {
    let lower = tag_body.to_ascii_lowercase();
    let idx = lower.find("href=")?;
    let after = tag_body[idx + 5..].trim_start();
    if let Some(rest) = after.strip_prefix('"') {
        let end = rest.find('"')?;
        Some(rest[..end].trim().to_string())
    } else if let Some(rest) = after.strip_prefix('\'') {
        let end = rest.find('\'')?;
        Some(rest[..end].trim().to_string())
    } else {
        let end = after
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(after.len());
        Some(after[..end].trim().to_string())
    }
}

pub fn fetch_article_text(url: &str) -> String {
    let html = match curl_fetch(url, 2_097_152) {
        Ok(s) => s,
        Err(_) => return String::new(),
    };

    // Try extracting <article> or <main> first
    let lower = html.to_ascii_lowercase();
    for tag in ["article", "main"] {
        let open = format!("<{tag}");
        let close = format!("</{tag}>");
        if let Some(s_idx) = lower.find(&open) {
            if let Some(gt) = lower[s_idx..].find('>') {
                let body_start = s_idx + gt + 1;
                if let Some(e_rel) = lower[body_start..].find(&close) {
                    let candidate = sanitize_reader_html(&html[body_start..body_start + e_rel]);
                    if strip_tags(&candidate).len() > 200 {
                        return candidate;
                    }
                }
            }
        }
    }

    // Fallback: collect meaningful <p>...</p>
    let mut paragraphs = String::new();
    let mut pos = 0usize;
    while let Some(p_rel) = lower[pos..].find("<p") {
        let p_start = pos + p_rel;
        let next_ch = lower.as_bytes().get(p_start + 2).copied().unwrap_or(b' ');
        if next_ch != b'>' && !next_ch.is_ascii_whitespace() {
            pos = p_start + 2;
            continue;
        }
        if let Some(gt) = lower[p_start..].find('>') {
            let content_start = p_start + gt + 1;
            if let Some(end_rel) = lower[content_start..].find("</p>") {
                let raw_p = &html[content_start..content_start + end_rel];
                let plain = strip_tags(raw_p);
                if plain.len() >= 40 {
                    paragraphs.push_str("<p>");
                    paragraphs.push_str(&h(&plain));
                    paragraphs.push_str("</p>");
                }
                pos = content_start + end_rel + 4;
                continue;
            }
        }
        pos = p_start + 2;
    }

    paragraphs
}

pub fn fetch_feed(store: &Store, feed: &RssFeed) -> String {
    let xml_str = match curl_fetch(&feed.url, 1_572_864) {
        Ok(s) => s,
        Err(e) => {
            let mut d = store.data.lock().unwrap();
            if let Some(f) = d.rss_feeds.iter_mut().find(|f| f.id == feed.id) {
                f.last_fetch = now_str("%Y-%m-%d %H:%M");
                f.last_error = e.clone();
            }
            store.save_state(&d);
            return e;
        }
    };

    let parsed = match parse_feed_xml(&xml_str) {
        Ok(v) => v,
        Err(e) => {
            let mut d = store.data.lock().unwrap();
            if let Some(f) = d.rss_feeds.iter_mut().find(|f| f.id == feed.id) {
                f.last_fetch = now_str("%Y-%m-%d %H:%M");
                f.last_error = e.clone();
            }
            store.save_state(&d);
            return e;
        }
    };

    let now = now_unix() as i64;
    let mut added = 0usize;
    let mut to_prefetch: Vec<(u64, String)> = Vec::new();

    {
        let mut d = store.data.lock().unwrap();
        for (idx, row) in parsed.into_iter().take(20).enumerate() {
            if row.title.is_empty() && row.link.is_empty() {
                continue;
            }
            let guid: String = row.guid.chars().take(250).collect();
            if d.rss_items
                .iter()
                .any(|it| it.feed_id == feed.id && it.guid == guid)
            {
                continue;
            }
            let mut desc = row.desc;
            if desc.chars().count() > 220 {
                let trunc: String = desc.chars().take(217).collect();
                desc = format!("{trunc}...");
            }
            let pub_short = format_pub_date(&row.pub_date, now);
            d.next_item_id += 1;
            let new_id = d.next_item_id;
            let need_pf = row.content_html.is_empty() && !row.link.is_empty();
            let link_clone = row.link.clone();
            d.rss_items.push(RssItem {
                id: new_id,
                feed_id: feed.id,
                guid,
                title: if row.title.is_empty() {
                    "(Tanpa Judul)".into()
                } else {
                    row.title
                },
                link: row.link,
                pub_date: pub_short,
                summary: desc,
                content_html: row.content_html,
                is_read: false,
                created_at: now - idx as i64,
            });
            added += 1;
            if need_pf && to_prefetch.len() < 5 {
                to_prefetch.push((new_id, link_clone));
            }
        }

        // Keep at most 25 newest items per feed
        let mut feed_item_ids: Vec<(i64, u64)> = d
            .rss_items
            .iter()
            .filter(|i| i.feed_id == feed.id)
            .map(|i| (i.created_at, i.id))
            .collect();
        feed_item_ids.sort_by(|a, b| b.cmp(a));
        if feed_item_ids.len() > 25 {
            let keep: Vec<u64> = feed_item_ids.into_iter().take(25).map(|(_, id)| id).collect();
            d.rss_items
                .retain(|i| i.feed_id != feed.id || keep.contains(&i.id));
        }

        if let Some(f) = d.rss_feeds.iter_mut().find(|f| f.id == feed.id) {
            f.last_fetch = now_str("%Y-%m-%d %H:%M");
            f.last_error.clear();
        }
        store.save_state(&d);
    }

    // Pre-fetch up to 5 missing articles outside lock
    for (iid, link) in to_prefetch {
        let full = fetch_article_text(&link);
        if !full.is_empty() {
            let mut d = store.data.lock().unwrap();
            if let Some(it) = d.rss_items.iter_mut().find(|i| i.id == iid) {
                it.content_html = full;
            }
            store.save_state(&d);
        }
    }

    format!("OK (+{added})")
}

pub fn fetch_all_feeds(store: &Store) -> String {
    let feeds = store.data.lock().unwrap().rss_feeds.clone();
    let mut results = Vec::new();
    for f in feeds {
        let res = fetch_feed(store, &f);
        results.push(format!("{}: {}", f.title, res));
    }
    if results.is_empty() {
        "Belum ada feed.".into()
    } else {
        results.join(" · ")
    }
}

pub fn fetch_single_article(store: &Store, item_id: u64) -> String {
    let link = {
        let d = store.data.lock().unwrap();
        d.rss_items
            .iter()
            .find(|i| i.id == item_id)
            .map(|i| i.link.clone())
            .unwrap_or_default()
    };
    if link.is_empty() {
        return "EMPTY".into();
    }
    let full = fetch_article_text(&link);
    if full.is_empty() {
        return "EMPTY".into();
    }
    let len = full.len();
    let mut d = store.data.lock().unwrap();
    if let Some(it) = d.rss_items.iter_mut().find(|i| i.id == item_id) {
        it.content_html = full;
    }
    store.save_state(&d);
    format!("OK ({len} bytes)")
}
