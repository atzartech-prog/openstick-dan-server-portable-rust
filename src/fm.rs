use chrono::{DateTime, Local};
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

const FM_TMP_DIR: &str = "/tmp/openstick-fm";
const PROTECTED_PATHS: &[&str] = &[
    "/",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/home",
    "/home/user",
    "/lib",
    "/lib64",
    "/media",
    "/mnt",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/srv",
    "/sys",
    "/tmp",
    "/usr",
    "/var",
    "/var/lib",
    "/var/lib/openstick-hub",
    "/var/www",
    "/var/www/html",
    "/var/www/openstick-data",
];

#[derive(Debug, Clone, Serialize)]
pub struct FmEntry {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub size: u64,
    pub mtime: String,
    pub perm: String,
    pub owner: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FmListResult {
    pub ok: bool,
    pub path: String,
    pub parent: String,
    pub entries: Vec<FmEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn default_home() -> String {
    if Path::new("/home/user").is_dir() {
        "/home/user".into()
    } else if Path::new("/root").is_dir() {
        "/root".into()
    } else {
        "/".into()
    }
}

pub fn norm_dir(p: &str) -> PathBuf {
    let trimmed = p.trim();
    let candidate = if trimmed.is_empty() {
        default_home()
    } else {
        trimmed.to_string()
    };
    if let Ok(rp) = fs::canonicalize(&candidate) {
        if rp.is_dir() {
            return rp;
        }
    }
    PathBuf::from(default_home())
}

fn sanitize_name(name: &str) -> Option<String> {
    let cleaned = name.replace(['\0', '\\'], "");
    let trimmed = cleaned.trim();
    let base = Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if base.is_empty() || base == "." || base == ".." || base.contains('/') {
        None
    } else {
        Some(base.to_string())
    }
}

fn is_protected(p: &Path) -> bool {
    let s = p.to_string_lossy();
    PROTECTED_PATHS.iter().any(|&pp| pp == s.as_ref())
}

fn uid_to_name(uid: u32) -> String {
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0u8; 1024];
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(
            uid,
            &mut pwd,
            buf.as_mut_ptr() as *mut libc::c_char,
            buf.len(),
            &mut res,
        );
        if rc == 0 && !res.is_null() && !pwd.pw_name.is_null() {
            return std::ffi::CStr::from_ptr(pwd.pw_name)
                .to_string_lossy()
                .into_owned();
        }
    }
    uid.to_string()
}

pub fn list_dir(raw_dir: &str, show_hidden: bool) -> FmListResult {
    let dir = norm_dir(raw_dir);
    let dir_str = dir.to_string_lossy().into_owned();
    let parent = dir
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".into());

    let rd = match fs::read_dir(&dir) {
        Ok(r) => r,
        Err(e) => {
            return FmListResult {
                ok: false,
                path: dir_str,
                parent,
                entries: Vec::new(),
                error: Some(format!("Tidak bisa membaca direktori: {e}")),
            }
        }
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let full = entry.path();
        let lmeta = fs::symlink_metadata(&full).ok();
        let meta = fs::metadata(&full).ok();
        let is_link = lmeta
            .as_ref()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);

        let st = lmeta.as_ref().or(meta.as_ref());
        let mode = st.map(|m| m.mode() & 0o777).unwrap_or(0);
        let uid = st.map(|m| m.uid()).unwrap_or(0);
        let size = if is_dir {
            0
        } else {
            st.map(|m| m.len()).unwrap_or(0)
        };
        let mtime = st
            .and_then(|m| m.modified().ok())
            .map(|t| {
                let dt: DateTime<Local> = t.into();
                dt.format("%Y-%m-%d %H:%M").to_string()
            })
            .unwrap_or_else(|| "-".into());

        let row = FmEntry {
            name,
            path: full.to_string_lossy().into_owned(),
            entry_type: if is_dir {
                "dir".into()
            } else if is_link {
                "link".into()
            } else {
                "file".into()
            },
            size,
            mtime,
            perm: format!("{:04o}", mode),
            owner: uid_to_name(uid),
        };
        if is_dir {
            dirs.push(row);
        } else {
            files.push(row);
        }
    }

    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dirs.extend(files);

    FmListResult {
        ok: true,
        path: dir_str,
        parent,
        entries: dirs,
        error: None,
    }
}

pub fn stat_file(path: &str) -> Result<(PathBuf, String, u64), String> {
    let rp = fs::canonicalize(path).map_err(|_| "File tidak ditemukan.".to_string())?;
    let meta = fs::metadata(&rp).map_err(|_| "File tidak terbaca.".to_string())?;
    if !meta.is_file() {
        return Err("Target bukan file reguler.".into());
    }
    let name = rp
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .replace(['"', '\r', '\n'], "_");
    Ok((rp, name, meta.len()))
}

pub fn read_text(path: &str) -> Result<(String, String, usize, String), String> {
    let rp = fs::canonicalize(path).map_err(|_| "File tidak ditemukan.".to_string())?;
    let meta = fs::metadata(&rp).map_err(|_| "File tidak terbaca.".to_string())?;
    if !meta.is_file() {
        return Err("Target bukan file.".into());
    }
    if meta.len() > 262_144 {
        return Err("File > 256 KB, silakan Download langsung.".into());
    }
    let bytes = fs::read(&rp).map_err(|e| format!("Gagal membaca file: {e}"))?;
    if bytes.contains(&0) {
        return Err("File biner tidak bisa diedit sebagai teks.".into());
    }
    let content = String::from_utf8_lossy(&bytes).into_owned();
    let name = rp
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .to_string();
    Ok((rp.to_string_lossy().into_owned(), name, bytes.len(), content))
}

pub fn write_text(path: &str, content: &str) -> Result<(String, usize), String> {
    let rp = fs::canonicalize(path).map_err(|_| "File target tidak ditemukan.".to_string())?;
    if !rp.is_file() {
        return Err("File target bukan file reguler.".into());
    }
    if content.len() > 524_288 {
        return Err("Ukuran teks melebihi 512 KB.".into());
    }
    fs::write(&rp, content.as_bytes()).map_err(|e| format!("Gagal menulis file: {e}"))?;
    Ok((rp.to_string_lossy().into_owned(), content.len()))
}

pub fn upload_chunk(
    raw_dir: &str,
    raw_name: &str,
    raw_uid: &str,
    offset: u64,
    is_final: bool,
    chunk: &[u8],
) -> Result<(bool, String, u64), String> {
    let dir = norm_dir(raw_dir);
    let name = sanitize_name(raw_name).ok_or_else(|| "Nama file tidak valid.".to_string())?;
    let uid: String = raw_uid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if uid.is_empty() {
        return Err("Parameter upload UID tidak valid.".into());
    }

    let tmp_dir = Path::new(FM_TMP_DIR);
    let _ = fs::create_dir_all(tmp_dir);
    let part = tmp_dir.join(format!("{uid}.part"));
    if offset == 0 && part.exists() {
        let _ = fs::remove_file(&part);
    }

    {
        let mut f = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&part)
            .map_err(|e| format!("Gagal membuka file sementara: {e}"))?;
        f.seek(SeekFrom::Start(offset))
            .map_err(|e| format!("Gagal seek file sementara: {e}"))?;
        f.write_all(chunk)
            .map_err(|e| format!("Gagal menulis chunk: {e}"))?;
    }

    if is_final {
        let dest = dir.join(&name);
        if fs::rename(&part, &dest).is_err() {
            if let Err(e) = fs::copy(&part, &dest) {
                let _ = fs::remove_file(&part);
                return Err(format!("Gagal memindahkan file ke tujuan: {e}"));
            }
            let _ = fs::remove_file(&part);
        }
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o644));
        let sz = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        return Ok((true, dest.to_string_lossy().into_owned(), sz));
    }

    Ok((false, String::new(), chunk.len() as u64))
}

pub fn mkdir(raw_dir: &str, raw_name: &str) -> Result<String, String> {
    let dir = norm_dir(raw_dir);
    let name = sanitize_name(raw_name).ok_or_else(|| "Nama folder tidak valid.".to_string())?;
    let target = dir.join(&name);
    if target.exists() {
        return Err("Folder/file sudah ada.".into());
    }
    fs::create_dir(&target).map_err(|e| format!("Gagal membuat folder: {e}"))?;
    Ok(target.to_string_lossy().into_owned())
}

pub fn rename_item(raw_path: &str, raw_new_name: &str) -> Result<String, String> {
    let rp = fs::canonicalize(raw_path).map_err(|_| "Path tidak ditemukan.".to_string())?;
    let new_name =
        sanitize_name(raw_new_name).ok_or_else(|| "Nama baru tidak valid.".to_string())?;
    if is_protected(&rp) {
        return Err("Path sistem dilindungi.".into());
    }
    let parent = rp.parent().ok_or_else(|| "Parent path tidak valid.".to_string())?;
    let dest = parent.join(&new_name);
    if dest.exists() {
        return Err("Nama tujuan sudah ada.".into());
    }
    fs::rename(&rp, &dest).map_err(|e| format!("Gagal mengganti nama: {e}"))?;
    Ok(dest.to_string_lossy().into_owned())
}

pub fn delete_item(raw_path: &str) -> Result<(), String> {
    let p = Path::new(raw_path);
    let is_symlink = fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    let target = if is_symlink {
        p.to_path_buf()
    } else {
        fs::canonicalize(p).map_err(|_| "Target tidak ditemukan.".to_string())?
    };
    if is_protected(&target) {
        return Err("Direktori sistem dilindungi dari penghapusan.".into());
    }
    if is_symlink || !target.is_dir() {
        fs::remove_file(&target).map_err(|e| format!("Gagal menghapus file: {e}"))
    } else {
        fs::remove_dir_all(&target).map_err(|e| format!("Gagal menghapus folder: {e}"))
    }
}
