use crate::input::{format_output, OutputFormat, ThemeName};
use crate::model::Arena;
use crate::preview::{
    build_own_preview, classify_text_lines, default_json_preview, preview_cmd_input_json, LineKind,
    PreviewLine, PreviewRunner,
};
use crate::vim::{VimKey, VimMode, VimOutcome, VimState};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    List,
    Preview,
}

pub struct App {
    pub arena: Arena,
    pub current_dir: Option<usize>,
    pub sel: usize,
    pub mid_scroll: usize,
    pub filter_query: String,
    pub filter_input: Option<String>,
    pub focus: Focus,
    pub show_secrets: bool,
    pub full_preview: bool,
    pub help_open: bool,
    pub preview_lines: Vec<PreviewLine>,
    pub vim: VimState,
    pub status_msg: Option<(String, Instant)>,
    pub should_quit: bool,
    pub term_size: (u16, u16),
    pub preview_viewport: (usize, usize),
    pub theme: ThemeName,
    pub multi: bool,
    pub selected_nodes: Vec<usize>,
    pub find_all: bool,
    pub find_query: String,
    pub stream_done: bool,
    pub stream_count: usize,
    pub no_icons: bool,
    pub preview_loading: bool,
    pub spinner_frame: usize,
    pub preview_screen_scroll: usize,
    pub mid_col_start: u16,
    pub right_col_start: u16,

    output_format: OutputFormat,
    runner: Option<PreviewRunner>,
    runner_seq: u64,
    latest_req: Option<(u64, usize)>,
    external_cache: HashMap<usize, Vec<PreviewLine>>,
    clipboard_fn: Box<dyn Fn(&str) -> Result<(), String> + Send>,
    result: Option<String>,
    full_prev_focus: Focus,
    preview_for_node: Option<usize>,
    g_pending: bool,
    last_click: Option<(u16, u16, Instant)>,
    middle_cache: RefCell<Vec<usize>>,
    middle_cache_key: RefCell<(Option<usize>, String)>,
    middle_cache_valid: Cell<bool>,
    pending_preview_due: Option<Instant>,
    spinner_tick_accum: u8,
    find_cache: RefCell<Vec<usize>>,
    find_cache_valid: Cell<bool>,
    all_indices: Vec<usize>,
    all_leaf_indices: Vec<usize>,
    return_ctx: Option<(Option<usize>, usize)>,
    stream_rx: Option<std::sync::mpsc::Receiver<String>>,
    stream_builder: Option<crate::model::TreeBuilder>,
    stream_error: Option<String>,
}

impl App {
    pub fn new(
        arena: Arena,
        preview_cmd: Option<String>,
        output_format: OutputFormat,
        clipboard_fn: Box<dyn Fn(&str) -> Result<(), String> + Send>,
    ) -> Self {
        let runner = preview_cmd.map(PreviewRunner::new);
        let all_indices: Vec<usize> = (0..arena.nodes.len()).collect();
        let all_leaf_indices: Vec<usize> = (0..arena.nodes.len()).filter(|&i| !arena.nodes[i].is_dir).collect();
        let mut app = App {
            arena,
            current_dir: None,
            sel: 0,
            mid_scroll: 0,
            filter_query: String::new(),
            filter_input: None,
            focus: Focus::List,
            show_secrets: false,
            full_preview: false,
            help_open: false,
            preview_lines: Vec::new(),
            vim: VimState::new(),
            status_msg: None,
            should_quit: false,
            term_size: (100, 30),
            preview_viewport: (38, 20),
            theme: ThemeName::Gruvbox,
            multi: false,
            selected_nodes: Vec::new(),
            find_all: false,
            find_query: String::new(),
            stream_done: true,
            stream_count: 0,
            no_icons: false,
            preview_loading: false,
            spinner_frame: 0,
            preview_screen_scroll: 0,
            mid_col_start: 23,
            right_col_start: 60,
            output_format,
            runner,
            runner_seq: 0,
            latest_req: None,
            external_cache: HashMap::new(),
            clipboard_fn,
            result: None,
            full_prev_focus: Focus::List,
            preview_for_node: None,
            g_pending: false,
            last_click: None,
            middle_cache: RefCell::new(Vec::new()),
            middle_cache_key: RefCell::new((None, String::new())),
            middle_cache_valid: Cell::new(false),
            pending_preview_due: None,
            spinner_tick_accum: 0,
            find_cache: RefCell::new(Vec::new()),
            find_cache_valid: Cell::new(false),
            all_indices,
            all_leaf_indices,
            return_ctx: None,
            stream_rx: None,
            stream_builder: None,
            stream_error: None,
        };
        app.refresh_preview();
        app
    }

    pub fn result_string(&self) -> Option<String> {
        self.result.clone()
    }

    pub fn exit_code(&self) -> u8 {
        if self.result.is_some() { 0 } else { 130 }
    }

    fn ensure_middle_cache(&self) {
        let query = self.filter_input.as_deref().unwrap_or(&self.filter_query);
        let key_ok = self.middle_cache_valid.get()
            && self.middle_cache_key.borrow().0 == self.current_dir
            && self.middle_cache_key.borrow().1.as_str() == query;
        if !key_ok {
            let children = self.arena.children_of(self.current_dir);
            let filtered = self.arena.filter_indices(&children, query);
            *self.middle_cache.borrow_mut() = filtered;
            *self.middle_cache_key.borrow_mut() = (self.current_dir, query.to_string());
            self.middle_cache_valid.set(true);
        }
    }

    fn with_middle<R>(&self, f: impl FnOnce(&[usize]) -> R) -> R {
        self.ensure_middle_cache();
        let b = self.middle_cache.borrow();
        f(&b)
    }

    pub fn middle_count(&self) -> usize {
        if self.find_all {
            self.with_find(|s| s.len())
        } else {
            self.with_middle(|s| s.len())
        }
    }

    pub fn current_list_indices(&self) -> Vec<usize> {
        if self.find_all {
            self.with_find(|s| s.to_vec())
        } else {
            self.visible_middle()
        }
    }

    pub fn visible_middle(&self) -> Vec<usize> {
        self.ensure_middle_cache();
        self.middle_cache.borrow().clone()
    }

    pub fn visible_left(&self) -> (Vec<usize>, Option<usize>) {
        let parent = self.arena.parent_dir(self.current_dir);
        let items = self.arena.children_of(parent);
        let hl = self.current_dir.and_then(|d| items.iter().position(|&i| i == d));
        (items, hl)
    }

    pub fn current_selected(&self) -> Option<usize> {
        if self.find_all {
            self.with_find(|s| s.get(self.sel).copied())
        } else {
            self.with_middle(|s| s.get(self.sel).copied())
        }
    }

    fn with_find<R>(&self, f: impl FnOnce(&[usize]) -> R) -> R {
        if !self.find_cache_valid.get() {
            let filtered = self.arena.filter_indices(&self.all_leaf_indices, &self.find_query);
            *self.find_cache.borrow_mut() = filtered;
            self.find_cache_valid.set(true);
        }
        let b = self.find_cache.borrow();
        f(&b)
    }

    pub fn is_marked(&self, idx: usize) -> bool {
        self.selected_nodes.contains(&idx)
    }

    pub fn marked_count(&self) -> usize {
        self.selected_nodes.len()
    }

    fn toggle_mark_current(&mut self) {
        if let Some(idx) = self.current_selected() {
            if let Some(pos) = self.selected_nodes.iter().position(|&i| i == idx) {
                self.selected_nodes.remove(pos);
            } else {
                self.selected_nodes.push(idx);
            }
        }
    }

    fn finish_selection(&mut self) {
        if self.multi && !self.selected_nodes.is_empty() {
            let lines: Vec<String> = self
                .selected_nodes
                .iter()
                .filter(|&&i| i < self.arena.nodes.len())
                .map(|&i| format_output(&self.arena, i, self.output_format))
                .collect();
            if !lines.is_empty() {
                self.result = Some(lines.join("\n"));
                self.should_quit = true;
            }
            return;
        }
        if let Some(idx) = self.current_selected() {
            self.result = Some(format_output(&self.arena, idx, self.output_format));
            self.should_quit = true;
        } else {
            self.set_status("空目录无可选中项");
        }
    }

    fn enter_find_all(&mut self) {
        self.return_ctx = Some((self.current_dir, self.sel));
        self.find_all = true;
        self.find_query.clear();
        self.find_cache_valid.set(false);
        self.sel = 0;
        self.filter_input = None;
        self.pending_preview_due = None;
        self.refresh_preview();
    }

    fn exit_find_all(&mut self) {
        self.find_all = false;
        self.find_query.clear();
        self.find_cache_valid.set(false);
        if let Some((d, s)) = self.return_ctx.take() {
            self.current_dir = d;
            self.sel = s;
        }
        self.clamp_sel();
        self.refresh_preview();
    }

    fn handle_find_key(&mut self, key: KeyEvent) {
        let count = self.middle_count();
        match key.code {
            KeyCode::Esc => self.exit_find_all(),
            KeyCode::Enter => self.finish_selection(),
            KeyCode::Up => {
                self.sel = self.sel.saturating_sub(1);
                self.pending_preview_due = None;
                self.refresh_preview();
            }
            KeyCode::Down => {
                if count > 0 && self.sel + 1 < count {
                    self.sel += 1;
                }
                self.pending_preview_due = None;
                self.refresh_preview();
            }
            KeyCode::Tab if self.multi => {
                self.toggle_mark_current();
                if count > 0 && self.sel + 1 < count {
                    self.sel += 1;
                }
                self.refresh_preview();
            }
            KeyCode::BackTab if self.multi => {
                self.toggle_mark_current();
                self.sel = self.sel.saturating_sub(1);
                self.refresh_preview();
            }
            KeyCode::Tab | KeyCode::BackTab => {}
            KeyCode::Backspace => {
                self.find_query.pop();
                self.find_cache_valid.set(false);
                self.sel = 0;
                self.pending_preview_due = Some(Instant::now() + Duration::from_millis(25));
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT) => {
                self.find_query.push(c);
                self.find_cache_valid.set(false);
                self.sel = 0;
                self.pending_preview_due = Some(Instant::now() + Duration::from_millis(25));
            }
            KeyCode::Char(c) if key.modifiers.contains(KeyModifiers::CONTROL) => match c.to_ascii_lowercase() {
                'j' | 'n' => {
                    if count > 0 && self.sel + 1 < count {
                        self.sel += 1;
                    }
                    self.pending_preview_due = None;
                    self.refresh_preview();
                }
                'k' | 'p' => {
                    self.sel = self.sel.saturating_sub(1);
                    self.pending_preview_due = None;
                    self.refresh_preview();
                }
                _ => {}
            },
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enable_stream(
        &mut self,
        format: crate::input::InputFormat,
        delimiter: char,
        key_cols_0: Vec<usize>,
        header: bool,
        name_field: Option<String>,
        group_field: Option<String>,
        rx: std::sync::mpsc::Receiver<String>,
    ) {
        self.stream_builder = Some(crate::model::TreeBuilder::new(format, delimiter, key_cols_0, header, name_field, group_field));
        self.stream_rx = Some(rx);
        self.stream_done = false;
        self.stream_count = 0;
        self.stream_error = None;
        self.middle_cache_valid.set(false);
        self.find_cache_valid.set(false);
    }

    pub fn breadcrumb(&self) -> String {
        match self.current_dir {
            None => "/".to_string(),
            Some(d) => format!("/{}", self.arena.nodes[d].path),
        }
    }

    fn clamp_sel(&mut self) {
        let len = self.middle_count();
        if len == 0 {
            self.sel = 0;
        } else if self.sel >= len {
            self.sel = len - 1;
        }
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status_msg = Some((msg.into(), Instant::now()));
    }

    fn refresh_preview(&mut self) {
        self.pending_preview_due = None;
        let target = self.current_selected();
        let node_changed = self.preview_for_node != target;
        self.preview_for_node = target;
        self.preview_loading = false;

        if let Some(idx) = target {
            if let Some(lines) = build_own_preview(&self.arena, idx, self.show_secrets) {
                self.preview_lines = lines;
                if let Some(r) = self.runner.as_mut() {
                    r.cancel_all();
                }
                self.latest_req = None;
            } else if self.runner.is_some() {
                if let Some(cached) = self.external_cache.get(&idx) {
                    self.preview_lines = cached.clone();
                    if let Some(r) = self.runner.as_mut() {
                        r.cancel_all();
                    }
                    self.latest_req = None;
                } else {
                    self.preview_lines = vec![PreviewLine {
                        display: "正在加载预览…".to_string(),
                        raw_value: None,
                        kind: LineKind::Text,
                    }];
                    self.preview_loading = true;
                    if self.latest_req.map(|(_, n)| n) != Some(idx) {
                        self.runner_seq += 1;
                        let seq = self.runner_seq;
                        let json = preview_cmd_input_json(&self.arena, idx);
                        if let Some(r) = self.runner.as_mut() {
                            r.request(seq, json);
                            self.latest_req = Some((seq, idx));
                        }
                    }
                }
            } else {
                self.preview_lines = default_json_preview(&self.arena.nodes[idx].raw);
                if let Some(r) = self.runner.as_mut() {
                    r.cancel_all();
                }
                self.latest_req = None;
            }
        } else {
            self.preview_lines = Vec::new();
            if let Some(r) = self.runner.as_mut() {
                r.cancel_all();
            }
            self.latest_req = None;
        }

        if node_changed {
            self.vim = VimState::new();
            self.preview_screen_scroll = 0;
        }
        self.vim.ensure_visible(self.preview_viewport);
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if self.stream_rx.is_some() {
            let mut batch = Vec::new();
            let mut disconnected = false;
            if let Some(rx) = self.stream_rx.as_ref() {
                loop {
                    match rx.try_recv() {
                        Ok(l) => {
                            batch.push(l);
                            if batch.len() >= 1000 {
                                break;
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            disconnected = true;
                            break;
                        }
                    }
                }
            }
            if !batch.is_empty() {
                if let Some(builder) = self.stream_builder.as_mut() {
                    for line in &batch {
                        if self.stream_error.is_some() {
                            break;
                        }
                        match builder.push_line(&mut self.arena, line) {
                            Ok(()) => self.stream_count += 1,
                            Err(e) => {
                                self.stream_error = Some(e);
                                self.set_status("流式数据格式出错，已停止后续接收");
                                break;
                            }
                        }
                    }
                }
                self.all_indices = (0..self.arena.nodes.len()).collect();
                self.all_leaf_indices = (0..self.arena.nodes.len()).filter(|&i| !self.arena.nodes[i].is_dir).collect();
                self.middle_cache_valid.set(false);
                self.find_cache_valid.set(false);
                self.clamp_sel();
                if self.preview_for_node != self.current_selected() {
                    self.refresh_preview();
                }
                changed = true;
            }
            if disconnected || self.stream_error.is_some() {
                self.stream_rx = None;
                self.stream_done = true;
                if self.preview_for_node != self.current_selected() {
                    self.refresh_preview();
                }
                changed = true;
            }
        }
        if self.preview_loading {
            self.spinner_tick_accum = self.spinner_tick_accum.saturating_add(1);
            if self.spinner_tick_accum >= 4 {
                self.spinner_tick_accum = 0;
                self.spinner_frame = (self.spinner_frame + 1) % 10;
                changed = true;
            }
        }
        let results = match self.runner.as_mut() {
            Some(r) => r.poll(),
            None => Vec::new(),
        };
        for (seq, res) in results {
            if self.latest_req.map(|x| x.0) != Some(seq) {
                continue;
            }
            let idx = self.latest_req.map(|x| x.1).unwrap_or(0);
            let mut lines = match res {
                Ok(text) => classify_text_lines(&text),
                Err(msg) => vec![PreviewLine { display: msg, raw_value: None, kind: LineKind::Text }],
            };
            if lines.is_empty() {
                lines.push(PreviewLine { display: String::new(), raw_value: None, kind: LineKind::Text });
            }
            self.external_cache.insert(idx, lines.clone());
            if self.current_selected() == Some(idx) && build_own_preview(&self.arena, idx, self.show_secrets).is_none() {
                self.preview_lines = lines;
                self.preview_loading = false;
                self.vim.line = self.vim.line.min(self.preview_lines.len().saturating_sub(1));
                self.vim.ensure_visible(self.preview_viewport);
                changed = true;
            }
        }
        if let Some(due) = self.pending_preview_due {
            if Instant::now() >= due {
                self.pending_preview_due = None;
                self.refresh_preview();
                changed = true;
            }
        }
        if let Some((_, since)) = &self.status_msg {
            if since.elapsed() >= Duration::from_secs(3) {
                self.status_msg = None;
                changed = true;
            }
        }
        changed
    }

    pub fn next_poll_timeout(&self) -> Option<Duration> {
        let mut min_wait: Option<Duration> = None;
        let mut consider = |d: Duration| {
            min_wait = Some(match min_wait {
                Some(cur) if cur < d => cur,
                _ => d,
            });
        };
        if self.stream_rx.is_some() {
            consider(Duration::from_millis(30));
        }
        if self.preview_loading {
            consider(Duration::from_millis(20));
        }
        if self.runner.as_ref().map(|r| r.has_active_or_pending()).unwrap_or(false) {
            consider(Duration::from_millis(15));
        }
        let now = Instant::now();
        if let Some(due) = self.pending_preview_due {
            consider(due.saturating_duration_since(now).max(Duration::from_millis(1)));
        }
        if let Some((_, since)) = &self.status_msg {
            consider(Duration::from_secs(3).saturating_sub(since.elapsed()).max(Duration::from_millis(1)));
        }
        min_wait
    }

    fn handle_yank(&mut self, text: String, label: String) {
        if text.is_empty() {
            self.set_status("无可复制内容");
            return;
        }
        let count = text.chars().count();
        match (self.clipboard_fn)(&text) {
            Ok(()) => self.set_status(format!("已复制 [{}]（{} 字符）", label, count)),
            Err(e) => self.set_status(format!("复制失败：{}", e)),
        }
    }

    fn to_vim_key(key: KeyEvent) -> Option<VimKey> {
        match key.code {
            KeyCode::Esc => Some(VimKey::Esc),
            KeyCode::Enter => Some(VimKey::Enter),
            KeyCode::Backspace => Some(VimKey::Backspace),
            KeyCode::Up => Some(VimKey::Up),
            KeyCode::Down => Some(VimKey::Down),
            KeyCode::Left => Some(VimKey::Left),
            KeyCode::Right => Some(VimKey::Right),
            KeyCode::PageUp => Some(VimKey::PageUp),
            KeyCode::PageDown => Some(VimKey::PageDown),
            KeyCode::Home => Some(VimKey::Home),
            KeyCode::End => Some(VimKey::End),
            KeyCode::Char(c) => {
                if key.modifiers.contains(KeyModifiers::CONTROL) {
                    Some(VimKey::Ctrl(c.to_ascii_lowercase()))
                } else if key.modifiers.contains(KeyModifiers::ALT) {
                    None
                } else {
                    Some(VimKey::Char(c))
                }
            }
            _ => None,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.result = None;
            self.should_quit = true;
            return;
        }
        if self.help_open {
            match key.code {
                KeyCode::Esc | KeyCode::F(1) => self.help_open = false,
                KeyCode::Char('q') | KeyCode::Char('~') => self.help_open = false,
                _ => {}
            }
            return;
        }
        if self.find_all {
            self.handle_find_key(key);
            return;
        }
        let in_preview_search = self.focus == Focus::Preview && self.vim.mode == VimMode::Search;
        if key.code == KeyCode::F(1) || (key.code == KeyCode::Char('~') && !in_preview_search) {
            self.help_open = true;
            return;
        }
        if self.filter_input.is_some() {
            match key.code {
                KeyCode::Esc => {
                    self.filter_input = None;
                    self.filter_query.clear();
                    self.sel = 0;
                    self.refresh_preview();
                }
                KeyCode::Enter => {
                    self.filter_query = self.filter_input.take().unwrap_or_default();
                    self.clamp_sel();
                    self.refresh_preview();
                }
                KeyCode::Backspace => {
                    if let Some(s) = self.filter_input.as_mut() {
                        s.pop();
                    }
                    self.sel = 0;
                    self.pending_preview_due = Some(Instant::now() + Duration::from_millis(25));
                }
                KeyCode::Char(c) => {
                    if let Some(s) = self.filter_input.as_mut() {
                        s.push(c);
                    }
                    self.sel = 0;
                    self.pending_preview_due = Some(Instant::now() + Duration::from_millis(25));
                }
                _ => {}
            }
            return;
        }

        if key.code == KeyCode::Char('F') && !in_preview_search && !key.modifiers.contains(KeyModifiers::CONTROL) {
            if !self.full_preview {
                self.full_prev_focus = self.focus;
                self.full_preview = true;
            } else {
                self.full_preview = false;
                self.focus = self.full_prev_focus;
            }
            return;
        }
        if key.code == KeyCode::Char('p') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if in_preview_search {
                return;
            }
            self.focus = match self.focus {
                Focus::List => Focus::Preview,
                Focus::Preview => Focus::List,
            };
            return;
        }

        if self.focus == Focus::Preview {
            if let Some(vk) = Self::to_vim_key(key) {
                let outcome = self.vim.handle_key(vk, &self.preview_lines, self.preview_viewport);
                match outcome {
                    VimOutcome::None => {}
                    VimOutcome::ExitPreview => self.focus = Focus::List,
                    VimOutcome::Quit => {
                        self.result = None;
                        self.should_quit = true;
                    }
                    VimOutcome::ToggleSecret => {
                        self.show_secrets = !self.show_secrets;
                        self.refresh_preview();
                    }
                    VimOutcome::Message(m) => self.set_status(m),
                    VimOutcome::Yank { text, label } => self.handle_yank(text, label),
                }
            }
            return;
        }

        let mid_len = self.middle_count();
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if mid_len > 0 && self.sel < mid_len - 1 {
                    self.sel += 1;
                    self.refresh_preview();
                }
                self.g_pending = false;
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if self.sel > 0 {
                    self.sel -= 1;
                    self.refresh_preview();
                }
                self.g_pending = false;
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if let Some(d) = self.current_dir {
                    self.current_dir = self.arena.parent_dir(Some(d));
                    self.filter_query.clear();
                    self.filter_input = None;
                    self.sel = self
                        .visible_middle()
                        .iter()
                        .position(|&i| i == d)
                        .unwrap_or(0);
                    self.clamp_sel();
                    self.refresh_preview();
                }
                self.g_pending = false;
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if let Some(idx) = self.current_selected() {
                    if self.arena.nodes[idx].is_dir {
                        self.current_dir = Some(idx);
                        self.filter_query.clear();
                        self.filter_input = None;
                        self.sel = 0;
                        self.refresh_preview();
                    } else {
                        self.focus = Focus::Preview;
                    }
                }
                self.g_pending = false;
            }
            KeyCode::Enter | KeyCode::Char('o') => {
                self.finish_selection();
                self.g_pending = false;
            }
            KeyCode::Char('S') => {
                self.enter_find_all();
                self.g_pending = false;
            }
            KeyCode::Tab if self.multi => {
                self.toggle_mark_current();
                let len = self.middle_count();
                if len > 0 && self.sel + 1 < len {
                    self.sel += 1;
                }
                self.g_pending = false;
            }
            KeyCode::BackTab if self.multi => {
                self.toggle_mark_current();
                self.sel = self.sel.saturating_sub(1);
                self.g_pending = false;
            }
            KeyCode::Char('q') | KeyCode::Esc => {
                self.result = None;
                self.should_quit = true;
            }
            KeyCode::Char('f') => {
                self.filter_input = Some(self.filter_query.clone());
                self.g_pending = false;
            }
            KeyCode::Char('.') => {
                self.show_secrets = !self.show_secrets;
                self.refresh_preview();
            }
            KeyCode::Char('g') => {
                if self.g_pending {
                    self.sel = 0;
                    self.g_pending = false;
                    self.refresh_preview();
                } else {
                    self.g_pending = true;
                }
            }
            KeyCode::Char('G') | KeyCode::End => {
                self.sel = mid_len.saturating_sub(1);
                self.clamp_sel();
                self.refresh_preview();
                self.g_pending = false;
            }
            KeyCode::Home => {
                self.sel = 0;
                self.refresh_preview();
                self.g_pending = false;
            }
            _ => {
                self.g_pending = false;
            }
        }
    }

    pub fn handle_mouse(&mut self, m: MouseEvent) {
        let right_x = self.right_col_start;
        let left_x = self.mid_col_start;
        match m.kind {
            MouseEventKind::ScrollDown => {
                if !self.full_preview && m.column >= right_x {
                    self.vim.move_lines_by(3, &self.preview_lines, self.preview_viewport);
                } else {
                    let len = self.middle_count();
                    if len > 0 {
                        self.sel = (self.sel + 3).min(len - 1);
                        self.refresh_preview();
                    }
                }
            }
            MouseEventKind::ScrollUp => {
                if !self.full_preview && m.column >= right_x {
                    self.vim.move_lines_by(-3, &self.preview_lines, self.preview_viewport);
                } else {
                    self.sel = self.sel.saturating_sub(3);
                    self.refresh_preview();
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if !self.full_preview && m.column >= right_x {
                    self.focus = Focus::Preview;
                    self.last_click = None;
                } else if !self.full_preview {
                    self.focus = Focus::List;
                    if m.column >= left_x && m.column < right_x && m.row >= 2 {
                        let idx = (m.row.saturating_sub(2)) as usize + self.mid_scroll;
                        if idx < self.visible_middle().len() {
                            self.sel = idx;
                            self.refresh_preview();
                            let now = Instant::now();
                            let double = match self.last_click {
                                Some((_, lr, lt)) => lr == m.row && now.duration_since(lt) <= Duration::from_millis(350),
                                None => false,
                            };
                            if double {
                                self.last_click = None;
                                self.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                            } else {
                                self.last_click = Some((m.column, m.row, now));
                            }
                        }
                    } else {
                        self.last_click = None;
                    }
                } else {
                    self.focus = Focus::Preview;
                    self.last_click = None;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    fn make_app(v: serde_json::Value, fmt: OutputFormat) -> (App, Arc<Mutex<Vec<String>>>) {
        let store = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&store);
        let arena = Arena::from_json(&v).unwrap();
        let app = App::new(
            arena,
            None,
            fmt,
            Box::new(move |text: &str| {
                s2.lock().unwrap().push(text.to_string());
                Ok(())
            }),
        );
        (app, store)
    }

    fn key(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }

    fn sample() -> serde_json::Value {
        json!([
            { "id": "d1", "name": "dir1", "children": [
                { "id": "a", "name": "alpha" },
                { "id": "b", "name": "beta" }
            ] },
            { "id": "top", "name": "topleaf" }
        ])
    }

    #[test]
    fn navigation_l_enters_dir_and_h_returns_to_same_position() {
        let (mut app, _) = make_app(sample(), OutputFormat::Id);
        assert_eq!(app.breadcrumb(), "/");
        app.handle_key(key('l')); // enter dir1
        assert!(app.current_dir.is_some());
        assert_eq!(app.breadcrumb(), "/dir1");
        app.handle_key(key('j'));
        assert_eq!(app.current_selected().map(|i| app.arena.nodes[i].id.clone()), Some(Some("b".into())));
        app.handle_key(key('h')); // back to root
        assert_eq!(app.current_dir, None);
        assert_eq!(app.breadcrumb(), "/");
        assert_eq!(app.sel, 0); // dir1 was index 0
    }

    #[test]
    fn enter_outputs_selection_and_sets_exit_zero() {
        let (mut app, _) = make_app(sample(), OutputFormat::Name);
        app.handle_key(key('j')); // select topleaf
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.should_quit);
        assert_eq!(app.result_string().as_deref(), Some("topleaf"));
        assert_eq!(app.exit_code(), 0);
    }

    #[test]
    fn filter_f_type_enter_and_esc_clear_and_quit() {
        let (mut app, _) = make_app(sample(), OutputFormat::Name);
        app.handle_key(key('f'));
        assert!(app.filter_input.is_some());
        app.handle_key(key('t')); // matches topleaf at root
        assert_eq!(app.visible_middle().len(), 1);
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.filter_query, "t");
        assert!(app.filter_input.is_none());
        app.handle_key(key('f'));
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.filter_query, "");
        assert!(app.filter_input.is_none());
        assert!(!app.should_quit);

        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.should_quit);
        assert_eq!(app.exit_code(), 130);
    }

    #[test]
    fn preview_yank_secret_copies_real_value_and_status_hides_secret() {
        let v = json!([{
            "name": "mail", "preview": { "sections": [{ "title": "凭据", "fields": [
                { "label": "用户名", "value": "10908" },
                { "label": "密码", "value": "supersecret99", "secret": true }
            ] }] }
        }]);
        let (mut app, store) = make_app(v, OutputFormat::Name);
        assert!(app.preview_lines.iter().all(|l| !l.display.contains("supersecret99")));
        app.handle_key(key('l')); // focus preview on leaf
        assert_eq!(app.focus, Focus::Preview);
        // card: line0 title, line1 blank, line2 section, line3 username, line4 password
        app.vim.line = 4;
        app.handle_key(key('y'));
        app.handle_key(key('y'));
        assert_eq!(store.lock().unwrap().as_slice(), &["supersecret99".to_string()]);
        let (msg, _) = app.status_msg.clone().unwrap();
        assert!(!msg.contains("supersecret99"));
        assert!(msg.contains("密码"));

        // '.' toggles plaintext display while keeping cursor line
        app.handle_key(key('.'));
        assert!(app.preview_lines[app.vim.line].display.contains("supersecret99"));
        // Esc leaves preview focus back to list
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.focus, Focus::List);
        assert!(!app.should_quit);
        // q in list quits with 130
        app.handle_key(key('q'));
        assert!(app.should_quit);
        assert_eq!(app.exit_code(), 130);
    }

    #[test]
    fn help_overlay_blocks_other_keys_until_closed() {
        let (mut app, _) = make_app(sample(), OutputFormat::Name);
        app.handle_key(key('~'));
        assert!(app.help_open);
        app.handle_key(key('j'));
        assert_eq!(app.sel, 0);
        app.handle_key(key('q'));
        assert!(!app.help_open);
        assert!(!app.should_quit);
    }

    #[test]
    fn preview_search_mode_does_not_trigger_global_shortcuts() {
        let (mut app, _) = make_app(
            json!([{ "name": "leaf", "preview": { "text": "F~ match line\nplain" } }]),
            OutputFormat::Name,
        );
        app.handle_key(key('l'));
        assert_eq!(app.focus, Focus::Preview);
        app.handle_key(key('/'));
        assert_eq!(app.vim.mode, VimMode::Search);

        app.handle_key(KeyEvent::new(KeyCode::Char('F'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('~'), KeyModifiers::NONE));
        assert!(!app.full_preview);
        assert!(!app.help_open);
        assert_eq!(app.vim.mode, VimMode::Search);
        assert_eq!(app.vim.search_input, "F~");

        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
        assert_eq!(app.focus, Focus::Preview);
        assert_eq!(app.vim.mode, VimMode::Search);

        app.handle_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE));
        assert!(app.help_open);
        assert_eq!(app.vim.mode, VimMode::Search);
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.help_open);
        assert_eq!(app.vim.mode, VimMode::Search);
        assert_eq!(app.focus, Focus::Preview);

        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.vim.last_search, "F~");
        assert_eq!(app.vim.mode, VimMode::Normal);

        assert!(!app.full_preview);
        app.handle_key(key('F'));
        assert!(app.full_preview);
    }

    #[test]
    fn middle_cache_reused_on_cursor_move_and_debounce_preview() {
        let items: Vec<serde_json::Value> = (0..1000)
            .map(|i| serde_json::json!({"id": format!("i{}", i), "name": format!("item-{:04}", i)}))
            .collect();
        let (mut app, _) = make_app(serde_json::Value::Array(items), OutputFormat::Name);
        crate::model::reset_filter_runs();
        assert_eq!(app.middle_count(), 1000);
        let runs_after_first = crate::model::filter_runs();
        for _ in 0..20 {
            app.handle_key(key('j'));
            assert!(app.current_selected().is_some());
        }
        let runs_after_moves = crate::model::filter_runs();
        assert_eq!(runs_after_first, runs_after_moves, "cursor moves must not re-run filter_indices");

        // Filter input debounces preview rebuild (~25ms) while updating list immediately
        let prev_before = app.preview_lines.clone();
        app.handle_key(key('f'));
        app.handle_key(key('0'));
        assert_eq!(app.visible_middle().len(), 1000); // only index 0 has? all items have 0 except none? item-0000.. item-0999 all contain 0 -> 1000
        assert!(app.next_poll_timeout().is_some());
        std::thread::sleep(Duration::from_millis(35));
        assert!(app.tick(), "due preview refresh should mark dirty");
        assert!(app.next_poll_timeout().is_none(), "idle after timers fire should block indefinitely (0 CPU)");
        let _ = prev_before;
    }

    #[test]
    fn multi_tab_marks_and_enter_outputs_lines() {
        let (mut app, _) = make_app(sample(), OutputFormat::Name);
        app.multi = true;
        app.handle_key(key('l')); // enter dir1: children alpha, beta
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)); // mark alpha, move to beta
        assert!(app.is_marked(app.visible_middle()[0]));
        app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)); // mark beta (stays at last)
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.should_quit);
        assert_eq!(app.result_string().as_deref(), Some("alpha\nbeta"));
        assert_eq!(app.exit_code(), 0);
    }

    #[test]
    fn global_find_searches_nested_and_esc_restores() {
        let v = json!([
            { "name": "dirA", "children": [{ "name": "nested-target-77" }] },
            { "name": "dirB", "children": [{ "name": "other" }] }
        ]);
        let (mut app, _) = make_app(v.clone(), OutputFormat::Name);
        app.handle_key(key('S'));
        assert!(app.find_all);
        for c in "target".chars() {
            app.handle_key(key(c));
        }
        assert_eq!(app.middle_count(), 1);
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.should_quit);
        assert_eq!(app.result_string().as_deref(), Some("nested-target-77"));

        let (mut app2, _) = make_app(v, OutputFormat::Name);
        app2.handle_key(key('l')); // enter dirA
        let orig_dir = app2.current_dir;
        app2.handle_key(key('S'));
        app2.handle_key(key('z'));
        app2.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app2.find_all && !app2.should_quit);
        assert_eq!(app2.current_dir, orig_dir);
    }

    #[test]
    fn streaming_ingest_appends_incrementally() {
        use std::sync::mpsc;
        let (tx, rx) = mpsc::channel();
        let arena = Arena::default();
        let mut app = App::new(arena, None, OutputFormat::Name, Box::new(|_| Ok(())));
        app.enable_stream(crate::input::InputFormat::Paths, '/', vec![], false, None, None, rx);
        assert!(!app.stream_done);
        assert_eq!(app.next_poll_timeout(), Some(Duration::from_millis(30)));

        tx.send("a/b1".to_string()).unwrap();
        tx.send("a/b2".to_string()).unwrap();
        assert!(app.tick());
        assert_eq!(app.middle_count(), 1);
        let b1 = app.current_selected().unwrap();

        // Cursor on b1 while more items stream in -> index preserved
        tx.send("c/b3".to_string()).unwrap();
        tx.send("c/b4".to_string()).unwrap();
        assert!(app.tick());
        assert_eq!(app.middle_count(), 2);
        assert_eq!(app.current_selected(), Some(b1));

        drop(tx);
        assert!(app.tick());
        assert!(app.stream_done);
        assert_eq!(app.next_poll_timeout(), None);
    }
}
