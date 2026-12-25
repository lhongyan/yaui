use std::env;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn is_executable(p: &PathBuf) -> bool {
    if !p.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return p.metadata().map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false);
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    for dir in env::split_paths(&paths) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn detect_clipboard_cmd() -> Option<Vec<String>> {
    if let Some(p) = find_in_path("pbcopy") {
        return Some(vec![p.to_string_lossy().into_owned()]);
    }
    if env::var_os("WAYLAND_DISPLAY").is_some() {
        if let Some(p) = find_in_path("wl-copy") {
            return Some(vec![p.to_string_lossy().into_owned()]);
        }
    }
    if env::var_os("DISPLAY").is_some() {
        if let Some(p) = find_in_path("xclip") {
            return Some(vec![
                p.to_string_lossy().into_owned(),
                "-selection".to_string(),
                "clipboard".to_string(),
            ]);
        }
        if let Some(p) = find_in_path("xsel") {
            return Some(vec![p.to_string_lossy().into_owned(), "-ib".to_string()]);
        }
    }
    None
}

pub fn copy_with_argv(argv: &[String], text: &str) -> Result<(), String> {
    if argv.is_empty() {
        return Err("空剪贴板命令".to_string());
    }
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("启动剪贴板命令失败: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("写入剪贴板失败: {}", e))?;
    }
    let status = child.wait().map_err(|e| format!("等待剪贴板命令失败: {}", e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("剪贴板命令退出码 {:?}", status.code()))
    }
}

pub fn copy_text(text: &str) -> Result<(), String> {
    match detect_clipboard_cmd() {
        Some(argv) => copy_with_argv(&argv, text),
        None => Err("未找到剪贴板命令（pbcopy/wl-copy/xclip/xsel）".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_with_argv_writes_exact_bytes_to_stdin() {
        let dir = std::env::temp_dir().join(format!("yaziui-clip-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out_file = dir.join("out.txt");
        let script = format!("cat > '{}'", out_file.display());
        let argv = vec!["/bin/sh".to_string(), "-c".to_string(), script];
        let content = "密码abc\n第二行";
        copy_with_argv(&argv, content).unwrap();
        let written = std::fs::read_to_string(&out_file).unwrap();
        assert_eq!(written, content);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
