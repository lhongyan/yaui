use crate::preview::PreviewLine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimKey {
    Char(char),
    Ctrl(char),
    Esc,
    Enter,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Normal,
    Operator(char),
    VisualChar,
    VisualLine,
    Search,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VimOutcome {
    None,
    ExitPreview,
    Quit,
    ToggleSecret,
    Message(String),
    Yank { text: String, label: String },
}

#[derive(Debug, Clone)]
pub struct VimState {
    pub line: usize,
    pub col: usize,
    pub mode: VimMode,
    pub anchor: (usize, usize),
    pub pending: String,
    pub count: Option<usize>,
    pub search_input: String,
    pub last_search: String,
    pub search_origin: (usize, usize),
    pub scroll: usize,
    pub col_scroll: usize,
}

impl Default for VimState {
    fn default() -> Self {
        Self::new()
    }
}

impl VimState {
    pub fn new() -> Self {
        VimState {
            line: 0,
            col: 0,
            mode: VimMode::Normal,
            anchor: (0, 0),
            pending: String::new(),
            count: None,
            search_input: String::new(),
            last_search: String::new(),
            search_origin: (0, 0),
            scroll: 0,
            col_scroll: 0,
        }
    }

    pub fn line_char_count(lines: &[PreviewLine], line: usize) -> usize {
        lines.get(line).map(|l| l.display.chars().count()).unwrap_or(0)
    }

    pub fn clamp_col(&mut self, lines: &[PreviewLine]) {
        let max_col = Self::line_char_count(lines, self.line).saturating_sub(1);
        if self.col > max_col {
            self.col = max_col;
        }
    }

    pub fn ensure_visible(&mut self, viewport: (usize, usize)) {
        let h = viewport.1.max(1);
        if self.line < self.scroll {
            self.scroll = self.line;
        } else if self.line >= self.scroll + h {
            self.scroll = self.line + 1 - h;
        }
        let w = viewport.0.saturating_sub(4).max(1);
        if self.col < self.col_scroll {
            self.col_scroll = self.col;
        } else if self.col >= self.col_scroll + w {
            self.col_scroll = self.col + 1 - w;
        }
    }

    pub fn take_count(&mut self) -> usize {
        self.count.take().unwrap_or(1).max(1)
    }

    pub fn move_lines_by(&mut self, delta: isize, lines: &[PreviewLine], viewport: (usize, usize)) {
        if lines.is_empty() {
            self.line = 0;
            self.col = 0;
            self.scroll = 0;
            return;
        }
        let last = lines.len() - 1;
        let next = (self.line as isize + delta).clamp(0, last as isize) as usize;
        self.line = next;
        self.clamp_col(lines);
        self.ensure_visible(viewport);
    }

    pub(crate) fn apply_motion(&mut self, key: VimKey, lines: &[PreviewLine], viewport: (usize, usize)) -> bool {
        if lines.is_empty() {
            return false;
        }
        let last = lines.len() - 1;
        let count = match self.count {
            Some(c) if c > 0 => c,
            _ => 1,
        };
        match key {
            VimKey::Char('j') | VimKey::Down => {
                self.move_lines_by(count as isize, lines, viewport);
            }
            VimKey::Char('k') | VimKey::Up => {
                self.move_lines_by(-(count as isize), lines, viewport);
            }
            VimKey::Char('h') | VimKey::Left => {
                self.col = self.col.saturating_sub(count);
                self.ensure_visible(viewport);
            }
            VimKey::Char('l') | VimKey::Right => {
                self.col += count;
                self.clamp_col(lines);
                self.ensure_visible(viewport);
            }
            VimKey::Char('0') => {
                self.col = 0;
                self.ensure_visible(viewport);
            }
            VimKey::Char('^') => {
                self.col = lines[self.line]
                    .display
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .count();
                self.clamp_col(lines);
                self.ensure_visible(viewport);
            }
            VimKey::Char('$') => {
                self.col = Self::line_char_count(lines, self.line).saturating_sub(1);
                self.ensure_visible(viewport);
            }
            VimKey::Char('G') | VimKey::End => {
                self.line = match self.count {
                    Some(n) => n.saturating_sub(1).min(last),
                    None => last,
                };
                self.clamp_col(lines);
                self.ensure_visible(viewport);
            }
            VimKey::Home => {
                self.line = 0;
                self.clamp_col(lines);
                self.ensure_visible(viewport);
            }
            VimKey::PageDown => {
                self.move_lines_by(count as isize * viewport.1.max(1) as isize, lines, viewport);
            }
            VimKey::PageUp => {
                self.move_lines_by(-(count as isize * viewport.1.max(1) as isize), lines, viewport);
            }
            _ => return false,
        }
        self.pending.clear();
        self.count = None;
        true
    }

    fn char_index_of_match(display: &str, byte_idx: usize) -> usize {
        display[..byte_idx].chars().count()
    }

    fn find_match_on_line(&self, lines: &[PreviewLine], row: usize, min_col: usize, query: &str) -> Option<usize> {
        let disp = &lines.get(row)?.display;
        let mut search_from_byte = 0usize;
        while search_from_byte <= disp.len() {
            let rel = disp[search_from_byte..].find(query)?;
            let byte_idx = search_from_byte + rel;
            let cidx = Self::char_index_of_match(disp, byte_idx);
            if cidx >= min_col {
                return Some(cidx);
            }
            let next_char_len = disp[byte_idx..].chars().next()?.len_utf8();
            search_from_byte = byte_idx + next_char_len;
        }
        None
    }

    fn search_direction(&mut self, lines: &[PreviewLine], forward: bool, include_current: bool, viewport: (usize, usize)) -> VimOutcome {
        if lines.is_empty() || self.last_search.is_empty() {
            return VimOutcome::Message("无匹配".to_string());
        }
        let n = lines.len();
        let start_line = self.line.min(n - 1);
        for step in 0..=n {
            let row = if forward {
                (start_line + step) % n
            } else if step == 0 {
                start_line
            } else {
                (start_line + n - step) % n
            };
            let found = if forward {
                let min_col = if step == 0 {
                    if include_current { self.col } else { self.col + 1 }
                } else {
                    0
                };
                self.find_match_on_line(lines, row, min_col, &self.last_search)
            } else {
                let limit = if step == 0 { self.col } else { usize::MAX };
                let disp = &lines[row].display;
                let mut best: Option<usize> = None;
                let mut off = 0usize;
                while off <= disp.len() {
                    match disp[off..].find(&self.last_search) {
                        Some(rel) => {
                            let b = off + rel;
                            let c = Self::char_index_of_match(disp, b);
                            if c < limit {
                                best = Some(c);
                            }
                            let len = disp[b..].chars().next().map(|ch| ch.len_utf8()).unwrap_or(1);
                            off = b + len.max(1);
                        }
                        None => break,
                    }
                }
                best
            };
            if let Some(c) = found {
                self.line = row;
                self.col = c;
                self.ensure_visible(viewport);
                return VimOutcome::None;
            }
        }
        VimOutcome::Message("无匹配".to_string())
    }

    fn reset_to_normal(&mut self) {
        self.mode = VimMode::Normal;
        self.pending.clear();
        self.count = None;
    }

    fn is_word_char(c: char) -> bool {
        !c.is_whitespace() && !"！？，。；：、“”‘’（）《》【】!?,;:\"'()[]{}<>".contains(c)
    }

    fn finish_yank(&mut self, text: String, label: &str, cursor_line: usize) -> VimOutcome {
        self.reset_to_normal();
        self.line = cursor_line;
        self.pending.clear();
        self.count = None;
        VimOutcome::Yank { text, label: label.to_string() }
    }

    fn yank_range(&mut self, lines: &[PreviewLine], s: usize, e_incl: usize, label: &str) -> VimOutcome {
        let text = if s > e_incl || s >= lines.len() {
            String::new()
        } else {
            let e = e_incl.min(lines.len() - 1);
            lines[s..=e].iter().map(|l| l.display.as_str()).collect::<Vec<_>>().join("\n")
        };
        let target_line = s.min(lines.len().saturating_sub(1));
        self.finish_yank(text, label, target_line)
    }

    fn para_range(&self, lines: &[PreviewLine], line: usize, inner: bool) -> (usize, usize) {
        use crate::preview::LineKind;
        let is_same_run = |l: &PreviewLine| {
            if lines[line].kind == LineKind::Blank {
                l.kind == LineKind::Blank
            } else if lines[line].kind == LineKind::SectionTitle {
                l.kind == LineKind::SectionTitle
            } else {
                l.kind != LineKind::Blank && l.kind != LineKind::SectionTitle
            }
        };
        let mut s = line;
        let mut e = line;
        while s > 0 && is_same_run(&lines[s - 1]) {
            s -= 1;
        }
        while e + 1 < lines.len() && is_same_run(&lines[e + 1]) {
            e += 1;
        }
        if !inner && e + 1 < lines.len() && lines[e + 1].kind == LineKind::Blank {
            e += 1;
        }
        (s, e)
    }

    fn code_block_at(&self, lines: &[PreviewLine], line: usize) -> Option<(usize, Option<usize>)> {
        use crate::preview::LineKind;
        let fences: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.kind == LineKind::CodeFence).map(|(i, _)| i).collect();
        let mut blocks = Vec::new();
        let mut idx = 0;
        while idx < fences.len() {
            if idx + 1 < fences.len() {
                blocks.push((fences[idx], Some(fences[idx + 1])));
                idx += 2;
            } else {
                blocks.push((fences[idx], None));
                idx += 1;
            }
        }
        blocks
            .into_iter()
            .filter(|&(open, close)| {
                let end_incl = close.unwrap_or(lines.len().saturating_sub(1));
                line >= open && line <= end_incl
            })
            .min_by_key(|&(open, close)| close.unwrap_or(lines.len()).saturating_sub(open))
    }

    fn section_bounds(&self, lines: &[PreviewLine]) -> Option<(usize, usize)> {
        use crate::preview::LineKind;
        let s = (0..=self.line.min(lines.len() - 1)).rev().find(|&i| lines[i].kind == LineKind::SectionTitle)?;
        let next = ((s + 1)..lines.len()).find(|&i| lines[i].kind == LineKind::SectionTitle).unwrap_or(lines.len());
        Some((s, next))
    }

    fn yy_value(&self, lines: &[PreviewLine]) -> (String, String) {
        let l = &lines[self.line];
        match &l.raw_value {
            Some(v) => {
                let label = l.display.split('：').next().unwrap_or("字段").to_string();
                (v.clone(), if label.is_empty() { "字段".to_string() } else { label })
            }
            None => (l.display.clone(), "当前行".to_string()),
        }
    }

    fn yank_all(&mut self, lines: &[PreviewLine], viewport: (usize, usize)) -> VimOutcome {
        let text = lines.iter().map(|l| l.display.as_str()).collect::<Vec<_>>().join("\n");
        let line_no = self.line;
        let out = self.finish_yank(text, "全文", line_no);
        self.clamp_col(lines);
        self.ensure_visible(viewport);
        out
    }

    fn handle_operator(&mut self, key: VimKey, lines: &[PreviewLine], viewport: (usize, usize)) -> VimOutcome {
        use crate::preview::LineKind;
        if key == VimKey::Esc {
            self.reset_to_normal();
            return VimOutcome::None;
        }
        if let VimKey::Char(c) = key {
            if c.is_ascii_digit() && (c != '0' || self.count.is_some()) {
                let d = c.to_digit(10).unwrap() as usize;
                self.count = Some((self.count.unwrap_or(0) * 10 + d).min(10000));
                return VimOutcome::None;
            }
        }
        if self.mode != VimMode::Operator('y') {
            self.reset_to_normal();
            return VimOutcome::None;
        }
        let ch = match key {
            VimKey::Char(c) => c,
            _ => {
                self.reset_to_normal();
                return VimOutcome::None;
            }
        };
        self.pending.push(ch);
        let suffix = self.pending.clone();

        if suffix == "g" || suffix == "i" || suffix == "a" {
            return VimOutcome::None;
        }

        let last = lines.len() - 1;
        let n = self.take_count();
        self.pending.clear();

        match suffix.as_str() {
            "y" => {
                let (text, label) = self.yy_value(lines);
                self.finish_yank(text, &label, self.line)
            }
            "j" => self.yank_range(lines, self.line, (self.line + n).min(last), "多行"),
            "k" => self.yank_range(lines, self.line.saturating_sub(n), self.line, "多行"),
            "G" => self.yank_range(lines, self.line, last, "多行"),
            "gg" => self.yank_range(lines, 0, self.line, "多行"),
            "gy" => self.yank_all(lines, viewport),
            "}" => {
                let mut e = (self.line + 1..lines.len()).find(|&i| lines[i].kind == LineKind::Blank).map(|i| i.saturating_sub(1)).unwrap_or(last);
                if e < self.line { e = self.line; }
                self.yank_range(lines, self.line, e, "段落运动")
            }
            "{" => {
                let s = (0..self.line).rev().find(|&i| lines[i].kind == LineKind::Blank).map(|i| i + 1).unwrap_or(0);
                self.yank_range(lines, s, self.line, "段落运动")
            }
            "ip" => {
                let (s, e) = self.para_range(lines, self.line, true);
                self.yank_range(lines, s, e, "段落")
            }
            "ap" => {
                let (s, e) = self.para_range(lines, self.line, false);
                self.yank_range(lines, s, e, "段落")
            }
            "ic" | "ac" => {
                let inner = suffix == "ic";
                match self.code_block_at(lines, self.line) {
                    Some((open, close_opt)) => {
                        let full_last = close_opt.unwrap_or_else(|| lines.len() - 1);
                        let inner_last = close_opt.map(|c| c.saturating_sub(1)).unwrap_or(full_last);
                        if inner {
                            if inner_last <= open {
                                self.finish_yank(String::new(), "代码块", self.line)
                            } else {
                                let mut e = inner_last;
                                while e > open + 1 && lines[e].kind == LineKind::Blank {
                                    e -= 1;
                                }
                                if lines[e].kind == LineKind::Blank {
                                    self.finish_yank(String::new(), "代码块", self.line)
                                } else {
                                    self.yank_range(lines, open + 1, e, "代码块")
                                }
                            }
                        } else {
                            self.yank_range(lines, open, full_last, "代码块")
                        }
                    }
                    _ => {
                        let (s, e) = self.para_range(lines, self.line, inner);
                        self.yank_range(lines, s, e, "段落")
                    }
                }
            }
            "is" | "as" => {
                let inner = suffix == "is";
                match self.section_bounds(lines) {
                    Some((s, next)) => {
                        if inner {
                            let mut e = next;
                            while e > s + 1 && lines[e - 1].kind == LineKind::Blank {
                                e -= 1;
                            }
                            if e <= s + 1 {
                                self.finish_yank(String::new(), "小节", self.line)
                            } else {
                                self.yank_range(lines, s + 1, e - 1, "小节")
                            }
                        } else {
                            self.yank_range(lines, s, next - 1, "小节")
                        }
                    }
                    None => {
                        let (s, e) = self.para_range(lines, self.line, inner);
                        self.yank_range(lines, s, e, "段落")
                    }
                }
            }
            "il" | "al" => {
                if lines[self.line].kind != LineKind::ListItem {
                    let (text, label) = self.yy_value(lines);
                    return self.finish_yank(text, &label, self.line);
                }
                let cur_indent = lines[self.line].display.chars().take_while(|c| *c == ' ').count();
                let mut e = self.line;
                if suffix == "al" {
                    while e + 1 < lines.len() {
                        let nxt = &lines[e + 1];
                        let indent = nxt.display.chars().take_while(|c| *c == ' ').count();
                        if nxt.kind == LineKind::Blank || nxt.kind == LineKind::Heading || nxt.kind == LineKind::SectionTitle {
                            break;
                        }
                        if indent <= cur_indent {
                            break;
                        }
                        e += 1;
                    }
                }
                self.yank_range(lines, self.line, e, "列表项")
            }
            "iw" | "aw" => {
                let inner = suffix == "iw";
                let chars: Vec<char> = lines[self.line].display.chars().collect();
                if chars.is_empty() {
                    return self.finish_yank(String::new(), "单词", self.line);
                }
                let c0 = self.col.min(chars.len() - 1);
                let (s, mut e) = if chars[c0].is_whitespace() {
                    let mut s = c0;
                    let mut e = c0 + 1;
                    while s > 0 && chars[s - 1].is_whitespace() { s -= 1; }
                    while e < chars.len() && chars[e].is_whitespace() { e += 1; }
                    (s, e)
                } else if Self::is_word_char(chars[c0]) {
                    let mut s = c0;
                    let mut e = c0 + 1;
                    while s > 0 && Self::is_word_char(chars[s - 1]) { s -= 1; }
                    while e < chars.len() && Self::is_word_char(chars[e]) { e += 1; }
                    (s, e)
                } else {
                    (c0, c0 + 1)
                };
                if !inner {
                    while e < chars.len() && chars[e].is_whitespace() { e += 1; }
                }
                let text: String = chars[s..e].iter().collect();
                let line_no = self.line;
                let out = self.finish_yank(text, "单词", line_no);
                self.col = s;
                self.clamp_col(lines);
                self.ensure_visible(viewport);
                out
            }
            _ => {
                self.reset_to_normal();
                VimOutcome::None
            }
        }
    }

    fn char_span_text(lines: &[PreviewLine], a: (usize, usize), b: (usize, usize)) -> String {
        if a.0 == b.0 {
            let chars: Vec<char> = lines[a.0].display.chars().collect();
            let lo = a.1.min(chars.len());
            let hi = (b.1 + 1).min(chars.len());
            if lo >= hi { String::new() } else { chars[lo..hi].iter().collect() }
        } else {
            let mut parts = Vec::new();
            let top_chars: Vec<char> = lines[a.0].display.chars().collect();
            let lo = a.1.min(top_chars.len());
            parts.push(top_chars[lo..].iter().collect::<String>());
            for row in (a.0 + 1)..b.0 {
                parts.push(lines[row].display.clone());
            }
            let bot_chars: Vec<char> = lines[b.0].display.chars().collect();
            let hi = (b.1 + 1).min(bot_chars.len());
            parts.push(bot_chars[..hi].iter().collect::<String>());
            parts.join("\n")
        }
    }

    pub fn handle_key(&mut self, key: VimKey, lines: &[PreviewLine], viewport: (usize, usize)) -> VimOutcome {
        if self.mode == VimMode::Search {
            match key {
                VimKey::Char(c) => {
                    self.search_input.push(c);
                    return VimOutcome::None;
                }
                VimKey::Backspace => {
                    self.search_input.pop();
                    return VimOutcome::None;
                }
                VimKey::Esc => {
                    self.mode = VimMode::Normal;
                    self.line = self.search_origin.0.min(lines.len().saturating_sub(1));
                    self.col = self.search_origin.1;
                    self.clamp_col(lines);
                    self.ensure_visible(viewport);
                    return VimOutcome::None;
                }
                VimKey::Enter => {
                    self.last_search = self.search_input.clone();
                    self.mode = VimMode::Normal;
                    return self.search_direction(lines, true, true, viewport);
                }
                _ => return VimOutcome::None,
            }
        }

        if lines.is_empty() {
            self.line = 0;
            self.col = 0;
            self.scroll = 0;
            self.col_scroll = 0;
            return match (self.mode, key) {
                (_, VimKey::Esc) => {
                    self.reset_to_normal();
                    VimOutcome::ExitPreview
                }
                (VimMode::Normal, VimKey::Char('q')) => VimOutcome::Quit,
                _ => {
                    self.reset_to_normal();
                    VimOutcome::None
                }
            };
        }

        self.line = self.line.min(lines.len() - 1);
        match self.mode {
            VimMode::Search => unreachable!(),
            VimMode::Operator(_) => self.handle_operator(key, lines, viewport),
            VimMode::VisualChar | VimMode::VisualLine => {
                if let VimKey::Char(c) = key {
                    if c.is_ascii_digit() && (c != '0' || self.count.is_some()) {
                        let d = c.to_digit(10).unwrap() as usize;
                        self.count = Some((self.count.unwrap_or(0) * 10 + d).min(10000));
                        return VimOutcome::None;
                    }
                }
                let is_char_mode = self.mode == VimMode::VisualChar;
                match key {
                    VimKey::Esc | VimKey::Char('q') => {
                        self.reset_to_normal();
                        VimOutcome::None
                    }
                    VimKey::Char('v') if is_char_mode => {
                        self.reset_to_normal();
                        VimOutcome::None
                    }
                    VimKey::Char('V') if !is_char_mode => {
                        self.reset_to_normal();
                        VimOutcome::None
                    }
                    VimKey::Char('g') if self.pending.is_empty() => {
                        self.pending = "g".to_string();
                        VimOutcome::None
                    }
                    VimKey::Char('g') if self.pending == "g" => {
                        self.pending.clear();
                        self.count = None;
                        self.line = 0;
                        self.clamp_col(lines);
                        self.ensure_visible(viewport);
                        VimOutcome::None
                    }
                    VimKey::Char('y') => {
                        let (al, ac) = self.anchor;
                        let (cl, cc) = (self.line, self.col);
                        let text;
                        let (sl, sc);
                        if !is_char_mode {
                            let s = al.min(cl);
                            let e = al.max(cl);
                            text = format!("{}\n", lines[s..=e].iter().map(|l| l.display.as_str()).collect::<Vec<_>>().join("\n"));
                            sl = s;
                            sc = 0;
                        } else if (al, ac) <= (cl, cc) {
                            text = Self::char_span_text(lines, (al, ac), (cl, cc));
                            sl = al;
                            sc = ac;
                        } else {
                            text = Self::char_span_text(lines, (cl, cc), (al, ac));
                            sl = cl;
                            sc = cc;
                        }
                        self.reset_to_normal();
                        self.line = sl.min(lines.len() - 1);
                        self.col = sc;
                        self.clamp_col(lines);
                        self.ensure_visible(viewport);
                        VimOutcome::Yank { text, label: "选区".to_string() }
                    }
                    _ => {
                        self.apply_motion(key, lines, viewport);
                        VimOutcome::None
                    }
                }
            }
            VimMode::Normal => {
                if self.pending == "g" && key == VimKey::Char('y') {
                    return self.yank_all(lines, viewport);
                }
                if self.pending == "g" && key != VimKey::Char('g') {
                    self.pending.clear();
                }
                match key {
                    VimKey::Char('0') if self.count.is_some() => {
                        let c = self.count.unwrap_or(0);
                        self.count = Some((c * 10).min(10000));
                        return VimOutcome::None;
                    }
                    VimKey::Char(c) if c.is_ascii_digit() && c != '0' => {
                        let digit = c.to_digit(10).unwrap() as usize;
                        let cur = self.count.unwrap_or(0);
                        self.count = Some((cur * 10 + digit).min(10000));
                        self.pending.clear();
                        return VimOutcome::None;
                    }
                    _ => {}
                }
                match key {
                    VimKey::Esc => VimOutcome::ExitPreview,
                    VimKey::Char('q') => VimOutcome::Quit,
                    VimKey::Char('.') => {
                        self.count = None;
                        self.pending.clear();
                        VimOutcome::ToggleSecret
                    }
                    VimKey::Char('g') if self.pending != "g" => {
                        self.pending = "g".to_string();
                        VimOutcome::None
                    }
                    VimKey::Char('g') if self.pending == "g" => {
                        self.line = 0;
                        self.clamp_col(lines);
                        self.ensure_visible(viewport);
                        self.pending.clear();
                        self.count = None;
                        VimOutcome::None
                    }
                    VimKey::Char('/') => {
                        self.mode = VimMode::Search;
                        self.search_input.clear();
                        self.search_origin = (self.line, self.col);
                        self.count = None;
                        self.pending.clear();
                        VimOutcome::None
                    }
                    VimKey::Char('n') => {
                        if self.last_search.is_empty() {
                            VimOutcome::None
                        } else {
                            self.search_direction(lines, true, false, viewport)
                        }
                    }
                    VimKey::Char('N') => {
                        if self.last_search.is_empty() {
                            VimOutcome::None
                        } else {
                            self.search_direction(lines, false, false, viewport)
                        }
                    }
                    VimKey::Char('y') => {
                        self.mode = VimMode::Operator('y');
                        self.pending.clear();
                        VimOutcome::None
                    }
                    VimKey::Char('v') => {
                        self.mode = VimMode::VisualChar;
                        self.anchor = (self.line, self.col);
                        self.count = None;
                        self.pending.clear();
                        VimOutcome::None
                    }
                    VimKey::Char('V') => {
                        self.mode = VimMode::VisualLine;
                        self.anchor = (self.line, self.col);
                        self.count = None;
                        self.pending.clear();
                        VimOutcome::None
                    }
                    VimKey::Ctrl('d') => {
                        let step = (viewport.1 / 2).max(1) as isize * self.take_count() as isize;
                        self.pending.clear();
                        self.move_lines_by(step, lines, viewport);
                        VimOutcome::None
                    }
                    VimKey::Ctrl('u') => {
                        let step = (viewport.1 / 2).max(1) as isize * self.take_count() as isize;
                        self.pending.clear();
                        self.move_lines_by(-step, lines, viewport);
                        VimOutcome::None
                    }
                    VimKey::Ctrl('f') => {
                        let step = viewport.1.max(1) as isize * self.take_count() as isize;
                        self.pending.clear();
                        self.move_lines_by(step, lines, viewport);
                        VimOutcome::None
                    }
                    VimKey::Ctrl('b') => {
                        let step = viewport.1.max(1) as isize * self.take_count() as isize;
                        self.pending.clear();
                        self.move_lines_by(-step, lines, viewport);
                        VimOutcome::None
                    }
                    VimKey::Char('J') => {
                        let step = 5 * self.take_count() as isize;
                        self.pending.clear();
                        self.move_lines_by(step, lines, viewport);
                        VimOutcome::None
                    }
                    VimKey::Char('K') => {
                        let step = -(5 * self.take_count() as isize);
                        self.pending.clear();
                        self.move_lines_by(step, lines, viewport);
                        VimOutcome::None
                    }
                    VimKey::Char('h') if self.col == 0 => {
                        self.count = None;
                        VimOutcome::ExitPreview
                    }
                    _ => {
                        self.apply_motion(key, lines, viewport);
                        VimOutcome::None
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::LineKind;

    fn lines_of(v: &[&str]) -> Vec<PreviewLine> {
        v.iter().map(|s| PreviewLine { display: s.to_string(), raw_value: None, kind: LineKind::Text }).collect()
    }

    fn press(s: &mut VimState, key: VimKey, lines: &[PreviewLine]) -> VimOutcome {
        s.handle_key(key, lines, (40, 10))
    }

    #[test]
    fn normal_movement_counts_and_utf8_col() {
        let ls = lines_of(&["汉得邮箱 10908", "abc", "x"]);
        let mut s = VimState::new();
        press(&mut s, VimKey::Char('3'), &ls);
        press(&mut s, VimKey::Char('l'), &ls);
        assert_eq!(s.col, 3); // 3 chars right on 汉得邮箱
        press(&mut s, VimKey::Char('l'), &ls);
        assert_eq!(s.col, 4);
        press(&mut s, VimKey::Char('$'), &ls);
        assert_eq!(s.col, "汉得邮箱 10908".chars().count() - 1);
        press(&mut s, VimKey::Char('0'), &ls);
        assert_eq!(s.col, 0);
        press(&mut s, VimKey::Char('G'), &ls);
        assert_eq!(s.line, 2);
        press(&mut s, VimKey::Char('g'), &ls);
        press(&mut s, VimKey::Char('g'), &ls);
        assert_eq!(s.line, 0);
        press(&mut s, VimKey::Char('5'), &ls);
        press(&mut s, VimKey::Char('j'), &ls);
        assert_eq!(s.line, 2); // clamped to last line
    }

    #[test]
    fn half_and_full_page_scroll_and_visibility() {
        let ls = lines_of(&["l0", "l1", "l2", "l3", "l4", "l5", "l6", "l7", "l8", "l9", "l10", "l11", "l12", "l13", "l14", "l15", "l16", "l17", "l18", "l19"]);
        let mut s = VimState::new();
        press(&mut s, VimKey::Ctrl('d'), &ls); // height 10 -> +5
        assert_eq!(s.line, 5);
        press(&mut s, VimKey::Ctrl('f'), &ls); // +10 -> 15
        assert_eq!(s.line, 15);
        assert!(s.line >= s.scroll && s.line < s.scroll + 10);
        press(&mut s, VimKey::Ctrl('b'), &ls);
        assert_eq!(s.line, 5);
        press(&mut s, VimKey::Char('J'), &ls);
        assert_eq!(s.line, 10);
    }

    #[test]
    fn search_and_repeat_wrap_and_esc_restores() {
        let ls = lines_of(&["apple", "banana", "apple pie", "Cherry", "APPLE"]);
        let mut s = VimState::new();
        press(&mut s, VimKey::Char('/'), &ls);
        for c in "apple".chars() {
            press(&mut s, VimKey::Char(c), &ls);
        }
        press(&mut s, VimKey::Enter, &ls);
        assert_eq!(s.line, 0); // case-sensitive match skips APPLE
        press(&mut s, VimKey::Char('n'), &ls);
        assert_eq!(s.line, 2);
        press(&mut s, VimKey::Char('n'), &ls); // wraps? line 4 is APPLE case mismatch -> wraps to 0
        assert_eq!(s.line, 0);
        press(&mut s, VimKey::Char('N'), &ls); // back to 2
        assert_eq!(s.line, 2);

        let origin = (s.line, s.col);
        press(&mut s, VimKey::Char('/'), &ls);
        press(&mut s, VimKey::Char('z'), &ls);
        press(&mut s, VimKey::Esc, &ls);
        assert_eq!(s.mode, VimMode::Normal);
        assert_eq!((s.line, s.col), origin);

        // no match anywhere -> stays and Message
        press(&mut s, VimKey::Char('/'), &ls);
        for c in "zzz".chars() {
            press(&mut s, VimKey::Char(c), &ls);
        }
        let out = press(&mut s, VimKey::Enter, &ls);
        assert_eq!(out, VimOutcome::Message("无匹配".to_string()));
        assert_eq!((s.line, s.col), origin);
    }

    #[test]
    fn search_wraps_to_earlier_match_on_same_start_row() {
        let ls = lines_of(&["foo x foo", "zzz"]);
        let mut s = VimState::new();
        s.last_search = "foo".to_string();

        // n from after the last match on row 0 wraps to (0, 0)
        s.line = 0;
        s.col = 8;
        assert_eq!(press(&mut s, VimKey::Char('n'), &ls), VimOutcome::None);
        assert_eq!((s.line, s.col), (0, 0));

        // N from before the first match on row 0 wraps to (0, 6)
        assert_eq!(press(&mut s, VimKey::Char('N'), &ls), VimOutcome::None);
        assert_eq!((s.line, s.col), (0, 6));

        // single-line n forward to second match then wrap back to col 0
        let single = lines_of(&["apple x apple"]);
        s.line = 0;
        s.col = 0;
        s.last_search = "apple".to_string();
        press(&mut s, VimKey::Char('n'), &single);
        assert_eq!((s.line, s.col), (0, 8));
        press(&mut s, VimKey::Char('n'), &single);
        assert_eq!((s.line, s.col), (0, 0));

        // / Enter from past the last match start on single line wraps back to col 0
        s.line = 0;
        s.col = 12;
        press(&mut s, VimKey::Char('/'), &single);
        for c in "apple".chars() {
            press(&mut s, VimKey::Char(c), &single);
        }
        assert_eq!(press(&mut s, VimKey::Enter, &single), VimOutcome::None);
        assert_eq!((s.line, s.col), (0, 0));

        // genuinely missing query still reports 无匹配 and keeps cursor
        press(&mut s, VimKey::Char('/'), &single);
        for c in "missing".chars() {
            press(&mut s, VimKey::Char(c), &single);
        }
        assert_eq!(
            press(&mut s, VimKey::Enter, &single),
            VimOutcome::Message("无匹配".to_string())
        );
        assert_eq!((s.line, s.col), (0, 0));
    }

    #[test]
    fn preview_exit_and_mode_switches() {
        let ls = lines_of(&["ab", "cd"]);
        let mut s = VimState::new();
        assert_eq!(press(&mut s, VimKey::Esc, &ls), VimOutcome::ExitPreview);
        assert_eq!(press(&mut s, VimKey::Char('q'), &ls), VimOutcome::Quit);
        assert_eq!(press(&mut s, VimKey::Char('.'), &ls), VimOutcome::ToggleSecret);
        press(&mut s, VimKey::Char('v'), &ls);
        assert_eq!(s.mode, VimMode::VisualChar);
        press(&mut s, VimKey::Char('l'), &ls);
        assert_eq!(s.col, 1);
        press(&mut s, VimKey::Esc, &ls);
        assert_eq!(s.mode, VimMode::Normal);
        press(&mut s, VimKey::Char('y'), &ls);
        assert_eq!(s.mode, VimMode::Operator('y'));
        press(&mut s, VimKey::Esc, &ls);
        assert_eq!(s.mode, VimMode::Normal);
    }

    fn pl(s: &str, kind: LineKind, raw: Option<&str>) -> PreviewLine {
        PreviewLine { display: s.to_string(), raw_value: raw.map(|x| x.to_string()), kind }
    }

    fn press_seq(s: &mut VimState, keys: &str, ls: &[PreviewLine]) -> VimOutcome {
        let mut out = VimOutcome::None;
        for c in keys.chars() {
            out = s.handle_key(VimKey::Char(c), ls, (40, 10));
        }
        out
    }

    #[test]
    fn yy_copies_secret_raw_value_on_masked_field() {
        let ls = vec![
            pl("── 凭据 ──", LineKind::SectionTitle, None),
            pl("密码：••••••••", LineKind::Field, Some("real-pw-中文")),
            pl("用户名：10908", LineKind::Field, Some("10908")),
            pl("普通行", LineKind::Text, None),
        ];
        let mut s = VimState::new();
        s.line = 1;
        let out = press_seq(&mut s, "yy", &ls);
        assert_eq!(out, VimOutcome::Yank { text: "real-pw-中文".into(), label: "密码".into() });
        assert_eq!(s.mode, VimMode::Normal);

        s.line = 3;
        let out = press_seq(&mut s, "yy", &ls);
        assert_eq!(out, VimOutcome::Yank { text: "普通行".into(), label: "当前行".into() });
    }

    #[test]
    fn yank_line_paragraph_and_section_operators() {
        let ls = vec![
            pl("── S1 ──", LineKind::SectionTitle, None), // 0
            pl("a", LineKind::Field, Some("raw-a")),      // 1
            pl("b", LineKind::Field, Some("raw-b")),      // 2
            pl("", LineKind::Blank, None),                // 3
            pl("── S2 ──", LineKind::SectionTitle, None), // 4
            pl("```", LineKind::CodeFence, None),         // 5
            pl("code1", LineKind::CodeLine, None),        // 6
            pl("code2", LineKind::CodeLine, None),        // 7
            pl("```", LineKind::CodeFence, None),         // 8
        ];
        let mut s = VimState::new();
        s.line = 0;
        assert_eq!(press_seq(&mut s, "yj", &ls), VimOutcome::Yank { text: "── S1 ──\na".into(), label: "多行".into() });
        s.line = 2;
        assert_eq!(press_seq(&mut s, "yk", &ls), VimOutcome::Yank { text: "a\nb".into(), label: "多行".into() });

        s.line = 1;
        assert_eq!(press_seq(&mut s, "yip", &ls), VimOutcome::Yank { text: "a\nb".into(), label: "段落".into() });
        s.line = 1;
        assert_eq!(press_seq(&mut s, "yap", &ls), VimOutcome::Yank { text: "a\nb\n".into(), label: "段落".into() });

        s.line = 2;
        assert_eq!(press_seq(&mut s, "yis", &ls), VimOutcome::Yank { text: "a\nb".into(), label: "小节".into() });
        s.line = 1;
        assert_eq!(press_seq(&mut s, "yas", &ls), VimOutcome::Yank { text: "── S1 ──\na\nb\n".into(), label: "小节".into() });

        s.line = 6;
        assert_eq!(press_seq(&mut s, "yic", &ls), VimOutcome::Yank { text: "code1\ncode2".into(), label: "代码块".into() });
        s.line = 6;
        assert_eq!(press_seq(&mut s, "yac", &ls), VimOutcome::Yank { text: "```\ncode1\ncode2\n```".into(), label: "代码块".into() });
        // outside code block fallback to paragraph
        s.line = 1;
        assert_eq!(press_seq(&mut s, "yic", &ls), VimOutcome::Yank { text: "a\nb".into(), label: "段落".into() });

        s.line = 8;
        assert_eq!(press_seq(&mut s, "2k", &ls), VimOutcome::None);
        assert_eq!(s.line, 6);
    }

    #[test]
    fn yank_list_and_word_and_visual_modes() {
        let ls = vec![
            pl("- item1", LineKind::ListItem, None),      // 0
            pl("  cont", LineKind::Text, None),           // 1 (2 leading spaces > 0)
            pl("  - sub", LineKind::ListItem, None),      // 2 (2 > 0)
            pl("- item2", LineKind::ListItem, None),      // 3
            pl("hello 世界", LineKind::Text, None),       // 4
        ];
        let mut s = VimState::new();
        assert_eq!(press_seq(&mut s, "yal", &ls), VimOutcome::Yank { text: "- item1\n  cont\n  - sub".into(), label: "列表项".into() });
        s.line = 0;
        assert_eq!(press_seq(&mut s, "yil", &ls), VimOutcome::Yank { text: "- item1".into(), label: "列表项".into() });

        s.line = 4;
        s.col = 0;
        assert_eq!(press_seq(&mut s, "yiw", &ls), VimOutcome::Yank { text: "hello".into(), label: "单词".into() });
        s.line = 4;
        s.col = 0;
        assert_eq!(press_seq(&mut s, "yaw", &ls), VimOutcome::Yank { text: "hello ".into(), label: "单词".into() });
        // cursor on 世 (index 6 in chars: h0 e1 l2 l3 o4 space5 世6 界7)
        s.col = 6;
        assert_eq!(press_seq(&mut s, "yiw", &ls), VimOutcome::Yank { text: "世界".into(), label: "单词".into() });

        // Visual char selection on ASCII line
        let ls2 = lines_of(&["abcdef"]);
        let mut v = VimState::new();
        press_seq(&mut v, "v", &ls2);
        press_seq(&mut v, "ll", &ls2); // col 2
        let out = press_seq(&mut v, "y", &ls2);
        assert_eq!(out, VimOutcome::Yank { text: "abc".into(), label: "选区".into() });
        assert_eq!(v.mode, VimMode::Normal);

        // Visual line selection with trailing newline
        let ls3 = lines_of(&["r1", "r2", "r3"]);
        let mut vl = VimState::new();
        press_seq(&mut vl, "V", &ls3);
        press_seq(&mut vl, "j", &ls3);
        let out = press_seq(&mut vl, "y", &ls3);
        assert_eq!(out, VimOutcome::Yank { text: "r1\nr2\n".into(), label: "选区".into() });

        // Visual q cancels without yank or quitting
        let mut vc = VimState::new();
        press_seq(&mut vc, "v", &ls3);
        let out = press_seq(&mut vc, "q", &ls3);
        assert_eq!(out, VimOutcome::None);
        assert_eq!(vc.mode, VimMode::Normal);
    }

    #[test]
    fn gy_yanks_all_lines_in_both_sequences() {
        let ls = lines_of(&["r1", "r2", "r3"]);
        let expected = VimOutcome::Yank { text: "r1\nr2\nr3".into(), label: "全文".into() };

        let mut s = VimState::new();
        s.line = 1;
        assert_eq!(press_seq(&mut s, "g", &ls), VimOutcome::None);
        assert_eq!(press_seq(&mut s, "y", &ls), expected);
        assert_eq!(s.mode, VimMode::Normal);
        assert_eq!(s.line, 1);

        let mut s2 = VimState::new();
        s2.line = 2;
        assert_eq!(press_seq(&mut s2, "y", &ls), VimOutcome::None);
        assert_eq!(s2.mode, VimMode::Operator('y'));
        assert_eq!(press_seq(&mut s2, "g", &ls), VimOutcome::None);
        assert_eq!(press_seq(&mut s2, "y", &ls), expected);
        assert_eq!(s2.mode, VimMode::Normal);
        assert_eq!(s2.line, 2);
    }
}
