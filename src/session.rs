use crate::config::{HarnessConfig, PromptMode, QcinConfig};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrollbackLine {
    pub line_no: usize,
    pub scrollback_offset: usize,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Working,
    Blocked,
    Idle,
    Dormant,
    Exited,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMeta {
    pub name: String,
    #[serde(default)]
    pub title: String,
    pub harness: String,
    pub created_at: u64,
    pub last_active_at: u64,
    #[serde(default)]
    pub pinned: bool,
    /// Present when attached to an existing external project directory (e.g. `qcin --dir .`).
    /// External directories are never deleted on session removal.
    #[serde(default)]
    pub custom_path: Option<String>,
}

impl SessionMeta {
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.name
        } else {
            &self.title
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedState {
    sessions: HashMap<String, SessionMeta>,
}

pub struct SessionRuntime {
    pub parser: Arc<Mutex<vt100::Parser>>,
    pub writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    pub alive: Arc<AtomicBool>,
    pub last_output_ms: Arc<AtomicU64>,
    pub dirty_gen: Arc<AtomicU64>,
    pub output_log: Arc<Mutex<VecDeque<String>>>,
    pub cols: u16,
    pub rows: u16,
}

impl SessionRuntime {
    pub fn dirty_generation(&self) -> u64 {
        self.dirty_gen.load(Ordering::Acquire)
    }

    pub fn write_bytes(&self, bytes: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(20);
        let rows = rows.max(5);
        if self.cols == cols && self.rows == rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
        if let Ok(mut p) = self.parser.lock() {
            p.set_size(rows, cols);
        }
        self.dirty_gen.fetch_add(1, Ordering::Release);
    }

    pub fn poll_status(&mut self) -> SessionStatus {
        if let Ok(Some(_)) = self.child.try_wait() {
            self.alive.store(false, Ordering::Relaxed);
            return SessionStatus::Exited;
        }
        if !self.alive.load(Ordering::Relaxed) {
            return SessionStatus::Exited;
        }
        let now = now_millis();
        let last = self.last_output_ms.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 1400 {
            return SessionStatus::Working;
        }

        if let Ok(p) = self.parser.lock() {
            let screen = p.screen();
            let contents = screen.contents();
            let tail: Vec<&str> = contents
                .lines()
                .rev()
                .filter(|l| !l.trim().is_empty())
                .take(8)
                .collect();
            let joined = tail.join("\n");
            if is_blocked_prompt(&joined) {
                return SessionStatus::Blocked;
            }
            if is_working_indicator(&joined) {
                return SessionStatus::Working;
            }
        }
        SessionStatus::Idle
    }

    pub fn kill(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        let _ = self.child.kill();
    }

    pub fn dump_screen_text(&self) -> String {
        if let Ok(p) = self.parser.lock() {
            let contents = p.screen().contents();
            let lines: Vec<&str> = contents.lines().map(|l| l.trim_end()).collect();
            let trimmed = lines.join("\n").trim().to_string();
            return trimmed;
        }
        String::new()
    }

    /// Snapshot searchable scrollback lines (ANSI-stripped 2000-line stream log + live VT100 screen).
    pub fn capture_scrollback_lines(&self) -> Vec<ScrollbackLine> {
        let mut lines: Vec<ScrollbackLine> = Vec::new();
        let (rows, max_safe_sb) = if let Ok(mut p) = self.parser.lock() {
            let orig_sb = p.screen().scrollback();
            let rows = p.screen().size().0 as usize;
            p.set_scrollback(rows);
            let clamped = p.screen().scrollback().min(rows);
            p.set_scrollback(orig_sb);
            (rows.max(1), clamped)
        } else {
            (24, 0)
        };

        if let Ok(log) = self.output_log.lock() {
            let total = log.len();
            for (idx, text) in log.iter().enumerate() {
                let dist_from_bottom = total.saturating_sub(idx + 1);
                let target_sb = if dist_from_bottom >= rows {
                    dist_from_bottom.saturating_sub(rows / 2).min(max_safe_sb)
                } else {
                    0
                };
                lines.push(ScrollbackLine {
                    line_no: idx + 1,
                    scrollback_offset: target_sb,
                    text: text.clone(),
                });
            }
        }

        // Also include any visible live screen lines not already at the tail (handles TUI redraws)
        if let Ok(p) = self.parser.lock() {
            let contents = p.screen().contents();
            let mut next_no = lines.len() + 1;
            for raw in contents.lines() {
                let trimmed = raw.trim_end();
                if trimmed.is_empty() {
                    continue;
                }
                if lines.iter().rev().take(40).any(|l| l.text == trimmed) {
                    continue;
                }
                lines.push(ScrollbackLine {
                    line_no: next_no,
                    scrollback_offset: 0,
                    text: trimmed.to_string(),
                });
                next_no += 1;
            }
        }
        lines
    }

    pub fn jump_to_scrollback(&self, offset: usize) {
        if let Ok(mut p) = self.parser.lock() {
            // Clamp to viewport rows to avoid vt100 0.15 visible_rows() underflow
            let safe = offset.min(p.screen().size().0 as usize);
            p.set_scrollback(safe);
        }
        self.dirty_gen.fetch_add(1, Ordering::Release);
    }
}

/// Strip ANSI CSI / OSC / ESC control sequences from raw PTY output into clean searchable lines.
pub fn append_stripped_pty_lines(log: &mut VecDeque<String>, pending: &mut String, chunk: &[u8]) {
    const MAX_LOG_LINES: usize = 2000;
    let text = String::from_utf8_lossy(chunk);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' => match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            },
            '\n' => {
                let trimmed = pending.trim_end();
                if !trimmed.is_empty() {
                    if log.back().map(|s| s.as_str()) != Some(trimmed) {
                        log.push_back(trimmed.to_string());
                        if log.len() > MAX_LOG_LINES {
                            log.pop_front();
                        }
                    }
                }
                pending.clear();
            }
            '\r' => {
                // Overwrite current line on carriage return if followed by non-newline content
                if chars.peek() != Some(&'\n') {
                    pending.clear();
                }
            }
            c if !c.is_control() || c == '\t' => {
                if pending.len() < 4096 {
                    pending.push(c);
                }
            }
            _ => {}
        }
    }
}

/// Filter scrollback lines newest-first using case-insensitive substring matching.
pub fn search_scrollback_lines<'a>(
    lines: &'a [ScrollbackLine],
    query: &str,
) -> Vec<&'a ScrollbackLine> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return lines.iter().rev().collect();
    }
    lines
        .iter()
        .rev()
        .filter(|l| l.text.to_ascii_lowercase().contains(&q))
        .collect()
}

impl Drop for SessionRuntime {
    fn drop(&mut self) {
        self.kill();
    }
}

pub struct SessionItem {
    pub meta: SessionMeta,
    pub path: PathBuf,
    pub runtime: Option<SessionRuntime>,
    pub cached_status: SessionStatus,
    pub has_unread: bool,
}

impl SessionItem {
    pub fn is_external(&self) -> bool {
        self.meta.custom_path.is_some()
    }

    pub fn status(&mut self) -> SessionStatus {
        if let Some(ref mut rt) = self.runtime {
            let st = rt.poll_status();
            self.cached_status = st;
            st
        } else {
            self.cached_status = SessionStatus::Dormant;
            SessionStatus::Dormant
        }
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn sort_sessions(items: &mut [SessionItem]) {
    items.sort_by(|a, b| {
        b.meta
            .pinned
            .cmp(&a.meta.pinned)
            .then_with(|| b.meta.last_active_at.cmp(&a.meta.last_active_at))
    });
}

pub fn load_sessions(workspace_dir: &Path, default_harness: &str) -> Vec<SessionItem> {
    let _ = fs::create_dir_all(workspace_dir);
    let state_path = QcinConfig::state_path();
    let persisted: PersistedState = fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut items = Vec::new();
    if let Ok(entries) = fs::read_dir(workspace_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or_else(now_secs);

            let meta = persisted
                .sessions
                .get(name)
                .cloned()
                .unwrap_or_else(|| SessionMeta {
                    name: name.to_string(),
                    title: name.to_string(),
                    harness: default_harness.to_string(),
                    created_at: mtime,
                    last_active_at: mtime,
                    pinned: false,
                    custom_path: None,
                });

            items.push(SessionItem {
                meta,
                path,
                runtime: None,
                cached_status: SessionStatus::Dormant,
                has_unread: false,
            });
        }
    }

    // Also restore persisted externally-attached project directories if they still exist
    for meta in persisted.sessions.values() {
        let Some(ref raw_path) = meta.custom_path else {
            continue;
        };
        let ext_path = PathBuf::from(raw_path);
        if !ext_path.is_dir() {
            continue;
        }
        if items.iter().any(|it| it.meta.name == meta.name || it.path == ext_path) {
            continue;
        }
        items.push(SessionItem {
            meta: meta.clone(),
            path: ext_path,
            runtime: None,
            cached_status: SessionStatus::Dormant,
            has_unread: false,
        });
    }

    sort_sessions(&mut items);
    items
}

pub fn save_sessions(items: &[SessionItem]) {
    let state_path = QcinConfig::state_path();
    if let Some(parent) = state_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut persisted = PersistedState::default();
    for item in items {
        persisted
            .sessions
            .insert(item.meta.name.clone(), item.meta.clone());
    }
    if let Ok(json) = serde_json::to_string_pretty(&persisted) {
        let _ = fs::write(state_path, json);
    }
}

pub fn spawn_harness_pty(
    dir: &Path,
    harness: &HarnessConfig,
    cols: u16,
    rows: u16,
    initial_prompt: Option<&str>,
    is_resume: bool,
) -> Result<SessionRuntime, String> {
    let mut args: Vec<String> = Vec::new();
    args.extend(harness.extra_args.iter().cloned());
    if is_resume {
        args.extend(harness.resume_args.iter().cloned());
    } else if let Some(prompt) = initial_prompt {
        if harness.prompt_mode == PromptMode::Arg && !prompt.trim().is_empty() {
            args.push(prompt.to_string());
        }
    }

    let cmd = build_cross_platform_command(&harness.cmd, &args);
    let rt = spawn_pty_command(dir, cmd, &harness.cmd, cols, rows)?;

    if !is_resume {
        if let Some(prompt) = initial_prompt {
            if harness.prompt_mode == PromptMode::Paste && !prompt.trim().is_empty() {
                let w_clone = Arc::clone(&rt.writer);
                let prompt_owned = prompt.to_string();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(900));
                    if let Ok(mut w) = w_clone.lock() {
                        let _ = w.write_all(b"\x1b[200~");
                        let _ = w.write_all(prompt_owned.as_bytes());
                        let _ = w.write_all(b"\x1b[201~\r");
                        let _ = w.flush();
                    }
                });
            }
        }
    }

    Ok(rt)
}

/// Resolve the user's preferred interactive shell across Linux, macOS, and Windows.
pub fn default_user_shell() -> String {
    #[cfg(windows)]
    {
        if let Ok(comspec) = std::env::var("COMSPEC") {
            if !comspec.trim().is_empty() {
                return comspec;
            }
        }
        "powershell.exe".to_string()
    }
    #[cfg(not(windows))]
    {
        if let Ok(shell) = std::env::var("SHELL") {
            if !shell.trim().is_empty() {
                return shell;
            }
        }
        "/bin/sh".to_string()
    }
}

/// Spawn a lightweight interactive scratch shell PTY in `dir` (for `Alt+T` quick terminal).
pub fn spawn_shell_pty(dir: &Path, cols: u16, rows: u16) -> Result<SessionRuntime, String> {
    let shell = default_user_shell();
    let cmd = CommandBuilder::new(&shell);
    spawn_pty_command(dir, cmd, &shell, cols, rows)
}

fn spawn_pty_command(
    dir: &Path,
    mut cmd: CommandBuilder,
    label: &str,
    cols: u16,
    rows: u16,
) -> Result<SessionRuntime, String> {
    let cols = cols.max(20);
    let rows = rows.max(5);

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("openpty failed: {e}"))?;

    cmd.cwd(dir);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");

    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("failed to spawn '{label}': {e}"))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("pty reader clone failed: {e}"))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|e| format!("pty writer take failed: {e}"))?;
    let writer = Arc::new(Mutex::new(writer));

    let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, 2000)));
    let alive = Arc::new(AtomicBool::new(true));
    let last_output_ms = Arc::new(AtomicU64::new(now_millis()));
    let dirty_gen = Arc::new(AtomicU64::new(1));
    let output_log = Arc::new(Mutex::new(VecDeque::with_capacity(256)));

    let parser_bg = Arc::clone(&parser);
    let alive_bg = Arc::clone(&alive);
    let last_out_bg = Arc::clone(&last_output_ms);
    let dirty_gen_bg = Arc::clone(&dirty_gen);
    let output_log_bg = Arc::clone(&output_log);

    // Background reader thread with Synchronized Output (DEC 2026) anti-flicker coalescing
    thread::spawn(move || {
        const SYNC_START: &[u8] = b"\x1b[?2026h";
        const SYNC_END: &[u8] = b"\x1b[?2026l";
        const MAX_SYNC_BUF: usize = 256 * 1024;

        let mut buf = [0u8; 32768];
        let mut sync_buf: Vec<u8> = Vec::new();
        let mut log_pending = String::new();
        let mut in_sync = false;

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let chunk = &buf[..n];
                    last_out_bg.store(now_millis(), Ordering::Relaxed);
                    if let Ok(mut log) = output_log_bg.lock() {
                        append_stripped_pty_lines(&mut log, &mut log_pending, chunk);
                    }

                    if !in_sync {
                        if let Some(pos) = find_subslice(chunk, SYNC_START) {
                            let before = &chunk[..pos];
                            if !before.is_empty() {
                                if let Ok(mut p) = parser_bg.lock() {
                                    p.process(before);
                                }
                                dirty_gen_bg.fetch_add(1, Ordering::Release);
                            }
                            sync_buf.clear();
                            sync_buf.extend_from_slice(&chunk[pos..]);
                            if find_subslice(&sync_buf, SYNC_END).is_some()
                                || sync_buf.len() > MAX_SYNC_BUF
                            {
                                if let Ok(mut p) = parser_bg.lock() {
                                    p.process(&sync_buf);
                                }
                                dirty_gen_bg.fetch_add(1, Ordering::Release);
                                sync_buf.clear();
                            } else {
                                in_sync = true;
                            }
                        } else {
                            if let Ok(mut p) = parser_bg.lock() {
                                p.process(chunk);
                            }
                            dirty_gen_bg.fetch_add(1, Ordering::Release);
                        }
                    } else {
                        sync_buf.extend_from_slice(chunk);
                        if find_subslice(&sync_buf, SYNC_END).is_some()
                            || sync_buf.len() > MAX_SYNC_BUF
                        {
                            if let Ok(mut p) = parser_bg.lock() {
                                p.process(&sync_buf);
                            }
                            dirty_gen_bg.fetch_add(1, Ordering::Release);
                            sync_buf.clear();
                            in_sync = false;
                        }
                    }
                }
                Err(_) => break,
            }
        }
        if !sync_buf.is_empty() {
            if let Ok(mut p) = parser_bg.lock() {
                p.process(&sync_buf);
            }
        }
        alive_bg.store(false, Ordering::Relaxed);
        dirty_gen_bg.fetch_add(1, Ordering::Release);
    });

    Ok(SessionRuntime {
        parser,
        writer,
        master: pair.master,
        child,
        alive,
        last_output_ms,
        dirty_gen,
        output_log,
        cols,
        rows,
    })
}

fn build_cross_platform_command(program: &str, args: &[String]) -> CommandBuilder {
    #[cfg(windows)]
    {
        let mut cmd = CommandBuilder::new("cmd.exe");
        cmd.arg("/C");
        cmd.arg(program);
        for a in args {
            cmd.arg(a);
        }
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = CommandBuilder::new(program);
        for a in args {
            cmd.arg(a);
        }
        cmd
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn is_blocked_prompt(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("[y/n]")
        || lower.contains("(y/n)")
        || lower.contains("approve")
        || lower.contains("allow once")
        || lower.contains("press enter to continue")
        || lower.contains("do you want to")
}

fn is_working_indicator(text: &str) -> bool {
    const SPINNERS: &[char] = &['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    if text.chars().any(|c| SPINNERS.contains(&c)) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    lower.contains("working") || lower.contains("thinking")
}

pub fn format_relative_time(ts_secs: u64) -> String {
    let diff = now_secs().saturating_sub(ts_secs);
    if diff < 60 {
        "now".to_string()
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86400 {
        format!("{}h", diff / 3600)
    } else {
        format!("{}d", diff / 86400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_user_shell_returns_non_empty_executable() {
        let sh = default_user_shell();
        assert!(!sh.trim().is_empty());
    }

    #[test]
    fn stripped_pty_log_removes_ansi_and_caps_at_2000_lines() {
        let mut log = VecDeque::new();
        let mut pending = String::new();
        let raw = b"\x1b[32m\xe2\x9c\x93 Build OK\x1b[0m\r\n\x1b]0;window title\x07\x1b[1;36mLine 2\x1b[0m\n";
        append_stripped_pty_lines(&mut log, &mut pending, raw);
        assert_eq!(log.len(), 2);
        assert_eq!(log[0], "✓ Build OK");
        assert_eq!(log[1], "Line 2");

        for i in 0..2100 {
            append_stripped_pty_lines(&mut log, &mut pending, format!("row-{i}\n").as_bytes());
        }
        assert_eq!(log.len(), 2000);
        assert_eq!(log.back().map(|s| s.as_str()), Some("row-2099"));
    }

    #[test]
    fn search_scrollback_matches_case_insensitively_and_handles_cjk() {
        let lines = vec![
            ScrollbackLine {
                line_no: 1,
                scrollback_offset: 20,
                text: "Error: Connection Timeout".to_string(),
            },
            ScrollbackLine {
                line_no: 2,
                scrollback_offset: 10,
                text: "正在重构终端渲染引擎".to_string(),
            },
            ScrollbackLine {
                line_no: 3,
                scrollback_offset: 0,
                text: "all tests passed".to_string(),
            },
        ];

        // Empty query returns newest-first
        let all = search_scrollback_lines(&lines, "");
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].line_no, 3);

        // Case-insensitive ASCII match
        let err = search_scrollback_lines(&lines, "timeout");
        assert_eq!(err.len(), 1);
        assert_eq!(err[0].line_no, 1);

        // CJK match
        let cn = search_scrollback_lines(&lines, "渲染引擎");
        assert_eq!(cn.len(), 1);
        assert_eq!(cn[0].line_no, 2);
    }
}
