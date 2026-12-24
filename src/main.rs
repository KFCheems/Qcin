mod config;
mod input;
mod naming;
mod session;
mod ui;

use config::{NamingMode, QcinConfig};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use input::{key_event_to_vt_bytes, DraftInput};
use naming::{create_named_workspace, NamingResult};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use session::{load_sessions, now_secs, save_sessions, spawn_harness_pty, SessionItem, SessionMeta, SessionStatus};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use ui::{
    compute_layout, confirm_delete_rects, context_menu_rect, draw, ActiveView, FocusPane,
    LayoutAreas, ModalState, RenderState, SettingsModal, CONTEXT_MENU_ITEMS,
};

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(
            stdout,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(
            stdout,
            DisableBracketedPaste,
            DisableMouseCapture,
            LeaveAlternateScreen
        );
    }
}

struct PendingLaunch {
    rx: Receiver<Result<NamingResult, String>>,
    prompt: String,
    harness: String,
    started: Instant,
}

struct App {
    config: QcinConfig,
    sessions: Vec<SessionItem>,
    active_view: ActiveView,
    focus: FocusPane,
    sidebar_visible: bool,
    sidebar_scroll: usize,
    draft: DraftInput,
    draft_harness: String,
    pending_launch: Option<PendingLaunch>,
    modal: ModalState,
    toast: Option<(String, Instant)>,
    last_areas: LayoutAreas,
    last_frame: ratatui::layout::Rect,
    should_quit: bool,
}

impl App {
    fn new() -> Self {
        let config = QcinConfig::load_or_create();
        let ws = config.resolved_workspace_dir();
        let sessions = load_sessions(&ws, &config.default_harness);
        let draft_harness = config.default_harness.clone();
        Self {
            config,
            sessions,
            active_view: ActiveView::Draft,
            focus: FocusPane::Main,
            sidebar_visible: true,
            sidebar_scroll: 0,
            draft: DraftInput::default(),
            draft_harness,
            pending_launch: None,
            modal: ModalState::None,
            toast: None,
            last_areas: LayoutAreas::default(),
            last_frame: ratatui::layout::Rect::default(),
            should_quit: false,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn current_toast(&self) -> Option<&str> {
        self.toast.as_ref().and_then(|(m, t)| {
            if t.elapsed() < Duration::from_secs(4) {
                Some(m.as_str())
            } else {
                None
            }
        })
    }

    fn cycle_draft_harness(&mut self) {
        let names = self.config.harness_names();
        if names.is_empty() {
            return;
        }
        let pos = names
            .iter()
            .position(|n| n == &self.draft_harness)
            .unwrap_or(0);
        self.draft_harness = names[(pos + 1) % names.len()].clone();
        self.set_toast(format!("Harness -> {}", self.draft_harness));
    }

    fn trigger_draft_launch(&mut self) {
        if self.draft.is_empty() || self.pending_launch.is_some() {
            return;
        }
        let prompt = self.draft.text.trim().to_string();
        let harness = self.draft_harness.clone();
        let ws_dir = self.config.resolved_workspace_dir();
        let endpoint = self.config.resolve_naming_endpoint(&harness);
        let timeout_ms = self.config.naming.timeout_ms;

        let (tx, rx) = mpsc::channel();
        let prompt_bg = prompt.clone();
        thread::spawn(move || {
            let res = create_named_workspace(&ws_dir, &prompt_bg, endpoint.as_ref(), timeout_ms);
            let _ = tx.send(res);
        });

        self.pending_launch = Some(PendingLaunch {
            rx,
            prompt,
            harness,
            started: Instant::now(),
        });
    }

    fn poll_pending_launch(&mut self) {
        let Some(ref pending) = self.pending_launch else {
            return;
        };
        let Ok(result) = pending.rx.try_recv() else {
            return;
        };
        let pending = self.pending_launch.take().unwrap();
        match result {
            Ok(named) => {
                let Some(hcfg) = self.config.get_harness(&pending.harness).cloned() else {
                    self.set_toast(format!("Unknown harness: {}", pending.harness));
                    return;
                };
                let cols = self.last_areas.pty_area.width.max(60);
                let rows = self.last_areas.pty_area.height.max(18);
                match spawn_harness_pty(
                    &named.path,
                    &hcfg,
                    cols,
                    rows,
                    Some(&pending.prompt),
                    false,
                ) {
                    Ok(rt) => {
                        let now = now_secs();
                        let item = SessionItem {
                            meta: SessionMeta {
                                name: named.slug.clone(),
                                title: named.title.clone(),
                                harness: pending.harness.clone(),
                                created_at: now,
                                last_active_at: now,
                            },
                            path: named.path,
                            runtime: Some(rt),
                            cached_status: SessionStatus::Working,
                        };
                        self.sessions.insert(0, item);
                        save_sessions(&self.sessions);
                        self.draft.clear();
                        self.active_view = ActiveView::Session(0);
                        self.focus = FocusPane::Main;
                        let mode_tag = if named.used_llm { "AI" } else { "local" };
                        self.set_toast(format!(
                            "{} -> {} ({}, {}ms)",
                            named.title, named.slug, mode_tag, named.elapsed_ms
                        ));
                    }
                    Err(e) => {
                        self.set_toast(format!("Spawn failed: {e}"));
                    }
                }
            }
            Err(e) => {
                self.set_toast(format!("Naming failed: {e}"));
            }
        }
    }

    fn select_session(&mut self, idx: usize) {
        if idx >= self.sessions.len() {
            return;
        }
        self.active_view = ActiveView::Session(idx);
        self.ensure_session_running(idx);
        self.resize_active_pty();
    }

    fn ensure_session_running(&mut self, idx: usize) {
        let (need_spawn, harness_name, dir_path) = {
            let Some(item) = self.sessions.get_mut(idx) else {
                return;
            };
            let need = match item.runtime.as_mut() {
                Some(rt) => rt.poll_status() == SessionStatus::Exited,
                None => true,
            };
            (need, item.meta.harness.clone(), item.path.clone())
        };
        if !need_spawn {
            return;
        }
        let Some(hcfg) = self.config.get_harness(&harness_name).cloned() else {
            self.set_toast(format!("Harness '{}' missing", harness_name));
            return;
        };
        let cols = self.last_areas.pty_area.width.max(60);
        let rows = self.last_areas.pty_area.height.max(18);
        match spawn_harness_pty(&dir_path, &hcfg, cols, rows, None, true) {
            Ok(rt) => {
                if let Some(item) = self.sessions.get_mut(idx) {
                    item.runtime = Some(rt);
                    item.meta.last_active_at = now_secs();
                    item.cached_status = SessionStatus::Working;
                }
                save_sessions(&self.sessions);
            }
            Err(e) => {
                self.set_toast(format!("Resume failed: {e}"));
            }
        }
    }

    fn resize_active_pty(&mut self) {
        if let ActiveView::Session(idx) = self.active_view {
            if let Some(item) = self.sessions.get_mut(idx) {
                if let Some(ref mut rt) = item.runtime {
                    rt.resize(self.last_areas.pty_area.width, self.last_areas.pty_area.height);
                }
            }
        }
    }

    fn switch_relative(&mut self, delta: isize) {
        if self.sessions.is_empty() {
            self.active_view = ActiveView::Draft;
            return;
        }
        let next = match self.active_view {
            ActiveView::Draft => {
                if delta > 0 {
                    0
                } else {
                    self.sessions.len() - 1
                }
            }
            ActiveView::Session(cur) => {
                let len = self.sessions.len() as isize;
                let n = (cur as isize + delta).rem_euclid(len) as usize;
                n
            }
        };
        self.select_session(next);
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        // Modal takes priority
        if !matches!(self.modal, ModalState::None) {
            self.handle_modal_key(key);
            return;
        }

        let alt = key.modifiers.contains(KeyModifiers::ALT);

        // Global Alt shortcuts (never conflict with Pi / Codex Ctrl keys)
        if alt {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('Q') => {
                    self.should_quit = true;
                    return;
                }
                KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.active_view = ActiveView::Draft;
                    self.focus = FocusPane::Main;
                    return;
                }
                KeyCode::Char('b') | KeyCode::Char('B') => {
                    self.sidebar_visible = !self.sidebar_visible;
                    return;
                }
                KeyCode::Char('j') | KeyCode::Char('J') | KeyCode::Down => {
                    self.switch_relative(1);
                    return;
                }
                KeyCode::Char('k') | KeyCode::Char('K') | KeyCode::Up => {
                    self.switch_relative(-1);
                    return;
                }
                KeyCode::Char('h') | KeyCode::Char('H') | KeyCode::Left => {
                    self.sidebar_visible = true;
                    self.focus = FocusPane::Sidebar;
                    return;
                }
                KeyCode::Char('l') | KeyCode::Char('L') | KeyCode::Right => {
                    self.focus = FocusPane::Main;
                    return;
                }
                KeyCode::Char('m') | KeyCode::Char('M') => {
                    if self.active_view == ActiveView::Draft {
                        self.cycle_draft_harness();
                        return;
                    }
                }
                KeyCode::Char(',') => {
                    self.modal = ModalState::Settings(SettingsModal::from_config(&self.config));
                    return;
                }
                _ => {}
            }
        }

        match self.focus {
            FocusPane::Sidebar => self.handle_sidebar_key(key),
            FocusPane::Main => match self.active_view {
                ActiveView::Draft => self.handle_draft_key(key),
                ActiveView::Session(idx) => {
                    if let Some(bytes) = key_event_to_vt_bytes(key) {
                        if let Some(item) = self.sessions.get_mut(idx) {
                            if let Some(ref rt) = item.runtime {
                                rt.write_bytes(&bytes);
                                item.meta.last_active_at = now_secs();
                            } else if key.code == KeyCode::Enter {
                                self.ensure_session_running(idx);
                            }
                        }
                    }
                }
            },
        }
    }

    fn handle_sidebar_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.switch_relative(1),
            KeyCode::Char('k') | KeyCode::Up => self.switch_relative(-1),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') | KeyCode::Esc => {
                self.focus = FocusPane::Main;
            }
            KeyCode::Char('n') => {
                self.active_view = ActiveView::Draft;
                self.focus = FocusPane::Main;
            }
            KeyCode::Char('d') => {
                if let ActiveView::Session(idx) = self.active_view {
                    self.modal = ModalState::ConfirmDelete(idx);
                }
            }
            KeyCode::Char('r') => {
                if let ActiveView::Session(idx) = self.active_view {
                    if let Some(item) = self.sessions.get(idx) {
                        self.modal = ModalState::Rename {
                            idx,
                            input: item.meta.display_title().to_string(),
                        };
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_draft_key(&mut self, key: KeyEvent) {
        if self.pending_launch.is_some() {
            return;
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        match key.code {
            KeyCode::Enter => {
                if shift || alt {
                    self.draft.insert_char('\n');
                } else {
                    self.trigger_draft_launch();
                }
            }
            KeyCode::Backspace => self.draft.backspace(),
            KeyCode::Delete => self.draft.delete(),
            KeyCode::Left => self.draft.move_left(),
            KeyCode::Right => self.draft.move_right(),
            KeyCode::Home => self.draft.move_home(),
            KeyCode::End => self.draft.move_end(),
            KeyCode::Char('u') if ctrl => self.draft.clear(),
            KeyCode::Char('c') if ctrl => {
                if self.draft.is_empty() {
                    self.should_quit = true;
                } else {
                    self.draft.clear();
                }
            }
            KeyCode::Char(c) if !ctrl && !alt => self.draft.insert_char(c),
            _ => {}
        }
    }

    fn execute_context_action(&mut self, idx: usize, action: usize) {
        self.modal = ModalState::None;
        match action {
            0 => {
                if let Some(item) = self.sessions.get(idx) {
                    self.modal = ModalState::Rename {
                        idx,
                        input: item.meta.display_title().to_string(),
                    };
                }
            }
            1 => {
                if let Some(item) = self.sessions.get(idx) {
                    open_in_file_manager(&item.path);
                    self.set_toast(format!("Opened {}", item.meta.name));
                }
            }
            2 => {
                if idx < self.sessions.len() {
                    self.modal = ModalState::ConfirmDelete(idx);
                }
            }
            _ => {}
        }
    }

    fn delete_session(&mut self, target_idx: usize) {
        if target_idx >= self.sessions.len() {
            return;
        }
        let mut item = self.sessions.remove(target_idx);
        if let Some(ref mut rt) = item.runtime {
            rt.kill();
        }
        cleanup_pi_session_history(&item.path);
        let _ = fs::remove_dir_all(&item.path);
        save_sessions(&self.sessions);

        self.active_view = match self.active_view {
            ActiveView::Session(cur) if cur == target_idx => ActiveView::Draft,
            ActiveView::Session(cur) if cur > target_idx => ActiveView::Session(cur - 1),
            other => other,
        };
        if self.sidebar_scroll > 0 && self.sidebar_scroll >= self.sessions.len() {
            self.sidebar_scroll = self.sessions.len().saturating_sub(1);
        }
        self.focus = FocusPane::Main;
        self.set_toast(format!("已删除 {} ({})", item.meta.display_title(), item.meta.name));
    }

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let mut next_modal: Option<ModalState> = None;
        let mut toast_msg: Option<String> = None;
        let mut exec_ctx: Option<(usize, usize)> = None;
        let mut do_delete: Option<usize> = None;

        match &mut self.modal {
            ModalState::None => {}
            ModalState::ContextMenu { idx, selected, .. } => match key.code {
                KeyCode::Esc => next_modal = Some(ModalState::None),
                KeyCode::Up | KeyCode::Char('k') => {
                    let len = CONTEXT_MENU_ITEMS.len();
                    *selected = (*selected + len - 1) % len;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let len = CONTEXT_MENU_ITEMS.len();
                    *selected = (*selected + 1) % len;
                }
                KeyCode::Enter => {
                    exec_ctx = Some((*idx, *selected));
                }
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    exec_ctx = Some((*idx, 2));
                }
                KeyCode::Char('r') | KeyCode::Char('R') => {
                    exec_ctx = Some((*idx, 0));
                }
                _ => {}
            },
            ModalState::Settings(sm) => match key.code {
                KeyCode::Esc => next_modal = Some(ModalState::None),
                KeyCode::Up | KeyCode::BackTab => {
                    sm.field = (sm.field + SettingsModal::field_count() - 1)
                        % SettingsModal::field_count();
                }
                KeyCode::Down | KeyCode::Tab => {
                    sm.field = (sm.field + 1) % SettingsModal::field_count();
                }
                KeyCode::Char(' ') if sm.field == 1 => {
                    let names = self.config.harness_names();
                    if !names.is_empty() {
                        let pos = names
                            .iter()
                            .position(|n| n == &sm.default_harness)
                            .unwrap_or(0);
                        sm.default_harness = names[(pos + 1) % names.len()].clone();
                    }
                }
                KeyCode::Char(' ') if sm.field == 2 => {
                    sm.naming_mode = match sm.naming_mode {
                        NamingMode::Inherit => NamingMode::Custom,
                        NamingMode::Custom => NamingMode::Inherit,
                    };
                }
                KeyCode::Backspace => match sm.field {
                    0 => {
                        sm.workspace_dir.pop();
                    }
                    3 => {
                        sm.custom_base_url.pop();
                    }
                    4 => {
                        sm.custom_model.pop();
                    }
                    5 => {
                        sm.custom_api_key_env.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c) => match sm.field {
                    0 => sm.workspace_dir.push(c),
                    3 => sm.custom_base_url.push(c),
                    4 => sm.custom_model.push(c),
                    5 => sm.custom_api_key_env.push(c),
                    _ => {}
                },
                KeyCode::Enter => {
                    self.config.workspace_dir = sm.workspace_dir.trim().to_string();
                    self.config.default_harness = sm.default_harness.clone();
                    self.draft_harness = sm.default_harness.clone();
                    self.config.naming.mode = sm.naming_mode.clone();
                    self.config.naming.custom_base_url = sm.custom_base_url.trim().to_string();
                    self.config.naming.custom_model = sm.custom_model.trim().to_string();
                    self.config.naming.custom_api_key_env =
                        sm.custom_api_key_env.trim().to_string();
                    match self.config.save() {
                        Ok(()) => toast_msg = Some("Settings saved".to_string()),
                        Err(e) => toast_msg = Some(format!("Save error: {e}")),
                    }
                    next_modal = Some(ModalState::None);
                }
                _ => {}
            },
            ModalState::ConfirmDelete(idx) => {
                let target_idx = *idx;
                match key.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                        do_delete = Some(target_idx);
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                        next_modal = Some(ModalState::None);
                    }
                    _ => {}
                }
            }
            ModalState::Rename { idx, input } => {
                let target_idx = *idx;
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::Char(c) => input.push(c),
                    KeyCode::Enter => {
                        let new_title = input.trim().to_string();
                        if !new_title.is_empty() && target_idx < self.sessions.len() {
                            self.sessions[target_idx].meta.title = new_title.clone();
                            save_sessions(&self.sessions);
                            toast_msg = Some(format!("Title -> {new_title}"));
                        }
                        next_modal = Some(ModalState::None);
                    }
                    _ => {}
                }
            }
        }

        if let Some(m) = next_modal {
            self.modal = m;
        }
        if let Some((idx, action)) = exec_ctx {
            self.execute_context_action(idx, action);
        }
        if let Some(idx) = do_delete {
            self.delete_session(idx);
        }
        if let Some(t) = toast_msg {
            self.set_toast(t);
        }
    }

    fn sidebar_session_at(&self, column: u16, row: u16) -> Option<usize> {
        let sb = self.last_areas.sidebar;
        if !self.sidebar_visible
            || column < sb.x
            || column >= sb.x + sb.width
            || row < sb.y
            || row >= sb.y + sb.height
        {
            return None;
        }
        let rel_y = row.checked_sub(sb.y + 1)? as usize;
        if rel_y == 0 {
            return None;
        }
        let idx = self.sidebar_scroll + (rel_y - 1);
        if idx < self.sessions.len() {
            Some(idx)
        } else {
            None
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        // Handle clicks on ConfirmDelete modal buttons
        if let ModalState::ConfirmDelete(idx) = self.modal {
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                let (modal, confirm_btn, cancel_btn) = confirm_delete_rects(self.last_frame);
                let in_rect = |r: ratatui::layout::Rect| {
                    mouse.column >= r.x
                        && mouse.column < r.x + r.width
                        && mouse.row >= r.y
                        && mouse.row < r.y + r.height
                };
                if in_rect(confirm_btn) {
                    self.modal = ModalState::None;
                    self.delete_session(idx);
                } else if in_rect(cancel_btn) || !in_rect(modal) {
                    self.modal = ModalState::None;
                }
            }
            return;
        }

        // Handle clicks on open ContextMenu first
        if let ModalState::ContextMenu { idx, x, y, .. } = self.modal {
            let area = context_menu_rect(x, y, self.last_frame);
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    if mouse.column > area.x
                        && mouse.column + 1 < area.x + area.width
                        && mouse.row > area.y
                        && mouse.row + 1 < area.y + area.height
                    {
                        let item_idx = (mouse.row - area.y - 1) as usize;
                        if item_idx < CONTEXT_MENU_ITEMS.len() {
                            self.execute_context_action(idx, item_idx);
                            return;
                        }
                    }
                    self.modal = ModalState::None;
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    if let Some(new_idx) = self.sidebar_session_at(mouse.column, mouse.row) {
                        self.modal = ModalState::ContextMenu {
                            idx: new_idx,
                            x: mouse.column,
                            y: mouse.row,
                            selected: 0,
                        };
                    } else {
                        self.modal = ModalState::None;
                    }
                }
                _ => {}
            }
            return;
        }

        if !matches!(self.modal, ModalState::None) {
            return;
        }

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Right) => {
                if let Some(idx) = self.sidebar_session_at(mouse.column, mouse.row) {
                    self.modal = ModalState::ContextMenu {
                        idx,
                        x: mouse.column,
                        y: mouse.row,
                        selected: 2,
                    };
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let sb = self.last_areas.sidebar;
                if self.sidebar_visible
                    && mouse.column >= sb.x
                    && mouse.column < sb.x + sb.width
                    && mouse.row >= sb.y
                    && mouse.row < sb.y + sb.height
                {
                    let rel_y = mouse.row.saturating_sub(sb.y + 1) as usize;
                    if rel_y == 0 {
                        self.active_view = ActiveView::Draft;
                        self.focus = FocusPane::Main;
                    } else {
                        let idx = self.sidebar_scroll + (rel_y - 1);
                        if idx < self.sessions.len() {
                            self.select_session(idx);
                            self.focus = FocusPane::Main;
                        }
                    }
                } else {
                    self.focus = FocusPane::Main;
                }
            }
            MouseEventKind::ScrollUp => {
                let sb = self.last_areas.sidebar;
                if self.sidebar_visible && mouse.column < sb.x + sb.width {
                    self.sidebar_scroll = self.sidebar_scroll.saturating_sub(1);
                } else if let ActiveView::Session(idx) = self.active_view {
                    if let Some(item) = self.sessions.get(idx) {
                        if let Some(ref rt) = item.runtime {
                            // Forward PageUp or mouse wheel up
                            rt.write_bytes(b"\x1b[5~");
                        }
                    }
                }
            }
            MouseEventKind::ScrollDown => {
                let sb = self.last_areas.sidebar;
                if self.sidebar_visible && mouse.column < sb.x + sb.width {
                    if self.sidebar_scroll + 1 < self.sessions.len() {
                        self.sidebar_scroll += 1;
                    }
                } else if let ActiveView::Session(idx) = self.active_view {
                    if let Some(item) = self.sessions.get(idx) {
                        if let Some(ref rt) = item.runtime {
                            rt.write_bytes(b"\x1b[6~");
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_paste(&mut self, text: String) {
        if !matches!(self.modal, ModalState::None) {
            return;
        }
        match self.active_view {
            ActiveView::Draft => {
                if self.pending_launch.is_none() {
                    self.draft.insert_str(&text);
                }
            }
            ActiveView::Session(idx) => {
                if let Some(item) = self.sessions.get(idx) {
                    if let Some(ref rt) = item.runtime {
                        let mut payload = Vec::with_capacity(text.len() + 16);
                        payload.extend_from_slice(b"\x1b[200~");
                        payload.extend_from_slice(text.as_bytes());
                        payload.extend_from_slice(b"\x1b[201~");
                        rt.write_bytes(&payload);
                    }
                }
            }
        }
    }
}

fn main() -> io::Result<()> {
    // Handle quick CLI flags (--version / --help) before entering TUI
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("qcin {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "qcin {} — instant-capture, harness-agnostic dual-pane TUI\n\
             Usage: qcin [--check | --version | --help]\n\
             Config: {}\n\
             Shortcuts: Alt+N new | Alt+J/K switch | Alt+M harness | Alt+B sidebar | Alt+, settings | Alt+Q quit",
            env!("CARGO_PKG_VERSION"),
            QcinConfig::config_path().display()
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--check") {
        let cfg = QcinConfig::load_or_create();
        let ws = cfg.resolved_workspace_dir();
        let _ = fs::create_dir_all(&ws);
        println!("config:    {}", QcinConfig::config_path().display());
        println!("workspace: {}", ws.display());
        println!("harness:   {}", cfg.default_harness);
        match cfg.resolve_naming_endpoint(&cfg.default_harness) {
            Some(ep) => println!("naming:    {} -> {} (model: {})", ep.source_label, ep.base_url, ep.model),
            None => println!("naming:    local-fallback (no endpoint detected)"),
        }
        return Ok(());
    }

    let _guard = TerminalGuard::enter()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut app = App::new();

    while !app.should_quit {
        app.poll_pending_launch();

        // Poll statuses for all running sessions
        for item in &mut app.sessions {
            let _ = item.status();
        }

        let size = terminal.size()?;
        let total = ratatui::layout::Rect::new(0, 0, size.width, size.height);
        app.last_frame = total;
        let new_areas = compute_layout(total, app.sidebar_visible);
        if new_areas.pty_area != app.last_areas.pty_area {
            app.last_areas = new_areas;
            app.resize_active_pty();
        } else {
            app.last_areas = new_areas;
        }

        let naming_ms = app
            .pending_launch
            .as_ref()
            .map(|p| p.started.elapsed().as_millis());
        let toast = app.current_toast().map(|s| s.to_string());

        terminal.draw(|frame| {
            let rs = RenderState {
                config: &app.config,
                sessions: &app.sessions,
                active_view: app.active_view,
                focus: app.focus,
                sidebar_visible: app.sidebar_visible,
                sidebar_scroll: app.sidebar_scroll,
                draft: &app.draft,
                draft_harness: &app.draft_harness,
                naming_in_progress: naming_ms,
                status_toast: toast.as_deref(),
                modal: &app.modal,
            };
            let _ = draw(frame, &rs);
        })?;

        if event::poll(Duration::from_millis(33))? {
            match event::read()? {
                Event::Key(k) => app.handle_key(k),
                Event::Mouse(m) => app.handle_mouse(m),
                Event::Paste(s) => app.handle_paste(s),
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
    }

    save_sessions(&app.sessions);
    Ok(())
}

fn open_in_file_manager(path: &Path) {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("explorer");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Remove Pi's per-directory session history folder (e.g. ~/.pi/agent/sessions/--home-user-QcinSpace-slug--).
fn cleanup_pi_session_history(session_dir: &Path) {
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let agent_dir = std::env::var("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join(".pi").join("agent"));
    let sessions_root = agent_dir.join("sessions");
    if !sessions_root.is_dir() {
        return;
    }
    let abs = fs::canonicalize(session_dir).unwrap_or_else(|_| session_dir.to_path_buf());
    let raw = abs.to_string_lossy();
    let encoded: String = raw
        .trim_start_matches(['/', '\\'])
        .chars()
        .map(|c| if c == '/' || c == '\\' || c == ':' { '-' } else { c })
        .collect();
    let candidate = sessions_root.join(format!("--{encoded}--"));
    if candidate.is_dir() {
        let _ = fs::remove_dir_all(candidate);
    }
}
