use base64::Engine as _;
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::CString;
use std::os::unix::io::RawFd;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MAX_BUF: usize = 65_536;
const IDLE_TIMEOUT_SECS: u64 = 1200;

struct PtyState {
    buf: Vec<u8>,
    buf_start: usize,
    seq: usize,
    alive: bool,
    last_activity: Instant,
    cols: u16,
    rows: u16,
    master_fd: RawFd,
    child_pid: libc::pid_t,
}

pub struct PtySession {
    inner: Arc<Mutex<PtyState>>,
}

pub struct PtyManager {
    sessions: Mutex<HashMap<String, PtySession>>,
}

#[derive(Debug, Serialize)]
pub struct PtyIoResponse {
    pub ok: bool,
    pub alive: bool,
    pub seq: usize,
    pub from: usize,
    pub out: String,
}

impl PtyManager {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn start(&self, tok: &str, cols: u16, rows: u16) -> Result<(), String> {
        let mut map = self.sessions.lock().unwrap();
        // Clean dead or expired sessions
        map.retain(|_, s| {
            let st = s.inner.lock().unwrap();
            st.alive && st.last_activity.elapsed().as_secs() < IDLE_TIMEOUT_SECS
        });

        if let Some(existing) = map.get(tok) {
            let st = existing.inner.lock().unwrap();
            if st.alive {
                return Ok(());
            }
        }

        let session = spawn_pty_session(cols, rows)?;
        map.insert(tok.to_string(), session);
        Ok(())
    }

    pub fn stop(&self, tok: &str) {
        if let Some(sess) = self.sessions.lock().unwrap().remove(tok) {
            kill_session(&sess.inner);
        }
    }

    pub fn io(
        &self,
        tok: &str,
        since: usize,
        input_b64: &str,
        cols: u16,
        rows: u16,
    ) -> PtyIoResponse {
        let inner = {
            let map = self.sessions.lock().unwrap();
            match map.get(tok) {
                Some(s) => s.inner.clone(),
                None => {
                    return PtyIoResponse {
                        ok: false,
                        alive: false,
                        seq: 0,
                        from: 0,
                        out: String::new(),
                    }
                }
            }
        };

        let mut wrote_input = false;
        {
            let mut st = inner.lock().unwrap();
            st.last_activity = Instant::now();
            if st.alive && (cols != st.cols || rows != st.rows) && st.master_fd >= 0 {
                set_winsize(st.master_fd, cols, rows);
                st.cols = cols;
                st.rows = rows;
            }
            if st.alive && !input_b64.is_empty() && st.master_fd >= 0 {
                if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(input_b64) {
                    if !raw.is_empty() {
                        unsafe {
                            let _ = libc::write(
                                st.master_fd,
                                raw.as_ptr() as *const libc::c_void,
                                raw.len(),
                            );
                        }
                        wrote_input = true;
                    }
                }
            }
        }

        if wrote_input {
            thread::sleep(Duration::from_millis(15));
        }

        let st = inner.lock().unwrap();
        let eff_since = since.max(st.buf_start);
        let off = eff_since.saturating_sub(st.buf_start);
        let slice = if off < st.buf.len() {
            &st.buf[off..]
        } else {
            &[]
        };
        let out = base64::engine::general_purpose::STANDARD.encode(slice);

        PtyIoResponse {
            ok: true,
            alive: st.alive,
            seq: st.seq,
            from: st.buf_start,
            out,
        }
    }
}

fn set_winsize(fd: RawFd, cols: u16, rows: u16) {
    let ws = libc::winsize {
        ws_row: rows.clamp(8, 80),
        ws_col: cols.clamp(20, 240),
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    unsafe {
        libc::ioctl(fd, libc::TIOCSWINSZ, &ws);
    }
}

fn kill_session(inner: &Arc<Mutex<PtyState>>) {
    let mut st = inner.lock().unwrap();
    let pid = st.child_pid;
    let fd = st.master_fd;
    st.alive = false;
    st.master_fd = -1;
    st.child_pid = 0;
    drop(st);

    if pid > 0 {
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
            libc::kill(pid, libc::SIGTERM);
        }
    }
    if fd >= 0 {
        unsafe {
            libc::close(fd);
        }
    }
}

fn spawn_pty_session(cols: u16, rows: u16) -> Result<PtySession, String> {
    let cols = cols.clamp(20, 240);
    let rows = rows.clamp(8, 80);

    let master_fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY) };
    if master_fd < 0 {
        return Err("posix_openpt gagal".into());
    }

    if unsafe { libc::grantpt(master_fd) } != 0 || unsafe { libc::unlockpt(master_fd) } != 0 {
        unsafe { libc::close(master_fd) };
        return Err("grantpt/unlockpt gagal".into());
    }

    let mut name_buf = [0 as libc::c_char; 128];
    if unsafe { libc::ptsname_r(master_fd, name_buf.as_mut_ptr(), name_buf.len()) } != 0 {
        unsafe { libc::close(master_fd) };
        return Err("ptsname_r gagal".into());
    }

    let slave_path = unsafe { std::ffi::CStr::from_ptr(name_buf.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let slave_cstr = CString::new(slave_path).map_err(|_| "slave path invalid".to_string())?;

    set_winsize(master_fd, cols, rows);

    // Pick shell and working directory
    let work_dir = if Path::new("/root").is_dir() {
        "/root"
    } else if Path::new("/home/user").is_dir() {
        "/home/user"
    } else {
        "/"
    };
    let shell = if Path::new("/bin/bash").exists() {
        "/bin/bash"
    } else {
        "/bin/sh"
    };

    let c_shell = CString::new(shell).unwrap();
    let c_arg0 = CString::new(shell).unwrap();
    let c_arg1 = CString::new("-il").unwrap();
    let c_workdir = CString::new(work_dir).unwrap();

    let pid = unsafe { libc::fork() };
    if pid < 0 {
        unsafe { libc::close(master_fd) };
        return Err("fork gagal".into());
    }

    if pid == 0 {
        // Child process
        unsafe {
            libc::close(master_fd);
            libc::setsid();
            let slave_fd = libc::open(slave_cstr.as_ptr(), libc::O_RDWR);
            if slave_fd < 0 {
                libc::_exit(1);
            }
            libc::ioctl(slave_fd, libc::TIOCSCTTY as _, 0);
            libc::dup2(slave_fd, 0);
            libc::dup2(slave_fd, 1);
            libc::dup2(slave_fd, 2);
            if slave_fd > 2 {
                libc::close(slave_fd);
            }
            libc::chdir(c_workdir.as_ptr());

            let set_env = |k: &str, v: &str| {
                if let (Ok(ck), Ok(cv)) = (CString::new(k), CString::new(v)) {
                    libc::setenv(ck.as_ptr(), cv.as_ptr(), 1);
                }
            };
            set_env("HOME", work_dir);
            set_env("TERM", "xterm-256color");
            set_env("LANG", "C.UTF-8");
            set_env(
                "PATH",
                "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
            );
            set_env("OPENSTICK_HUD_SHOWN", "1");

            let argv = [c_arg0.as_ptr(), c_arg1.as_ptr(), std::ptr::null()];
            libc::execv(c_shell.as_ptr(), argv.as_ptr());
            libc::_exit(127);
        }
    }

    // Parent: set master_fd non-blocking
    unsafe {
        let flags = libc::fcntl(master_fd, libc::F_GETFL);
        if flags >= 0 {
            libc::fcntl(master_fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }

    let inner = Arc::new(Mutex::new(PtyState {
        buf: Vec::with_capacity(8192),
        buf_start: 0,
        seq: 0,
        alive: true,
        last_activity: Instant::now(),
        cols,
        rows,
        master_fd,
        child_pid: pid,
    }));

    let reader_inner = inner.clone();
    thread::spawn(move || {
        let mut tmp = [0u8; 4096];
        loop {
            let (fd, cpid, idle_secs) = {
                let st = reader_inner.lock().unwrap();
                if !st.alive || st.master_fd < 0 {
                    break;
                }
                (st.master_fd, st.child_pid, st.last_activity.elapsed().as_secs())
            };

            if idle_secs > IDLE_TIMEOUT_SECS {
                kill_session(&reader_inner);
                break;
            }

            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let pr = unsafe { libc::poll(&mut pfd, 1, 200) };

            if pr > 0 {
                let mut got_eof = false;
                loop {
                    let n = unsafe {
                        libc::read(fd, tmp.as_mut_ptr() as *mut libc::c_void, tmp.len())
                    };
                    if n > 0 {
                        let mut st = reader_inner.lock().unwrap();
                        st.buf.extend_from_slice(&tmp[..n as usize]);
                        st.seq += n as usize;
                        if st.buf.len() > MAX_BUF {
                            let drop_n = st.buf.len() - MAX_BUF;
                            st.buf.drain(0..drop_n);
                            st.buf_start += drop_n;
                        }
                        st.last_activity = Instant::now();
                    } else if n == 0 {
                        got_eof = true;
                        break;
                    } else {
                        let err = std::io::Error::last_os_error();
                        if err.kind() == std::io::ErrorKind::WouldBlock {
                            break;
                        }
                        got_eof = true;
                        break;
                    }
                }
                if got_eof {
                    break;
                }
            }

            // Reap child if exited
            let mut status: libc::c_int = 0;
            let wr = unsafe { libc::waitpid(cpid, &mut status, libc::WNOHANG) };
            if wr > 0 {
                break;
            }
        }

        // Cleanup child & master_fd
        let mut st = reader_inner.lock().unwrap();
        let pid_to_wait = st.child_pid;
        let fd_to_close = st.master_fd;
        st.alive = false;
        st.master_fd = -1;
        st.child_pid = 0;
        drop(st);

        if fd_to_close >= 0 {
            unsafe { libc::close(fd_to_close) };
        }
        if pid_to_wait > 0 {
            let mut status: libc::c_int = 0;
            unsafe {
                libc::waitpid(pid_to_wait, &mut status, libc::WNOHANG);
            }
        }
    });

    Ok(PtySession { inner })
}
