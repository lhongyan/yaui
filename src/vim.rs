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
            VimMode::Operator(_) => {
                match key {
                    VimKey::Esc => self.reset_to_normal(),
                    k if self.apply_motion(k, lines, viewport) => {}
                    _ => self.reset_to_normal(),
                }
                VimOutcome::None
            }
            VimMode::VisualChar | VimMode::VisualLine => {
                let is_char = self.mode == VimMode::VisualChar;
                match key {
                    VimKey::Esc | VimKey::Char('q') => {
                        self.reset_to_normal();
                        VimOutcome::None
                    }
                    VimKey::Char('v') if is_char => {
                        self.reset_to_normal();
                        VimOutcome::None
                    }
                    VimKey::Char('V') if !is_char => {
                        self.reset_to_normal();
                        VimOutcome::None
                    }
                    VimKey::Char('y') => {
                        self.reset_to_normal();
                        VimOutcome::None
                    }
                    VimKey::Char('g') if self.pending.is_empty() => {
                        self.pending = "g".to_string();
                        VimOutcome::None
                    }
                    VimKey::Char('g') if self.pending == "g" => {
                        self.line = 0;
                        self.pending.clear();
                        self.count = None;
                        self.clamp_col(lines);
                        self.ensure_visible(viewport);
                        VimOutcome::None
                    }
                    _ => {
                        self.apply_motion(key, lines, viewport);
                        VimOutcome::None
                    }
                }
            }
            VimMode::Normal => {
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
}
