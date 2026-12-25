use crossterm::cursor::{Hide, Show};
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::io::AsRawFd;

pub fn read_stdin_to_end() -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut io::stdin().lock(), &mut buf)?;
    Ok(buf)
}

pub fn redirect_stdin_to_tty() -> io::Result<()> {
    let tty_in = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    let rc = unsafe { libc::dup2(tty_in.as_raw_fd(), 0) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub struct TerminalSession {
    pub terminal: Terminal<CrosstermBackend<File>>,
}

struct EnterGuard {
    file: File,
    active: bool,
}

impl Drop for EnterGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = disable_raw_mode();
            let _ = execute!(self.file, LeaveAlternateScreen, DisableMouseCapture, Show);
        }
    }
}

impl TerminalSession {
    pub fn enter(tty_out: File) -> Result<Self, String> {
        let guard_file = tty_out.try_clone().map_err(|e| format!("克隆终端句柄失败: {}", e))?;
        let mut guard = EnterGuard { file: guard_file, active: true };
        enable_raw_mode().map_err(|e| format!("启用 raw 模式失败: {}", e))?;
        let mut out = tty_out;
        execute!(out, EnterAlternateScreen, EnableMouseCapture, Hide)
            .map_err(|e| format!("进入备用屏幕失败: {}", e))?;
        let backend = CrosstermBackend::new(out);
        let mut terminal = Terminal::new(backend).map_err(|e| format!("初始化终端失败: {}", e))?;
        if let Err(e) = terminal.clear() {
            return Err(format!("清屏失败: {}", e));
        }
        guard.active = false;
        Ok(TerminalSession { terminal })
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            self.terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            Show
        );
        let _ = self.terminal.show_cursor();
    }
}
