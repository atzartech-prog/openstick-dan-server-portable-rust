use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: u64,
    pub username: String,
    pub password_hash: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub title: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: u64,
    pub action: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricSample {
    pub ts: i64,
    pub ram_used: u64,
    pub ram_avail: u64,
    pub swap_used: u64,
    pub cpu_temp: f64,
    pub modem_temp: f64,
    pub load1: f64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RssFeed {
    pub id: u64,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub last_fetch: String,
    #[serde(default)]
    pub last_error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RssItem {
    pub id: u64,
    pub feed_id: u64,
    pub guid: String,
    pub title: String,
    pub link: String,
    pub pub_date: String,
    pub summary: String,
    #[serde(default)]
    pub content_html: String,
    #[serde(default)]
    pub is_read: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppData {
    pub next_user_id: u64,
    pub next_note_id: u64,
    pub next_audit_id: u64,
    pub next_feed_id: u64,
    pub next_item_id: u64,
    pub users: Vec<User>,
    pub notes: Vec<Note>,
    pub audit_log: Vec<AuditEntry>,
    pub rss_feeds: Vec<RssFeed>,
    pub rss_items: Vec<RssItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MetricsData {
    pub samples: Vec<MetricSample>,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub uid: u64,
    pub uname: String,
    pub csrf: String,
    pub term_tok: String,
    pub last_seen: u64,
}

pub struct Store {
    state_path: PathBuf,
    metrics_path: PathBuf,
    pub data: Mutex<AppData>,
    pub metrics: Mutex<MetricsData>,
    pub sessions: Mutex<HashMap<String, Session>>,
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_str(fmt: &str) -> String {
    chrono::Local::now().format(fmt).to_string()
}

pub fn random_hex(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    if getrandom::getrandom(&mut buf).is_err() {
        let t = now_unix();
        for (i, b) in buf.iter_mut().enumerate() {
            *b = ((t >> ((i % 8) * 8)) ^ (i as u64 * 31)) as u8;
        }
    }
    let mut out = String::with_capacity(num_bytes * 2);
    for b in buf {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn atomic_write_json<T: Serialize>(path: &Path, val: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec(val)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

impl Store {
    pub fn open(data_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&data_dir);
        let state_path = data_dir.join("state.json");
        let metrics_path = data_dir.join("metrics.json");

        let data: AppData = fs::read_to_string(&state_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let metrics: MetricsData = fs::read_to_string(&metrics_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Self {
            state_path,
            metrics_path,
            data: Mutex::new(data),
            metrics: Mutex::new(metrics),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn save_state(&self, data: &AppData) {
        if let Err(e) = atomic_write_json(&self.state_path, data) {
            eprintln!("Warning: failed saving state.json: {e}");
        }
    }

    pub fn save_metrics(&self, m: &MetricsData) {
        if let Err(e) = atomic_write_json(&self.metrics_path, m) {
            eprintln!("Warning: failed saving metrics.json: {e}");
        }
    }

    pub fn needs_initial_setup(&self) -> bool {
        self.data.lock().unwrap().users.is_empty()
    }

    pub fn create_admin(&self, username: &str, password: &str) -> Result<User, String> {
        let hash = bcrypt::hash(password, 10).map_err(|e| format!("Hash gagal: {e}"))?;
        let mut d = self.data.lock().unwrap();
        if !d.users.is_empty() {
            return Err("Admin sudah terdaftar.".into());
        }
        d.next_user_id += 1;
        let user = User {
            id: d.next_user_id,
            username: username.to_string(),
            password_hash: hash,
            created_at: now_str("%Y-%m-%dT%H:%M:%S%:z"),
        };
        d.users.push(user.clone());
        Self::push_audit_locked(&mut d, &format!("Akun admin awal dibuat ({username})"));
        self.save_state(&d);
        Ok(user)
    }

    pub fn verify_login(&self, username: &str, password: &str) -> Option<User> {
        let mut d = self.data.lock().unwrap();
        let found = d.users.iter().find(|u| u.username == username).cloned()?;
        if bcrypt::verify(password, &found.password_hash).unwrap_or(false) {
            Self::push_audit_locked(&mut d, &format!("Login sukses ({})", found.username));
            self.save_state(&d);
            Some(found)
        } else {
            None
        }
    }

    pub fn change_password(&self, uid: u64, new_password: &str) -> Result<(), String> {
        let hash = bcrypt::hash(new_password, 10).map_err(|e| format!("Hash gagal: {e}"))?;
        let mut d = self.data.lock().unwrap();
        if let Some(u) = d.users.iter_mut().find(|u| u.id == uid) {
            u.password_hash = hash;
            Self::push_audit_locked(&mut d, "Password admin diubah");
            self.save_state(&d);
            Ok(())
        } else {
            Err("User tidak ditemukan.".into())
        }
    }

    fn push_audit_locked(d: &mut AppData, msg: &str) {
        d.next_audit_id += 1;
        let id = d.next_audit_id;
        d.audit_log.push(AuditEntry {
            id,
            action: msg.to_string(),
            created_at: now_str("%Y-%m-%d %H:%M:%S"),
        });
        if d.audit_log.len() > 20 {
            let drop_n = d.audit_log.len() - 20;
            d.audit_log.drain(0..drop_n);
        }
    }

    pub fn log_action(&self, msg: &str) {
        let mut d = self.data.lock().unwrap();
        Self::push_audit_locked(&mut d, msg);
        self.save_state(&d);
    }

    pub fn add_note(&self, title: &str, content: &str) {
        let mut d = self.data.lock().unwrap();
        d.next_note_id += 1;
        let id = d.next_note_id;
        d.notes.push(Note {
            id,
            title: if title.is_empty() {
                "Catatan".into()
            } else {
                title.to_string()
            },
            content: content.to_string(),
            created_at: now_str("%Y-%m-%d %H:%M"),
        });
        self.save_state(&d);
    }

    pub fn delete_note(&self, id: u64) {
        let mut d = self.data.lock().unwrap();
        d.notes.retain(|n| n.id != id);
        self.save_state(&d);
    }

    pub fn push_metric(&self, sample: MetricSample) {
        let mut m = self.metrics.lock().unwrap();
        if let Some(last) = m.samples.last_mut() {
            if last.ts == sample.ts {
                *last = sample;
            } else {
                m.samples.push(sample);
            }
        } else {
            m.samples.push(sample);
        }
        if m.samples.len() > 288 {
            let drop_n = m.samples.len() - 288;
            m.samples.drain(0..drop_n);
        }
        self.save_metrics(&m);
    }

    pub fn create_session(&self, uid: u64, uname: String) -> (String, Session) {
        let sid = random_hex(24);
        let sess = Session {
            uid,
            uname,
            csrf: random_hex(16),
            term_tok: random_hex(16),
            last_seen: now_unix(),
        };
        let mut map = self.sessions.lock().unwrap();
        let now = now_unix();
        map.retain(|_, v| now.saturating_sub(v.last_seen) < 86400 * 7);
        map.insert(sid.clone(), sess.clone());
        (sid, sess)
    }

    pub fn get_session(&self, sid: &str) -> Option<Session> {
        let mut map = self.sessions.lock().unwrap();
        if let Some(s) = map.get_mut(sid) {
            s.last_seen = now_unix();
            return Some(s.clone());
        }
        None
    }

    pub fn remove_session(&self, sid: &str) -> Option<Session> {
        self.sessions.lock().unwrap().remove(sid)
    }

    pub fn unread_rss_count(&self) -> usize {
        self.data
            .lock()
            .unwrap()
            .rss_items
            .iter()
            .filter(|i| !i.is_read)
            .count()
    }
}
