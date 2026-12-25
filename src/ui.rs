use crate::app::{App, Focus};
use crate::input::ThemeName;
use crate::preview::{LineKind, PreviewLine};
use crate::vim::VimMode;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;
use std::collections::HashSet;
use std::time::Duration;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub bar_bg: Color,
    pub code_bg: Color,
    pub toast_bg: Color,
    pub fg: Color,
    pub label_fg: Color,
    pub gray: Color,
    pub border: Color,
    pub yellow: Color,
    pub orange: Color,
    pub green: Color,
    pub blue: Color,
    pub aqua: Color,
    pub purple: Color,
    pub select_bg: Color,
    pub visual_bg: Color,
}

impl Palette {
    pub fn for_theme(theme: ThemeName) -> Self {
        match theme {
            ThemeName::Gruvbox => Palette {
                bg: Color::Rgb(40, 40, 40),
                bar_bg: Color::Rgb(60, 56, 54),
                code_bg: Color::Rgb(50, 48, 47),
                toast_bg: Color::Rgb(60, 56, 54),
                fg: Color::Rgb(235, 219, 178),
                label_fg: Color::Rgb(189, 174, 147),
                gray: Color::Rgb(146, 131, 116),
                border: Color::Rgb(80, 73, 69),
                yellow: Color::Rgb(250, 189, 47),
                orange: Color::Rgb(254, 128, 25),
                green: Color::Rgb(184, 187, 38),
                blue: Color::Rgb(131, 165, 152),
                aqua: Color::Rgb(142, 192, 124),
                purple: Color::Rgb(211, 134, 155),
                select_bg: Color::Rgb(80, 73, 69),
                visual_bg: Color::Rgb(102, 92, 54),
            },
            ThemeName::TokyoNight => Palette {
                bg: Color::Rgb(26, 27, 38),
                bar_bg: Color::Rgb(36, 40, 59),
                code_bg: Color::Rgb(30, 32, 48),
                toast_bg: Color::Rgb(36, 40, 59),
                fg: Color::Rgb(192, 202, 245),
                label_fg: Color::Rgb(169, 177, 214),
                gray: Color::Rgb(86, 95, 137),
                border: Color::Rgb(59, 66, 97),
                yellow: Color::Rgb(224, 175, 104),
                orange: Color::Rgb(255, 158, 100),
                green: Color::Rgb(158, 206, 106),
                blue: Color::Rgb(122, 162, 247),
                aqua: Color::Rgb(125, 207, 255),
                purple: Color::Rgb(187, 154, 247),
                select_bg: Color::Rgb(41, 46, 66),
                visual_bg: Color::Rgb(59, 66, 97),
            },
            ThemeName::OneDark => Palette {
                bg: Color::Rgb(40, 44, 52),
                bar_bg: Color::Rgb(33, 37, 43),
                code_bg: Color::Rgb(33, 37, 43),
                toast_bg: Color::Rgb(44, 49, 58),
                fg: Color::Rgb(171, 178, 191),
                label_fg: Color::Rgb(157, 165, 180),
                gray: Color::Rgb(92, 99, 112),
                border: Color::Rgb(62, 68, 81),
                yellow: Color::Rgb(229, 192, 123),
                orange: Color::Rgb(209, 154, 102),
                green: Color::Rgb(152, 195, 121),
                blue: Color::Rgb(97, 175, 239),
                aqua: Color::Rgb(86, 182, 194),
                purple: Color::Rgb(198, 120, 221),
                select_bg: Color::Rgb(62, 68, 81),
                visual_bg: Color::Rgb(62, 68, 81),
            },
            ThemeName::Catppuccin => Palette {
                bg: Color::Rgb(30, 30, 46),
                bar_bg: Color::Rgb(49, 50, 68),
                code_bg: Color::Rgb(24, 24, 37),
                toast_bg: Color::Rgb(49, 50, 68),
                fg: Color::Rgb(205, 214, 244),
                label_fg: Color::Rgb(186, 194, 222),
                gray: Color::Rgb(127, 132, 156),
                border: Color::Rgb(69, 71, 90),
                yellow: Color::Rgb(249, 226, 175),
                orange: Color::Rgb(250, 179, 135),
                green: Color::Rgb(166, 227, 161),
                blue: Color::Rgb(137, 180, 250),
                aqua: Color::Rgb(148, 226, 213),
                purple: Color::Rgb(203, 166, 247),
                select_bg: Color::Rgb(49, 50, 68),
                visual_bg: Color::Rgb(69, 71, 90),
            },
        }
    }
}

const ICON_FOLDER: &str = "\u{f07b}";
const ICON_FILE: &str = "\u{f15b}";
const ICON_EYE: &str = "\u{f06e}";
const ICON_KEY: &str = "\u{f084}";
const ICON_USER: &str = "\u{f007}";
const ICON_LINK: &str = "\u{f0c1}";
const ICON_NOTE: &str = "\u{f249}";
const ICON_COG: &str = "\u{f013}";
const ICON_SEARCH: &str = "\u{f002}";
const ICON_COPY: &str = "\u{f0c5}";
const ICON_CHECK: &str = "\u{f00c}";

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

fn subseq_positions(query: &str, target: &str) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let q: Vec<char> = query.to_lowercase().chars().collect();
    let t: Vec<(usize, char)> = target
        .chars()
        .enumerate()
        .map(|(i, c)| (i, c.to_lowercase().next().unwrap_or(c)))
        .collect();
    let mut positions = Vec::new();
    let mut qi = 0usize;
    for (idx, lc) in t {
        if qi < q.len() && lc == q[qi] {
            positions.push(idx);
            qi += 1;
        }
    }
    if qi == q.len() { positions } else { Vec::new() }
}

fn label_with_hits(
    name: &str,
    query: &str,
    width: usize,
    base_style: Style,
    hit_style: Style,
) -> Vec<Span<'static>> {
    if width == 0 {
        return Vec::new();
    }
    let hits: HashSet<usize> = if query.is_empty() {
        HashSet::new()
    } else {
        subseq_positions(query, name).into_iter().collect()
    };
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut cur = String::new();
    let mut cur_hit = false;
    let mut used = 0usize;
    let mut started = false;

    let flush = |out: &mut Vec<Span<'static>>, s: &mut String, is_hit: bool| {
        if !s.is_empty() {
            out.push(Span::styled(std::mem::take(s), if is_hit { hit_style } else { base_style }));
        }
    };

    for (i, ch) in name.chars().enumerate() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + cw > width {
            break;
        }
        let is_hit = hits.contains(&i);
        if !started {
            cur_hit = is_hit;
            started = true;
        } else if is_hit != cur_hit {
            flush(&mut out, &mut cur, cur_hit);
            cur_hit = is_hit;
        }
        cur.push(ch);
        used += cw;
    }
    flush(&mut out, &mut cur, cur_hit);
    if used < width {
        out.push(Span::styled(" ".repeat(width - used), base_style));
    }
    out
}

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|s| UnicodeWidthStr::width(s.content.as_ref())).sum()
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

fn draw_scrollbar(f: &mut Frame, x: u16, y: u16, height: usize, total: usize, scroll: usize, pal: &Palette) {
    if height == 0 || total <= height {
        return;
    }
    let thumb_h = ((height * height) / total).max(1);
    let max_scroll = (total - height).max(1);
    let thumb_y = (scroll.min(max_scroll) * (height - thumb_h)) / max_scroll;
    for i in 0..height {
        let is_thumb = i >= thumb_y && i < thumb_y + thumb_h;
        let (ch, color) = if is_thumb { ("█", pal.gray) } else { ("│", pal.border) };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(ch, Style::default().fg(color).bg(pal.bg))))
                .style(Style::default().bg(pal.bg)),
            Rect { x, y: y + i as u16, width: 1, height: 1 },
        );
    }
}

fn draw_col_header(f: &mut Frame, area: Rect, spans: Vec<Span<'static>>, w: usize, pal: &Palette) {
    let mut all = spans;
    let used = spans_width(&all);
    if used < w {
        all.push(Span::styled(" ".repeat(w - used), Style::default().bg(pal.bar_bg)));
    }
    f.render_widget(
        Paragraph::new(Line::from(all)).style(Style::default().bg(pal.bar_bg)),
        area,
    );
}

fn draw_list_body(
    f: &mut Frame,
    area: Rect,
    items: &[(String, bool, usize)],
    hl: Option<usize>,
    is_focused_list: bool,
    query: &str,
    pal: &Palette,
    scroll: &mut usize,
) {
    let full_w = area.width as usize;
    let inner_h = area.height as usize;
    if full_w == 0 || inner_h == 0 {
        return;
    }

    if items.is_empty() {
        let icon = if query.is_empty() { ICON_FOLDER } else { ICON_SEARCH };
        let msg = if query.is_empty() { "空目录".to_string() } else { "没有匹配项 · Esc 清空过滤".to_string() };
        let mid = inner_h / 2;
        let mut lines: Vec<Line<'static>> = Vec::with_capacity(inner_h);
        for r in 0..inner_h {
            let line = if r + 1 == mid {
                let pad = full_w.saturating_sub(UnicodeWidthStr::width(icon)) / 2;
                Line::from(Span::styled(format!("{}{}", " ".repeat(pad), icon), Style::default().fg(pal.gray).bg(pal.bg)))
            } else if r == mid {
                let mw = UnicodeWidthStr::width(msg.as_str());
                let pad = full_w.saturating_sub(mw) / 2;
                Line::from(Span::styled(format!("{}{}", " ".repeat(pad), msg), Style::default().fg(pal.gray).bg(pal.bg)))
            } else {
                Line::from(Span::styled(" ".repeat(full_w), Style::default().bg(pal.bg)))
            };
            lines.push(line);
        }
        f.render_widget(Paragraph::new(lines).style(Style::default().bg(pal.bg)), area);
        return;
    }

    let sb_w = if items.len() > inner_h { 1 } else { 0 };
    let inner_w = full_w - sb_w;
    *scroll = calc_scroll(hl, items.len(), inner_h, *scroll);

    let mut lines: Vec<Line<'static>> = Vec::with_capacity(inner_h);
    for i in 0..inner_h {
        let idx = *scroll + i;
        if idx >= items.len() {
            lines.push(Line::from(Span::styled(" ".repeat(inner_w), Style::default().bg(pal.bg))));
            continue;
        }
        let (name, is_dir, count) = &items[idx];
        let is_selected = Some(idx) == hl;
        let bg = if is_selected { pal.select_bg } else { pal.bg };
        let marker = if is_selected { "▌ " } else { "  " };
        let marker_fg = if is_selected && is_focused_list { pal.orange } else { pal.border };
        let icon = if *is_dir { ICON_FOLDER } else { ICON_FILE };
        let icon_fg = if *is_dir { pal.yellow } else { pal.blue };
        let mut label_style = Style::default().fg(pal.fg).bg(bg);
        let mut hit_style = Style::default().fg(pal.orange).bg(bg).add_modifier(Modifier::BOLD);
        if is_selected && is_focused_list {
            label_style = label_style.fg(pal.yellow).add_modifier(Modifier::BOLD);
            hit_style = Style::default().fg(pal.yellow).bg(bg).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        }

        let badge = if *is_dir { format!(" {} 项 ", count) } else { String::new() };
        let badge_w = UnicodeWidthStr::width(badge.as_str());
        let label_budget = inner_w.saturating_sub(4 + badge_w);
        let mut spans = vec![
            Span::styled(marker, Style::default().fg(marker_fg).bg(bg)),
            Span::styled(format!("{} ", icon), Style::default().fg(icon_fg).bg(bg)),
        ];
        spans.extend(label_with_hits(name, query, label_budget, label_style, hit_style));
        if badge_w > 0 {
            spans.push(Span::styled(badge, Style::default().fg(pal.gray).bg(bg)));
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(pal.bg)),
        Rect { x: area.x, y: area.y, width: inner_w as u16, height: area.height },
    );
    if sb_w == 1 {
        draw_scrollbar(f, area.right() - 1, area.y, inner_h, items.len(), *scroll, pal);
    }
}

fn field_icon(label: &str, value: &str, pal: &Palette) -> (&'static str, Color) {
    if label.contains("密码") || label.contains("密钥") || label.contains("口令") {
        (ICON_KEY, pal.yellow)
    } else if label.contains("用户") || label.contains("账号") || label.contains("账户") {
        (ICON_USER, pal.blue)
    } else if label.contains("网址") || label.contains("链接") || value.starts_with("http") {
        (ICON_LINK, pal.aqua)
    } else if label == "内容" || label.contains("备注") {
        (ICON_NOTE, pal.green)
    } else {
        (ICON_COG, pal.purple)
    }
}

fn preview_line_spans(
    pl: &PreviewLine,
    inner_w: usize,
    bg: Color,
    col_scroll: usize,
    pal: &Palette,
    right_copy_hint: bool,
) -> Vec<Span<'static>> {
    let base_bg = match pl.kind {
        LineKind::CodeLine | LineKind::CodeFence if bg == pal.bg => pal.code_bg,
        _ => bg,
    };
    match pl.kind {
        LineKind::SectionTitle if col_scroll == 0 => {
            let title = pl.display.trim_matches('─').trim();
            let label_budget = inner_w.saturating_sub(4);
            let section_bg = if bg == pal.bg { pal.bar_bg } else { bg };
            vec![
                Span::styled(" ▌ ", Style::default().fg(pal.orange).bg(section_bg)),
                Span::styled(
                    fit_width(title, label_budget),
                    Style::default().fg(pal.yellow).bg(section_bg).add_modifier(Modifier::BOLD),
                ),
            ]
        }
        LineKind::Field if col_scroll == 0 => {
            if let Some((label, value)) = pl.display.split_once('：') {
                let (icon, icon_fg) = field_icon(label, value, pal);
                let label_w = if inner_w >= 36 { 14 } else { 10 };
                let hint = if right_copy_hint {
                    format!("  {} 复制 ", ICON_COPY)
                } else {
                    String::new()
                };
                let hint_w = UnicodeWidthStr::width(hint.as_str());
                let val_budget = inner_w.saturating_sub(3 + label_w + 2 + hint_w);
                let mut out = vec![
                    Span::styled(format!(" {} ", icon), Style::default().fg(icon_fg).bg(base_bg)),
                    Span::styled(fit_ellipsis(label, label_w), Style::default().fg(pal.label_fg).bg(base_bg)),
                    Span::styled("  ", Style::default().bg(base_bg)),
                    Span::styled(fit_width(value, val_budget), Style::default().fg(pal.fg).bg(base_bg)),
                ];
                if hint_w > 0 {
                    out.push(Span::styled(hint, Style::default().fg(pal.green).bg(base_bg)));
                }
                out
            } else {
                vec![Span::styled(
                    fit_width(&pl.display, inner_w),
                    Style::default().fg(pal.fg).bg(base_bg),
                )]
            }
        }
        LineKind::CodeLine if col_scroll == 0 => {
            vec![Span::styled(
                fit_width(&format!("  {}", pl.display), inner_w),
                Style::default().fg(pal.aqua).bg(base_bg),
            )]
        }
        LineKind::CodeFence => {
            vec![Span::styled(
                fit_width(&pl.display.chars().skip(col_scroll).collect::<String>(), inner_w),
                Style::default().fg(pal.blue).bg(base_bg),
            )]
        }
        _ => {
            let color = match pl.kind {
                LineKind::Heading => pal.green,
                LineKind::ListItem => pal.orange,
                _ => pal.fg,
            };
            let mut st = Style::default().fg(color).bg(base_bg);
            if pl.kind == LineKind::Heading {
                st = st.add_modifier(Modifier::BOLD);
            }
            let sliced: String = pl.display.chars().skip(col_scroll).collect();
            vec![Span::styled(fit_width(&sliced, inner_w), st)]
        }
    }
}

fn draw_preview_body(f: &mut Frame, area: Rect, app: &mut App, pal: &Palette) {
    let full_w = area.width as usize;
    let inner_h = area.height as usize;
    let sb_w = if app.preview_lines.len() > inner_h && inner_h > 0 { 1 } else { 0 };
    let inner_w = full_w.saturating_sub(sb_w);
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
            lines.push(Line::from(Span::styled(" ".repeat(inner_w), Style::default().bg(pal.bg))));
            continue;
        }
        let pl = &app.preview_lines[ri];
        let bg = if in_visual && ri >= vis_start && ri <= vis_end {
            pal.visual_bg
        } else if ri == app.vim.line && focused {
            pal.select_bg
        } else {
            pal.bg
        };
        let copy_hint = ri == app.vim.line && focused && pl.kind == LineKind::Field;
        lines.push(Line::from(preview_line_spans(pl, inner_w, bg, app.vim.col_scroll, pal, copy_hint)));
    }
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(pal.bg)),
        Rect { x: area.x, y: area.y, width: inner_w as u16, height: area.height },
    );
    if sb_w == 1 {
        draw_scrollbar(f, area.right() - 1, area.y, inner_h, app.preview_lines.len(), start, pal);
    }
}

fn draw_status_bar(f: &mut Frame, area: Rect, app: &App, pal: &Palette) {
    let w = area.width as usize;
    if w == 0 {
        return;
    }
    let (mode_text, badge_bg) = if app.help_open {
        (" HELP ", pal.blue)
    } else if app.filter_input.is_some() {
        (" FILTER ", pal.green)
    } else if app.vim.mode == VimMode::Search {
        (" SEARCH ", pal.purple)
    } else if matches!(app.vim.mode, VimMode::VisualChar | VimMode::VisualLine) {
        (" VISUAL ", pal.orange)
    } else if matches!(app.vim.mode, VimMode::Operator(_)) {
        (" OP-Y ", pal.orange)
    } else if app.focus == Focus::Preview {
        (" PREVIEW ", pal.blue)
    } else {
        (" NORMAL ", pal.yellow)
    };

    let mut spans: Vec<Span<'static>> = vec![
        Span::styled(mode_text, Style::default().fg(pal.bg).bg(badge_bg).add_modifier(Modifier::BOLD)),
        Span::styled("\u{e0b0}", Style::default().fg(badge_bg).bg(pal.bar_bg)),
        Span::styled(format!(" {} {}  ", ICON_FOLDER, app.breadcrumb()), Style::default().fg(pal.fg).bg(pal.bar_bg)),
    ];

    let (msg, msg_fg) = if let Some((m, _)) = &app.status_msg {
        let color = if m.starts_with("已复制") {
            pal.green
        } else if m.starts_with("复制失败") || m.contains("无") {
            pal.orange
        } else {
            pal.yellow
        };
        (m.clone(), color)
    } else {
        let count = app.visible_middle().len();
        (format!("{} 项", count), pal.gray)
    };

    let used = spans_width(&spans);
    let right_budget = w.saturating_sub(used).min(w / 2).max(1);
    let right_trimmed = fit_width(&msg, right_budget);
    let right_w = UnicodeWidthStr::width(right_trimmed.as_str());
    if used + right_w < w {
        spans.push(Span::styled(" ".repeat(w - used - right_w), Style::default().bg(pal.bar_bg)));
    }
    spans.push(Span::styled(right_trimmed, Style::default().fg(msg_fg).bg(pal.bar_bg).add_modifier(Modifier::BOLD)));

    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(pal.bar_bg)),
        area,
    );
}

fn push_keycap(spans: &mut Vec<Span<'static>>, key: &str, desc: &str, color: Color, pal: &Palette, max_w: usize) -> bool {
    let seg_w = UnicodeWidthStr::width(key) + 2;
    let desc_w = UnicodeWidthStr::width(desc);
    let need = seg_w + 1 + desc_w + 2;
    if spans_width(spans) + need > max_w {
        return false;
    }
    spans.push(Span::styled(
        format!(" {} ", key),
        Style::default().fg(pal.bg).bg(color).add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::styled(format!(" {}", desc), Style::default().fg(pal.fg).bg(pal.bg)));
    spans.push(Span::styled("  ", Style::default().bg(pal.bg)));
    true
}

fn draw_hint_bar(f: &mut Frame, area: Rect, app: &App, pal: &Palette) {
    let w = area.width as usize;
    if w == 0 {
        return;
    }
    let mut spans: Vec<Span<'static>> = vec![Span::styled(" ", Style::default().bg(pal.bg))];

    if let Some(inp) = &app.filter_input {
        let prompt = format!("  {} 过滤: {}  ", ICON_SEARCH, inp);
        let pw = UnicodeWidthStr::width(prompt.as_str());
        let hint: &[(&str, &str, Color)] = &[
            ("Enter", "应用过滤", pal.green),
            ("Esc", "清空取消", pal.orange),
            ("Backspace", "删字符", pal.blue),
        ];
        let mut body: Vec<Span<'static>> = Vec::new();
        for (k, d, c) in hint {
            if !push_keycap(&mut body, k, d, *c, pal, w.saturating_sub(pw + 1)) {
                break;
            }
        }
        let mut all = vec![Span::styled(prompt, Style::default().fg(pal.green).bg(pal.bg).add_modifier(Modifier::BOLD))];
        all.extend(body);
        let used = spans_width(&all);
        if used < w {
            all.push(Span::styled(" ".repeat(w - used), Style::default().bg(pal.bg)));
        }
        f.render_widget(Paragraph::new(Line::from(all)).style(Style::default().bg(pal.bg)), area);
        return;
    }

    if app.vim.mode == VimMode::Search {
        let prompt = format!("  /{}  ", app.vim.search_input);
        let pw = UnicodeWidthStr::width(prompt.as_str());
        let mut all = vec![Span::styled(prompt, Style::default().fg(pal.purple).bg(pal.bg).add_modifier(Modifier::BOLD))];
        let rest = [("Enter", "跳到匹配", pal.purple), ("Esc", "取消搜索", pal.orange), ("Backspace", "删除", pal.blue)];
        let mut body: Vec<Span<'static>> = Vec::new();
        for (k, d, c) in rest {
            if !push_keycap(&mut body, k, d, c, pal, w.saturating_sub(pw + 1)) {
                break;
            }
        }
        all.extend(body);
        let used = spans_width(&all);
        if used < w {
            all.push(Span::styled(" ".repeat(w - used), Style::default().bg(pal.bg)));
        }
        f.render_widget(Paragraph::new(Line::from(all)).style(Style::default().bg(pal.bg)), area);
        return;
    }

    let keys: &[(&str, &str, Color)] = if app.focus == Focus::Preview {
        &[
            ("j/k", "移动", pal.blue),
            ("y", "复制…", pal.yellow),
            ("v", "可视", pal.orange),
            ("/", "搜索", pal.purple),
            (".", "明文", pal.green),
            ("Esc", "回列表", pal.blue),
        ]
    } else {
        &[
            ("Enter", "选中", pal.yellow),
            ("l", "进入/预览", pal.blue),
            ("h", "上级", pal.blue),
            ("f", "过滤", pal.green),
            (".", "明文", pal.green),
            ("Ctrl+p", "预览", pal.purple),
            ("~", "帮助", pal.orange),
        ]
    };
    for &(k, d, c) in keys {
        if !push_keycap(&mut spans, k, d, c, pal, w) {
            break;
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)).style(Style::default().bg(pal.bg)), area);
}

fn which_key_candidates(app: &App) -> Option<(String, Vec<(String, String)>)> {
    if app.help_open || app.filter_input.is_some() || app.vim.mode == VimMode::Search {
        return None;
    }
    let items: Vec<(&str, &str)> = vec![
        ("yy", "复制行(字段复制真值)"),
        ("yj", "当前+下一行"),
        ("yk", "当前+上一行"),
        ("yG", "到文末"),
        ("ygg", "到文首"),
        ("yip", "段落(不含空行)"),
        ("yap", "段落(含空行)"),
        ("yic", "代码块(去围栏)"),
        ("yac", "代码块(含围栏)"),
        ("yis", "小节(去标题)"),
        ("yas", "小节(含标题)"),
        ("yil", "当前列表项"),
        ("yal", "列表子树"),
        ("yiw", "单词"),
        ("yaw", "单词(含空格)"),
        ("y}", "到下段边界"),
        ("y{", "到上段边界"),
        ("ygy", "复制全部预览"),
    ];
    if app.focus == Focus::Preview && app.vim.mode == crate::vim::VimMode::Operator('y') {
        let typed = format!("y{}", app.vim.pending);
        let filtered: Vec<(String, String)> = items
            .into_iter()
            .filter(|(k, _)| k.starts_with(&typed))
            .map(|(k, d)| (k.to_string(), d.to_string()))
            .collect();
        if filtered.is_empty() {
            return None;
        }
        return Some((format!("  复制按键提示 · 已输入 {} · Esc 取消 ", typed), filtered));
    }
    if app.focus == Focus::Preview && app.vim.mode == VimMode::Normal && app.vim.pending == "g" {
        return Some((
            "  g 前缀 · Esc 取消 ".to_string(),
            vec![("gg".to_string(), "跳到首行".to_string()), ("gy".to_string(), "复制全部预览".to_string())],
        ));
    }
    None
}

fn draw_which_key_overlay(f: &mut Frame, area: Rect, bottom_y: u16, app: &App, pal: &Palette) {
    let Some((title, items)) = which_key_candidates(app) else {
        return;
    };
    let cols_n: usize = if area.width >= 84 { 3 } else if area.width >= 50 { 2 } else { 1 };
    let item_rows = (items.len() + cols_n - 1) / cols_n;
    let body_rows = item_rows.min(6).max(1);
    let ph = (body_rows + 2) as u16;
    let y = bottom_y.saturating_sub(ph).max(area.y);
    let height = bottom_y.saturating_sub(y).min(ph).max(3);
    let popup = Rect { x: area.x, y, width: area.width, height };

    f.render_widget(Clear, popup);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal.blue).bg(pal.bg))
        .style(Style::default().bg(pal.bg))
        .title(Line::from(Span::styled(title, Style::default().fg(pal.yellow).bg(pal.bg).add_modifier(Modifier::BOLD))));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let w = inner.width as usize;
    let cell_w = w / cols_n;
    let h = inner.height as usize;
    let mut lines: Vec<Line<'static>> = Vec::with_capacity(h);
    for r in 0..h {
        let mut spans: Vec<Span<'static>> = Vec::new();
        for c in 0..cols_n {
            let idx = r * cols_n + c;
            let cw = if c + 1 == cols_n { w.saturating_sub(spans_width(&spans)) } else { cell_w };
            if idx >= items.len() {
                spans.push(Span::styled(" ".repeat(cw), Style::default().bg(pal.bg)));
                continue;
            }
            let (k, d) = &items[idx];
            let key_part = fit_width(&format!(" {} ", k), 8);
            spans.push(Span::styled(key_part, Style::default().fg(pal.yellow).bg(pal.bg).add_modifier(Modifier::BOLD)));
            let desc_budget = cw.saturating_sub(8);
            spans.push(Span::styled(fit_width(d, desc_budget), Style::default().fg(pal.fg).bg(pal.bg)));
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(pal.bg)), inner);
}

fn draw_toast_overlay(f: &mut Frame, area: Rect, status_y: u16, app: &App, pal: &Palette) {
    if app.help_open {
        return;
    }
    let Some((msg, since)) = &app.status_msg else { return };
    if since.elapsed() >= Duration::from_secs(3) {
        return;
    }
    let ok = msg.starts_with("已复制");
    if !ok && !msg.starts_with("复制失败") {
        return;
    }
    let border_fg = if ok { pal.green } else { pal.orange };
    let tw = (UnicodeWidthStr::width(msg.as_str()) + 7).min(area.width.saturating_sub(4) as usize).max(12) as u16;
    if tw >= area.width || status_y < 4 {
        return;
    }
    let rect = Rect { x: area.right().saturating_sub(tw + 2), y: status_y - 4, width: tw, height: 3 };
    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_fg).bg(pal.toast_bg))
        .style(Style::default().bg(pal.toast_bg));
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    let text = fit_ellipsis(msg, inner.width.saturating_sub(4) as usize);
    let iw = inner.width as usize;
    let content_w = UnicodeWidthStr::width(text.as_str()) + 3;
    let pad = iw.saturating_sub(content_w) / 2;
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" ".repeat(pad), Style::default().bg(pal.toast_bg)),
            Span::styled(format!("{} ", if ok { ICON_CHECK } else { "!" }), Style::default().fg(border_fg).bg(pal.toast_bg).add_modifier(Modifier::BOLD)),
            Span::styled(text, Style::default().fg(pal.fg).bg(pal.toast_bg)),
        ])).style(Style::default().bg(pal.toast_bg)),
        inner,
    );
}

fn draw_help_overlay(f: &mut Frame, area: Rect, pal: &Palette) {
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
        .border_style(Style::default().fg(pal.yellow).bg(pal.bg))
        .style(Style::default().bg(pal.bg))
        .title(Line::from(Span::styled(
            " 帮助 · 快捷键（Esc / q / ~ 关闭） ",
            Style::default().fg(pal.yellow).bg(pal.bg).add_modifier(Modifier::BOLD),
        )));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let rows_help: &[(&str, &str, bool)] = &[
        ("浏览导航", "", true),
        ("j/k  h / l", "上下移动 / 上级目录、进入目录或聚焦预览", false),
        ("Enter / o", "选中当前项并输出到 stdout（退出码 0）", false),
        ("f  /  gg / G", "过滤当前栏（高亮命中字符）/ 首尾跳转", false),
        ("Ctrl+p  F", "切换预览焦点 / 全屏预览", false),
        ("预览 · vim 模式", "", true),
        ("j/k h/l 0 $", "移动光标（支持 3j、12G 计数，0 行首 $ 行尾）", false),
        ("/  n / N", "页内搜索 / 下一个 / 上一个匹配（环绕）", false),
        ("y 前缀", "按 y 自动弹出复制按键提示面板（which-key 风）", false),
        ("yy", "复制当前行：字段行复制纯值（掩码下也复制真密码）", false),
        ("v / V   y", "字符或行可视选择，按 y 复制选区", false),
        ("gy  .", "复制全文 / 切换密码明文显示", false),
        ("Esc / q", "预览焦点下 Esc 回列表；q 退出程序", false),
    ];
    let w = inner.width as usize;
    let h = inner.height as usize;
    let lines: Vec<Line<'static>> = (0..h)
        .map(|i| {
            if i == 0 {
                return Line::from(Span::styled(" ".repeat(w), Style::default().bg(pal.bg)));
            }
            let Some(&(key, desc, is_group)) = rows_help.get(i - 1) else {
                return Line::from(Span::styled(" ".repeat(w), Style::default().bg(pal.bg)));
            };
            if is_group {
                Line::from(vec![
                    Span::styled(" ▌ ", Style::default().fg(pal.orange).bg(pal.bg)),
                    Span::styled(fit_width(key, w.saturating_sub(3)), Style::default().fg(pal.yellow).bg(pal.bg).add_modifier(Modifier::BOLD)),
                ])
            } else {
                Line::from(vec![
                    Span::styled(fit_width(&format!(" {}", key), 24), Style::default().fg(pal.blue).bg(pal.bg)),
                    Span::styled(fit_width(desc, w.saturating_sub(24)), Style::default().fg(pal.fg).bg(pal.bg)),
                ])
            }
        })
        .collect();
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(pal.bg)), inner);
}

fn draw_vertical_separator(f: &mut Frame, x: u16, area: Rect, pal: &Palette) {
    let lines: Vec<Line<'static>> = (0..area.height)
        .map(|_| Line::from(Span::styled("│", Style::default().fg(pal.border).bg(pal.bg))))
        .collect();
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(pal.bg)),
        Rect { x, y: area.y, width: 1, height: area.height },
    );
}

pub fn render(f: &mut Frame, app: &mut App) {
    let pal = Palette::for_theme(app.theme);
    let area = f.area();
    app.term_size = (area.width, area.height);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    f.render_widget(Paragraph::new("").style(Style::default().bg(pal.bg)), area);

    let outer_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal.border).bg(pal.bg))
        .style(Style::default().bg(pal.bg));
    let inner = outer_block.inner(rows[0]);
    f.render_widget(outer_block, rows[0]);

    if inner.width >= 40 && inner.height >= 3 {
        if app.full_preview {
            draw_col_header(
                f,
                Rect { x: inner.x, y: inner.y, width: inner.width, height: 1 },
                vec![
                    Span::styled(format!(" {} ", ICON_EYE), Style::default().fg(pal.aqua).bg(pal.bar_bg)),
                    Span::styled("全屏预览", Style::default().fg(pal.yellow).bg(pal.bar_bg).add_modifier(Modifier::BOLD)),
                ],
                inner.width as usize,
                &pal,
            );
            draw_preview_body(f, Rect { y: inner.y + 1, height: inner.height - 1, ..inner }, app, &pal);
        } else {
            let w = inner.width as usize;
            let c0w = w * 23 / 100;
            let c1w = w * 35 / 100;
            let sep1_x = inner.x + c0w as u16;
            let c1_x = sep1_x + 1;
            let sep2_x = c1_x + c1w as u16;
            let c2_x = sep2_x + 1;
            let c2w = (inner.x + inner.width).saturating_sub(c2_x);

            draw_vertical_separator(f, sep1_x, inner, &pal);
            draw_vertical_separator(f, sep2_x, inner, &pal);

            draw_col_header(
                f,
                Rect { x: inner.x, y: inner.y, width: c0w as u16, height: 1 },
                vec![
                    Span::styled(format!(" {} ", ICON_FOLDER), Style::default().fg(pal.gray).bg(pal.bar_bg)),
                    Span::styled("上级目录", Style::default().fg(pal.gray).bg(pal.bar_bg)),
                ],
                c0w,
                &pal,
            );

            let mid_title = app.current_dir.map(|d| app.arena.nodes[d].name.clone()).unwrap_or_else(|| "Root".to_string());
            let mid_head_fg = if app.focus == Focus::List { pal.yellow } else { pal.fg };
            draw_col_header(
                f,
                Rect { x: c1_x, y: inner.y, width: c1w as u16, height: 1 },
                vec![
                    Span::styled(format!(" {} ", ICON_FOLDER), Style::default().fg(pal.yellow).bg(pal.bar_bg)),
                    Span::styled(mid_title, Style::default().fg(mid_head_fg).bg(pal.bar_bg).add_modifier(Modifier::BOLD)),
                ],
                c1w,
                &pal,
            );

            let mode_label = match app.vim.mode {
                VimMode::VisualChar => "字符可视",
                VimMode::VisualLine => "行可视",
                crate::vim::VimMode::Operator('y') => "选择复制范围",
                _ => "预览",
            };
            draw_col_header(
                f,
                Rect { x: c2_x, y: inner.y, width: c2w, height: 1 },
                vec![
                    Span::styled(format!(" {} ", ICON_EYE), Style::default().fg(pal.aqua).bg(pal.bar_bg)),
                    Span::styled(mode_label, Style::default().fg(pal.aqua).bg(pal.bar_bg).add_modifier(Modifier::BOLD)),
                ],
                c2w as usize,
                &pal,
            );

            let body_h = inner.height - 1;
            let left_body = Rect { x: inner.x, y: inner.y + 1, width: c0w as u16, height: body_h };
            let (left_idx, left_hl) = app.visible_left();
            let left_items: Vec<(String, bool, usize)> = left_idx
                .iter()
                .map(|&i| {
                    let n = &app.arena.nodes[i];
                    (n.name.clone(), n.is_dir, n.children.len())
                })
                .collect();
            let mut left_scroll = 0usize;
            draw_list_body(f, left_body, &left_items, left_hl, false, "", &pal, &mut left_scroll);

            let mid_body = Rect { x: c1_x, y: inner.y + 1, width: c1w as u16, height: body_h };
            let mid_idx = app.visible_middle();
            let mid_items: Vec<(String, bool, usize)> = mid_idx
                .iter()
                .map(|&i| {
                    let n = &app.arena.nodes[i];
                    (n.name.clone(), n.is_dir, n.children.len())
                })
                .collect();
            let eff_query = app.filter_input.as_deref().unwrap_or(&app.filter_query);
            draw_list_body(f, mid_body, &mid_items, Some(app.sel), app.focus == Focus::List, eff_query, &pal, &mut app.mid_scroll);

            let right_body = Rect { x: c2_x, y: inner.y + 1, width: c2w, height: body_h };
            draw_preview_body(f, right_body, app, &pal);
        }
    } else {
        draw_preview_body(f, inner, app, &pal);
    }

    draw_status_bar(f, rows[1], app, &pal);
    draw_hint_bar(f, rows[2], app, &pal);
    draw_toast_overlay(f, area, rows[1].y, app, &pal);
    draw_which_key_overlay(f, area, rows[1].y, app, &pal);
    if app.help_open {
        draw_help_overlay(f, area, &pal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{OutputFormat, ThemeName};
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

    fn key(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }

    #[test]
    fn fit_width_handles_cjk_and_truncation() {
        assert_eq!(fit_width("abc", 5), "abc  ");
        let s = fit_width("汉得邮箱", 7);
        assert_eq!(s, "汉得邮 ");
        assert_eq!(fit_width("x", 0), "");
        assert_eq!(fit_ellipsis("旧密码 & SVN密码", 10), "旧密码 & …");
        assert_eq!(fit_ellipsis("短", 10), "短        ");
        assert_eq!(subseq_positions("109", "10-10908"), vec![0, 1, 5]);
        assert!(subseq_positions("xyz", "abc").is_empty());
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
        app.handle_key(key('l'));

        let backend = TestBackend::new(100, 30);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("邮箱目录"));
        assert!(text.contains("登录凭据"));
        assert!(text.contains("••••••••"));
        assert!(!text.contains("real-pw-xyz"), "secret must not be rendered by default");

        app.handle_key(key('.'));
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(buffer_text(&term).contains("real-pw-xyz"));

        app.handle_key(key('F'));
        term.draw(|f| render(f, &mut app)).unwrap();
        app.handle_key(key('~'));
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
        app.handle_key(key('l'));

        let backend = TestBackend::new(110, 30);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains(ICON_FOLDER));
        assert!(text.contains(ICON_FILE));
        assert!(text.contains("NORMAL"));
        assert!(text.contains('\u{e0b0}'));
        assert!(text.contains("▌"));
        assert!(text.contains(ICON_KEY));
        assert!(text.contains("••••••••"));
        assert!(text.contains("1 项"), "directory child count badge should render");
        assert!(!text.contains("── 登录凭据 ──"));

        app.handle_key(key('l'));
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(buffer_text(&term).contains("PREVIEW"));
    }

    #[test]
    fn which_key_toast_highlight_and_theme_switch() {
        let arena = Arena::from_json(&json!([
            { "id": "d1", "name": "alpha-mail", "children": [] },
            { "id": "d2", "name": "beta-notes", "children": [] },
            { "id": "leaf", "name": "mail", "preview": { "sections": [{ "title": "凭据", "fields": [
                { "label": "密码", "value": "s3cr3t", "secret": true }
            ] }] } }
        ]))
        .unwrap();
        // Filter highlight: query "am" matches alpha-mail (a,m positions)
        let mut app = App::new(arena, None, OutputFormat::Name, Box::new(|_| Ok(())));
        app.handle_key(key('f'));
        app.handle_key(key('a'));
        app.handle_key(key('m'));
        let backend = TestBackend::new(120, 34);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        let text = buffer_text(&term);
        assert!(text.contains("FILTER"));
        assert!(text.contains("alpha-mail"));
        assert_eq!(app.visible_middle().len(), 1);
        assert!(text.contains("1 项"));

        // Close filter via Esc, select password item then focus preview and open which-key
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        app.sel = 2;
        app.handle_key(key('l')); // focus preview on leaf mail
        app.handle_key(key('y'));
        assert_eq!(app.vim.mode, VimMode::Operator('y'));
        term.draw(|f| render(f, &mut app)).unwrap();
        let wk = buffer_text(&term);
        assert!(wk.contains("yip") && wk.contains("yiw") && wk.contains("复制按键提示"));

        // Narrow with 'i' -> shows yip/yiw/yic etc, not yk
        app.handle_key(key('i'));
        term.draw(|f| render(f, &mut app)).unwrap();
        let wk2 = buffer_text(&term);
        assert!(wk2.contains("yip") && !wk2.contains("yk"));

        // Cancel operator then yy on password -> toast without secret text
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        app.vim.line = 4; // card: 0 title,1 blank,2 sec,3 password row? single field -> line 3
        let lines = app.preview_lines.clone();
        app.vim.line = lines.iter().position(|l| l.kind == LineKind::Field).unwrap_or(0);
        app.handle_key(key('y'));
        app.handle_key(key('y'));
        term.draw(|f| render(f, &mut app)).unwrap();
        let toast_txt = buffer_text(&term);
        assert!(toast_txt.contains("已复制"));
        assert!(toast_txt.contains(ICON_CHECK));
        assert!(!toast_txt.contains("s3cr3t"));

        // Palette changes actual style colors on TestBackend
        app.theme = ThemeName::TokyoNight;
        term.draw(|f| render(f, &mut app)).unwrap();
        let bg_cell = term.backend().buffer().cell((1, 1)).unwrap();
        assert_eq!(bg_cell.bg, Palette::for_theme(ThemeName::TokyoNight).bar_bg);
    }

    #[test]
    fn empty_state_and_scrollbar_render() {
        let arena = Arena::from_json(&json!([
            { "name": "empty-dir", "children": [] },
            { "name": "many", "children": (0..80).map(|i| serde_json::json!({"name": format!("item{}", i)})).collect::<Vec<_>>() }
        ]))
        .unwrap();
        let mut app = App::new(arena, None, OutputFormat::Name, Box::new(|_| Ok(())));
        let backend = TestBackend::new(90, 20);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|f| render(f, &mut app)).unwrap();
        // Enter empty dir -> shows 空目录 empty state
        app.handle_key(key('l'));
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(buffer_text(&term).contains("空目录"));
        // Go back and select many -> list body shows scrollbar thumb block
        app.handle_key(key('h'));
        app.handle_key(key('j'));
        app.handle_key(key('l'));
        term.draw(|f| render(f, &mut app)).unwrap();
        assert!(buffer_text(&term).contains('█'));
    }
}
