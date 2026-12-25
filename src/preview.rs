use crate::model::{Arena, PreviewSpec};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    SectionTitle,
    Field,
    CodeFence,
    CodeLine,
    Heading,
    ListItem,
    Blank,
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewLine {
    pub display: String,
    pub raw_value: Option<String>,
    pub kind: LineKind,
}

fn plain_line(display: String, kind: LineKind) -> PreviewLine {
    PreviewLine { display, raw_value: None, kind }
}

fn is_list_item(s: &str) -> bool {
    let t = s.trim_start();
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return true;
    }
    let digits: usize = t.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0 && t.chars().skip(digits).take(2).collect::<String>() == ". "
}

pub fn classify_text_lines(text: &str) -> Vec<PreviewLine> {
    let mut out = Vec::new();
    let mut fence: Option<String> = None;
    for raw in text.split('\n') {
        let trimmed = raw.trim_start();
        let marker = if trimmed.starts_with("```") {
            Some("```")
        } else if trimmed.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        if let Some(m) = marker {
            match &fence {
                Some(cur) if cur == m => {
                    out.push(plain_line(raw.to_string(), LineKind::CodeFence));
                    fence = None;
                    continue;
                }
                None => {
                    fence = Some(m.to_string());
                    out.push(plain_line(raw.to_string(), LineKind::CodeFence));
                    continue;
                }
                Some(_) => {}
            }
        }
        let kind = if fence.is_some() {
            LineKind::CodeLine
        } else if raw.trim().is_empty() {
            LineKind::Blank
        } else if trimmed.starts_with('#') {
            LineKind::Heading
        } else if is_list_item(raw) {
            LineKind::ListItem
        } else {
            LineKind::Text
        };
        out.push(plain_line(raw.to_string(), kind));
    }
    out
}

pub fn default_json_preview(raw: &serde_json::Value) -> Vec<PreviewLine> {
    let s = serde_json::to_string_pretty(raw).unwrap_or_else(|_| "{}".to_string());
    classify_text_lines(&s)
}

pub fn build_own_preview(arena: &Arena, idx: usize, show_secrets: bool) -> Option<Vec<PreviewLine>> {
    let node = &arena.nodes[idx];
    if node.is_dir {
        let total = node.children.len();
        let dirs = node
            .children
            .iter()
            .filter(|&&c| arena.nodes[c].is_dir)
            .count();
        let mut out = Vec::new();
        out.push(plain_line(format!("共 {} 项（{} 个目录）", total, dirs), LineKind::Text));
        out.push(plain_line(String::new(), LineKind::Blank));
        for &c in &node.children {
            let cn = &arena.nodes[c];
            let text = if cn.is_dir { format!("/{}", cn.name) } else { cn.name.clone() };
            out.push(plain_line(text, LineKind::Text));
        }
        return Some(out);
    }
    match node.preview.as_ref() {
        Some(PreviewSpec::Sections(sections)) if !sections.is_empty() => {
            let mut out = Vec::new();
            out.push(plain_line(node.name.clone(), LineKind::Text));
            out.push(plain_line(String::new(), LineKind::Blank));
            for (si, sec) in sections.iter().enumerate() {
                if si > 0 {
                    out.push(plain_line(String::new(), LineKind::Blank));
                }
                out.push(plain_line(format!("── {} ──", sec.title), LineKind::SectionTitle));
                for f in &sec.fields {
                    if f.secret && !show_secrets {
                        out.push(PreviewLine {
                            display: format!("{}：••••••••", f.label),
                            raw_value: Some(f.value.clone()),
                            kind: LineKind::Field,
                        });
                    } else {
                        let mut parts = f.value.split('\n');
                        let first = parts.next().unwrap_or("");
                        out.push(PreviewLine {
                            display: format!("{}：{}", f.label, first),
                            raw_value: Some(f.value.clone()),
                            kind: LineKind::Field,
                        });
                        for extra in parts {
                            out.push(plain_line(extra.to_string(), LineKind::Text));
                        }
                    }
                }
            }
            while out.last().map(|l| l.kind == LineKind::Blank).unwrap_or(false) {
                out.pop();
            }
            Some(out)
        }
        Some(PreviewSpec::Text(t)) if !t.is_empty() => Some(classify_text_lines(t)),
        _ => None,
    }
}

pub fn preview_cmd_input_json(arena: &Arena, idx: usize) -> String {
    let node = &arena.nodes[idx];
    let mut val = node.raw.clone();
    if !val.is_object() {
        val = serde_json::json!({});
    }
    val["name"] = serde_json::json!(node.name);
    val["path"] = serde_json::json!(node.path);
    serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_string())
}

struct ActiveJob {
    seq: u64,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<String, String>>,
}

pub struct PreviewRunner {
    cmd: String,
    debounce: Duration,
    timeout: Duration,
    pending: Option<(u64, String, Instant)>,
    active: Option<ActiveJob>,
}

fn set_nonblocking<T: std::os::unix::io::AsRawFd>(handle: &T) {
    unsafe {
        let fd = handle.as_raw_fd();
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags >= 0 {
            let _ = libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
}

fn drain_pipe<R: std::io::Read>(slot: &mut Option<R>, buf: &mut Vec<u8>, max_keep: usize) {
    let mut chunk = [0u8; 8192];
    if let Some(p) = slot.as_mut() {
        loop {
            match p.read(&mut chunk) {
                Ok(0) => {
                    slot.take();
                    break;
                }
                Ok(n) => {
                    if buf.len() < max_keep {
                        let keep = (max_keep - buf.len()).min(n);
                        buf.extend_from_slice(&chunk[..keep]);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    slot.take();
                    break;
                }
            }
        }
    }
}

impl PreviewRunner {
    pub fn new(cmd: String) -> Self {
        Self::with_timeouts(cmd, Duration::from_millis(60), Duration::from_secs(5))
    }

    pub fn with_timeouts(cmd: String, debounce: Duration, timeout: Duration) -> Self {
        PreviewRunner { cmd, debounce, timeout, pending: None, active: None }
    }

    fn cancel_active(&mut self) {
        if let Some(job) = self.active.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn request(&mut self, seq: u64, node_json: String) {
        self.cancel_active();
        self.pending = Some((seq, node_json, Instant::now()));
    }

    pub fn has_active_or_pending(&self) -> bool {
        self.pending.is_some() || self.active.is_some()
    }

    pub fn cancel_all(&mut self) {
        self.cancel_active();
        self.pending = None;
    }

    pub fn poll(&mut self) -> Vec<(u64, Result<String, String>)> {
        let mut out = Vec::new();
        let mut disconnected = false;
        if let Some(job) = &self.active {
            loop {
                match job.rx.try_recv() {
                    Ok(res) => out.push((job.seq, res)),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.active = None;
        }

        let due = match &self.pending {
            Some((_, _, since)) => since.elapsed() >= self.debounce,
            None => false,
        };
        if due {
            if let Some((seq, json, _)) = self.pending.take() {
                self.cancel_active();
                self.spawn_job(seq, json, &mut out);
            }
        }
        out
    }

    fn spawn_job(&mut self, seq: u64, json: String, immediate_out: &mut Vec<(u64, Result<String, String>)>) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(&self.cmd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let spawned = command.spawn();

        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                immediate_out.push((seq, Err(format!("预览命令启动失败: {}", e))));
                return;
            }
        };

        let cancel_thread = Arc::clone(&cancel);
        let timeout = self.timeout;
        std::thread::spawn(move || {
            const OUT_CAP: usize = 32 * 1024 * 1024;
            const ERR_CAP: usize = 64 * 1024;
            let kill_child = |child: &mut std::process::Child| {
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
            };
            use std::io::Write;
            let mut stdin = child.stdin.take();
            let mut stdout = child.stdout.take();
            let mut stderr = child.stderr.take();
            if let Some(s) = &stdin {
                set_nonblocking(s);
            }
            if let Some(s) = &stdout {
                set_nonblocking(s);
            }
            if let Some(s) = &stderr {
                set_nonblocking(s);
            }
            let bytes = json.as_bytes();
            let mut written = 0usize;
            let mut out_buf: Vec<u8> = Vec::new();
            let mut err_buf: Vec<u8> = Vec::new();
            let start = Instant::now();
            let status = loop {
                if cancel_thread.load(Ordering::Relaxed) {
                    drop(stdin.take());
                    drop(stdout.take());
                    drop(stderr.take());
                    kill_child(&mut child);
                    let _ = child.wait();
                    return;
                }
                drain_pipe(&mut stdout, &mut out_buf, OUT_CAP);
                drain_pipe(&mut stderr, &mut err_buf, ERR_CAP);
                match child.try_wait() {
                    Ok(Some(status)) => {
                        drop(stdin.take());
                        break status;
                    }
                    Ok(None) => {
                        if start.elapsed() >= timeout {
                            drop(stdin.take());
                            drop(stdout.take());
                            drop(stderr.take());
                            kill_child(&mut child);
                            let _ = child.wait();
                            let _ = tx.send(Err("预览命令超时".to_string()));
                            return;
                        }
                    }
                    Err(e) => {
                        drop(stdin.take());
                        drop(stdout.take());
                        drop(stderr.take());
                        kill_child(&mut child);
                        let _ = child.wait();
                        let _ = tx.send(Err(format!("预览命令状态查询失败: {}", e)));
                        return;
                    }
                }

                if let Some(s) = stdin.as_mut() {
                    if written < bytes.len() {
                        match s.write(&bytes[written..]) {
                            Ok(0) => drop(stdin.take()),
                            Ok(n) => {
                                written += n;
                                if written >= bytes.len() {
                                    drop(stdin.take());
                                }
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                            Err(_) => drop(stdin.take()),
                        }
                    } else {
                        drop(stdin.take());
                    }
                }

                std::thread::sleep(Duration::from_millis(10));
            };

            let drain_start = Instant::now();
            while (stdout.is_some() || stderr.is_some()) && drain_start.elapsed() < Duration::from_millis(200) {
                drain_pipe(&mut stdout, &mut out_buf, OUT_CAP);
                drain_pipe(&mut stderr, &mut err_buf, ERR_CAP);
                if stdout.is_some() || stderr.is_some() {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            drop(stdout.take());
            drop(stderr.take());
            let _ = child.wait();

            if status.success() {
                let text = String::from_utf8_lossy(&out_buf);
                let _ = tx.send(Ok(text.trim_end_matches(['\r', '\n']).to_string()));
            } else {
                let stderr = String::from_utf8_lossy(&err_buf);
                let short: String = stderr.chars().take(2000).collect();
                let code = status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".to_string());
                let _ = tx.send(Err(format!("预览命令退出码 {}:\n{}", code, short.trim_end())));
            }
        });

        self.active = Some(ActiveJob { seq, cancel, rx });
    }
}

impl Drop for PreviewRunner {
    fn drop(&mut self) {
        if let Some(job) = self.active.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{Duration, Instant};

    #[test]
    fn sections_card_masks_secret_and_keeps_raw_value() {
        let a = Arena::from_json(&json!([{
            "name": "邮箱 10908",
            "preview": {
                "sections": [
                    { "title": "登录凭据", "fields": [
                        { "label": "用户名", "value": "10908" },
                        { "label": "密码", "value": "topsecret", "secret": true }
                    ] },
                    { "title": "自定义字段", "fields": [
                        { "label": "submit", "value": "登录" }
                    ] }
                ]
            }
        }]))
        .unwrap();
        let idx = a.roots[0];
        let masked = build_own_preview(&a, idx, false).unwrap();
        assert_eq!(masked[0].display, "邮箱 10908");
        assert!(masked.iter().any(|l| l.kind == LineKind::SectionTitle && l.display.contains("登录凭据")));
        let pw_line = masked.iter().find(|l| l.kind == LineKind::Field && l.display.starts_with("密码：")).unwrap();
        assert_eq!(pw_line.display, "密码：••••••••");
        assert_eq!(pw_line.raw_value.as_deref(), Some("topsecret"));
        assert!(masked.iter().all(|l| !l.display.contains("topsecret")));
        assert_eq!(masked.last().unwrap().kind, LineKind::Field);

        let plain = build_own_preview(&a, idx, true).unwrap();
        assert!(plain.iter().any(|l| l.display == "密码：topsecret"));
    }

    #[test]
    fn dir_preview_and_priority_fallback() {
        let a = Arena::from_json(&json!([
            { "name": "dir", "children": [{ "name": "sub", "children": [] }, { "name": "f" }] },
            { "name": "no-preview" }
        ]))
        .unwrap();
        let lines = build_own_preview(&a, a.roots[0], false).unwrap();
        assert_eq!(lines[0].display, "共 2 项（1 个目录）");
        assert!(lines.iter().any(|l| l.display == "/sub"));
        assert!(lines.iter().any(|l| l.display == "f"));
        assert!(build_own_preview(&a, a.roots[1], false).is_none());
    }

    #[test]
    fn text_classification_handles_code_fences_headings_lists() {
        let t = "# Title\n- one\n1. two\n```lua\n# not heading\nlocal x = 1\n```\nplain\n\nend";
        let ls = classify_text_lines(t);
        let kinds: Vec<LineKind> = ls.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                LineKind::Heading, LineKind::ListItem, LineKind::ListItem,
                LineKind::CodeFence, LineKind::CodeLine, LineKind::CodeLine,
                LineKind::CodeFence, LineKind::Text, LineKind::Blank, LineKind::Text
            ]
        );
        assert!(ls.iter().all(|l| l.raw_value.is_none()));
    }

    #[test]
    fn preview_cmd_json_contains_path_and_name() {
        let a = Arena::from_json(&json!([{
            "id": "1", "name": "n", "children": [{ "name": "c" }]
        }]))
        .unwrap();
        let child = a.nodes[a.roots[0]].children[0];
        let s = preview_cmd_input_json(&a, child);
        assert!(!s.contains('\n'));
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["path"], json!("n/c"));
        assert_eq!(v["name"], json!("c"));
    }

    #[test]
    fn runner_runs_command_and_passes_stdin_json() {
        let mut r = PreviewRunner::with_timeouts("cat".to_string(), Duration::from_millis(10), Duration::from_secs(2));
        r.request(1, "{\"path\":\"a\"}".to_string());
        let start = Instant::now();
        let mut found = None;
        while start.elapsed() < Duration::from_secs(2) {
            for (seq, res) in r.poll() {
                if seq == 1 {
                    found = Some(res);
                }
            }
            if found.is_some() { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        let val = found.expect("no result within 2s").expect("cmd failed");
        assert_eq!(val.trim(), "{\"path\":\"a\"}");
    }

    #[test]
    fn runner_cancels_old_slow_command_and_drops_stale_result() {
        let mut r = PreviewRunner::with_timeouts(
            "read line; case \"$line\" in slow) sleep 5 ;; esac; echo got:$line".to_string(),
            Duration::from_millis(10),
            Duration::from_secs(3),
        );
        r.request(1, "slow\n".to_string());
        std::thread::sleep(Duration::from_millis(40));
        let _ = r.poll(); // start job 1
        std::thread::sleep(Duration::from_millis(30));
        let t0 = Instant::now();
        r.request(2, "fast\n".to_string()); // cancels job 1 (which would sleep 5s)
        let mut got2 = None;
        let mut got1 = false;
        while t0.elapsed() < Duration::from_millis(800) {
            for (seq, res) in r.poll() {
                if seq == 1 { got1 = true; }
                if seq == 2 { got2 = Some(res); }
            }
            if got2.is_some() { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!got1, "cancelled job 1 must not emit result");
        assert_eq!(got2.expect("job 2 should finish quickly").unwrap(), "got:fast");
        assert!(t0.elapsed() < Duration::from_millis(500), "job 1 cancellation did not interrupt slow job");
    }

    #[test]
    fn runner_timeout_kills_hung_command() {
        let mut r = PreviewRunner::with_timeouts("sleep 5".to_string(), Duration::from_millis(5), Duration::from_millis(120));
        r.request(7, "x".to_string());
        let start = Instant::now();
        let mut res = None;
        while start.elapsed() < Duration::from_secs(2) {
            for (seq, v) in r.poll() {
                if seq == 7 { res = Some(v); }
            }
            if res.is_some() { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        let err = res.expect("timeout did not produce result in 2s").unwrap_err();
        assert!(err.contains("超时"));
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn runner_large_stdin_to_nonreading_child_times_out_cleanly() {
        let mut r = PreviewRunner::with_timeouts("sleep 5".into(), Duration::from_millis(5), Duration::from_millis(300));
        r.request(9, "x".repeat(256 * 1024));
        let start = Instant::now();
        let mut res = None;
        while start.elapsed() < Duration::from_secs(2) {
            for (seq, v) in r.poll() {
                if seq == 9 { res = Some(v); }
            }
            if res.is_some() { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        let err = res.expect("large stdin timeout did not produce result in 2s").unwrap_err();
        assert!(err.contains("超时"));
        assert!(start.elapsed() < Duration::from_millis(1500));
        let drop_start = Instant::now();
        drop(r);
        assert!(drop_start.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn runner_large_stdin_cancel_cleans_up_quickly() {
        let mut r = PreviewRunner::with_timeouts("sleep 5".into(), Duration::from_millis(5), Duration::from_secs(5));
        r.request(10, "x".repeat(256 * 1024));
        std::thread::sleep(Duration::from_millis(30));
        let _ = r.poll();
        std::thread::sleep(Duration::from_millis(20));
        r.cancel_all();
        assert!(!r.has_active_or_pending());
        let start = Instant::now();
        drop(r);
        assert!(start.elapsed() < Duration::from_millis(200));
        std::thread::sleep(Duration::from_millis(50));
    }

    #[test]
    fn runner_large_stdout_over_pipe_capacity_succeeds() {
        let mut r = PreviewRunner::with_timeouts(
            "awk 'BEGIN{for(i=0;i<20000;i++)printf \"abcdefghij\"}'".to_string(),
            Duration::from_millis(5),
            Duration::from_secs(5),
        );
        r.request(11, "{\"path\":\"big\"}".to_string());
        let start = Instant::now();
        let mut found = None;
        while start.elapsed() < Duration::from_secs(3) {
            for (seq, res) in r.poll() {
                if seq == 11 {
                    found = Some(res);
                }
            }
            if found.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let text = found.expect("large stdout result not received within 3s").expect("command failed");
        assert_eq!(text.len(), 200_000);
    }
}
