use crate::app::{App, Focus};
use crate::preview::LineKind;
use crate::vim::VimMode;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const C_BG: Color = Color::Rgb(40, 40, 40);
const C_FG: Color = Color::Rgb(235, 219, 178);
const C_GRAY: Color = Color::Rgb(146, 131, 116);
const C_YELLOW: Color = Color::Rgb(250, 189, 47);
const C_GREEN: Color = Color::Rgb(184, 187, 38);
const C_BLUE: Color = Color::Rgb(131, 165, 152);
const C_SELECT_BG: Color = Color::Rgb(80, 73, 69);
const C_VISUAL_BG: Color = Color::Rgb(102, 92, 54);

pub(crate) fn fit_width(s: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut w = 0usize;
    for c in s.chars() {
        let cw = UnicodeWidthChar::width(c).unwrap_or(0);
        if w + cw > width {
            break;
        }
        out.push(c);
        w += cw;
    }
    if w < width {
        out.extend(std::iter::repeat(' ').take(width - w));
    }
    out
}

fn pane_block(title: String, focused: bool) -> Block<'static> {
    let border_color = if focused { C_YELLOW } else { C_GRAY };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color).bg(C_BG))
        .style(Style::default().bg(C_BG))
        .title(Line::from(Span::styled(title, Style::default().fg(C_YELLOW).bg(C_BG))))
}

fn calc_scroll(hl: Option<usize>, len: usize, inner_h: usize, cur: usize) -> usize {
    if inner_h == 0 {
        return 0;
    }
    let mut scroll = cur;
    if let Some(h) = hl {
        if h < scroll {
            scroll = h;
        } else if h >= scroll + inner_h {
            scroll = h + 1 - inner_h;
        }
    }
    scroll.min(len.saturating_sub(inner_h))
}

#[allow(clippy::too_many_arguments)]
fn draw_list_pane(
    f: &mut Frame,
    area: Rect,
    title: String,
    labels: &[String],
    hl: Option<usize>,
    hl_fg: Color,
    focused: bool,
    scroll: &mut usize,
) {
    let block = pane_block(title, focused);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let inner_w = inner.width as usize;
    let inner_h = inner.height as usize;
    if inner_w == 0 || inner_h == 0 {
        return;
    }
    *scroll = calc_scroll(hl, labels.len(), inner_h, *scroll);
    let mut lines = Vec::with_capacity(inner_h);
    for i in 0..inner_h {
        let idx = *scroll + i;
        if idx < labels.len() {
            let style = if Some(idx) == hl {
                Style::default().fg(hl_fg).bg(C_SELECT_BG)
            } else {
                Style::default().fg(C_FG).bg(C_BG)
            };
            lines.push(Line::from(Span::styled(fit_width(&labels[idx], inner_w), style)));
        } else {
            lines.push(Line::from(Span::styled(" ".repeat(inner_w), Style::default().bg(C_BG))));
        }
    }
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(C_BG)), inner);
}

fn draw_preview_pane(f: &mut Frame, area: Rect, app: &mut App) {
    let title = app
        .current_selected()
        .map(|i| app.arena.nodes[i].name.clone())
        .unwrap_or_else(|| "预览".to_string());
    let focused = app.focus == Focus::Preview || app.full_preview;
    let block = pane_block(format!(" {} ", title), focused);
    let inner = block.inner(area);
    f.render_widget(block, area);
    let inner_w = inner.width as usize;
    let inner_h = inner.height as usize;
    app.preview_viewport = (inner_w, inner_h);
    if inner_w == 0 || inner_h == 0 {
        return;
    }
    app.vim.ensure_visible(app.preview_viewport);

    let vis_start = app.vim.line.min(app.vim.anchor.0);
    let vis_end = app.vim.line.max(app.vim.anchor.0);
    let in_visual = matches!(app.vim.mode, VimMode::VisualChar | VimMode::VisualLine);

    let start = app.vim.scroll.min(app.preview_lines.len());
    let end = (start + inner_h).min(app.preview_lines.len());
    let mut lines = Vec::with_capacity(inner_h);
    for i in 0..inner_h {
        let ri = start + i;
        if ri >= end {
            lines.push(Line::from(Span::styled(" ".repeat(inner_w), Style::default().bg(C_BG))));
            continue;
        }
        let pl = &app.preview_lines[ri];
        let fg = match pl.kind {
            LineKind::SectionTitle => C_YELLOW,
            LineKind::Heading => C_GREEN,
            LineKind::CodeFence | LineKind::CodeLine => C_BLUE,
            _ => C_FG,
        };
        let bg = if in_visual && ri >= vis_start && ri <= vis_end {
            C_VISUAL_BG
        } else if ri == app.vim.line && focused {
            C_SELECT_BG
        } else {
            C_BG
        };
        let mut style = Style::default().fg(fg).bg(bg);
        if pl.kind == LineKind::SectionTitle || pl.kind == LineKind::Heading {
            style = style.add_modifier(Modifier::BOLD);
        }
        let sliced: String = pl.display.chars().skip(app.vim.col_scroll).collect();
        lines.push(Line::from(Span::styled(fit_width(&sliced, inner_w), style)));
    }
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(C_BG)), inner);
}

fn draw_help_overlay(f: &mut Frame, area: Rect) {
    let pw = 68u16.min(area.width);
    let ph = 22u16.min(area.height);
    let popup = Rect {
        x: area.x + area.width.saturating_sub(pw) / 2,
        y: area.y + area.height.saturating_sub(ph) / 2,
        width: pw,
        height: ph,
    };
    f.render_widget(Clear, popup);
    let block = pane_block(" yaziui 帮助 (Esc / q / ~ 关闭) ".to_string(), true);
    let inner = block.inner(popup);
    f.render_widget(block, popup);
    let lines_text = [
        "列表：j/k 移动  h 上级  l 进目录(目录) / 聚焦预览(叶子)",
        "Enter / o 选中并输出到 stdout   f 过滤当前栏   gg/G 首尾",
        "Ctrl+p 切换预览焦点   F 全屏预览   . 切换 secret 明文/掩码",
        "Esc / q 退出不选 (130)   Ctrl+C 强制退出不选",
        "",
        "预览（vim 普通模式）：",
        "j/k h/l 0 ^ $ gg G 移动（支持 3j / 12G 计数）",
        "Ctrl+d/u 半页  Ctrl+f/b 翻页   / 搜索  n/N 上下匹配",
        "yy 复制当前行（字段行复制字段纯值，掩码下也是真值）",
        "yj yk yG ygg y} y{ yip yap yic yac yis yas yil yal yiw yaw",
        "v 字符可视  V 行可视（移动后 y 复制，Esc/q 取消可视）",
        "gy 复制全部预览   . 明文切换   Esc 或行首 h 返回列表",
    ];
    let w = inner.width as usize;
    let h = inner.height as usize;
    let lines: Vec<Line<'static>> = (0..h)
        .map(|i| {
            let s = lines_text.get(i).copied().unwrap_or("");
            Line::from(Span::styled(fit_width(s, w), Style::default().fg(C_FG).bg(C_BG)))
        })
        .collect();
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(C_BG)), inner);
}

pub fn render(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.term_size = (area.width, area.height);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    if app.full_preview {
        draw_preview_pane(f, rows[0], app);
        app.mid_scroll = calc_scroll(
            Some(app.sel),
            app.visible_middle().len(),
            rows[0].height.saturating_sub(2) as usize,
            app.mid_scroll,
        );
    } else {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(25), Constraint::Percentage(35), Constraint::Percentage(40)])
            .split(rows[0]);

        let (left_idx, left_hl) = app.visible_left();
        let left_labels: Vec<String> = left_idx.iter().map(|&i| app.arena.nodes[i].name.clone()).collect();
        let mut left_scroll = 0usize;
        draw_list_pane(
            f,
            cols[0],
            " 上级 ".to_string(),
            &left_labels,
            left_hl,
            C_FG,
            false,
            &mut left_scroll,
        );

        let mid_title = app
            .current_dir
            .map(|d| app.arena.nodes[d].name.clone())
            .unwrap_or_else(|| "Root".to_string());
        let mid_idx = app.visible_middle();
        let mid_labels: Vec<String> = mid_idx.iter().map(|&i| app.arena.nodes[i].name.clone()).collect();
        let mid_fg = if app.focus == Focus::List { C_YELLOW } else { C_GRAY };
        draw_list_pane(
            f,
            cols[1],
            format!(" {} ", mid_title),
            &mid_labels,
            Some(app.sel),
            mid_fg,
            app.focus == Focus::List,
            &mut app.mid_scroll,
        );

        draw_preview_pane(f, cols[2], app);
    }

    let sw = rows[1].width as usize;
    let crumb = format!(" {}", app.breadcrumb());
    let msg = app.status_msg.as_ref().map(|(m, _)| m.as_str()).unwrap_or("yaziui");
    let mw = UnicodeWidthStr::width(msg);
    let left_budget = sw.saturating_sub(mw + 1);
    let gap = sw.saturating_sub(left_budget + mw);
    let status_line = format!("{}{}{}", fit_width(&crumb, left_budget), " ".repeat(gap), msg);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            fit_width(&status_line, sw),
            Style::default().fg(C_YELLOW).bg(C_BG),
        )))
        .style(Style::default().bg(C_BG)),
        rows[1],
    );

    let hw = rows[2].width as usize;
    let (hint, fg) = if let Some(s) = &app.filter_input {
        (format!(" 过滤: {}", s), C_YELLOW)
    } else if app.vim.mode == VimMode::Search {
        (format!(" /{}", app.vim.search_input), C_YELLOW)
    } else if app.focus == Focus::Preview {
        (
            " j/k 移动  yy 复制  yip 段落  v/V 可视  / 搜索  . 明文  Esc 返回列表  q 退出".to_string(),
            C_GRAY,
        )
    } else {
        (
            " j/k 移动  l 进目录/预览  h 上级  Enter 选中输出  f 过滤  Ctrl+p 预览  . 明文  F 全屏  ~ 帮助  q 退出".to_string(),
            C_GRAY,
        )
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            fit_width(&hint, hw),
            Style::default().fg(fg).bg(C_BG),
        )))
        .style(Style::default().bg(C_BG)),
        rows[2],
    );

    if app.help_open {
        draw_help_overlay(f, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use serde_json::json;
    use crate::model::Arena;

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buf = terminal.backend().buffer();
        let area = buf.area;
        let mut out = String::new();
        for y in area.top()..area.bottom() {
            let mut x = area.left();
            while x < area.right() {
                let sym = buf.cell((x, y)).unwrap().symbol();
                out.push_str(sym);
                let w = UnicodeWidthStr::width(sym).max(1) as u16;
                x += w;
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn fit_width_handles_cjk_and_truncation() {
        assert_eq!(fit_width("abc", 5), "abc  ");
        let s = fit_width("汉得邮箱", 7);
        assert_eq!(s, "汉得邮 ");
        assert_eq!(fit_width("x", 0), "");
    }

    #[test]
    fn three_columns_render_masked_secret_and_toggle_plaintext() {
        let arena = Arena::from_json(&json!([
            { "id": "d", "name": "邮箱目录", "children": [
                { "id": "m", "name": "mail", "preview": { "sections": [{ "title": "登录凭据", "fields": [
                    { "label": "密码", "value": "real-pw-xyz", "secret": true }
                ] }] } }
            ] }
        ])).unwrap();
        let mut app = App::new(arena, None, crate::input::OutputFormat::Name, Box::new(|_| Ok(())));
        app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));

        let backend = TestBackend::new(100, 30);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("邮箱目录"));
        assert!(text.contains("登录凭据"));
        assert!(text.contains("••••••••"));
        assert!(!text.contains("real-pw-xyz"), "secret must not be rendered by default");

        app.handle_key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::NONE));
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(buffer_text(&term).contains("real-pw-xyz"));

        app.handle_key(KeyEvent::new(KeyCode::Char('F'), KeyModifiers::NONE));
        term.draw(|f| render(f, &mut app)).unwrap();
        app.handle_key(KeyEvent::new(KeyCode::Char('~'), KeyModifiers::NONE));
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(buffer_text(&term).contains("帮助"));
    }
}
