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
use ratatui::layout::Rect;
use ratatui::Terminal;
use session::{
    load_sessions, now_secs, save_sessions, sort_sessions, spawn_harness_pty, SessionItem,
    SessionMeta, SessionStatus,
};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use ui::{
    compute_layout, confirm_delete_rects, context_menu_rect, draw, settings_modal_rects,
    ActiveView, FocusPane, LayoutAreas, ModalState, RenderState, SettingsModal,
    CONTEXT_MENU_COUNT,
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
    search_active: bool,
    search_query: String,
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
    last_frame: Rect,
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
            search_active: false,
            search_query: String::new(),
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
            last_frame: Rect::default(),
            should_quit: false,
        }
    }

    fn visible_session_indices(&self) -> Vec<usize> {
        let q = self.search_query.trim().to_ascii_lowercase();
        if !self.search_active || q.is_empty() {
            return (0..self.sessions.len()).collect();
        }
        self.sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.meta.display_title().to_ascii_lowercase().contains(&q)
                    || s.meta.name.to_ascii_lowercase().contains(&q)
                    || s.meta.harness.to_ascii_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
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
                        let slug = named.slug.clone();
                        let item = SessionItem {
                            meta: SessionMeta {
                                name: named.slug.clone(),
                                title: named.title.clone(),
                                harness: pending.harness.clone(),
                                created_at: now,
                                last_active_at: now,
                                pinned: false,
                            },
                            path: named.path,
                            runtime: Some(rt),
                            cached_status: SessionStatus::Working,
                        };
                        self.sessions.push(item);
                        sort_sessions(&mut self.sessions);
                        let new_idx = self
                            .sessions
                            .iter()
                            .position(|s| s.meta.name == slug)
                            .unwrap_or(0);
                        save_sessions(&self.sessions);
                        self.draft.clear();
                        self.search_active = false;
                        self.search_query.clear();
                        self.active_view = ActiveView::Session(new_idx);
                        self.ensure_visible_in_sidebar(new_idx);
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

    fn ensure_visible_in_sidebar(&mut self, real_idx: usize) {
        let vis = self.visible_session_indices();
        let Some(pos) = vis.iter().position(|&i| i == real_idx) else {
            return;
        };
        let list_h = (self.last_areas.sidebar_list_area.height as usize).max(1);
        if pos < self.sidebar_scroll {
            self.sidebar_scroll = pos;
        } else if pos >= self.sidebar_scroll + list_h {
            self.sidebar_scroll = pos + 1 - list_h;
        }
    }

    fn select_session(&mut self, idx: usize) {
        if idx >= self.sessions.len() {
            return;
        }
        self.active_view = ActiveView::Session(idx);
        self.ensure_visible_in_sidebar(idx);
        self.ensure_session_running(idx, false);
        self.resize_active_pty();
    }

    fn ensure_session_running(&mut self, idx: usize, force_restart: bool) {
        let (need_spawn, harness_name, dir_path) = {
            let Some(item) = self.sessions.get_mut(idx) else {
                return;
            };
            if force_restart {
                if let Some(ref mut rt) = item.runtime {
                    rt.kill();
                }
                item.runtime = None;
            }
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
        let vis = self.visible_session_indices();
        if vis.is_empty() {
            self.active_view = ActiveView::Draft;
            return;
        }
        let next_real = match self.active_view {
            ActiveView::Draft => {
                if delta > 0 {
                    vis[0]
                } else {
                    vis[vis.len() - 1]
                }
            }
            ActiveView::Session(cur) => {
                let pos = vis.iter().position(|&i| i == cur).unwrap_or(0) as isize;
                let n = (pos + delta).rem_euclid(vis.len() as isize) as usize;
                vis[n]
            }
        };
        self.select_session(next_real);
    }

    fn toggle_pin(&mut self, idx: usize) {
        let Some(item) = self.sessions.get_mut(idx) else {
            return;
        };
        item.meta.pinned = !item.meta.pinned;
        let slug = item.meta.name.clone();
        let pinned = item.meta.pinned;
        let active_slug = match self.active_view {
            ActiveView::Session(cur) => self.sessions.get(cur).map(|s| s.meta.name.clone()),
            ActiveView::Draft => None,
        };
        sort_sessions(&mut self.sessions);
        if let Some(ref aslug) = active_slug {
            if let Some(new_cur) = self.sessions.iter().position(|s| &s.meta.name == aslug) {
                self.active_view = ActiveView::Session(new_cur);
                self.ensure_visible_in_sidebar(new_cur);
            }
        }
        save_sessions(&self.sessions);
        self.set_toast(if pinned {
            format!("已置顶 {slug}")
        } else {
            format!("已取消置顶 {slug}")
        });
    }

    fn execute_context_action(&mut self, idx: usize, action: usize) {
        self.modal = ModalState::None;
        match action {
            0 => self.toggle_pin(idx),
            1 => {
                if let Some(item) = self.sessions.get(idx) {
                    self.modal = ModalState::Rename {
                        idx,
                        input: item.meta.display_title().to_string(),
                    };
                }
            }
            2 => {
                if let Some(item) = self.sessions.get(idx) {
                    let path_str = item.path.display().to_string();
                    copy_to_clipboard_osc52(&path_str);
                    self.set_toast(format!("已复制路径: {path_str}"));
                }
            }
            3 => {
                if let Some(item) = self.sessions.get(idx) {
                    open_in_file_manager(&item.path);
                    self.set_toast(format!("已打开目录: {}", item.meta.name));
                }
            }
            4 => {
                if idx < self.sessions.len() {
                    self.active_view = ActiveView::Session(idx);
                    self.ensure_session_running(idx, true);
                    self.resize_active_pty();
                    self.focus = FocusPane::Main;
                    self.set_toast("已重启会话");
                }
            }
            5 => {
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
        self.set_toast(format!(
            "已删除 {} ({})",
            item.meta.display_title(),
            item.meta.name
        ));
    }

    fn save_settings_modal(&mut self, sm: &SettingsModal) {
        let old_ws = self.config.resolved_workspace_dir();
        self.config.workspace_dir = sm.workspace_dir.trim().to_string();
        self.config.default_harness = sm.default_harness.clone();
        self.draft_harness = sm.default_harness.clone();
        self.config.naming.mode = sm.naming_mode.clone();
        self.config.naming.custom_base_url = sm.custom_base_url.trim().to_string();
        self.config.naming.custom_model = sm.custom_model.trim().to_string();
        self.config.naming.custom_api_key_env = sm.custom_api_key_env.trim().to_string();

        let new_ws = self.config.resolved_workspace_dir();
        if new_ws != old_ws {
            self.sessions = load_sessions(&new_ws, &self.config.default_harness);
            self.active_view = ActiveView::Draft;
            self.sidebar_scroll = 0;
        }

        match self.config.save() {
            Ok(()) => self.set_toast("设置已保存"),
            Err(e) => self.set_toast(format!("保存失败: {e}")),
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        if !matches!(self.modal, ModalState::None) {
            self.handle_modal_key(key);
            return;
        }

        let alt = key.modifiers.contains(KeyModifiers::ALT);

        if alt {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('Q') => {
                    self.should_quit = true;
                    return;
                }
                KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.search_active = false;
                    self.active_view = ActiveView::Draft;
                    self.focus = FocusPane::Main;
                    return;
                }
                KeyCode::Char('b') | KeyCode::Char('B') => {
                    self.sidebar_visible = !self.sidebar_visible;
                    return;
                }
                KeyCode::Char('/') => {
                    self.sidebar_visible = true;
                    self.search_active = true;
                    self.sidebar_scroll = 0;
                    self.focus = FocusPane::Sidebar;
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
                    self.search_active = false;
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

        if self.search_active {
            match key.code {
                KeyCode::Esc => {
                    self.search_active = false;
                    self.search_query.clear();
                    self.sidebar_scroll = 0;
                }
                KeyCode::Enter => {
                    let vis = self.visible_session_indices();
                    if let Some(&first) = vis.first() {
                        self.select_session(first);
                        self.focus = FocusPane::Main;
                    }
                    self.search_active = false;
                }
                KeyCode::Backspace => {
                    self.search_query.pop();
                    self.sidebar_scroll = 0;
                }
                KeyCode::Down => self.switch_relative(1),
                KeyCode::Up => self.switch_relative(-1),
                KeyCode::Char(c) => {
                    self.search_query.push(c);
                    self.sidebar_scroll = 0;
                }
                _ => {}
            }
            return;
        }

        match self.focus {
            FocusPane::Sidebar => self.handle_sidebar_key(key),
            FocusPane::Main => match self.active_view {
                ActiveView::Draft => self.handle_draft_key(key),
                ActiveView::Session(idx) => {
                    let is_exited = self
                        .sessions
                        .get(idx)
                        .map(|s| {
                            s.runtime.is_none() || s.cached_status == SessionStatus::Exited
                        })
                        .unwrap_or(false);
                    if is_exited && key.code == KeyCode::Enter {
                        self.ensure_session_running(idx, true);
                        return;
                    }
                    if let Some(bytes) = key_event_to_vt_bytes(key) {
                        if let Some(item) = self.sessions.get_mut(idx) {
                            if let Some(ref rt) = item.runtime {
                                rt.write_bytes(&bytes);
                                item.meta.last_active_at = now_secs();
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
            KeyCode::Char('/') => {
                self.search_active = true;
                self.sidebar_scroll = 0;
            }
            KeyCode::Char('n') => {
                self.active_view = ActiveView::Draft;
                self.focus = FocusPane::Main;
            }
            KeyCode::Char('p') => {
                if let ActiveView::Session(idx) = self.active_view {
                    self.toggle_pin(idx);
                }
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
            KeyCode::Up => self.draft.move_up(),
            KeyCode::Down => self.draft.move_down(),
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

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let mut next_modal: Option<ModalState> = None;
        let mut toast_msg: Option<String> = None;
        let mut exec_ctx: Option<(usize, usize)> = None;
        let mut do_delete: Option<usize> = None;
        let mut save_sm: Option<SettingsModal> = None;

        match &mut self.modal {
            ModalState::None => {}
            ModalState::ContextMenu { idx, selected, .. } => match key.code {
                KeyCode::Esc => next_modal = Some(ModalState::None),
                KeyCode::Up | KeyCode::Char('k') => {
                    *selected = (*selected + CONTEXT_MENU_COUNT - 1) % CONTEXT_MENU_COUNT;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *selected = (*selected + 1) % CONTEXT_MENU_COUNT;
                }
                KeyCode::Enter => exec_ctx = Some((*idx, *selected)),
                KeyCode::Char('p') | KeyCode::Char('P') => exec_ctx = Some((*idx, 0)),
                KeyCode::Char('r') | KeyCode::Char('R') => exec_ctx = Some((*idx, 1)),
                KeyCode::Char('c') | KeyCode::Char('C') => exec_ctx = Some((*idx, 2)),
                KeyCode::Char('o') | KeyCode::Char('O') => exec_ctx = Some((*idx, 3)),
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    exec_ctx = Some((*idx, CONTEXT_MENU_COUNT - 1))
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
                    save_sm = Some(sm.clone());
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
                            toast_msg = Some(format!("标题已更新 -> {new_title}"));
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
        if let Some(sm) = save_sm {
            self.save_settings_modal(&sm);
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
        let list = self.last_areas.sidebar_list_area;
        if !self.sidebar_visible || !in_rect(list, column, row) {
            return None;
        }
        let rel_y = (row - list.y) as usize;
        let vis = self.visible_session_indices();
        vis.get(self.sidebar_scroll + rel_y).copied()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        // 1. ConfirmDelete modal mouse buttons
        if let ModalState::ConfirmDelete(idx) = self.modal {
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                let (modal, confirm_btn, cancel_btn) = confirm_delete_rects(self.last_frame);
                if in_rect(confirm_btn, mouse.column, mouse.row) {
                    self.modal = ModalState::None;
                    self.delete_session(idx);
                } else if in_rect(cancel_btn, mouse.column, mouse.row)
                    || !in_rect(modal, mouse.column, mouse.row)
                {
                    self.modal = ModalState::None;
                }
            }
            return;
        }

        // 2. Settings modal mouse clicks
        if let ModalState::Settings(mut sm) = self.modal.clone() {
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                let (modal, fields, save_btn, cancel_btn) = settings_modal_rects(self.last_frame);
                if in_rect(save_btn, mouse.column, mouse.row) {
                    self.modal = ModalState::None;
                    self.save_settings_modal(&sm);
                    return;
                }
                if in_rect(cancel_btn, mouse.column, mouse.row)
                    || !in_rect(modal, mouse.column, mouse.row)
                {
                    self.modal = ModalState::None;
                    return;
                }
                for (i, r) in fields.iter().enumerate() {
                    if in_rect(*r, mouse.column, mouse.row) {
                        sm.field = i;
                        if i == 1 {
                            let names = self.config.harness_names();
                            if !names.is_empty() {
                                let pos = names
                                    .iter()
                                    .position(|n| n == &sm.default_harness)
                                    .unwrap_or(0);
                                sm.default_harness = names[(pos + 1) % names.len()].clone();
                            }
                        } else if i == 2 {
                            sm.naming_mode = match sm.naming_mode {
                                NamingMode::Inherit => NamingMode::Custom,
                                NamingMode::Custom => NamingMode::Inherit,
                            };
                        }
                        self.modal = ModalState::Settings(sm);
                        return;
                    }
                }
            }
            return;
        }

        // 3. ContextMenu mouse clicks + hover highlight
        if let ModalState::ContextMenu { idx, x, y, .. } = self.modal {
            let area = context_menu_rect(x, y, self.last_frame);
            match mouse.kind {
                MouseEventKind::Moved => {
                    if mouse.column > area.x
                        && mouse.column + 1 < area.x + area.width
                        && mouse.row > area.y
                        && mouse.row + 1 < area.y + area.height
                    {
                        let item_idx = (mouse.row - area.y - 1) as usize;
                        if item_idx < CONTEXT_MENU_COUNT {
                            self.modal = ModalState::ContextMenu {
                                idx,
                                x,
                                y,
                                selected: item_idx,
                            };
                        }
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if mouse.column > area.x
                        && mouse.column + 1 < area.x + area.width
                        && mouse.row > area.y
                        && mouse.row + 1 < area.y + area.height
                    {
                        let item_idx = (mouse.row - area.y - 1) as usize;
                        if item_idx < CONTEXT_MENU_COUNT {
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
                            selected: CONTEXT_MENU_COUNT - 1,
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
                        selected: CONTEXT_MENU_COUNT - 1,
                    };
                    return;
                }
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if in_rect(self.last_areas.header_toggle_btn, mouse.column, mouse.row) {
                    self.sidebar_visible = !self.sidebar_visible;
                    return;
                }
                if self.sidebar_visible
                    && in_rect(self.last_areas.sidebar_settings_btn, mouse.column, mouse.row)
                {
                    self.modal = ModalState::Settings(SettingsModal::from_config(&self.config));
                    return;
                }
                if self.sidebar_visible
                    && in_rect(self.last_areas.sidebar_new_btn, mouse.column, mouse.row)
                {
                    self.active_view = ActiveView::Draft;
                    self.focus = FocusPane::Main;
                    return;
                }
                if let Some(idx) = self.sidebar_session_at(mouse.column, mouse.row) {
                    self.select_session(idx);
                    self.focus = FocusPane::Main;
                    return;
                }
                if self.active_view == ActiveView::Draft {
                    if in_rect(self.last_areas.draft_harness_btn, mouse.column, mouse.row) {
                        self.cycle_draft_harness();
                        return;
                    }
                    if in_rect(self.last_areas.draft_submit_btn, mouse.column, mouse.row) {
                        self.trigger_draft_launch();
                        return;
                    }
                }
                self.focus = FocusPane::Main;
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::Up(_) | MouseEventKind::Drag(_) => {
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::ScrollUp => {
                let sb = self.last_areas.sidebar;
                if self.sidebar_visible && in_rect(sb, mouse.column, mouse.row) {
                    self.sidebar_scroll = self.sidebar_scroll.saturating_sub(1);
                } else {
                    self.handle_pty_scroll(mouse, true);
                }
            }
            MouseEventKind::ScrollDown => {
                let sb = self.last_areas.sidebar;
                if self.sidebar_visible && in_rect(sb, mouse.column, mouse.row) {
                    let vis_len = self.visible_session_indices().len();
                    if self.sidebar_scroll + 1 < vis_len {
                        self.sidebar_scroll += 1;
                    }
                } else {
                    self.handle_pty_scroll(mouse, false);
                }
            }
            _ => {}
        }
    }

    fn forward_mouse_to_pty(&self, mouse: MouseEvent) {
        let ActiveView::Session(idx) = self.active_view else {
            return;
        };
        let pty = self.last_areas.pty_area;
        if !in_rect(pty, mouse.column, mouse.row) {
            return;
        }
        let Some(item) = self.sessions.get(idx) else {
            return;
        };
        let Some(ref rt) = item.runtime else {
            return;
        };
        let wants_mouse = rt
            .parser
            .lock()
            .map(|p| p.screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None)
            .unwrap_or(false);
        if !wants_mouse {
            return;
        }

        let cx = (mouse.column - pty.x) + 1;
        let cy = (mouse.row - pty.y) + 1;
        let seq = match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => Some(format!("\x1b[<0;{cx};{cy}M")),
            MouseEventKind::Down(MouseButton::Middle) => Some(format!("\x1b[<1;{cx};{cy}M")),
            MouseEventKind::Down(MouseButton::Right) => Some(format!("\x1b[<2;{cx};{cy}M")),
            MouseEventKind::Up(MouseButton::Left) => Some(format!("\x1b[<0;{cx};{cy}m")),
            MouseEventKind::Up(MouseButton::Middle) => Some(format!("\x1b[<1;{cx};{cy}m")),
            MouseEventKind::Up(MouseButton::Right) => Some(format!("\x1b[<2;{cx};{cy}m")),
            MouseEventKind::Drag(MouseButton::Left) => Some(format!("\x1b[<32;{cx};{cy}M")),
            _ => None,
        };
        if let Some(s) = seq {
            rt.write_bytes(s.as_bytes());
        }
    }

    fn handle_pty_scroll(&self, mouse: MouseEvent, up: bool) {
        let ActiveView::Session(idx) = self.active_view else {
            return;
        };
        let Some(item) = self.sessions.get(idx) else {
            return;
        };
        let Some(ref rt) = item.runtime else {
            return;
        };
        let pty = self.last_areas.pty_area;
        if let Ok(mut parser) = rt.parser.lock() {
            let screen = parser.screen();
            if screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None {
                let cx = mouse.column.saturating_sub(pty.x) + 1;
                let cy = mouse.row.saturating_sub(pty.y) + 1;
                let code = if up { 64 } else { 65 };
                drop(parser);
                rt.write_bytes(format!("\x1b[<{code};{cx};{cy}M").as_bytes());
                return;
            }
            if !screen.alternate_screen() {
                let cur = screen.scrollback();
                let next = if up {
                    cur.saturating_add(3)
                } else {
                    cur.saturating_sub(3)
                };
                parser.set_scrollback(next);
                return;
            }
        }
        rt.write_bytes(if up { b"\x1b[5~" } else { b"\x1b[6~" });
    }

    fn handle_paste(&mut self, text: String) {
        let clean_single = text.replace(['\r', '\n'], "");
        match &mut self.modal {
            ModalState::Settings(sm) => {
                match sm.field {
                    0 => sm.workspace_dir.push_str(&clean_single),
                    3 => sm.custom_base_url.push_str(&clean_single),
                    4 => sm.custom_model.push_str(&clean_single),
                    5 => sm.custom_api_key_env.push_str(&clean_single),
                    _ => {}
                }
                return;
            }
            ModalState::Rename { input, .. } => {
                input.push_str(&clean_single);
                return;
            }
            ModalState::None => {}
            _ => return,
        }

        if self.search_active {
            self.search_query.push_str(&clean_single);
            self.sidebar_scroll = 0;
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

fn in_rect(r: Rect, col: u16, row: u16) -> bool {
    r.width > 0 && r.height > 0 && col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

fn main() -> io::Result<()> {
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
             Shortcuts: Alt+N new | Alt+J/K switch | Alt+/ search | Alt+M harness | Alt+B sidebar | Alt+, settings | Alt+Q quit",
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
            Some(ep) => println!(
                "naming:    {} -> {} (model: {})",
                ep.source_label, ep.base_url, ep.model
            ),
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

        for item in &mut app.sessions {
            let _ = item.status();
        }

        let size = terminal.size()?;
        let total = Rect::new(0, 0, size.width, size.height);
        app.last_frame = total;
        let new_areas = compute_layout(total, app.sidebar_visible, app.search_active);
        if new_areas.pty_area != app.last_areas.pty_area {
            app.last_areas = new_areas;
            app.resize_active_pty();
        } else {
            app.last_areas = new_areas;
        }

        let visible_indices = app.visible_session_indices();
        let naming_ms = app
            .pending_launch
            .as_ref()
            .map(|p| p.started.elapsed().as_millis());
        let toast = app.current_toast().map(|s| s.to_string());

        terminal.draw(|frame| {
            let rs = RenderState {
                config: &app.config,
                sessions: &app.sessions,
                visible_indices: &visible_indices,
                search_active: app.search_active,
                search_query: &app.search_query,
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

/// Copy text to system clipboard via OSC 52 (works both locally and over SSH).
fn copy_to_clipboard_osc52(text: &str) {
    let encoded = base64_encode(text.as_bytes());
    let mut stdout = io::stdout();
    let _ = write!(stdout, "\x1b]52;c;{encoded}\x07");
    let _ = stdout.flush();
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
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
        .map(|c| {
            if c == '/' || c == '\\' || c == ':' {
                '-'
            } else {
                c
            }
        })
        .collect();
    let candidate = sessions_root.join(format!("--{encoded}--"));
    if candidate.is_dir() {
        let _ = fs::remove_dir_all(candidate);
    }
}
