#![cfg(unix)]

use std::ffi::{CStr, CString};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::RawFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct MasterGuard(RawFd);
impl Drop for MasterGuard {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.0);
        }
    }
}

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Spawned {
    child: ChildGuard,
    master: MasterGuard,
    dir: std::path::PathBuf,
}

fn spawn_pty(input: &[u8], args: &[&str]) -> Spawned {
    let unique = format!(
        "yaziui-pty-{}-{}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let dir = std::env::temp_dir().join(unique);
    let bin_dir = dir.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let clip_file = dir.join("clip.txt");

    let script = format!("#!/bin/sh\ncat > '{}'\n", clip_file.display());
    for name in ["pbcopy", "xclip"] {
        let p = bin_dir.join(name);
        std::fs::write(&p, &script).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let mut master: libc::c_int = -1;
    let mut slave: libc::c_int = -1;
    let mut ws = libc::winsize {
        ws_row: 30,
        ws_col: 100,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            &mut ws,
        )
    };
    assert_eq!(rc, 0, "openpty failed");

    let mut name_buf = [0 as libc::c_char; 128];
    let rc = unsafe { libc::ttyname_r(slave, name_buf.as_mut_ptr(), name_buf.len()) };
    assert_eq!(rc, 0, "ttyname_r failed");
    let slave_path = unsafe { CStr::from_ptr(name_buf.as_ptr()) }
        .to_str()
        .unwrap()
        .to_string();
    let slave_cstr = CString::new(slave_path).unwrap();
    let slave_addr = slave_cstr.as_ptr() as usize;

    let orig_path = std::env::var("PATH").unwrap_or_default();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_yaziui"));
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PATH", format!("{}:{}", bin_dir.display(), orig_path))
        .env("DISPLAY", ":0")
        .env_remove("WAYLAND_DISPLAY");

    unsafe {
        cmd.pre_exec(move || {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            let fd = libc::open(
                slave_addr as *const libc::c_char,
                libc::O_RDWR | libc::O_NOCTTY,
            );
            if fd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ioctl(fd, libc::TIOCSCTTY, 0) < 0 {
                let e = std::io::Error::last_os_error();
                libc::close(fd);
                return Err(e);
            }
            libc::close(fd);
            Ok(())
        });
    }

    let mut child = cmd.spawn().expect("spawn yaziui failed");
    unsafe {
        libc::close(slave);
    }
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input)
        .expect("write stdin json failed");
    // stdin dropped here -> EOF for child

    Spawned {
        child: ChildGuard(child),
        master: MasterGuard(master),
        dir,
    }
}

fn drain_master(fd: RawFd) {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
    let mut buf = [0u8; 16384];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if n <= 0 {
            break;
        }
    }
}

fn sleep_drain(fd: RawFd, ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        drain_master(fd);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn send_bytes(fd: RawFd, bytes: &[u8]) {
    let n = unsafe { libc::write(fd, bytes.as_ptr() as *const libc::c_void, bytes.len()) };
    assert_eq!(n as usize, bytes.len(), "pty write incomplete");
}

fn wait_exit(s: &mut Spawned, timeout_ms: u64) -> (std::process::ExitStatus, String, String) {
    let start = Instant::now();
    loop {
        drain_master(s.master.0);
        if let Some(st) = s.child.0.try_wait().unwrap() {
            let mut out = String::new();
            let mut err = String::new();
            s.child.0.stdout.take().unwrap().read_to_string(&mut out).unwrap();
            s.child.0.stderr.take().unwrap().read_to_string(&mut err).unwrap();
            return (st, out, err);
        }
        if start.elapsed() > Duration::from_millis(timeout_ms) {
            panic!("yaziui did not exit within {}ms", timeout_ms);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn e2e_masked_yank_copies_real_secret_and_enter_outputs_selection() {
    let input = r#"[{"id":"d","name":"box","children":[{"id":"leaf1","name":"item1","preview":{"sections":[{"title":"凭据","fields":[{"label":"密码","value":"supersecret99","secret":true}]}]}}]}]"#;
    let mut s = spawn_pty(input.as_bytes(), &["-o", "name"]);

    sleep_drain(s.master.0, 400); // initial frame rendered
    send_bytes(s.master.0, b"l"); // enter dir "box" -> highlights item1
    sleep_drain(s.master.0, 150);
    send_bytes(s.master.0, b"l"); // leaf -> focus preview
    sleep_drain(s.master.0, 150);
    // card lines: 0 title, 1 blank, 2 section title, 3 password field
    send_bytes(s.master.0, b"3j");
    sleep_drain(s.master.0, 120);
    send_bytes(s.master.0, b"yy"); // yank password row -> real value via fake clipboard
    sleep_drain(s.master.0, 300);
    send_bytes(s.master.0, b"\x1b"); // Esc -> back to list focus
    sleep_drain(s.master.0, 150);
    send_bytes(s.master.0, b"\r"); // Enter -> output item1 and exit 0

    let (st, out, err) = wait_exit(&mut s, 5000);
    assert_eq!(st.code(), Some(0), "expected exit 0, stderr: {}", err);
    assert_eq!(out, "item1\n", "stdout must contain only selected result");
    let clip = std::fs::read_to_string(s.dir.join("clip.txt")).expect("clipboard file missing");
    assert_eq!(clip, "supersecret99", "yy on masked password row must copy real secret value");

    let _ = std::fs::remove_dir_all(&s.dir);
}

#[test]
fn e2e_q_cancels_with_130_and_empty_stdout() {
    let input = r#"[{"id":"x","name":"single"}]"#;
    let mut s = spawn_pty(input.as_bytes(), &["-o", "id"]);
    sleep_drain(s.master.0, 400);
    send_bytes(s.master.0, b"q");
    let (st, out, _err) = wait_exit(&mut s, 5000);
    assert_eq!(st.code(), Some(130));
    assert_eq!(out, "");
    let _ = std::fs::remove_dir_all(&s.dir);
}
