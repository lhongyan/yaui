use crossterm::event::{self, Event};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::process::ExitCode;
use yaui::app::App;
use yaui::clipboard::copy_text;
use yaui::input::{parse_cli, parse_input_with, HELP_TEXT};
use yaui::tty::{read_stdin_to_end, redirect_stdin_to_tty, TerminalSession};

fn main() -> ExitCode {
    let code = run();
    ExitCode::from(code)
}

fn run() -> u8 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("参数错误: {}", e);
            eprintln!("{}", HELP_TEXT);
            return 2;
        }
    };
    if cli.help {
        print!("{}", HELP_TEXT);
        return 0;
    }

    let is_tty = unsafe { libc::isatty(0) } == 1;
    if is_tty {
        eprintln!("请通过管道或文件重定向向 yaui 提供数据，例如：cmd | yaui");
        return 2;
    }

    let (arena, stream_pipe_fd) = if cli.stream {
        // Streaming: hand a dup of stdin pipe to background thread; UI starts immediately on empty arena.
        let fd = unsafe { libc::dup(0) };
        if fd < 0 {
            eprintln!("复制 stdin 文件描述符失败");
            return 2;
        }
        (yaui::model::Arena::default(), Some(fd))
    } else {
        let bytes = match read_stdin_to_end() {
            Ok(b) => b,
            Err(e) => {
                eprintln!("读取 stdin 失败: {}", e);
                return 2;
            }
        };
        let arena = match parse_input_with(&cli, &bytes) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("输入数据错误: {}", e);
                return 2;
            }
        };
        (arena, None)
    };

    if let Err(e) = redirect_stdin_to_tty() {
        eprintln!("无法打开 /dev/tty 作为键盘输入: {}", e);
        return 2;
    }
    let tty_out = match OpenOptions::new().read(true).write(true).open("/dev/tty") {
        Ok(f) => f,
        Err(e) => {
            eprintln!("打开 /dev/tty 输出失败: {}", e);
            return 2;
        }
    };

    let (result, exit_code) = {
        let mut session = match TerminalSession::enter(tty_out) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("初始化终端失败: {}", e);
                return 2;
            }
        };
        let mut app = App::new(arena, cli.preview_cmd, cli.output_format, Box::new(copy_text));
        app.theme = cli.theme;
        app.no_icons = cli.no_icons;
        app.multi = cli.multi;
        if let Some(fd) = stream_pipe_fd {
            use std::io::BufRead;
            use std::os::unix::io::FromRawFd;
            let (tx, rx) = std::sync::mpsc::channel::<String>();
            std::thread::spawn(move || {
                let file = unsafe { std::fs::File::from_raw_fd(fd) };
                let mut reader = std::io::BufReader::new(file);
                loop {
                    let mut line = String::new();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            if tx.send(line).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            });
            let kc0: Vec<usize> = cli
                .key_cols
                .as_ref()
                .map(|cols| cols.iter().filter(|&&c| c > 0).map(|&c| c - 1).collect())
                .unwrap_or_default();
            app.enable_stream(
                cli.input_format,
                cli.delimiter,
                kc0,
                cli.header,
                cli.name_field.clone(),
                cli.group_field.clone(),
                rx,
            );
        }
        let mut need_draw = true;
        loop {
            if app.should_quit {
                break;
            }
            if app.tick() {
                need_draw = true;
            }
            if need_draw {
                if session.terminal.draw(|f| yaui::ui::render(f, &mut app)).is_err() {
                    break;
                }
                need_draw = false;
            }
            if app.should_quit {
                break;
            }
            match app.next_poll_timeout() {
                None => match event::read() {
                    Ok(Event::Key(k)) => {
                        app.handle_key(k);
                        need_draw = true;
                    }
                    Ok(Event::Mouse(m)) => {
                        app.handle_mouse(m);
                        need_draw = true;
                    }
                    Ok(Event::Resize(_, _)) => {
                        need_draw = true;
                    }
                    Ok(_) => {}
                    Err(_) => break,
                },
                Some(timeout) => match event::poll(timeout) {
                Ok(true) => match event::read() {
                    Ok(Event::Key(k)) => {
                        app.handle_key(k);
                        need_draw = true;
                    }
                    Ok(Event::Mouse(m)) => {
                        app.handle_mouse(m);
                        need_draw = true;
                    }
                    Ok(Event::Resize(_, _)) => {
                        need_draw = true;
                    }
                    Ok(_) => {}
                    Err(_) => break,
                },
                Ok(false) => {
                    if app.tick() {
                        need_draw = true;
                    }
                }
                Err(_) => break,
                },
            }
        }
        (app.result_string(), app.exit_code())
    };

    let mut stdout = io::stdout().lock();
    if let Some(res) = result {
        let _ = writeln!(stdout, "{}", res);
        let _ = stdout.flush();
    }
    exit_code
}
