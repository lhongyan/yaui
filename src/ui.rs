use crate::app::{App, Focus};
use crate::preview::{LineKind, PreviewLine};
use crate::vim::VimMode;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const C_BG: Color = Color::Rgb(40, 40, 40);
const C_BAR_BG: Color = Color::Rgb(60, 56, 54);
const C_CODE_BG: Color = Color::Rgb(50, 48, 47);
const C_FG: Color = Color::Rgb(235, 219, 178);
const C_LABEL_FG: Color = Color::Rgb(189, 174, 147);
const C_GRAY: Color = Color::Rgb(146, 131, 116);
const C_BORDER: Color = Color::Rgb(80, 73, 69);
const C_YELLOW: Color = Color::Rgb(250, 189, 47);
const C_ORANGE: Color = Color::Rgb(254, 128, 25);
const C_GREEN: Color = Color::Rgb(184, 187, 38);
const C_BLUE: Color = Color::Rgb(131, 165, 152);
const C_AQUA: Color = Color::Rgb(142, 192, 124);
const C_PURPLE: Color = Color::Rgb(211, 134, 155);
const C_SELECT_BG: Color = Color::Rgb(80, 73, 69);
const C_VISUAL_BG: Color = Color::Rgb(102, 92, 54);

const ICON_FOLDER: &str = "\u{f07b}";
const ICON_FILE: &str = "\u{f15b}";
const ICON_EYE: &str = "\u{f06e}";
const ICON_KEY: &str = "\u{f084}";
const ICON_USER: &str = "\u{f007}";
const ICON_LINK: &str = "\u{f0c1}";
const ICON_NOTE: &str = "\u{f249}";
const ICON_COG: &str = "\u{f013}";
const ICON_SEARCH: &str = "\u{f002}";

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

fn fit_ellipsis(s: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(s) <= width {
        return fit_width(s, width);
    }
    if width == 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    let mut w = 0usize;
    for c in s.chars() {
        let cw = UnicodeWidthChar::width(c).unwrap_or(0);
        if w + cw > width - 1 {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.push('…');
    fit_width(&out, width)
}

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans
        .iter()
        .map(|s| UnicodeWidthStr::width(s.content.as_ref()))
        .sum()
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

fn draw_col_header(f: &mut Frame, area: Rect, spans: Vec<Span<'static>>, w: usize) {
    let mut all = spans;
    let used = spans_width(&all);
    if used < w {
        all.push(Span::styled(" ".repeat(w - used), Style::default().bg(C_BAR_BG)));
    }
    f.render_widget(
        Paragraph::new(Line::from(all)).style(Style::default().bg(C_BAR_BG)),
        area,
    );
}

fn draw_list_body(
    f: &mut Frame,
    area: Rect,
    items: &[(String, bool)],
    hl: Option<usize>,
    is_focused_list: bool,
    scroll: &mut usize,
) {
    let inner_w = area.width as usize;
    let inner_h = area.height as usize;
    if inner_w == 0 || inner_h == 0 {
        return;
    }
    *scroll = calc_scroll(hl, items.len(), inner_h, *scroll);

    let mut lines: Vec<Line<'static>> = Vec::with_capacity(inner_h);
    for i in 0..inner_h {
        let idx = *scroll + i;
        if idx >= items.len() {
            lines.push(Line::from(Span::styled(" ".repeat(inner_w), Style::default().bg(C_BG))));
            continue;
        }
        let (name, is_dir) = &items[idx];
        let is_selected = Some(idx) == hl;
        let bg = if is_selected { C_SELECT_BG } else { C_BG };
        let marker = if is_selected { "▌ " } else { "  " };
        let marker_fg = if is_selected && is_focused_list { C_ORANGE } else { C_BORDER };
        let icon = if *is_dir { ICON_FOLDER } else { ICON_FILE };
        let icon_fg = if *is_dir { C_YELLOW } else { C_BLUE };
        let mut label_style = Style::default().fg(C_FG).bg(bg);
        if is_selected && is_focused_list {
            label_style = label_style.fg(C_YELLOW).add_modifier(Modifier::BOLD);
        } else if is_selected {
            label_style = label_style.fg(C_FG);
        }
        let label_budget = inner_w.saturating_sub(4);
        lines.push(Line::from(vec![
            Span::styled(marker, Style::default().fg(marker_fg).bg(bg)),
            Span::styled(format!("{} ", icon), Style::default().fg(icon_fg).bg(bg)),
            Span::styled(fit_width(name, label_budget), label_style),
        ]));
    }
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(C_BG)), area);
}

fn field_icon(label: &str, value: &str) -> (&'static str, Color) {
    if label.contains("密码") || label.contains("密钥") || label.contains("口令") {
        (ICON_KEY, C_YELLOW)
    } else if label.contains("用户") || label.contains("账号") || label.contains("账户") {
        (ICON_USER, C_BLUE)
    } else if label.contains("网址") || label.contains("链接") || value.starts_with("http") {
        (ICON_LINK, C_AQUA)
    } else if label == "内容" || label.contains("备注") {
        (ICON_NOTE, C_GREEN)
    } else {
        (ICON_COG, C_PURPLE)
    }
}

fn preview_line_spans(
    pl: &PreviewLine,
    inner_w: usize,
    bg: Color,
    fg_override: Option<Color>,
    col_scroll: usize,
) -> Vec<Span<'static>> {
    let base_bg = match pl.kind {
        LineKind::CodeLine | LineKind::CodeFence if bg == C_BG => C_CODE_BG,
        _ => bg,
    };
    match pl.kind {
        LineKind::SectionTitle if col_scroll == 0 => {
            let title = pl.display.trim_matches('─').trim();
            let label_budget = inner_w.saturating_sub(4);
            let section_bg = if bg == C_BG { C_BAR_BG } else { bg };
            vec![
                Span::styled(" ▌ ", Style::default().fg(C_ORANGE).bg(section_bg)),
                Span::styled(
                    fit_width(title, label_budget),
                    Style::default().fg(C_YELLOW).bg(section_bg).add_modifier(Modifier::BOLD),
                ),
            ]
        }
        LineKind::Field if col_scroll == 0 => {
            if let Some((label, value)) = pl.display.split_once('：') {
                let (icon, icon_fg) = field_icon(label, value);
                let label_w = if inner_w >= 36 { 14 } else { 10 };
                let val_budget = inner_w.saturating_sub(3 + label_w + 2);
                let val_fg = fg_override.unwrap_or(C_FG);
                vec![
                    Span::styled(format!(" {} ", icon), Style::default().fg(icon_fg).bg(base_bg)),
                    Span::styled(fit_ellipsis(label, label_w), Style::default().fg(C_LABEL_FG).bg(base_bg)),
                    Span::styled("  ", Style::default().bg(base_bg)),
                    Span::styled(fit_width(value, val_budget), Style::default().fg(val_fg).bg(base_bg)),
                ]
            } else {
                vec![Span::styled(
                    fit_width(&pl.display, inner_w),
                    Style::default().fg(fg_override.unwrap_or(C_FG)).bg(base_bg),
                )]
            }
        }
        LineKind::CodeLine if col_scroll == 0 => {
            vec![Span::styled(
                fit_width(&format!("  {}", pl.display), inner_w),
                Style::default().fg(fg_override.unwrap_or(C_AQUA)).bg(base_bg),
            )]
        }
        LineKind::CodeFence => {
            let color = fg_override.unwrap_or(C_BLUE);
            vec![Span::styled(
                fit_width(&pl.display.chars().skip(col_scroll).collect::<String>(), inner_w),
                Style::default().fg(color).bg(base_bg),
            )]
        }
        _ => {
            let color = fg_override.unwrap_or(match pl.kind {
                LineKind::Heading => C_GREEN,
                LineKind::ListItem => C_ORANGE,
                _ => C_FG,
            });
            let mut st = Style::default().fg(color).bg(base_bg);
            if pl.kind == LineKind::Heading {
                st = st.add_modifier(Modifier::BOLD);
            }
            let sliced: String = pl.display.chars().skip(col_scroll).collect();
            vec![Span::styled(fit_width(&sliced, inner_w), st)]
        }
    }
}

fn draw_preview_body(f: &mut Frame, area: Rect, app: &mut App) {
    let inner_w = area.width as usize;
    let inner_h = area.height as usize;
    app.preview_viewport = (inner_w, inner_h);
    if inner_w == 0 || inner_h == 0 {
        return;
    }
    app.vim.ensure_visible(app.preview_viewport);

    let vis_start = app.vim.line.min(app.vim.anchor.0);
    let vis_end = app.vim.line.max(app.vim.anchor.0);
    let in_visual = matches!(app.vim.mode, VimMode::VisualChar | VimMode::VisualLine);
    let focused = app.focus == Focus::Preview || app.full_preview;

    let start = app.vim.scroll.min(app.preview_lines.len());
    let mut lines: Vec<Line<'static>> = Vec::with_capacity(inner_h);
    for i in 0..inner_h {
        let ri = start + i;
        if ri >= app.preview_lines.len() {
            lines.push(Line::from(Span::styled(" ".repeat(inner_w), Style::default().bg(C_BG))));
            continue;
        }
        let pl = &app.preview_lines[ri];
        let bg = if in_visual && ri >= vis_start && ri <= vis_end {
            C_VISUAL_BG
        } else if ri == app.vim.line && focused {
            C_SELECT_BG
        } else {
            C_BG
        };
        lines.push(Line::from(preview_line_spans(pl, inner_w, bg, None, app.vim.col_scroll)));
    }
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(C_BG)), area);
}

fn draw_status_bar(f: &mut Frame, area: Rect, app: &App) {
    let w = area.width as usize;
    if w == 0 {
        return;
    }
    let (mode_text, badge_bg) = if app.help_open {
        (" HELP ", C_BLUE)
    } else if app.filter_input.is_some() {
        (" FILTER ", C_GREEN)
    } else if app.vim.mode == VimMode::Search {
        (" SEARCH ", C_PURPLE)
    } else if matches!(app.vim.mode, VimMode::VisualChar | VimMode::VisualLine) {
        (" VISUAL ", C_ORANGE)
    } else if app.focus == Focus::Preview {
        (" PREVIEW ", C_BLUE)
    } else {
        (" NORMAL ", C_YELLOW)
    };

    let mut spans: Vec<Span<'static>> = vec![
        Span::styled(mode_text, Style::default().fg(C_BG).bg(badge_bg).add_modifier(Modifier::BOLD)),
        Span::styled("\u{e0b0}", Style::default().fg(badge_bg).bg(C_BAR_BG)),
        Span::styled(format!(" {} {}  ", ICON_FOLDER, app.breadcrumb()), Style::default().fg(C_FG).bg(C_BAR_BG)),
    ];

    let (msg, msg_fg) = if let Some((m, _)) = &app.status_msg {
        let color = if m.starts_with("已复制") {
            C_GREEN
        } else if m.starts_with("复制失败") || m.contains("无") {
            C_ORANGE
        } else {
            C_YELLOW
        };
        (m.clone(), color)
    } else {
        let count = app.visible_middle().len();
        (format!("{} 项", count), C_GRAY)
    };

    let used = spans_width(&spans);
    let right_budget = w.saturating_sub(used).min(w / 2).max(1);
    let right_trimmed = fit_width(&msg, right_budget);
    let right_w = UnicodeWidthStr::width(right_trimmed.as_str());
    if used + right_w < w {
        spans.push(Span::styled(" ".repeat(w - used - right_w - 1), Style::default().bg(C_BAR_BG)));
        if w - used - right_w > 0 {
            spans.push(Span::styled(" ", Style::default().bg(C_BAR_BG)));
        }
    }
    spans.push(Span::styled(right_trimmed, Style::default().fg(msg_fg).bg(C_BAR_BG).add_modifier(Modifier::BOLD)));
    spans.push(Span::styled(" ", Style::default().bg(C_BAR_BG)));

    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(C_BAR_BG)),
        area,
    );
}

fn push_keycap(spans: &mut Vec<Span<'static>>, key: &str, desc: &str, color: Color, max_w: usize) -> bool {
    let seg_w = UnicodeWidthStr::width(key) + 2;
    let desc_w = UnicodeWidthStr::width(desc);
    let need = seg_w + 1 + desc_w + 2;
    if spans_width(spans) + need > max_w {
        return false;
    }
    spans.push(Span::styled(
        format!(" {} ", key),
        Style::default().fg(C_BG).bg(color).add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::styled(format!(" {}", desc), Style::default().fg(C_FG).bg(C_BG)));
    spans.push(Span::styled("  ", Style::default().bg(C_BG)));
    true
}

fn draw_hint_bar(f: &mut Frame, area: Rect, app: &App) {
    let w = area.width as usize;
    if w == 0 {
        return;
    }
    let mut spans: Vec<Span<'static>> = vec![Span::styled(" ", Style::default().bg(C_BG))];

    if app.filter_input.is_some() {
        let prompt = format!("  {} 过滤: {} ", ICON_SEARCH, app.filter_input.as_deref().unwrap_or(""));
        let pw = UnicodeWidthStr::width(prompt.as_str());
        let hint: &[(&str, &str)] = &[("Enter", "应用过滤"), ("Esc", "清空取消"), ("Backspace", "删字符")];
        let budget = w.saturating_sub(pw);
        for (k, d) in hint {
            if !push_keycap(&mut spans, k, d, C_GREEN, budget + 1) {
                break;
            }
        }
        let mut all = vec![Span::styled(prompt, Style::default().fg(C_GREEN).bg(C_BG).add_modifier(Modifier::BOLD))];
        all.extend(spans.into_iter().skip(1));
        let used = spans_width(&all);
        if used < w {
            all.push(Span::styled(" ".repeat(w - used), Style::default().bg(C_BG)));
        }
        f.render_widget(Paragraph::new(Line::from(all)).style(Style::default().bg(C_BG)), area);
        return;
    }

    if app.vim.mode == VimMode::Search {
        let prompt = format!("  /{} ", app.vim.search_input);
        let pw = UnicodeWidthStr::width(prompt.as_str());
        let mut all = vec![Span::styled(prompt, Style::default().fg(C_PURPLE).bg(C_BG).add_modifier(Modifier::BOLD))];
        let rest = [
            ("Enter", "跳到匹配"),
            ("Esc", "取消搜索"),
            ("Backspace", "删除"),
        ];
        let mut body: Vec<Span<'static>> = Vec::new();
        for (k, d) in rest {
            if !push_keycap(&mut body, k, d, C_PURPLE, w.saturating_sub(pw + 1)) {
                break;
            }
        }
        all.extend(body);
        let used = spans_width(&all);
        if used < w {
            all.push(Span::styled(" ".repeat(w - used), Style::default().bg(C_BG)));
        }
        f.render_widget(Paragraph::new(Line::from(all)).style(Style::default().bg(C_BG)), area);
        return;
    }

    let keys: &[(&str, &str, Color)] = if app.focus == Focus::Preview {
        &[
            ("j/k", "移动", C_BLUE),
            ("yy", "复制值", C_YELLOW),
            ("v", "可视", C_ORANGE),
            ("/", "搜索", C_PURPLE),
            (".", "明文", C_GREEN),
            ("Esc", "回列表", C_BLUE),
        ]
    } else {
        &[
            ("Enter", "选中", C_YELLOW),
            ("l", "进入/预览", C_BLUE),
            ("h", "上级", C_BLUE),
            ("f", "过滤", C_GREEN),
            (".", "明文", C_GREEN),
            ("Ctrl+p", "预览", C_PURPLE),
            ("~", "帮助", C_ORANGE),
        ]
    };
    for &(k, d, c) in keys {
        if !push_keycap(&mut spans, k, d, c, w) {
            break;
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)).style(Style::default().bg(C_BG)), area);
}

fn draw_help_overlay(f: &mut Frame, area: Rect) {
    let pw = 78u16.min(area.width);
    let ph = 24u16.min(area.height);
    let popup = Rect {
        x: area.x + area.width.saturating_sub(pw) / 2,
        y: area.y + area.height.saturating_sub(ph) / 2,
        width: pw,
        height: ph,
    };
    f.render_widget(Clear, popup);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(C_YELLOW).bg(C_BG))
        .style(Style::default().bg(C_BG))
        .title(Line::from(Span::styled(
            " 帮助 · 快捷键（Esc / q / ~ 关闭） ",
            Style::default().fg(C_YELLOW).bg(C_BG).add_modifier(Modifier::BOLD),
        )));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let rows_help: &[(&str, &str, bool)] = &[
        ("浏览导航", "", true),
        ("j/k  h / l", "上下移动 / 上级目录、进入目录或聚焦预览", false),
        ("Enter / o", "选中当前项并输出到 stdout（退出码 0）", false),
        ("f  /  gg / G", "过滤当前栏 / 跳到首项 / 末项", false),
        ("Ctrl+p  F", "切换预览焦点 / 全屏预览", false),
        ("预览 · vim 模式", "", true),
        ("j/k h/l 0 $", "移动光标（支持 3j、12G 计数，0 行首 $ 行尾）", false),
        ("/  n / N", "页内搜索 / 下一个 / 上一个匹配（环绕）", false),
        ("yy", "复制当前行：字段行复制纯值（掩码下也复制真密码）", false),
        ("yip yic yis", "复制段落 / 代码块 / 分组小节", false),
        ("v / V   y", "字符或行可视选择，按 y 复制选区", false),
        ("gy  .", "复制全文（也可 ygy）/ 切换密码明文显示", false),
        ("Esc / q", "预览焦点下 Esc 回列表；q 退出程序", false),
    ];
    let w = inner.width as usize;
    let h = inner.height as usize;
    let lines: Vec<Line<'static>> = (0..h)
        .map(|i| {
            if i == 0 {
                return Line::from(Span::styled(" ".repeat(w), Style::default().bg(C_BG)));
            }
            let Some(&(key, desc, is_group)) = rows_help.get(i - 1) else {
                return Line::from(Span::styled(" ".repeat(w), Style::default().bg(C_BG)));
            };
            if is_group {
                Line::from(vec![
                    Span::styled(" ▌ ", Style::default().fg(C_ORANGE).bg(C_BG)),
                    Span::styled(fit_width(key, w.saturating_sub(3)), Style::default().fg(C_YELLOW).bg(C_BG).add_modifier(Modifier::BOLD)),
                ])
                .style(Style::default().bg(C_BG))
            } else {
                Line::from(vec![
                    Span::styled(fit_width(&format!(" {}", key), 24), Style::default().fg(C_BLUE).bg(C_BG)),
                    Span::styled(fit_width(desc, w.saturating_sub(24)), Style::default().fg(C_FG).bg(C_BG)),
                ])
            }
        })
        .collect();
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(C_BG)), inner);
}

fn draw_vertical_separator(f: &mut Frame, x: u16, area: Rect) {
    let lines: Vec<Line<'static>> = (0..area.height)
        .map(|_| Line::from(Span::styled("│", Style::default().fg(C_BORDER).bg(C_BG))))
        .collect();
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(C_BG)),
        Rect { x, y: area.y, width: 1, height: area.height },
    );
}

pub fn render(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.term_size = (area.width, area.height);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    f.render_widget(
        Paragraph::new("").style(Style::default().bg(C_BG)),
        area,
    );

    let outer_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(C_BORDER).bg(C_BG))
        .style(Style::default().bg(C_BG));
    let inner = outer_block.inner(rows[0]);
    f.render_widget(outer_block, rows[0]);

    if inner.width >= 40 && inner.height >= 3 {
        if app.full_preview {
            let head_h = Rect { x: inner.x, y: inner.y, width: inner.width, height: 1 };
            draw_col_header(
                f,
                head_h,
                vec![
                    Span::styled(format!(" {} ", ICON_EYE), Style::default().fg(C_AQUA).bg(C_BAR_BG)),
                    Span::styled("全屏预览", Style::default().fg(C_YELLOW).bg(C_BAR_BG).add_modifier(Modifier::BOLD)),
                ],
                inner.width as usize,
            );
            draw_preview_body(f, Rect { y: inner.y + 1, height: inner.height - 1, ..inner }, app);
        } else {
            let w = inner.width as usize;
            let c0w = w * 23 / 100;
            let c1w = w * 35 / 100;
            let sep1_x = inner.x + c0w as u16;
            let c1_x = sep1_x + 1;
            let sep2_x = c1_x + c1w as u16;
            let c2_x = sep2_x + 1;
            let c2w = (inner.x + inner.width).saturating_sub(c2_x);

            draw_vertical_separator(f, sep1_x, inner);
            draw_vertical_separator(f, sep2_x, inner);

            let r0_h = Rect { x: inner.x, y: inner.y, width: c0w as u16, height: 1 };
            draw_col_header(
                f,
                r0_h,
                vec![
                    Span::styled(format!(" {} ", ICON_FOLDER), Style::default().fg(C_GRAY).bg(C_BAR_BG)),
                    Span::styled("上级目录", Style::default().fg(C_GRAY).bg(C_BAR_BG)),
                ],
                c0w,
            );

            let r1_h = Rect { x: c1_x, y: inner.y, width: c1w as u16, height: 1 };
            let mid_title = app
                .current_dir
                .map(|d| app.arena.nodes[d].name.clone())
                .unwrap_or_else(|| "Root".to_string());
            let mid_head_fg = if app.focus == Focus::List { C_YELLOW } else { C_FG };
            draw_col_header(
                f,
                r1_h,
                vec![
                    Span::styled(format!(" {} ", ICON_FOLDER), Style::default().fg(C_YELLOW).bg(C_BAR_BG)),
                    Span::styled(mid_title, Style::default().fg(mid_head_fg).bg(C_BAR_BG).add_modifier(Modifier::BOLD)),
                ],
                c1w,
            );

            let r2_h = Rect { x: c2_x, y: inner.y, width: c2w, height: 1 };
            let mode_label = match app.vim.mode {
                VimMode::VisualChar => "字符可视",
                VimMode::VisualLine => "行可视",
                _ => "预览",
            };
            draw_col_header(
                f,
                r2_h,
                vec![
                    Span::styled(format!(" {} ", ICON_EYE), Style::default().fg(C_AQUA).bg(C_BAR_BG)),
                    Span::styled(mode_label, Style::default().fg(C_AQUA).bg(C_BAR_BG).add_modifier(Modifier::BOLD)),
                ],
                c2w as usize,
            );

            let left_body = Rect { x: inner.x, y: inner.y + 1, width: c0w as u16, height: inner.height - 1 };
            let (left_idx, left_hl) = app.visible_left();
            let left_items: Vec<(String, bool)> = left_idx.iter().map(|&i| (app.arena.nodes[i].name.clone(), app.arena.nodes[i].is_dir)).collect();
            let mut left_scroll = 0usize;
            draw_list_body(f, left_body, &left_items, left_hl, false, &mut left_scroll);

            let mid_body = Rect { x: c1_x, y: inner.y + 1, width: c1w as u16, height: inner.height - 1 };
            let mid_idx = app.visible_middle();
            let mid_items: Vec<(String, bool)> = mid_idx.iter().map(|&i| (app.arena.nodes[i].name.clone(), app.arena.nodes[i].is_dir)).collect();
            draw_list_body(f, mid_body, &mid_items, Some(app.sel), app.focus == Focus::List, &mut app.mid_scroll);

            let right_body = Rect { x: c2_x, y: inner.y + 1, width: c2w, height: inner.height - 1 };
            draw_preview_body(f, right_body, app);
        }
    } else {
        draw_preview_body(f, inner, app);
    }

    draw_status_bar(f, rows[1], app);
    draw_hint_bar(f, rows[2], app);

    if app.help_open {
        draw_help_overlay(f, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::OutputFormat;
    use crate::model::Arena;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use serde_json::json;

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
        assert_eq!(fit_ellipsis("旧密码 & SVN密码", 10), "旧密码 & …");
        assert_eq!(fit_ellipsis("短", 10), "短        ");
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
        let mut app = App::new(arena, None, OutputFormat::Name, Box::new(|_| Ok(())));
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

    #[test]
    fn beautified_chrome_renders_icons_mode_badges_and_aligned_fields() {
        let arena = Arena::from_json(&json!([
            { "id": "d", "name": "个人邮箱", "children": [
                { "id": "m", "name": "mail 10908", "preview": { "sections": [
                    { "title": "登录凭据", "fields": [
                        { "label": "用户名", "value": "10908" },
                        { "label": "密码", "value": "pw", "secret": true }
                    ] }
                ] } }
            ] }
        ]))
        .unwrap();
        let mut app = App::new(arena, None, OutputFormat::Name, Box::new(|_| Ok(())));
        app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));

        let backend = TestBackend::new(110, 30);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains(ICON_FOLDER), "folder icon should render");
        assert!(text.contains(ICON_FILE), "file icon should render");
        assert!(text.contains("NORMAL"), "mode badge should render");
        assert!(text.contains('\u{e0b0}'), "powerline separator should render");
        assert!(text.contains("▌"), "selection accent bar should render");
        assert!(text.contains(ICON_KEY), "password field icon should render");
        assert!(text.contains("••••••••"));
        assert!(!text.contains("── 登录凭据 ──"), "raw dash header should be styled into section bar");

        // Preview focus switches mode badge to PREVIEW
        app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(buffer_text(&term).contains("PREVIEW"));
    }
}
