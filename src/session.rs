use crate::config::{HarnessConfig, PromptMode, QcinConfig};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU16, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrippedLogLine {
    pub text: String,
    pub osc8_uris: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrollbackLine {
    pub line_no: usize,
    pub scrollback_offset: usize,
    pub text: String,
    pub osc8_uris: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputAnchorKind {
    FileLocation {
        path: String,
        line: Option<usize>,
        col: Option<usize>,
    },
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputAnchor {
    pub kind: OutputAnchorKind,
    pub label: String,
    pub from_osc8: bool,
}

impl OutputAnchor {
    pub fn inject_token(&self) -> String {
        match &self.kind {
            OutputAnchorKind::FileLocation { path, line, .. } => {
                let quoted = if path.contains(' ') {
                    format!("\"{path}\"")
                } else {
                    path.clone()
                };
                if let Some(l) = line {
                    format!("@{quoted}:{l}")
                } else {
                    format!("@{quoted}")
                }
            }
            OutputAnchorKind::Url(u) => u.clone(),
        }
    }

    pub fn file_location(&self) -> Option<(&str, Option<usize>)> {
        match &self.kind {
            OutputAnchorKind::FileLocation { path, line, .. } => Some((path.as_str(), *line)),
            OutputAnchorKind::Url(_) => None,
        }
    }

    pub fn is_url(&self) -> bool {
        matches!(self.kind, OutputAnchorKind::Url(_))
    }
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
    /// Optional explicit harness session ID or `.jsonl` file path for imported conversations
    /// (e.g. Pi `--session <path|id>`, Codex `resume <id>`, Claude `--resume <id>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_session_id: Option<String>,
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

const OSC133_NONE: u8 = 0;
const OSC133_EXECUTING: u8 = 1;
const OSC133_READY: u8 = 2;
const OSC133_FAILED: u8 = 3;
const OSC133_NO_EXIT: i32 = i32::MIN;

/// Native terminal progress state reported via `OSC 9;4;<state>[;<progress>]`
/// (supported by Cargo, Windows Terminal, Ghostty, Kitty, WezTerm, ConEmu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OscProgress {
    #[default]
    Hidden,
    Normal(u8),
    Error(u8),
    Indeterminate,
    Paused(u8),
}

impl OscProgress {
    pub fn to_packed(self) -> u16 {
        match self {
            Self::Hidden => 0,
            Self::Normal(p) => (1u16 << 8) | u16::from(p.min(100)),
            Self::Error(p) => (2u16 << 8) | u16::from(p.min(100)),
            Self::Indeterminate => 3u16 << 8,
            Self::Paused(p) => (4u16 << 8) | u16::from(p.min(100)),
        }
    }

    pub fn from_packed(raw: u16) -> Self {
        let state = (raw >> 8) as u8;
        let pct = ((raw & 0xff) as u8).min(100);
        match state {
            1 => Self::Normal(pct),
            2 => Self::Error(pct),
            3 => Self::Indeterminate,
            4 => Self::Paused(pct),
            _ => Self::Hidden,
        }
    }

    /// Encode as an `OSC 9;4` escape sequence terminated with ST (`ESC \`) for host terminal passthrough.
    pub fn to_osc94_sequence(self) -> String {
        match self {
            Self::Hidden => "\x1b]9;4;0;0\x1b\\".to_string(),
            Self::Normal(p) => format!("\x1b]9;4;1;{}\x1b\\", p.min(100)),
            Self::Error(p) => format!("\x1b]9;4;2;{}\x1b\\", p.min(100)),
            Self::Indeterminate => "\x1b]9;4;3;0\x1b\\".to_string(),
            Self::Paused(p) => format!("\x1b]9;4;4;{}\x1b\\", p.min(100)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Osc133Event {
    PromptStart,
    InputStart,
    CommandStart,
    CommandDone(Option<i32>),
    Progress(OscProgress),
}

/// Streaming zero-dependency OSC 133 (`A/B/C/D[;exit_code]`) semantic shell marker scanner.
/// Handles split chunks, both `BEL` (`\x07`) and `ST` (`\x1b\\`) terminators, and bounded tail memory.
#[derive(Debug, Default)]
pub struct Osc133Scanner {
    tail: Vec<u8>,
}

impl Osc133Scanner {
    const MAX_TAIL: usize = 64;

    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Osc133Event> {
        if self.tail.is_empty() && !chunk.contains(&0x1b) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let combined: std::borrow::Cow<'_, [u8]> = if self.tail.is_empty() {
            std::borrow::Cow::Borrowed(chunk)
        } else {
            let mut v = Vec::with_capacity(self.tail.len() + chunk.len());
            v.extend_from_slice(&self.tail);
            v.extend_from_slice(chunk);
            self.tail.clear();
            std::borrow::Cow::Owned(v)
        };

        let mut i = 0;
        while i < combined.len() {
            if combined[i] != 0x1b {
                i += 1;
                continue;
            }
            // Both `\x1b]133;` (OSC 133) and `\x1b]9;4;` (OSC 9;4 progress) are 6-byte prefixes.
            if i + 6 > combined.len() {
                let rem = &combined[i..];
                if b"\x1b]133;".starts_with(rem) || b"\x1b]9;4;".starts_with(rem) {
                    self.tail.extend_from_slice(rem);
                }
                break;
            }
            let prefix = &combined[i..i + 6];
            let is_osc133 = prefix == b"\x1b]133;";
            let is_osc94 = !is_osc133 && prefix == b"\x1b]9;4;";
            if !is_osc133 && !is_osc94 {
                i += 1;
                continue;
            }
            // Scan for terminator: BEL (0x07) or ST (0x1b 0x5c)
            let payload_start = i + 6;
            let mut j = payload_start;
            let mut found: Option<(usize, usize)> = None;
            while j < combined.len() && j.saturating_sub(payload_start) < Self::MAX_TAIL {
                if combined[j] == 0x07 {
                    found = Some((j, j + 1));
                    break;
                }
                if combined[j] == 0x1b {
                    if j + 1 < combined.len() {
                        if combined[j + 1] == b'\\' {
                            found = Some((j, j + 2));
                            break;
                        }
                    } else {
                        // Trailing ESC might be start of ST split across chunks
                        self.tail.extend_from_slice(&combined[i..]);
                        return out;
                    }
                }
                j += 1;
            }
            if let Some((payload_end, next_i)) = found {
                if let Ok(payload) = std::str::from_utf8(&combined[payload_start..payload_end]) {
                    if is_osc133 {
                        if let Some(ev) = parse_osc133_payload(payload) {
                            out.push(ev);
                        }
                    } else if let Some(prog) = parse_osc94_payload(payload) {
                        out.push(Osc133Event::Progress(prog));
                    }
                }
                i = next_i;
            } else if j == combined.len() && combined.len().saturating_sub(i) <= Self::MAX_TAIL {
                // Incomplete OSC 133 sequence at end of chunk: keep tail for next chunk
                self.tail.extend_from_slice(&combined[i..]);
                break;
            } else {
                // Malformed/overlong unterminated OSC: skip prefix and continue
                i += 6;
            }
        }
        out
    }
}

fn parse_osc94_payload(payload: &str) -> Option<OscProgress> {
    let mut parts = payload.split(';');
    let state = parts.next()?.trim().parse::<u8>().ok()?;
    let pct = parts
        .next()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .map_or(0, |v| v.min(100) as u8);
    match state {
        0 => Some(OscProgress::Hidden),
        1 => Some(OscProgress::Normal(pct)),
        2 => Some(OscProgress::Error(pct)),
        3 => Some(OscProgress::Indeterminate),
        4 => Some(OscProgress::Paused(pct)),
        _ => None,
    }
}

fn parse_osc133_payload(payload: &str) -> Option<Osc133Event> {
    let mut parts = payload.split(';');
    let kind = parts.next()?.trim();
    match kind {
        "A" => Some(Osc133Event::PromptStart),
        "B" => Some(Osc133Event::InputStart),
        "C" => Some(Osc133Event::CommandStart),
        "D" => {
            let exit_code = parts
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|s| s.parse::<i32>().ok());
            Some(Osc133Event::CommandDone(exit_code))
        }
        _ => None,
    }
}

pub fn resolve_status_with_osc133(
    osc_state: u8,
    idle_ms: u64,
    screen_tail: &[&str],
) -> SessionStatus {
    match osc_state {
        OSC133_FAILED => SessionStatus::Blocked,
        OSC133_EXECUTING => SessionStatus::Working,
        OSC133_READY => {
            if classify_screen_status(screen_tail, idle_ms) == SessionStatus::Blocked {
                SessionStatus::Blocked
            } else if idle_ms < 150 {
                SessionStatus::Working
            } else {
                SessionStatus::Idle
            }
        }
        _ => {
            if idle_ms < 1200 {
                SessionStatus::Working
            } else {
                classify_screen_status(screen_tail, idle_ms)
            }
        }
    }
}

pub struct SessionRuntime {
    pub parser: Arc<Mutex<vt100::Parser>>,
    pub writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    pub alive: Arc<AtomicBool>,
    pub last_output_ms: Arc<AtomicU64>,
    pub dirty_gen: Arc<AtomicU64>,
    pub output_log: Arc<Mutex<VecDeque<StrippedLogLine>>>,
    pub osc133_state: Arc<AtomicU8>,
    pub osc133_last_exit: Arc<AtomicI32>,
    pub osc_progress: Arc<AtomicU16>,
    pub cols: u16,
    pub rows: u16,
    cached_status_gen: u64,
    cached_status_osc: u8,
    cached_status_bucket: u8,
    cached_screen_status: SessionStatus,
}

impl SessionRuntime {
    pub fn dirty_generation(&self) -> u64 {
        self.dirty_gen.load(Ordering::Acquire)
    }

    pub fn write_bytes(&self, bytes: &[u8]) {
        // User input acknowledges any prior OSC 133 non-zero exit alert
        let _ = self.osc133_state.compare_exchange(
            OSC133_FAILED,
            OSC133_NONE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        );
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }

    pub fn osc_progress(&self) -> OscProgress {
        OscProgress::from_packed(self.osc_progress.load(Ordering::Acquire))
    }

    pub fn last_nonzero_exit_code(&self) -> Option<i32> {
        if self.osc133_state.load(Ordering::Acquire) == OSC133_FAILED {
            let code = self.osc133_last_exit.load(Ordering::Acquire);
            if code != OSC133_NO_EXIT && code != 0 {
                return Some(code);
            }
        }
        None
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
        let idle_ms = now.saturating_sub(last);
        let osc_state = self.osc133_state.load(Ordering::Acquire);
        if osc_state == OSC133_FAILED {
            return SessionStatus::Blocked;
        }
        if osc_state == OSC133_EXECUTING {
            return SessionStatus::Working;
        }
        if osc_state == OSC133_NONE && idle_ms < 1200 {
            return SessionStatus::Working;
        }

        let gen = self.dirty_gen.load(Ordering::Acquire);
        let idle_bucket: u8 = if idle_ms < 150 {
            0
        } else if idle_ms < 1200 {
            1
        } else {
            2
        };
        if gen == self.cached_status_gen
            && osc_state == self.cached_status_osc
            && idle_bucket == self.cached_status_bucket
        {
            return self.cached_screen_status;
        }

        if let Ok(p) = self.parser.lock() {
            let tail_owned = extract_screen_tail_lines(p.screen(), 8);
            let tail: Vec<&str> = tail_owned.iter().map(String::as_str).collect();
            let resolved = resolve_status_with_osc133(osc_state, idle_ms, &tail);
            self.cached_status_gen = gen;
            self.cached_status_osc = osc_state;
            self.cached_status_bucket = idle_bucket;
            self.cached_screen_status = resolved;
            return resolved;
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
            let lines: Vec<&str> = contents.lines().map(str::trim_end).collect();
            let trimmed = lines.join("\n").trim().to_string();
            return trimmed;
        }
        String::new()
    }

    /// Snapshot searchable scrollback lines (ANSI-stripped 2000-line stream log + live VT100 screen).
    /// Capture up to `max_lines` of the newest plain-text output lines from `output_log`,
    /// falling back to the live VT100 screen when `output_log` has no lines yet.
    pub fn capture_recent_output_tail(&self, max_lines: usize) -> Vec<String> {
        if max_lines == 0 {
            return Vec::new();
        }
        if let Ok(log) = self.output_log.lock() {
            if !log.is_empty() {
                let skip = log.len().saturating_sub(max_lines);
                return log.iter().skip(skip).map(|e| e.text.clone()).collect();
            }
        }
        if let Ok(p) = self.parser.lock() {
            return extract_screen_tail_lines(p.screen(), max_lines);
        }
        Vec::new()
    }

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
            for (idx, entry) in log.iter().enumerate() {
                let dist_from_bottom = total.saturating_sub(idx + 1);
                let target_sb = if dist_from_bottom >= rows {
                    dist_from_bottom.saturating_sub(rows / 2).min(max_safe_sb)
                } else {
                    0
                };
                lines.push(ScrollbackLine {
                    line_no: idx + 1,
                    scrollback_offset: target_sb,
                    text: entry.text.clone(),
                    osc8_uris: entry.osc8_uris.clone(),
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
                    osc8_uris: Vec::new(),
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

    /// Resolve the primary `OutputAnchor` (`file:line`, URL, or hidden OSC 8 hyperlink)
    /// on a visible `row` of the live PTY screen.
    pub fn resolve_anchor_on_row(&self, row: u16, repo_root: Option<&Path>) -> Option<OutputAnchor> {
        let row_text = self
            .parser
            .lock()
            .ok()
            .map(|p| extract_screen_row_text(p.screen(), row))?;
        let trimmed = row_text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut matched_osc8: Vec<String> = Vec::new();
        if let Ok(log) = self.output_log.lock() {
            for entry in log.iter().rev().take(80) {
                if !entry.osc8_uris.is_empty()
                    && (entry.text.trim() == trimmed
                        || entry.text.contains(trimmed)
                        || trimmed.contains(entry.text.trim()))
                {
                    matched_osc8.clone_from(&entry.osc8_uris);
                    break;
                }
            }
        }
        extract_anchors_from_text(&row_text, &matched_osc8, repo_root)
            .into_iter()
            .next()
    }
}

/// Strip ANSI CSI / OSC / ESC control sequences from raw PTY output into clean searchable lines,
/// while preserving OSC 8 hyperlink URIs (`\x1b]8;params;URI\x07` / ST) per line.
pub fn append_stripped_pty_lines_with_osc8(
    log: &mut VecDeque<StrippedLogLine>,
    pending: &mut String,
    pending_osc8: &mut Vec<String>,
    chunk: &[u8],
) {
    const MAX_LOG_LINES: usize = 2000;
    const MAX_OSC8_LEN: usize = 512;
    const MAX_OSC8_PER_LINE: usize = 8;

    let text = String::from_utf8_lossy(chunk);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' => match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // Zero-alloc fast path: only allocate when OSC starts with '8' (OSC 8 hyperlink)
                    if chars.peek() == Some(&'8') {
                        let mut osc = String::with_capacity(64);
                        while let Some(c) = chars.next() {
                            if c == '\x07' {
                                break;
                            }
                            if c == '\x1b' && chars.peek() == Some(&'\\') {
                                chars.next();
                                break;
                            }
                            if osc.len() < MAX_OSC8_LEN {
                                osc.push(c);
                            }
                        }
                        if let Some(rest) = osc.strip_prefix("8;") {
                            if let Some((_, uri)) = rest.split_once(';') {
                                let uri = uri.trim();
                                if !uri.is_empty()
                                    && (uri.starts_with("http://")
                                        || uri.starts_with("https://")
                                        || uri.starts_with("file://"))
                                    && pending_osc8.len() < MAX_OSC8_PER_LINE
                                    && !pending_osc8.iter().any(|u| u == uri)
                                {
                                    pending_osc8.push(uri.to_string());
                                }
                            }
                        }
                    } else {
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
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            },
            '\n' => {
                let trimmed = pending.trim_end();
                if !trimmed.is_empty() {
                    let is_dup = log.back().is_some_and(|prev| {
                        prev.text == trimmed && prev.osc8_uris == *pending_osc8
                    });
                    if !is_dup {
                        log.push_back(StrippedLogLine {
                            text: trimmed.to_string(),
                            osc8_uris: std::mem::take(pending_osc8),
                        });
                        if log.len() > MAX_LOG_LINES {
                            log.pop_front();
                        }
                    } else {
                        pending_osc8.clear();
                    }
                } else {
                    pending_osc8.clear();
                }
                pending.clear();
            }
            '\r' => {
                // Overwrite current line on carriage return if followed by non-newline content
                if chars.peek() != Some(&'\n') {
                    pending.clear();
                    pending_osc8.clear();
                }
            }
            c if (!c.is_control() || c == '\t') && pending.len() < 4096 => {
                pending.push(c);
            }
            _ => {}
        }
    }
}

/// Strip ANSI CSI / OSC / ESC control sequences from raw PTY output into clean searchable lines.
#[cfg(test)]
pub fn append_stripped_pty_lines(log: &mut VecDeque<String>, pending: &mut String, chunk: &[u8]) {
    const MAX_LOG_LINES: usize = 2000;
    let mut rich: VecDeque<StrippedLogLine> = VecDeque::new();
    let mut osc8: Vec<String> = Vec::new();
    append_stripped_pty_lines_with_osc8(&mut rich, pending, &mut osc8, chunk);
    for entry in rich {
        if log.back().map(String::as_str) != Some(entry.text.as_str()) {
            log.push_back(entry.text);
            if log.len() > MAX_LOG_LINES {
                log.pop_front();
            }
        }
    }
}

/// Extract a single visible row from a `vt100::Screen`, skipping wide CJK/Emoji continuation cells.
pub fn extract_screen_row_text(screen: &vt100::Screen, row: u16) -> String {
    let (rows, cols) = screen.size();
    if row >= rows || cols == 0 {
        return String::new();
    }
    let mut line = String::with_capacity(cols as usize);
    for c in 0..cols {
        if let Some(cell) = screen.cell(row, c) {
            if cell.is_wide_continuation() {
                continue;
            }
            if !cell.has_contents() {
                line.push(' ');
            } else {
                let s = cell.contents();
                if s.is_empty() {
                    line.push(' ');
                } else {
                    line.push_str(&s);
                }
            }
        }
    }
    let trimmed_len = line.trim_end().len();
    line.truncate(trimmed_len);
    line
}

/// Extract the newest meaningful lines from subshell output within `(max_lines, max_bytes)` bounds.
/// Preserves the tail (latest errors/test output) and truncates strictly on UTF-8 char boundaries.
pub fn format_subshell_output_tail(
    lines: &[String],
    max_lines: usize,
    max_bytes: usize,
) -> Option<(String, usize)> {
    if lines.is_empty() || max_lines == 0 || max_bytes == 0 {
        return None;
    }
    let end = lines
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map(|i| i + 1)?;
    let start = end.saturating_sub(max_lines);
    let mut slice = &lines[start..end];
    while let Some(first) = slice.first() {
        if first.trim().is_empty() {
            slice = &slice[1..];
        } else {
            break;
        }
    }
    if slice.is_empty() {
        return None;
    }

    let mut chosen: Vec<&str> = Vec::with_capacity(slice.len());
    let mut used_bytes = 0usize;
    let mut truncated = lines[..start].iter().any(|l| !l.trim().is_empty());

    for line in slice.iter().rev() {
        let trimmed_end = line.trim_end();
        let add_len = trimmed_end.len() + usize::from(!chosen.is_empty());
        if used_bytes.saturating_add(add_len) > max_bytes {
            if chosen.is_empty() {
                let mut cut = trimmed_end.len().saturating_sub(max_bytes);
                while cut < trimmed_end.len() && !trimmed_end.is_char_boundary(cut) {
                    cut += 1;
                }
                chosen.push(&trimmed_end[cut..]);
            }
            truncated = true;
            break;
        }
        used_bytes += add_len;
        chosen.push(trimmed_end);
    }
    chosen.reverse();

    let count = chosen.len();
    let mut out = String::with_capacity(used_bytes + 32);
    if truncated {
        out.push_str("... (前文已截断)\n");
    }
    for (idx, line) in chosen.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(line);
    }
    Some((out, count))
}

/// Pick a CommonMark-safe backtick fence strictly longer than any backtick run in `body`
/// so nested Markdown code blocks inside Agent or subshell output cannot break out of the fence.
fn markdown_code_fence(body: &str) -> String {
    let mut max_run = 0usize;
    let mut cur_run = 0usize;
    for b in body.bytes() {
        if b == b'`' {
            cur_run += 1;
            if cur_run > max_run {
                max_run = cur_run;
            }
        } else {
            cur_run = 0;
        }
    }
    "`".repeat(max_run.clamp(2, 15) + 1)
}

/// Format subshell recent output into a ready-to-edit Markdown prompt for Coding Agent CLI injection.
pub fn format_subshell_inject_prompt(
    dir_display: &str,
    lines: &[String],
) -> Option<(String, usize)> {
    const MAX_SUBSHELL_LINES: usize = 60;
    const MAX_SUBSHELL_BYTES: usize = 4096;
    let (tail, count) = format_subshell_output_tail(lines, MAX_SUBSHELL_LINES, MAX_SUBSHELL_BYTES)?;
    let dir = dir_display.trim();
    let header = if dir.is_empty() {
        "以下是临时终端（Alt+T）最新输出，请分析并协助处理：".to_string()
    } else {
        format!("以下是临时终端（Alt+T · {dir}）最新输出，请分析并协助处理：")
    };
    let fence = markdown_code_fence(&tail);
    let prompt = format!("{header}\n{fence}text\n{tail}\n{fence}\n");
    Some((prompt, count))
}

/// Format another managed Agent's recent output tail into a bounded Markdown handoff prompt
/// for cross-Agent injection (`Alt+M` -> `i` / `[ i 注入 ]`).
pub fn format_agent_handoff_prompt(
    title: &str,
    harness: &str,
    lines: &[String],
) -> Option<(String, usize)> {
    const MAX_HANDOFF_LINES: usize = 60;
    const MAX_HANDOFF_BYTES: usize = 4096;
    let (tail, count) = format_subshell_output_tail(lines, MAX_HANDOFF_LINES, MAX_HANDOFF_BYTES)?;
    let title = title.trim();
    let harness = harness.trim();
    let header = match (title.is_empty(), harness.is_empty()) {
        (false, false) => format!("以下是 Agent「{title}」（{harness}）的最新输出，请结合上下文继续处理："),
        (false, true) => format!("以下是 Agent「{title}」的最新输出，请结合上下文继续处理："),
        (true, _) => "以下是另一位 Agent 的最新输出，请结合上下文继续处理：".to_string(),
    };
    let fence = markdown_code_fence(&tail);
    let prompt = format!("{header}\n{fence}text\n{tail}\n{fence}\n");
    Some((prompt, count))
}

pub fn extract_screen_tail_lines(screen: &vt100::Screen, max_non_empty: usize) -> Vec<String> {
    let (rows, cols) = screen.size();
    if rows == 0 || cols == 0 || max_non_empty == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(max_non_empty);
    for r in (0..rows).rev() {
        let mut line = String::with_capacity(cols as usize);
        for c in 0..cols {
            if let Some(cell) = screen.cell(r, c) {
                if cell.is_wide_continuation() {
                    continue;
                }
                if !cell.has_contents() {
                    line.push(' ');
                } else {
                    let s = cell.contents();
                    if s.is_empty() {
                        line.push(' ');
                    } else {
                        line.push_str(&s);
                    }
                }
            }
        }
        let trimmed_len = line.trim_end().len();
        if trimmed_len > 0 {
            line.truncate(trimmed_len);
            out.push(line);
            if out.len() >= max_non_empty {
                break;
            }
        }
    }
    out.reverse();
    out
}

/// Extract selected text from a `vt100::Screen` given ordered `(row, col)` endpoints.
/// Skips wide-character continuation cells (CJK/Emoji) and trims trailing spaces per line.
pub fn extract_screen_selection(
    screen: &vt100::Screen,
    start: (u16, u16),
    end: (u16, u16),
) -> String {
    let ((r0, c0), (r1, c1)) = if start <= end { (start, end) } else { (end, start) };
    let (rows, cols) = screen.size();
    if rows == 0 || cols == 0 || r0 >= rows {
        return String::new();
    }
    let last_r = r1.min(rows - 1);
    let mut lines = Vec::with_capacity((last_r - r0 + 1) as usize);

    for r in r0..=last_r {
        let cs = if r == r0 { c0.min(cols - 1) } else { 0 };
        let ce = if r == r1 { c1.min(cols - 1) } else { cols - 1 };
        let mut line = String::new();
        for c in cs..=ce {
            if let Some(cell) = screen.cell(r, c) {
                if cell.is_wide_continuation() {
                    continue;
                }
                if !cell.has_contents() {
                    line.push(' ');
                    continue;
                }
                let s = cell.contents();
                if s.is_empty() {
                    line.push(' ');
                } else {
                    line.push_str(&s);
                }
            }
        }
        lines.push(line.trim_end().to_string());
    }

    lines.join("\n")
}

/// Zero-allocation ASCII case-insensitive substring search returning the byte offset in `haystack`.
/// Preserves UTF-8 char boundaries: ASCII bytes never appear inside multi-byte UTF-8 sequences,
/// and non-ASCII bytes match exact byte-for-byte.
pub fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let n = needle.as_bytes();
    if n.is_empty() {
        return Some(0);
    }
    let h = haystack.as_bytes();
    if n.len() > h.len() {
        return None;
    }
    let first_lo = n[0].to_ascii_lowercase();
    let last_start = h.len() - n.len();
    for i in 0..=last_start {
        if h[i].to_ascii_lowercase() == first_lo && h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

/// Zero-allocation ASCII case-insensitive substring check.
#[inline]
pub fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    find_ascii_ci(haystack, needle).is_some()
}

fn percent_decode_uri_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn normalize_anchor_path(raw: &str, repo_root: Option<&Path>) -> String {
    let mut p = raw.trim().replace('\\', "/");
    while let Some(rest) = p.strip_prefix("./") {
        p = rest.to_string();
    }
    if let Some(root) = repo_root {
        let root_str = root.to_string_lossy().replace('\\', "/");
        let root_trimmed = root_str.trim_end_matches('/');
        if !root_trimmed.is_empty() {
            if let Some(rel) = p.strip_prefix(root_trimmed) {
                if let Some(clean) = rel.strip_prefix('/') {
                    if !clean.is_empty() {
                        p = clean.to_string();
                    }
                }
            }
        }
    }
    p
}

fn has_known_code_extension(path: &str) -> bool {
    const KNOWN_CODE_EXTS: &[&str] = &[
        "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "c", "h", "cc", "cpp", "hpp",
        "toml", "json", "yaml", "yml", "md", "html", "css", "scss", "sh", "bash", "zsh", "sql",
        "java", "kt", "swift", "rb", "php", "zig", "vue", "svelte", "txt", "cfg", "ini", "lock",
        "xml", "proto",
    ];
    let Some((_, ext)) = path.rsplit_once('.') else {
        return false;
    };
    KNOWN_CODE_EXTS.iter().any(|k| ext.eq_ignore_ascii_case(k))
}

fn format_file_anchor_label(path: &str, line: Option<usize>, col: Option<usize>) -> String {
    match (line, col) {
        (Some(l), Some(c)) => format!("{path}:{l}:{c}"),
        (Some(l), None) => format!("{path}:{l}"),
        _ => path.to_string(),
    }
}

fn split_trailing_line_col(token: &str) -> (&str, Option<usize>, Option<usize>) {
    let trimmed = token.trim_end_matches(':');
    let Some((prefix, last)) = trimmed.rsplit_once(':') else {
        return (trimmed, None, None);
    };
    let Ok(n1) = last.parse::<usize>() else {
        return (trimmed, None, None);
    };
    if n1 == 0 || n1 > 10_000_000 {
        return (trimmed, None, None);
    }
    if let Some((prefix2, prev)) = prefix.rsplit_once(':') {
        if let Ok(n0) = prev.parse::<usize>() {
            if n0 > 0 && n0 <= 10_000_000 && !prefix2.is_empty() {
                return (prefix2, Some(n0), Some(n1));
            }
        }
    }
    (prefix, Some(n1), None)
}

fn is_plausible_file_path(path: &str) -> bool {
    if path.is_empty() || path.len() > 260 {
        return false;
    }
    if path.starts_with("http://")
        || path.starts_with("https://")
        || path.contains("://")
        || path
            .chars()
            .all(|c| c.is_ascii_digit() || c == ':' || c == '-' || c == '.')
    {
        return false;
    }
    if path.ends_with('/') || path.ends_with('\\') {
        return false;
    }
    let has_sep = path.contains('/') || path.contains('\\');
    let has_ext = has_known_code_extension(path);
    if !has_sep && !has_ext {
        return false;
    }
    !path.chars().any(char::is_control)
}

/// Parse an OSC 8 or inline URI (`http://`, `https://`, `file://`) into an `OutputAnchor`.
pub fn parse_osc8_uri(
    uri: &str,
    repo_root: Option<&Path>,
    from_osc8: bool,
) -> Option<OutputAnchor> {
    let uri = uri.trim();
    if uri.starts_with("http://") || uri.starts_with("https://") {
        if uri.len() <= 10 {
            return None;
        }
        return Some(OutputAnchor {
            kind: OutputAnchorKind::Url(uri.to_string()),
            label: uri.to_string(),
            from_osc8,
        });
    }
    let after_scheme = uri.strip_prefix("file://")?;
    let raw_path = if after_scheme.starts_with('/') {
        after_scheme
    } else {
        let slash = after_scheme.find('/')?;
        &after_scheme[slash..]
    };
    let (before_frag, frag) = match raw_path.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (raw_path, None),
    };
    let mut line: Option<usize> = None;
    let mut col: Option<usize> = None;
    if let Some(f) = frag {
        let f_trim = f.trim_start_matches(['L', 'l']);
        if let Some((l_s, c_s)) = f_trim.split_once(['C', 'c', ':']) {
            line = l_s.parse::<usize>().ok().filter(|&n| n > 0);
            col = c_s.parse::<usize>().ok().filter(|&n| n > 0);
        } else {
            line = f_trim.parse::<usize>().ok().filter(|&n| n > 0);
        }
    }
    let decoded = percent_decode_uri_path(before_frag);
    // Normalize Windows file:///C:/path -> C:/path
    let decoded_slice = if decoded.len() >= 3
        && decoded.as_bytes()[0] == b'/'
        && decoded.as_bytes()[1].is_ascii_alphabetic()
        && decoded.as_bytes()[2] == b':'
    {
        &decoded[1..]
    } else {
        decoded.as_str()
    };
    let (clean_raw, parsed_l, parsed_c) = if line.is_none() {
        split_trailing_line_col(decoded_slice)
    } else {
        (decoded_slice, line, col)
    };
    if parsed_l.is_some() {
        line = parsed_l;
        col = parsed_c;
    }
    let norm = normalize_anchor_path(clean_raw, repo_root);
    if norm.is_empty() {
        return None;
    }
    let label = format_file_anchor_label(&norm, line, col);
    Some(OutputAnchor {
        kind: OutputAnchorKind::FileLocation {
            path: norm,
            line,
            col,
        },
        label,
        from_osc8,
    })
}

fn push_unique_anchor(out: &mut Vec<OutputAnchor>, anchor: OutputAnchor) {
    let dup = out.iter().any(|existing| match (&existing.kind, &anchor.kind) {
        (
            OutputAnchorKind::FileLocation {
                path: p1,
                line: l1,
                ..
            },
            OutputAnchorKind::FileLocation {
                path: p2,
                line: l2,
                ..
            },
        ) => p1 == p2 && l1 == l2,
        (OutputAnchorKind::Url(u1), OutputAnchorKind::Url(u2)) => u1 == u2,
        _ => false,
    });
    if !dup {
        out.push(anchor);
    }
}

/// Extract OSC 8 hyperlinks, `file:line[:col]` stack anchors, Python tracebacks, and URLs from a line.
pub fn extract_anchors_from_text(
    text: &str,
    osc8_uris: &[String],
    repo_root: Option<&Path>,
) -> Vec<OutputAnchor> {
    if osc8_uris.is_empty() && !text.contains(':') && !text.contains("File \"") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for uri in osc8_uris {
        if let Some(a) = parse_osc8_uri(uri, repo_root, true) {
            push_unique_anchor(&mut out, a);
        }
    }

    // Python traceback: File "src/app.py", line 42
    if let Some(pos) = text.find("File \"") {
        let rest = &text[pos + 6..];
        if let Some(end_q) = rest.find('"') {
            let raw_p = &rest[..end_q];
            let after_q = &rest[end_q + 1..];
            let py_line = after_q.find("line ").and_then(|lp| {
                let digits: String = after_q[lp + 5..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                digits.parse::<usize>().ok().filter(|&n| n > 0)
            });
            if is_plausible_file_path(raw_p) {
                let norm = normalize_anchor_path(raw_p, repo_root);
                let label = format_file_anchor_label(&norm, py_line, None);
                push_unique_anchor(
                    &mut out,
                    OutputAnchor {
                        kind: OutputAnchorKind::FileLocation {
                            path: norm,
                            line: py_line,
                            col: None,
                        },
                        label,
                        from_osc8: false,
                    },
                );
            }
        }
    }

    for raw_tok in text.split_whitespace() {
        let tok = raw_tok
            .trim_start_matches(['(', '[', '<', '{', '\'', '"', '`', '*'])
            .trim_end_matches([')', ']', '>', '}', ',', ';', '\'', '"', '`', '*']);
        if tok.is_empty() {
            continue;
        }
        if let Some(idx) = tok.find("https://").or_else(|| tok.find("http://")) {
            let url = tok[idx..].trim_end_matches(['.', ',', ')', ']', '>', ';', '\'', '"', '`']);
            if let Some(a) = parse_osc8_uri(url, repo_root, false) {
                push_unique_anchor(&mut out, a);
            }
            continue;
        }
        if let Some(idx) = tok.find("file://") {
            let url = tok[idx..].trim_end_matches(['.', ',', ')', ']', '>', ';', '\'', '"', '`']);
            if let Some(a) = parse_osc8_uri(url, repo_root, false) {
                push_unique_anchor(&mut out, a);
            }
            continue;
        }
        if tok.contains(':') {
            let (raw_path, line, col) = split_trailing_line_col(tok);
            if line.is_some() && is_plausible_file_path(raw_path) {
                let norm = normalize_anchor_path(raw_path, repo_root);
                let label = format_file_anchor_label(&norm, line, col);
                push_unique_anchor(
                    &mut out,
                    OutputAnchor {
                        kind: OutputAnchorKind::FileLocation {
                            path: norm,
                            line,
                            col,
                        },
                        label,
                        from_osc8: false,
                    },
                );
            }
        }
    }
    out
}

/// Fast helper returning the primary (first) anchor on a scrollback line.
pub fn extract_first_anchor_from_line(
    line: &ScrollbackLine,
    repo_root: Option<&Path>,
) -> Option<OutputAnchor> {
    extract_anchors_from_text(&line.text, &line.osc8_uris, repo_root)
        .into_iter()
        .next()
}

/// Fast helper returning the primary (first) anchor inside an extracted code block.
pub fn extract_first_anchor_from_block(
    body: &str,
    repo_root: Option<&Path>,
) -> Option<OutputAnchor> {
    for l in body.lines().take(200) {
        if let Some(a) = extract_anchors_from_text(l, &[], repo_root)
            .into_iter()
            .next()
        {
            return Some(a);
        }
    }
    None
}

/// Filter scrollback lines newest-first using zero-allocation ASCII case-insensitive substring matching.
/// Matches both visible text and captured OSC 8 hyperlink URIs.
pub fn search_scrollback_lines<'a>(
    lines: &'a [ScrollbackLine],
    query: &str,
) -> Vec<&'a ScrollbackLine> {
    let q = query.trim();
    if q.is_empty() {
        return lines.iter().rev().collect();
    }
    lines
        .iter()
        .rev()
        .filter(|l| {
            contains_ascii_ci(&l.text, q) || l.osc8_uris.iter().any(|u| contains_ascii_ci(u, q))
        })
        .collect()
}

/// Filter scrollback lines with optional anchor-only mode (`file:line` / OSC 8 / URLs).
pub fn filter_scrollback_lines<'a>(
    lines: &'a [ScrollbackLine],
    query: &str,
    only_anchors: bool,
    repo_root: Option<&Path>,
) -> Vec<&'a ScrollbackLine> {
    let base = search_scrollback_lines(lines, query);
    if !only_anchors {
        return base;
    }
    base.into_iter()
        .filter(|l| extract_first_anchor_from_line(l, repo_root).is_some())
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
                    external_session_id: None,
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
        let duplicate = items.iter().any(|it| {
            it.meta.name == meta.name
                || (meta.external_session_id.is_none()
                    && it.meta.external_session_id.is_none()
                    && it.path == ext_path)
        });
        if duplicate {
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

pub fn build_resume_args(
    harness: &HarnessConfig,
    external_session_id: Option<&str>,
) -> Vec<String> {
    if let Some(sid) = external_session_id.map(str::trim).filter(|s| !s.is_empty()) {
        let src = harness.config_source.as_deref().unwrap_or("");
        let cmd_lower = harness.cmd.to_ascii_lowercase();
        if src == "codex" || cmd_lower.contains("codex") {
            return vec!["resume".to_string(), sid.to_string()];
        }
        if src == "claude" || cmd_lower.contains("claude") {
            return vec!["--resume".to_string(), sid.to_string()];
        }
        if cmd_lower.contains("opencode") {
            return vec!["-s".to_string(), sid.to_string()];
        }
        // Default / Pi (`pi`, `pi-pure`, etc.)
        return vec!["--session".to_string(), sid.to_string()];
    }
    harness.resume_args.clone()
}

pub fn should_inject_prompt_interactively(prompt_mode: &PromptMode, prompt: &str) -> bool {
    *prompt_mode == PromptMode::Paste || prompt.trim_start().starts_with('/')
}

fn spawn_ready_aware_prompt_injector(rt: &SessionRuntime, prompt: String) {
    let writer = Arc::clone(&rt.writer);
    let parser = Arc::clone(&rt.parser);
    let dirty_gen = Arc::clone(&rt.dirty_gen);
    let last_output_ms = Arc::clone(&rt.last_output_ms);
    let alive = Arc::clone(&rt.alive);

    thread::spawn(move || {
        let started = std::time::Instant::now();
        let mut first_screen_at: Option<std::time::Instant> = None;

        loop {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let elapsed = started.elapsed();
            if elapsed >= Duration::from_millis(6000) {
                break;
            }

            if first_screen_at.is_none() && dirty_gen.load(Ordering::Acquire) > 1 {
                let has_text = parser
                    .lock()
                    .ok()
                    .map(|p| !p.screen().contents().trim().is_empty())
                    .unwrap_or(false);
                if has_text {
                    first_screen_at = Some(std::time::Instant::now());
                }
            }

            if let Some(screen_at) = first_screen_at {
                let quiet_ms = now_millis().saturating_sub(last_output_ms.load(Ordering::Relaxed));
                let bp_ready = parser
                    .lock()
                    .ok()
                    .map(|p| p.screen().bracketed_paste())
                    .unwrap_or(false);
                if elapsed >= Duration::from_millis(300)
                    && screen_at.elapsed() >= Duration::from_millis(180)
                    && quiet_ms >= 260
                    && (bp_ready || elapsed >= Duration::from_millis(650))
                {
                    break;
                }
            }

            thread::sleep(Duration::from_millis(40));
        }

        if !alive.load(Ordering::Relaxed) {
            return;
        }
        let use_bracketed_paste = parser
            .lock()
            .ok()
            .map(|p| p.screen().bracketed_paste())
            .unwrap_or(true)
            || prompt.contains('\n');

        if let Ok(mut w) = writer.lock() {
            if use_bracketed_paste {
                let _ = w.write_all(b"\x1b[200~");
                let _ = w.write_all(prompt.as_bytes());
                let _ = w.write_all(b"\x1b[201~");
            } else {
                let _ = w.write_all(prompt.as_bytes());
            }
            let _ = w.flush();
        }

        // Give Ink/Ratatui/OpenTUI/pi-tui time to commit pasted text into editor state before Enter.
        thread::sleep(Duration::from_millis(120));
        if !alive.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut w) = writer.lock() {
            let _ = w.write_all(b"\r");
            let _ = w.flush();
        }
    });
}

pub fn spawn_harness_pty(
    dir: &Path,
    harness: &HarnessConfig,
    cols: u16,
    rows: u16,
    initial_prompt: Option<&str>,
    is_resume: bool,
    external_session_id: Option<&str>,
) -> Result<SessionRuntime, String> {
    spawn_harness_pty_with_extra(
        dir,
        harness,
        cols,
        rows,
        &[],
        initial_prompt,
        is_resume,
        external_session_id,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_harness_pty_with_extra(
    dir: &Path,
    harness: &HarnessConfig,
    cols: u16,
    rows: u16,
    extra_launch_args: &[String],
    initial_prompt: Option<&str>,
    is_resume: bool,
    external_session_id: Option<&str>,
) -> Result<SessionRuntime, String> {
    let mut args: Vec<String> = Vec::new();
    args.extend(harness.extra_args.iter().cloned());
    args.extend(extra_launch_args.iter().cloned());
    let mut inject_prompt: Option<String> = None;

    if is_resume {
        args.extend(build_resume_args(harness, external_session_id));
    } else if let Some(prompt) = initial_prompt {
        let trimmed = prompt.trim();
        if !trimmed.is_empty() {
            if should_inject_prompt_interactively(&harness.prompt_mode, trimmed) {
                inject_prompt = Some(trimmed.to_string());
            } else {
                args.push(prompt.to_string());
            }
        }
    }

    let cmd = build_cross_platform_command(&harness.cmd, &args);
    let rt = spawn_pty_command(dir, cmd, &harness.cmd, cols, rows)?;

    if let Some(prompt) = inject_prompt {
        spawn_ready_aware_prompt_injector(&rt, prompt);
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
    let osc133_state = Arc::new(AtomicU8::new(OSC133_NONE));
    let osc133_last_exit = Arc::new(AtomicI32::new(OSC133_NO_EXIT));
    let osc_progress = Arc::new(AtomicU16::new(0));

    let parser_bg = Arc::clone(&parser);
    let writer_bg = Arc::clone(&writer);
    let alive_bg = Arc::clone(&alive);
    let last_out_bg = Arc::clone(&last_output_ms);
    let dirty_gen_bg = Arc::clone(&dirty_gen);
    let output_log_bg = Arc::clone(&output_log);
    let osc133_state_bg = Arc::clone(&osc133_state);
    let osc133_exit_bg = Arc::clone(&osc133_last_exit);
    let osc_progress_bg = Arc::clone(&osc_progress);

    // Background reader thread with Synchronized Output (DEC 2026) anti-flicker coalescing
    // and embedded terminal query responder (DSR 6n/5n, DA1/DA2, Kitty keyboard, OSC 10/11).
    thread::spawn(move || {
        const SYNC_START: &[u8] = b"\x1b[?2026h";
        const SYNC_END: &[u8] = b"\x1b[?2026l";
        const MAX_SYNC_BUF: usize = 256 * 1024;

        let mut buf = [0u8; 32768];
        let mut sync_buf: Vec<u8> = Vec::new();
        let mut query_tail: Vec<u8> = Vec::new();
        let mut osc133_scanner = Osc133Scanner::default();
        let mut log_pending = String::new();
        let mut log_pending_osc8: Vec<String> = Vec::new();
        let mut in_sync = false;

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let chunk = &buf[..n];
                    last_out_bg.store(now_millis(), Ordering::Relaxed);
                    for ev in osc133_scanner.feed(chunk) {
                        match ev {
                            Osc133Event::CommandStart => {
                                osc133_state_bg.store(OSC133_EXECUTING, Ordering::Release);
                                dirty_gen_bg.fetch_add(1, Ordering::Release);
                            }
                            Osc133Event::CommandDone(code) => {
                                if let Some(c) = code {
                                    osc133_exit_bg.store(c, Ordering::Release);
                                    if c != 0 {
                                        osc133_state_bg.store(OSC133_FAILED, Ordering::Release);
                                    } else {
                                        osc133_state_bg.store(OSC133_READY, Ordering::Release);
                                    }
                                } else {
                                    osc133_state_bg.store(OSC133_READY, Ordering::Release);
                                }
                                dirty_gen_bg.fetch_add(1, Ordering::Release);
                            }
                            Osc133Event::PromptStart | Osc133Event::InputStart => {
                                let _ = osc133_state_bg.compare_exchange(
                                    OSC133_EXECUTING,
                                    OSC133_READY,
                                    Ordering::AcqRel,
                                    Ordering::Relaxed,
                                );
                                dirty_gen_bg.fetch_add(1, Ordering::Release);
                            }
                            Osc133Event::Progress(prog) => {
                                osc_progress_bg.store(prog.to_packed(), Ordering::Release);
                                dirty_gen_bg.fetch_add(1, Ordering::Release);
                            }
                        }
                    }
                    if let Ok(mut log) = output_log_bg.lock() {
                        append_stripped_pty_lines_with_osc8(
                            &mut log,
                            &mut log_pending,
                            &mut log_pending_osc8,
                            chunk,
                        );
                    }

                    let has_esc = chunk.contains(&0x1b);
                    let need_query_check = has_esc || !query_tail.is_empty();
                    let mut cursor_pos: Option<(u16, u16)> = None;

                    if !in_sync {
                        if let Some(pos) = if has_esc {
                            find_subslice(chunk, SYNC_START)
                        } else {
                            None
                        } {
                            let before = &chunk[..pos];
                            sync_buf.clear();
                            sync_buf.extend_from_slice(&chunk[pos..]);
                            let flush = find_subslice(&sync_buf, SYNC_END).is_some()
                                || sync_buf.len() > MAX_SYNC_BUF;
                            if let Ok(mut p) = parser_bg.lock() {
                                if !before.is_empty() {
                                    p.process(before);
                                }
                                if flush {
                                    p.process(&sync_buf);
                                }
                                if need_query_check {
                                    cursor_pos = Some(p.screen().cursor_position());
                                }
                            }
                            if !before.is_empty() || flush {
                                dirty_gen_bg.fetch_add(1, Ordering::Release);
                            }
                            if flush {
                                sync_buf.clear();
                            } else {
                                in_sync = true;
                            }
                        } else {
                            if let Ok(mut p) = parser_bg.lock() {
                                p.process(chunk);
                                if need_query_check {
                                    cursor_pos = Some(p.screen().cursor_position());
                                }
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
                                if need_query_check {
                                    cursor_pos = Some(p.screen().cursor_position());
                                }
                            }
                            dirty_gen_bg.fetch_add(1, Ordering::Release);
                            sync_buf.clear();
                            in_sync = false;
                        }
                    }

                    // Reply to terminal capability / cursor position queries (fixes Codex/Claude/Pi
                    // startup hangs when awaiting DSR ESC[6n, DA1 ESC[c, Kitty ESC[?u, OSC 10/11).
                    if need_query_check {
                        let cp = cursor_pos.unwrap_or_else(|| {
                            parser_bg
                                .lock()
                                .map(|p| p.screen().cursor_position())
                                .unwrap_or((0, 0))
                        });
                        let replies = collect_terminal_query_replies(&mut query_tail, chunk, cp);
                        if !replies.is_empty() {
                            if let Ok(mut w) = writer_bg.lock() {
                                let _ = w.write_all(&replies);
                                let _ = w.flush();
                            }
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
        osc_progress_bg.store(0, Ordering::Release);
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
        osc133_state,
        osc133_last_exit,
        osc_progress,
        cols,
        rows,
        cached_status_gen: 0,
        cached_status_osc: u8::MAX,
        cached_status_bucket: u8::MAX,
        cached_screen_status: SessionStatus::Working,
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

/// Scan PTY output (preserving partial escape sequences across chunk boundaries via `tail`)
/// and synthesize standard terminal replies so child TUIs (Codex, Claude, Pi, OpenCode)
/// never stall waiting for DSR / DA / Kitty / OSC color responses.
pub fn collect_terminal_query_replies(
    tail: &mut Vec<u8>,
    chunk: &[u8],
    cursor_pos: (u16, u16),
) -> Vec<u8> {
    if tail.is_empty() && !chunk.contains(&0x1b) {
        return Vec::new();
    }
    let combined: std::borrow::Cow<'_, [u8]> = if tail.is_empty() {
        std::borrow::Cow::Borrowed(chunk)
    } else {
        let mut v = Vec::with_capacity(tail.len() + chunk.len());
        v.extend_from_slice(tail);
        v.extend_from_slice(chunk);
        tail.clear();
        std::borrow::Cow::Owned(v)
    };

    let mut out = Vec::new();
    let len = combined.len();
    let mut i = 0usize;

    while i < len {
        if combined[i] != 0x1b {
            i += 1;
            continue;
        }
        if i + 1 >= len {
            tail.extend_from_slice(&combined[i..]);
            break;
        }
        match combined[i + 1] {
            b'[' => {
                // CSI sequence: ESC [ <params/intermediates> <final 0x40..=0x7e>
                let mut j = i + 2;
                while j < len && !(0x40..=0x7e).contains(&combined[j]) {
                    if j - i > 20 {
                        break;
                    }
                    j += 1;
                }
                if j >= len {
                    if len - i <= 20 {
                        tail.extend_from_slice(&combined[i..]);
                    }
                    break;
                }
                if (0x40..=0x7e).contains(&combined[j]) {
                    let seq = &combined[i + 2..=j];
                    match seq {
                        b"6n" => {
                            let (r, c) = cursor_pos;
                            out.extend_from_slice(
                                format!("\x1b[{};{}R", r.saturating_add(1), c.saturating_add(1))
                                    .as_bytes(),
                            );
                        }
                        b"5n" => out.extend_from_slice(b"\x1b[0n"),
                        b"c" | b"0c" => out.extend_from_slice(b"\x1b[?62;22c"),
                        b">c" | b">0c" => out.extend_from_slice(b"\x1b[>0;10;1c"),
                        b"?u" => out.extend_from_slice(b"\x1b[?0u"),
                        b"?2026$p" => out.extend_from_slice(b"\x1b[?2026;1$y"),
                        _ => {}
                    }
                    i = j + 1;
                } else {
                    i += 2;
                }
            }
            b']' => {
                // OSC sequence: ESC ] ... (BEL 0x07 or ST ESC \)
                let mut j = i + 2;
                let mut end = None;
                while j < len && j - i <= 24 {
                    if combined[j] == 0x07 {
                        end = Some((j, j + 1));
                        break;
                    }
                    if combined[j] == 0x1b && j + 1 < len && combined[j + 1] == b'\\' {
                        end = Some((j, j + 2));
                        break;
                    }
                    j += 1;
                }
                if let Some((body_end, next_i)) = end {
                    let body = &combined[i + 2..body_end];
                    if body == b"10;?" {
                        out.extend_from_slice(b"\x1b]10;rgb:ecec/f0f0/fafa\x1b\\");
                    } else if body == b"11;?" {
                        out.extend_from_slice(b"\x1b]11;rgb:1010/1212/1a1a\x1b\\");
                    }
                    i = next_i;
                } else if len - i <= 24 {
                    tail.extend_from_slice(&combined[i..]);
                    break;
                } else {
                    i += 2;
                }
            }
            _ => {
                i += 2;
            }
        }
    }

    out
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Classify a running Coding Agent's visible bottom screen lines into Working / Blocked / Idle.
/// Tuned for Pi (pi-pure), Codex CLI, Claude Code, and OpenCode while avoiding false positives
/// on ordinary completed prose (e.g. "Everything is working now" or "please approve the PR").
pub fn classify_screen_status(tail_lines: &[&str], idle_ms: u64) -> SessionStatus {
    if idle_ms < 1200 {
        return SessionStatus::Working;
    }
    let joined = tail_lines.join("\n");
    if is_blocked_prompt(&joined, tail_lines) {
        return SessionStatus::Blocked;
    }
    if is_working_indicator(tail_lines) {
        return SessionStatus::Working;
    }
    SessionStatus::Idle
}

fn is_blocked_prompt(joined: &str, tail_lines: &[&str]) -> bool {
    let lower = joined.to_ascii_lowercase();
    // High-precision confirmation cues across Pi, Codex, Claude Code, OpenCode, and shells
    if lower.contains("[y/n]")
        || lower.contains("(y/n)")
        || lower.contains("[y/n/a]")
        || lower.contains("allow once")
        || lower.contains("allow always")
        || lower.contains("allow for this session")
        || lower.contains("allow permission")
        || lower.contains("approve and run")
        || lower.contains("yes, proceed")
        || lower.contains("yes, allow")
        || lower.contains("do you want to proceed")
        || lower.contains("do you want to run")
        || lower.contains("do you want to allow")
        || lower.contains("would you like to run")
        || lower.contains("press enter to continue")
        || lower.contains("press enter to confirm")
        || lower.contains("confirm tool")
        || lower.contains("allow tool")
        || lower.contains("no, and tell claude")
    {
        return true;
    }
    // Numbered interactive choice menu at the very bottom (e.g. "1. Yes" / "2. No" or "❯ 1. Yes")
    let has_opt_yes = tail_lines.iter().any(|l| {
        let t = l.trim_start_matches([' ', '❯', '›', '>', '•', '▸', '*']).trim().to_ascii_lowercase();
        t.starts_with("1. yes") || t.starts_with("1) yes") || t.starts_with("1. allow")
    });
    let has_opt_no = tail_lines.iter().any(|l| {
        let t = l.trim_start_matches([' ', '❯', '›', '>', '•', '▸', '*']).trim().to_ascii_lowercase();
        t.starts_with("2. ") || t.starts_with("3. no") || t.starts_with("2) ")
    });
    has_opt_yes && has_opt_no
}

fn is_working_indicator(tail_lines: &[&str]) -> bool {
    const SPINNERS: &[char] = &[
        '⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏',
        '⣾', '⣽', '⣻', '⢿', '⡿', '⣟', '⣯', '⣷',
    ];
    // Only inspect the bottom 4 status/activity lines to avoid stale prose above
    let bottom = if tail_lines.len() > 4 {
        &tail_lines[tail_lines.len() - 4..]
    } else {
        tail_lines
    };
    for line in bottom {
        if line.chars().any(|c| SPINNERS.contains(&c)) {
            return true;
        }
        let lower = line.trim().to_ascii_lowercase();
        // Explicit interrupt/cancel hints shown exclusively while an agent turn is actively running
        if lower.contains("esc to interrupt")
            || lower.contains("esc to abort")
            || lower.contains("esc to cancel")
            || lower.contains("ctrl+c to interrupt")
            || lower.contains("ctrl+c to cancel")
        {
            return true;
        }
        // Active progress verbs with trailing ellipsis or status-bar elapsed time (e.g. "Thinking…", "Working (12s)")
        let has_ellipsis = lower.contains("...") || line.contains('…');
        if has_ellipsis
            && (lower.contains("thinking")
                || lower.contains("working")
                || lower.contains("running")
                || lower.contains("streaming")
                || lower.contains("generating")
                || lower.contains("executing"))
        {
            return true;
        }
        if (lower.starts_with("• working (")
            || lower.starts_with("working (")
            || lower.starts_with("thinking ("))
            && lower.contains('s')
        {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportableConversation {
    pub harness: String,
    /// Value passed to harness CLI on resume (Pi: `.jsonl` path or UUID; Codex/Claude: session UUID).
    pub session_ref: String,
    /// Short display ID (e.g. first 8 chars of UUID).
    pub short_id: String,
    pub cwd: PathBuf,
    pub title: String,
    pub updated_at: u64,
}

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or_else(now_secs)
}

fn clean_preview_title(raw: &str, max_chars: usize) -> String {
    let single: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = single.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn extract_json_text(val: &serde_json::Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(arr) = val.as_array() {
        for item in arr {
            if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                let t = text.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
            if let Some(text) = item.as_str() {
                let t = text.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

fn short_id_from(id: &str) -> String {
    let trimmed = id.trim();
    if trimmed.len() <= 8 {
        trimmed.to_string()
    } else {
        trimmed.chars().take(8).collect()
    }
}

pub fn parse_pi_jsonl(path: &Path) -> Option<ImportableConversation> {
    let file = fs::File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut session_id = String::new();
    let mut cwd: Option<PathBuf> = None;
    let mut title = String::new();

    for (idx, line) in reader.lines().take(50).enumerate() {
        let Ok(line) = line else {
            break;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        if idx == 0 && kind == "session" {
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                session_id = id.to_string();
            }
            if let Some(c) = v.get("cwd").and_then(|x| x.as_str()) {
                if !c.trim().is_empty() {
                    cwd = Some(PathBuf::from(c));
                }
            }
        } else if kind == "session_info" {
            if let Some(name) = v.get("name").and_then(|x| x.as_str()) {
                let cleaned = clean_preview_title(name, 48);
                if !cleaned.is_empty() {
                    title = cleaned;
                }
            }
        } else if kind == "message" && title.is_empty() {
            let role = v
                .get("message")
                .and_then(|m| m.get("role"))
                .and_then(|r| r.as_str())
                .unwrap_or("");
            if role == "user" {
                if let Some(content) = v.get("message").and_then(|m| m.get("content")) {
                    if let Some(txt) = extract_json_text(content) {
                        title = clean_preview_title(&txt, 48);
                    }
                }
            }
        }
    }

    if session_id.is_empty() {
        session_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("pi-session")
            .to_string();
    }
    let cwd = cwd.unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")));
    if title.is_empty() {
        let dir_name = cwd
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("pi");
        title = format!("Pi · {dir_name} ({})", short_id_from(&session_id));
    }

    Some(ImportableConversation {
        harness: "pi".to_string(),
        session_ref: path.to_string_lossy().to_string(),
        short_id: short_id_from(&session_id),
        cwd,
        title,
        updated_at: file_mtime_secs(path),
    })
}

pub fn parse_claude_jsonl(path: &Path) -> Option<ImportableConversation> {
    let file = fs::File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut session_id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let mut cwd: Option<PathBuf> = None;
    let mut title = String::new();

    for line in reader.lines().take(120) {
        let Ok(line) = line else {
            break;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(sid) = v.get("sessionId").and_then(|x| x.as_str()) {
            if !sid.trim().is_empty() {
                session_id = sid.to_string();
            }
        }
        if cwd.is_none() {
            if let Some(c) = v
                .get("cwd")
                .and_then(|x| x.as_str())
                .or_else(|| {
                    v.get("attachment")
                        .and_then(|a| a.get("snapshot"))
                        .and_then(|s| s.get("workingDirectory"))
                        .and_then(|w| w.as_str())
                })
            {
                if !c.trim().is_empty() {
                    cwd = Some(PathBuf::from(c));
                }
            }
        }
        if title.is_empty() {
            let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
            if kind == "queue-operation" {
                if let Some(c) = v.get("content").and_then(|x| x.as_str()) {
                    title = clean_preview_title(c, 48);
                }
            } else if kind == "user" {
                if let Some(content) = v.get("message").and_then(|m| m.get("content")) {
                    if let Some(txt) = extract_json_text(content) {
                        title = clean_preview_title(&txt, 48);
                    }
                }
            }
        }
    }

    if session_id.is_empty() {
        return None;
    }
    let cwd = cwd.unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")));
    if title.is_empty() {
        let dir_name = cwd
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("claude");
        title = format!("Claude · {dir_name} ({})", short_id_from(&session_id));
    }

    Some(ImportableConversation {
        harness: "claude".to_string(),
        session_ref: session_id.clone(),
        short_id: short_id_from(&session_id),
        cwd,
        title,
        updated_at: file_mtime_secs(path),
    })
}

pub fn extract_codex_uuid_from_filename(name: &str) -> Option<String> {
    let base = name
        .strip_suffix(".jsonl.zst")
        .or_else(|| name.strip_suffix(".jsonl"))
        .unwrap_or(name);
    let primary = base.split('_').next().unwrap_or(base);
    // Pattern: rollout-YYYY-MM-DDTHH-MM-SS-<36-char-uuid>
    if primary.len() >= 36 {
        let tail = &primary[primary.len() - 36..];
        let hyphen_ok = tail.as_bytes().get(8) == Some(&b'-')
            && tail.as_bytes().get(13) == Some(&b'-')
            && tail.as_bytes().get(18) == Some(&b'-')
            && tail.as_bytes().get(23) == Some(&b'-');
        if hyphen_ok {
            return Some(tail.to_string());
        }
    }
    None
}

pub fn parse_codex_session(path: &Path) -> Option<ImportableConversation> {
    let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut session_id = extract_codex_uuid_from_filename(fname).unwrap_or_default();
    let mut cwd: Option<PathBuf> = None;
    let mut title = String::new();

    if fname.ends_with(".jsonl") {
        if let Ok(file) = fs::File::open(path) {
            let reader = BufReader::new(file);
            for line in reader.lines().take(35) {
                let Ok(line) = line else {
                    break;
                };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
                if kind == "session_meta" {
                    if let Some(p) = v.get("payload") {
                        if let Some(sid) = p
                            .get("session_id")
                            .or_else(|| p.get("id"))
                            .and_then(|x| x.as_str())
                        {
                            session_id = sid.to_string();
                        }
                        if let Some(c) = p.get("cwd").and_then(|x| x.as_str()) {
                            if !c.trim().is_empty() {
                                cwd = Some(PathBuf::from(c));
                            }
                        }
                    }
                } else if kind == "response_item" && title.is_empty() {
                    if let Some(p) = v.get("payload") {
                        if p.get("role").and_then(|r| r.as_str()) == Some("user") {
                            if let Some(content) = p.get("content") {
                                if let Some(txt) = extract_json_text(content) {
                                    title = clean_preview_title(&txt, 48);
                                }
                            }
                        }
                    }
                } else if kind == "event_msg" && title.is_empty() {
                    if let Some(p) = v.get("payload") {
                        if p.get("type").and_then(|t| t.as_str()) == Some("user_message") {
                            if let Some(msg) = p.get("message").and_then(|m| m.as_str()) {
                                title = clean_preview_title(msg, 48);
                            }
                        }
                    }
                }
            }
        }
    }

    if session_id.is_empty() {
        return None;
    }
    let cwd = cwd.unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")));
    if title.is_empty() {
        title = format!("Codex 会话 ({})", short_id_from(&session_id));
    }

    Some(ImportableConversation {
        harness: "codex".to_string(),
        session_ref: session_id.clone(),
        short_id: short_id_from(&session_id),
        cwd,
        title,
        updated_at: file_mtime_secs(path),
    })
}

/// Inspect a user-provided `.jsonl` file path and auto-detect Pi / Claude / Codex metadata.
pub fn inspect_conversation_file(path: &Path) -> Option<ImportableConversation> {
    let raw = path.to_string_lossy();
    if raw.contains("/.claude/") || raw.contains("\\.claude\\") {
        return parse_claude_jsonl(path);
    }
    if raw.contains("/.codex/") || raw.contains("\\.codex\\") {
        return parse_codex_session(path);
    }
    if raw.contains("/.pi/") || raw.contains("\\.pi\\") {
        return parse_pi_jsonl(path);
    }
    // Peek first line to detect schema
    if let Ok(file) = fs::File::open(path) {
        let mut reader = BufReader::new(file);
        let mut first = String::new();
        if reader.read_line(&mut first).is_ok() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&first) {
                let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
                if kind == "session" {
                    return parse_pi_jsonl(path);
                }
                if kind == "session_meta" {
                    return parse_codex_session(path);
                }
                if v.get("sessionId").is_some() || kind == "queue-operation" {
                    return parse_claude_jsonl(path);
                }
            }
        }
    }
    parse_pi_jsonl(path)
}

fn collect_files_recursive(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, u64)>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, depth - 1, out);
        } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            if name.ends_with(".jsonl") || name.ends_with(".jsonl.zst") {
                out.push((p.clone(), file_mtime_secs(&p)));
            }
        }
    }
}

/// Discover recent local conversations across Pi, Claude Code, and Codex, newest first.
pub fn discover_importable_conversations() -> Vec<ImportableConversation> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut results: Vec<ImportableConversation> = Vec::new();

    // 1. Pi sessions (~/.pi/agent/sessions/<encoded-cwd>/*.jsonl)
    let pi_agent_dir = std::env::var("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join(".pi").join("agent"));
    let pi_root = pi_agent_dir.join("sessions");
    if pi_root.is_dir() {
        let mut files = Vec::new();
        collect_files_recursive(&pi_root, 3, &mut files);
        files.sort_by_key(|a| std::cmp::Reverse(a.1));
        for (p, _) in files.into_iter().take(100) {
            if let Some(conv) = parse_pi_jsonl(&p) {
                results.push(conv);
            }
        }
    }

    // 2. Claude Code sessions (~/.claude/projects/<encoded-cwd>/*.jsonl)
    let claude_root = home.join(".claude").join("projects");
    if claude_root.is_dir() {
        let mut files = Vec::new();
        collect_files_recursive(&claude_root, 3, &mut files);
        files.sort_by_key(|a| std::cmp::Reverse(a.1));
        for (p, _) in files.into_iter().take(100) {
            if let Some(conv) = parse_claude_jsonl(&p) {
                results.push(conv);
            }
        }
    }

    // 3. Codex sessions (~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl[.zst])
    let codex_root = home.join(".codex").join("sessions");
    if codex_root.is_dir() {
        let mut files = Vec::new();
        collect_files_recursive(&codex_root, 5, &mut files);
        files.sort_by_key(|a| std::cmp::Reverse(a.1));
        for (p, _) in files.into_iter().take(100) {
            if let Some(conv) = parse_codex_session(&p) {
                results.push(conv);
            }
        }
    }

    results.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
    results.truncate(250);
    results
}

pub fn filter_importable_conversations<'a>(
    items: &'a [ImportableConversation],
    query: &str,
    harness_filter: Option<&str>,
) -> Vec<&'a ImportableConversation> {
    let q = query.trim();
    items
        .iter()
        .filter(|c| {
            if let Some(hf) = harness_filter {
                if !hf.is_empty() && c.harness != hf {
                    return false;
                }
            }
            if q.is_empty() {
                return true;
            }
            contains_ascii_ci(&c.title, q)
                || contains_ascii_ci(&c.harness, q)
                || contains_ascii_ci(&c.session_ref, q)
                || contains_ascii_ci(&c.short_id, q)
                || contains_ascii_ci(&c.cwd.to_string_lossy(), q)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewTurn {
    pub role: &'static str,
    pub text: String,
}

/// Read up to the last 64 KiB of a Pi / Claude / Codex `.jsonl` session file
/// and extract the most recent `max_turns` user/assistant turns without spawning any process.
pub fn extract_preview_turns_from_jsonl(path: &Path, max_turns: usize) -> Vec<PreviewTurn> {
    use std::io::{Read, Seek, SeekFrom};
    if max_turns == 0 {
        return Vec::new();
    }
    let Ok(mut file) = fs::File::open(path) else {
        return Vec::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        return Vec::new();
    }
    const TAIL_BYTES: u64 = 65_536;
    let start = len.saturating_sub(TAIL_BYTES);
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut raw = Vec::with_capacity((len - start) as usize);
    if file.read_to_end(&mut raw).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&raw);
    let mut lines_iter = text.lines();
    if start > 0 {
        // Drop potentially truncated leading line
        lines_iter.next();
    }

    let mut turns: Vec<PreviewTurn> = Vec::new();
    for line in lines_iter {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let parsed: Option<(&'static str, String)> = match kind {
            // Pi format: { "type": "message", "message": { "role": "user"|"assistant", "content": ... } }
            "message" => {
                let msg = v.get("message");
                let role = msg
                    .and_then(|m| m.get("role"))
                    .and_then(|r| r.as_str())
                    .unwrap_or("");
                let label = match role {
                    "user" => Some("你"),
                    "assistant" => Some("AI"),
                    _ => None,
                };
                label.and_then(|r| {
                    msg.and_then(|m| m.get("content"))
                        .and_then(extract_json_text)
                        .map(|t| (r, t))
                })
            }
            // Claude Code format: { "type": "user"|"assistant", "message": { "content": ... } }
            "user" | "assistant" => {
                let label = if kind == "user" { "你" } else { "AI" };
                v.get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(extract_json_text)
                    .map(|t| (label, t))
            }
            // Codex rollout response_item
            "response_item" => {
                let p = v.get("payload");
                let role = p
                    .and_then(|x| x.get("role"))
                    .and_then(|r| r.as_str())
                    .unwrap_or("");
                let label = match role {
                    "user" => Some("你"),
                    "assistant" => Some("AI"),
                    _ => None,
                };
                label.and_then(|r| {
                    p.and_then(|x| x.get("content"))
                        .and_then(extract_json_text)
                        .map(|t| (r, t))
                })
            }
            // Codex event_msg
            "event_msg" => {
                let p = v.get("payload");
                let et = p
                    .and_then(|x| x.get("type"))
                    .and_then(|t| t.as_str())
                    .unwrap_or("");
                let label = match et {
                    "user_message" => Some("你"),
                    "agent_message" => Some("AI"),
                    _ => None,
                };
                label.and_then(|r| {
                    p.and_then(|x| x.get("message"))
                        .and_then(|m| m.as_str())
                        .map(|t| (r, t.to_string()))
                })
            }
            _ => None,
        };

        if let Some((role, body)) = parsed {
            let cleaned = clean_preview_title(&body, 140);
            if cleaned.is_empty() {
                continue;
            }
            if let Some(last) = turns.last() {
                if last.role == role && last.text == cleaned {
                    continue;
                }
            }
            turns.push(PreviewTurn {
                role,
                text: cleaned,
            });
        }
    }

    if turns.len() > max_turns {
        turns.drain(0..turns.len() - max_turns);
    }
    turns
}

fn newest_jsonl_in_dir(dir: &Path) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let mut best: Option<(u64, PathBuf)> = None;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("jsonl"))
                    .unwrap_or(false)
            {
                let mtime = file_mtime_secs(&p);
                if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                    best = Some((mtime, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn resolve_session_jsonl_path(item: &SessionItem) -> Option<PathBuf> {
    if let Some(ref sid) = item.meta.external_session_id {
        let p = PathBuf::from(sid);
        if p.is_file() && sid.ends_with(".jsonl") {
            return Some(p);
        }
    }
    let home = dirs::home_dir()?;
    let harness = item.meta.harness.to_ascii_lowercase();
    if harness == "pi" || harness == "pi-pure" {
        let agent_dir = std::env::var("PI_CODING_AGENT_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| home.join(".pi").join("agent"));
        let canonical = fs::canonicalize(&item.path).unwrap_or_else(|_| item.path.clone());
        let encoded = canonical
            .to_string_lossy()
            .trim_start_matches(['/', '\\'])
            .replace(['/', '\\', ':'], "-");
        let dir = agent_dir.join("sessions").join(format!("--{encoded}--"));
        return newest_jsonl_in_dir(&dir);
    }
    if harness == "claude" {
        let canonical = fs::canonicalize(&item.path).unwrap_or_else(|_| item.path.clone());
        let encoded = canonical.to_string_lossy().replace(['/', '\\', ':'], "-");
        let dir = home.join(".claude").join("projects").join(encoded);
        if let Some(ref sid) = item.meta.external_session_id {
            let exact = dir.join(format!("{sid}.jsonl"));
            if exact.is_file() {
                return Some(exact);
            }
        }
        return newest_jsonl_in_dir(&dir);
    }
    if harness == "codex" {
        if let Some(ref sid) = item.meta.external_session_id {
            let codex_root = home.join(".codex").join("sessions");
            if codex_root.is_dir() {
                let mut files = Vec::new();
                collect_files_recursive(&codex_root, 5, &mut files);
                files.sort_by_key(|a| std::cmp::Reverse(a.1));
                for (p, _) in files {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.ends_with(".jsonl") && name.contains(sid.as_str()) {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Load a read-only tail preview of the last `max_turns` conversation messages for a dormant session.
pub fn load_session_preview_messages(item: &SessionItem, max_turns: usize) -> Vec<PreviewTurn> {
    let Some(path) = resolve_session_jsonl_path(item) else {
        return Vec::new();
    };
    extract_preview_turns_from_jsonl(&path, max_turns)
}

/// Zero-subprocess pure-Rust Git HEAD branch reader (supports standard repos,
/// detached HEAD short SHA, and linked worktrees where `.git` is a `gitdir:` file).
pub fn read_git_branch(dir: &Path) -> Option<String> {
    let mut cur = Some(dir);
    for _ in 0..16 {
        let Some(d) = cur else {
            break;
        };
        let dot_git = d.join(".git");
        let head_path = if dot_git.is_dir() {
            Some(dot_git.join("HEAD"))
        } else if dot_git.is_file() {
            fs::read_to_string(&dot_git).ok().and_then(|s| {
                let raw = s.trim().strip_prefix("gitdir:")?.trim();
                let p = PathBuf::from(raw);
                let resolved = if p.is_absolute() { p } else { d.join(p) };
                Some(resolved.join("HEAD"))
            })
        } else {
            None
        };
        if let Some(hp) = head_path {
            let content = fs::read_to_string(&hp).ok()?;
            let line = content.lines().next()?.trim();
            if let Some(r) = line.strip_prefix("ref: refs/heads/") {
                let branch: String = r.chars().take(24).collect();
                if !branch.is_empty() {
                    return Some(branch);
                }
            } else if let Some(r) = line.strip_prefix("ref: ") {
                let tail = r.rsplit('/').next().unwrap_or(r);
                let branch: String = tail.chars().take(24).collect();
                if !branch.is_empty() {
                    return Some(branch);
                }
            } else if line.len() >= 7 && line.chars().all(|c| c.is_ascii_hexdigit()) {
                return Some(format!("@{}", &line[..7]));
            }
            return None;
        }
        cur = d.parent();
    }
    None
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirCandidate {
    pub name: String,
    pub path: PathBuf,
    pub is_parent: bool,
    pub is_git_repo: bool,
}

/// Expand leading `~` or `~/` (or `~\` on Windows) to the user's home directory.
pub fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    }
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = dirs::home_dir() {
            return if rest.is_empty() {
                home
            } else {
                home.join(rest)
            };
        }
    }
    PathBuf::from(trimmed)
}

/// Pure-Rust interactive directory browser & prefix filter for `Alt+O` Attach Folder modal.
/// Returns `(resolved_target_dir, candidates)` capped at 120 entries, prioritizing Git repos.
pub fn list_dir_candidates(raw: &str) -> (PathBuf, Vec<DirCandidate>) {
    let trimmed = raw.trim();
    let ends_sep = trimmed.ends_with('/') || trimmed.ends_with('\\');
    let expanded = expand_tilde_path(trimmed);

    let (scan_dir, filter_lower) = if ends_sep || expanded.is_dir() {
        (expanded.clone(), String::new())
    } else {
        let parent = expanded
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let frag = expanded
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        (parent, frag)
    };

    let mut out = Vec::new();
    if filter_lower.is_empty() {
        if let Some(parent) = scan_dir.parent() {
            if parent != scan_dir {
                out.push(DirCandidate {
                    name: "..".to_string(),
                    path: parent.to_path_buf(),
                    is_parent: true,
                    is_git_repo: false,
                });
            }
        }
    }

    let mut subdirs = Vec::new();
    if let Ok(rd) = fs::read_dir(&scan_dir) {
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if !ft.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && !filter_lower.starts_with('.') {
                continue;
            }
            if !filter_lower.is_empty() && !name.to_lowercase().contains(&filter_lower) {
                continue;
            }
            let path = entry.path();
            let is_git_repo = path.join(".git").exists();
            subdirs.push(DirCandidate {
                name,
                path,
                is_parent: false,
                is_git_repo,
            });
            if subdirs.len() >= 120 {
                break;
            }
        }
    }

    subdirs.sort_by(|a, b| {
        b.is_git_repo
            .cmp(&a.is_git_repo)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out.extend(subdirs);
    (expanded, out)
}

/// Format a session's metadata, structured JSONL turns, and ANSI-stripped terminal scrollback
/// into a clean, self-contained Markdown transcript (pure Rust, zero external crates).
pub fn format_session_markdown(
    item: &SessionItem,
    scrollback: &[ScrollbackLine],
    turns: &[PreviewTurn],
    git_branch: Option<&str>,
    exported_at_secs: u64,
) -> String {
    let mut md = String::with_capacity(4096);
    md.push_str(&format!("# {}\n\n", item.meta.display_title()));
    md.push_str(&format!("- **Harness**: `{}`\n", item.meta.harness));
    md.push_str(&format!("- **目录**: `{}`\n", item.path.display()));
    if let Some(br) = git_branch {
        md.push_str(&format!("- **Git 分支**: `{br}`\n"));
    }
    md.push_str(&format!("- **导出时间戳**: `{exported_at_secs}`\n\n"));

    if !turns.is_empty() {
        md.push_str("## 对话记录摘要\n\n");
        for turn in turns {
            md.push_str(&format!("### {}\n\n{}\n\n", turn.role, turn.text));
        }
    }

    if !scrollback.is_empty() {
        md.push_str("## 终端完整回滚输出\n\n```text\n");
        for line in scrollback {
            md.push_str(&line.text);
            md.push('\n');
        }
        md.push_str("```\n");
    } else if turns.is_empty() {
        md.push_str("_（当前会话暂无可导出的对话记录或终端输出）_\n");
    }
    md
}

/// Export a session's transcript into `<workspace_dir>/exports/<slug>-<ts>.md`.
/// Never writes inside external mounted project directories (`custom_path.is_some()`).
pub fn export_session_markdown(
    item: &SessionItem,
    workspace_dir: &Path,
) -> Result<PathBuf, String> {
    let exports_dir = workspace_dir.join("exports");
    fs::create_dir_all(&exports_dir).map_err(|e| format!("无法创建导出目录: {e}"))?;

    let scrollback = item
        .runtime
        .as_ref()
        .map(SessionRuntime::capture_scrollback_lines)
        .unwrap_or_default();
    let turns = load_session_preview_messages(item, 60);
    let git_branch = read_git_branch(&item.path);
    let ts = now_secs();
    let md = format_session_markdown(item, &scrollback, &turns, git_branch.as_deref(), ts);

    let safe_slug: String = item
        .meta
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let slug = if safe_slug.is_empty() {
        "session".to_string()
    } else {
        safe_slug
    };
    let out_path = exports_dir.join(format!("{slug}-{ts}.md"));
    fs::write(&out_path, md).map_err(|e| format!("写入 Markdown 失败: {e}"))?;
    Ok(out_path)
}

/// Pure-Rust bounded project file collector for `Alt+A` Quick File Picker (`@path` injection).
/// Skips noisy build/VCS dirs and symlinks; capped at depth 7 and 1500 files for <5ms response.
pub fn collect_project_files(root: &Path) -> Vec<String> {
    const MAX_DEPTH: usize = 7;
    const MAX_FILES: usize = 1500;
    const SKIP_DIRS: &[&str] = &[
        ".git",
        "target",
        "node_modules",
        ".venv",
        "__pycache__",
        "dist",
        "build",
        ".next",
        ".cache",
        "vendor",
    ];

    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];

    while let Some((dir, prefix, depth)) = stack.pop() {
        if out.len() >= MAX_FILES {
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        let mut subdirs = Vec::new();
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if ft.is_dir() {
                if depth < MAX_DEPTH && !SKIP_DIRS.contains(&name.as_str()) {
                    let rel = if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    };
                    subdirs.push((entry.path(), rel, depth + 1));
                }
            } else if ft.is_file() {
                let rel = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                out.push(rel);
                if out.len() >= MAX_FILES {
                    break;
                }
            }
        }
        for sd in subdirs.into_iter().rev() {
            stack.push(sd);
        }
    }
    out.sort();
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedCodeBlock {
    pub lang: String,
    pub body: String,
    pub line_count: usize,
}

fn strip_tui_quote_prefix(s: &str) -> &str {
    let mut cur = s.trim_start();
    while let Some(rest) = cur
        .strip_prefix('│')
        .or_else(|| cur.strip_prefix('┃'))
        .or_else(|| cur.strip_prefix('▎'))
        .or_else(|| cur.strip_prefix('▌'))
    {
        cur = rest.strip_prefix(' ').unwrap_or(rest);
    }
    cur
}

/// Extract Markdown fenced code blocks (or `$ ` / `❯ ` shell command fallback)
/// from ANSI-stripped terminal scrollback lines, returned newest-first.
pub fn extract_code_blocks_from_lines(lines: &[ScrollbackLine]) -> Vec<ExtractedCodeBlock> {
    let mut blocks: Vec<ExtractedCodeBlock> = Vec::new();
    let mut in_fence: Option<(char, usize, String, Vec<String>)> = None;

    for line in lines {
        let cleaned = strip_tui_quote_prefix(&line.text);
        let trimmed = cleaned.trim();
        if let Some((fence_ch, fence_len, lang, mut buf)) = in_fence.take() {
            let run_len = trimmed.chars().take_while(|&c| c == fence_ch).count();
            let rest_after_run = &trimmed[run_len..];
            let is_close = run_len >= fence_len && rest_after_run.trim().is_empty();
            if is_close {
                while buf.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
                    buf.pop();
                }
                if !buf.is_empty() {
                    let body = buf.join("\n");
                    let line_count = buf.len();
                    let lang_norm = if lang.is_empty() {
                        "text".to_string()
                    } else {
                        lang
                    };
                    if blocks.last().map(|b| b.body.as_str()) != Some(body.as_str()) {
                        blocks.push(ExtractedCodeBlock {
                            lang: lang_norm,
                            body,
                            line_count,
                        });
                    }
                }
            } else {
                buf.push(cleaned.trim_end().to_string());
                in_fence = Some((fence_ch, fence_len, lang, buf));
            }
        } else if let Some(ch) = trimmed.chars().next().filter(|&c| c == '`' || c == '~') {
            let run_len = trimmed.chars().take_while(|&c| c == ch).count();
            if run_len >= 3 {
                let rest = &trimmed[run_len..];
                if ch == '`' && rest.contains('`') {
                    continue;
                }
                let lang = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| {
                        !c.is_alphanumeric() && c != '_' && c != '-' && c != '+'
                    })
                    .to_lowercase();
                in_fence = Some((ch, run_len, lang, Vec::new()));
            }
        }
    }

    if blocks.is_empty() {
        // Fallback: extract `$ cmd` / `❯ cmd` shell command lines
        for line in lines {
            let trimmed = strip_tui_quote_prefix(&line.text).trim();
            let cmd = trimmed
                .strip_prefix("$ ")
                .or_else(|| trimmed.strip_prefix("❯ "))
                .map(str::trim)
                .filter(|c| !c.is_empty() && c.len() <= 512);
            if let Some(c) = cmd {
                if blocks.last().map(|b| b.body.as_str()) != Some(c) {
                    blocks.push(ExtractedCodeBlock {
                        lang: "sh".to_string(),
                        body: c.to_string(),
                        line_count: 1,
                    });
                }
            }
        }
    }

    blocks.reverse();
    blocks.truncate(60);
    blocks
}

/// Build a compact Markdown handoff brief summarizing a source session's workspace,
/// modified files, and recent conversation turns (or live scrollback fallback)
/// so another Harness can continue seamlessly.
pub fn build_handoff_prompt(
    item: &SessionItem,
    git_branch: Option<&str>,
    changed_files: &[String],
    max_chars: usize,
) -> String {
    let mut out = String::new();
    let branch_str = git_branch.unwrap_or("(none)");
    out.push_str(&format!(
        "[Qcin 上下文接力] 源会话: {} ({}) | 目录: {} | 分支: {}\n\n",
        item.meta.display_title(),
        item.meta.harness,
        item.path.display(),
        branch_str
    ));

    if !changed_files.is_empty() {
        out.push_str("当前未提交变更文件:\n");
        for f in changed_files.iter().take(12) {
            out.push_str(&format!("- {f}\n"));
        }
        if changed_files.len() > 12 {
            out.push_str(&format!("... (+{})\n", changed_files.len() - 12));
        }
        out.push('\n');
    }

    let turns = load_session_preview_messages(item, 6);
    if !turns.is_empty() {
        out.push_str("最近对话摘要:\n");
        for turn in turns {
            let snippet: String = turn.text.chars().take(300).collect();
            out.push_str(&format!("{}: {}\n", turn.role, snippet));
        }
        out.push('\n');
    } else if let Some(ref rt) = item.runtime {
        let lines = rt.capture_scrollback_lines();
        let mut tail: Vec<String> = lines
            .into_iter()
            .map(|l| l.text.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if tail.len() > 28 {
            tail.drain(0..tail.len() - 28);
        }
        if !tail.is_empty() {
            out.push_str("最近终端输出摘要:\n");
            for l in tail {
                let clipped: String = l.chars().take(180).collect();
                out.push_str(&format!("{clipped}\n"));
            }
            out.push('\n');
        }
    }

    out.push_str("请基于以上交接上下文继续推进任务；先确认当前工作区状态，再给出或执行下一步。");
    if out.chars().count() > max_chars {
        out.chars().take(max_chars).collect()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_inject_prompt_interactively_handles_slash_and_paste_mode() {
        assert!(!should_inject_prompt_interactively(&PromptMode::Arg, "fix tests"));
        assert!(should_inject_prompt_interactively(&PromptMode::Arg, "/model"));
        assert!(should_inject_prompt_interactively(&PromptMode::Arg, "  /review src"));
        assert!(should_inject_prompt_interactively(&PromptMode::Paste, "fix tests"));
        assert!(should_inject_prompt_interactively(&PromptMode::Paste, "/models"));
    }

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
        assert_eq!(log.back().map(std::string::String::as_str), Some("row-2099"));
    }

    #[test]
    fn search_scrollback_matches_case_insensitively_and_handles_cjk() {
        let lines = vec![
            ScrollbackLine {
                line_no: 1,
                scrollback_offset: 20,
                text: "Error: Connection Timeout".to_string(),
                osc8_uris: Vec::new(),
            },
            ScrollbackLine {
                line_no: 2,
                scrollback_offset: 10,
                text: "正在重构终端渲染引擎".to_string(),
                osc8_uris: Vec::new(),
            },
            ScrollbackLine {
                line_no: 3,
                scrollback_offset: 0,
                text: "all tests passed".to_string(),
                osc8_uris: Vec::new(),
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

    #[test]
    fn build_resume_args_targets_exact_imported_session_per_harness() {
        let pi = HarnessConfig {
            cmd: "pi-pure".to_string(),
            extra_args: vec![],
            resume_args: vec!["-c".to_string()],
            prompt_mode: PromptMode::Arg,
            config_source: Some("pi".to_string()),
        };
        assert_eq!(
            build_resume_args(&pi, Some("/tmp/s1.jsonl")),
            vec!["--session", "/tmp/s1.jsonl"]
        );
        assert_eq!(build_resume_args(&pi, None), vec!["-c"]);

        let codex = HarnessConfig {
            cmd: "codex".to_string(),
            extra_args: vec![],
            resume_args: vec!["resume".to_string(), "--last".to_string()],
            prompt_mode: PromptMode::Arg,
            config_source: Some("codex".to_string()),
        };
        assert_eq!(
            build_resume_args(&codex, Some("01a24c69-81ea-7523-b542-0057182a96ce")),
            vec!["resume", "01a24c69-81ea-7523-b542-0057182a96ce"]
        );

        let claude = HarnessConfig {
            cmd: "claude".to_string(),
            extra_args: vec![],
            resume_args: vec!["-c".to_string()],
            prompt_mode: PromptMode::Arg,
            config_source: Some("claude".to_string()),
        };
        assert_eq!(
            build_resume_args(&claude, Some("dd4a8f3a-67ad-410c-b43c-815f57ed0de2")),
            vec!["--resume", "dd4a8f3a-67ad-410c-b43c-815f57ed0de2"]
        );
    }

    #[test]
    fn parse_imported_pi_claude_jsonl_and_codex_filename() {
        let tmp = std::env::temp_dir().join(format!("qcin-import-test-{}", now_millis()));
        let _ = fs::create_dir_all(&tmp);

        let pi_path = tmp.join("pi-sample.jsonl");
        fs::write(
            &pi_path,
            concat!(
                "{\"type\":\"session\",\"version\":3,\"id\":\"01a260d3-6b77-711d-a887-346c635a8d25\",\"cwd\":\"/tmp\"}\n",
                "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"重构双栏终端\"}]}}\n"
            ),
        )
        .unwrap();
        let pi_conv = inspect_conversation_file(&pi_path).expect("pi parsed");
        assert_eq!(pi_conv.harness, "pi");
        assert_eq!(pi_conv.short_id, "01a260d3");
        assert_eq!(pi_conv.title, "重构双栏终端");
        assert_eq!(pi_conv.cwd, PathBuf::from("/tmp"));

        let claude_path = tmp.join("dd4a8f3a-67ad-410c-b43c-815f57ed0de2.jsonl");
        fs::write(
            &claude_path,
            concat!(
                "{\"type\":\"queue-operation\",\"sessionId\":\"dd4a8f3a-67ad-410c-b43c-815f57ed0de2\",\"content\":\"排查网关超时\"}\n",
                "{\"attachment\":{\"snapshot\":{\"workingDirectory\":\"/tmp\"}}}\n"
            ),
        )
        .unwrap();
        let claude_conv = inspect_conversation_file(&claude_path).expect("claude parsed");
        assert_eq!(claude_conv.harness, "claude");
        assert_eq!(claude_conv.session_ref, "dd4a8f3a-67ad-410c-b43c-815f57ed0de2");
        assert_eq!(claude_conv.title, "排查网关超时");

        let codex_uuid = extract_codex_uuid_from_filename(
            "rollout-2026-12-07T01-31-52-01a24c69-81ea-7523-b542-0057182a96ce.jsonl.zst",
        );
        assert_eq!(
            codex_uuid.as_deref(),
            Some("01a24c69-81ea-7523-b542-0057182a96ce")
        );

        let all = vec![pi_conv, claude_conv];
        assert_eq!(filter_importable_conversations(&all, "", Some("pi")).len(), 1);
        assert_eq!(filter_importable_conversations(&all, "网关", None).len(), 1);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn terminal_query_responder_answers_dsr_da_kitty_osc_and_split_chunks() {
        let mut tail = Vec::new();
        let r1 = collect_terminal_query_replies(
            &mut tail,
            b"hello\x1b[6n\x1b[c\x1b[?u\x1b]11;?\x07",
            (4, 9),
        );
        assert_eq!(
            r1,
            b"\x1b[5;10R\x1b[?62;22c\x1b[?0u\x1b]11;rgb:1010/1212/1a1a\x1b\\"
        );
        assert!(tail.is_empty());

        // Query split across two read() chunks
        let r2 = collect_terminal_query_replies(&mut tail, b"abc\x1b[6", (0, 0));
        assert!(r2.is_empty());
        assert_eq!(tail, b"\x1b[6");
        let r3 = collect_terminal_query_replies(&mut tail, b"nxyz", (2, 3));
        assert_eq!(r3, b"\x1b[3;4R");
        assert!(tail.is_empty());
    }

    #[test]
    fn extract_screen_selection_handles_multiline_and_cjk() {
        let mut parser = vt100::Parser::new(5, 30, 0);
        parser.process(b"hello world\r\n\xe4\xb8\xad\xe6\x96\x87\xe6\xb5\x8b\xe8\xaf\x95 OK\r\nthird line");
        let screen = parser.screen();

        assert_eq!(extract_screen_selection(screen, (0, 6), (0, 10)), "world");
        // Reverse drag across CJK + ASCII
        assert_eq!(
            extract_screen_selection(screen, (1, 10), (1, 0)),
            "中文测试 OK"
        );
        // Multi-line selection
        assert_eq!(
            extract_screen_selection(screen, (0, 6), (2, 4)),
            "world\n中文测试 OK\nthird"
        );
    }

    #[test]
    fn classify_screen_status_distinguishes_agents_and_avoids_prose_false_positives() {
        // Active streaming always Working
        assert_eq!(classify_screen_status(&["done"], 300), SessionStatus::Working);

        // Claude Code / Codex / Pi / OpenCode confirmation prompts -> Blocked
        assert_eq!(
            classify_screen_status(&["Do you want to proceed?", "❯ 1. Yes", "  2. No"], 3000),
            SessionStatus::Blocked
        );
        assert_eq!(
            classify_screen_status(&["Approve and run `rm -f tmp.log`? [y/N]"], 3000),
            SessionStatus::Blocked
        );
        assert_eq!(
            classify_screen_status(&["Allow permission for bash tool (Allow once / Deny)"], 3000),
            SessionStatus::Blocked
        );

        // Active status bars / spinners -> Working
        assert_eq!(
            classify_screen_status(&["• Working (14s · esc to interrupt)"], 3000),
            SessionStatus::Working
        );
        assert_eq!(
            classify_screen_status(&["⠋ Thinking…"], 3000),
            SessionStatus::Working
        );
        assert_eq!(
            classify_screen_status(&["Streaming response... (esc to abort)"], 3000),
            SessionStatus::Working
        );

        // Completed prose mentioning "working", "thinking", or "approve" -> Idle (no false positive!)
        assert_eq!(
            classify_screen_status(
                &[
                    "Everything is working great now.",
                    "I was thinking we should approve the PR after CI passes.",
                    "> "
                ],
                3000
            ),
            SessionStatus::Idle
        );
    }

    #[test]
    fn redteam_streaming_throughput_50k_lines_bounded_memory() {
        let mut log = VecDeque::new();
        let mut pending = String::new();
        let mut parser = vt100::Parser::new(30, 100, 200);
        let mut payload = Vec::with_capacity(50_000 * 32);
        for i in 0..50_000usize {
            use std::io::Write;
            let _ = write!(
                payload,
                "\x1b[36m[stream #{i:05}]\x1b[0m 🚀 中文流式吞吐测试 ok\r\n"
            );
        }
        let start = std::time::Instant::now();
        for chunk in payload.chunks(8192) {
            parser.process(chunk);
            append_stripped_pty_lines(&mut log, &mut pending, chunk);
        }
        let elapsed = start.elapsed();
        assert_eq!(log.len(), 2000);
        assert!(log.back().unwrap().contains("[stream #49999]"));
        assert!(
            elapsed.as_secs_f64() < 5.0,
            "50k-line streaming stress test too slow: {elapsed:?}"
        );
    }

    #[test]
    fn extract_preview_turns_reads_pi_claude_and_codex_jsonl_tail() {
        let dir = std::env::temp_dir().join(format!(
            "qcin-preview-test-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("mixed.jsonl");
        let data = concat!(
            "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"帮我优化 Qcin 启动速度\"}}\n",
            "{\"type\":\"message\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"已完成渲染调度优化，空载 CPU 降至 0%。\"}]}}\n",
            "{\"type\":\"user\",\"message\":{\"content\":\"继续加上休眠预览\"}}\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":\"已支持 Alt+Z 一键休眠与零进程预览。\"}}\n",
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"验证 Codex 格式\"}}\n",
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"Codex 预览解析通过\"}}\n"
        );
        fs::write(&p, data).unwrap();

        let all = extract_preview_turns_from_jsonl(&p, 10);
        assert_eq!(all.len(), 6);
        assert_eq!(all[0].role, "你");
        assert!(all[0].text.contains("优化 Qcin"));
        assert_eq!(all[1].role, "AI");
        assert!(all[1].text.contains("空载 CPU"));
        assert_eq!(all[5].role, "AI");
        assert!(all[5].text.contains("Codex 预览解析通过"));

        let capped = extract_preview_turns_from_jsonl(&p, 2);
        assert_eq!(capped.len(), 2);
        assert_eq!(capped[0].role, "你");
        assert!(capped[0].text.contains("验证 Codex 格式"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_git_branch_handles_normal_repo_detached_head_and_worktree() {
        let base = std::env::temp_dir().join(format!("qcin-git-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        // 1. Standard repo with nested subdir
        let repo = base.join("repo");
        let sub = repo.join("src").join("nested");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(&sub).unwrap();
        fs::write(repo.join(".git").join("HEAD"), "ref: refs/heads/feat/swarm\n").unwrap();
        assert_eq!(read_git_branch(&sub).as_deref(), Some("feat/swarm"));

        // 2. Detached HEAD short SHA
        fs::write(
            repo.join(".git").join("HEAD"),
            "14e6d5489abcdef0123456789abcdef012345678\n",
        )
        .unwrap();
        assert_eq!(read_git_branch(&repo).as_deref(), Some("@14e6d54"));

        // 3. Linked worktree via `.git` file pointing to relative gitdir
        let wt = base.join("wt");
        let wt_gitdir = base.join("wt-gitdir");
        fs::create_dir_all(&wt).unwrap();
        fs::create_dir_all(&wt_gitdir).unwrap();
        fs::write(wt.join(".git"), "gitdir: ../wt-gitdir\n").unwrap();
        fs::write(wt_gitdir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(read_git_branch(&wt).as_deref(), Some("main"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn redteam_corrupted_jsonl_and_broken_git_never_panics() {
        let base = std::env::temp_dir().join(format!("qcin-redteam-rt8-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // 1. 256 KiB binary/invalid-UTF-8 prefix + truncated JSON + valid tail lines
        let corrupt = base.join("corrupt.jsonl");
        let mut raw = vec![0xFFu8, 0xFE, 0x00, b'{', b'\n'];
        raw.resize(256 * 1024, 0x80);
        raw.extend_from_slice(b"\n{\"broken_json\": [1, 2,\n");
        raw.extend_from_slice(
            b"{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"\xF0\x9F\x9A\x80 \xE4\xB8\xAD\xE6\x96\x87\xE7\xBA\xA2\xE9\x98\x9F\xE5\x8E\x8B\xE6\xB5\x8B\"}}\n",
        );
        raw.extend_from_slice(
            b"{\"type\":\"message\",\"message\":{\"role\":\"assistant\",\"content\":\"tail ok\"}}\n",
        );
        fs::write(&corrupt, &raw).unwrap();

        let t0 = std::time::Instant::now();
        let turns = extract_preview_turns_from_jsonl(&corrupt, 4);
        assert!(
            t0.elapsed().as_millis() < 200,
            "64 KiB tail preview took too long: {:?}",
            t0.elapsed()
        );
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].role, "你");
        assert!(turns[0].text.contains("红队压测"));
        assert_eq!(turns[1].role, "AI");
        assert_eq!(turns[1].text, "tail ok");
        assert!(extract_preview_turns_from_jsonl(&corrupt, 0).is_empty());

        // 2. Broken .git worktree file & empty HEAD must cleanly return None
        let broken_wt = base.join("broken-wt");
        fs::create_dir_all(&broken_wt).unwrap();
        fs::write(broken_wt.join(".git"), "gitdir: /nonexistent/qcin/path\n").unwrap();
        assert_eq!(read_git_branch(&broken_wt), None);

        let empty_repo = base.join("empty-head");
        fs::create_dir_all(empty_repo.join(".git")).unwrap();
        fs::write(empty_repo.join(".git").join("HEAD"), "   \n").unwrap();
        assert_eq!(read_git_branch(&empty_repo), None);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn expand_tilde_and_list_dir_candidates_filters_and_detects_git_repos() {
        let home = expand_tilde_path("~");
        assert!(!home.as_os_str().is_empty());
        let sub = expand_tilde_path("~/qcin_sub");
        assert!(sub.ends_with("qcin_sub"));

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("qcin_dir_browse_{ts}"));
        let alpha = base.join("alpha-notes");
        let z_repo = base.join("zeta-repo");
        let hidden = base.join(".secret");
        fs::create_dir_all(&alpha).unwrap();
        fs::create_dir_all(z_repo.join(".git")).unwrap();
        fs::create_dir_all(&hidden).unwrap();

        let (_, items) = list_dir_candidates(&format!("{}/", base.display()));
        assert!(items.iter().any(|c| c.is_parent && c.name == ".."));
        let non_parent: Vec<&DirCandidate> = items.iter().filter(|c| !c.is_parent).collect();
        assert_eq!(non_parent.len(), 2);
        assert_eq!(non_parent[0].name, "zeta-repo");
        assert!(non_parent[0].is_git_repo);
        assert_eq!(non_parent[1].name, "alpha-notes");
        assert!(!non_parent[1].is_git_repo);

        let (_, filtered) = list_dir_candidates(&format!("{}/alp", base.display()));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "alpha-notes");

        let (_, empty) = list_dir_candidates("/nonexistent_qcin_dir_xyz/foo");
        assert!(empty.is_empty());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn export_session_markdown_writes_clean_report_without_touching_external_dir() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let ws = std::env::temp_dir().join(format!("qcin_export_ws_{ts}"));
        let ext = std::env::temp_dir().join(format!("qcin_export_ext_{ts}"));
        fs::create_dir_all(&ws).unwrap();
        fs::create_dir_all(&ext).unwrap();

        let item = SessionItem {
            meta: SessionMeta {
                name: "demo-ext".into(),
                title: "演示外部项目".into(),
                harness: "pi".into(),
                created_at: 100,
                last_active_at: 200,
                pinned: false,
                custom_path: Some(ext.to_string_lossy().into_owned()),
                external_session_id: None,
            },
            path: ext.clone(),
            runtime: None,
            cached_status: SessionStatus::Dormant,
            has_unread: false,
        };

        let turns = vec![
            PreviewTurn {
                role: "你",
                text: "请优化构建体积".into(),
            },
            PreviewTurn {
                role: "AI",
                text: "已完成符号剥离".into(),
            },
        ];
        let sb = vec![ScrollbackLine {
            line_no: 1,
            text: "Finished release profile".into(),
            scrollback_offset: 0,
            osc8_uris: Vec::new(),
        }];
        let md = format_session_markdown(&item, &sb, &turns, Some("main"), 1700000000);
        assert!(md.contains("# 演示外部项目"));
        assert!(md.contains("Git 分支**: `main`"));
        assert!(md.contains("### 你\n\n请优化构建体积"));
        assert!(md.contains("Finished release profile"));

        let exported = export_session_markdown(&item, &ws).unwrap();
        assert!(exported.starts_with(ws.join("exports")));
        assert!(exported.is_file());
        assert_eq!(fs::read_dir(&ext).unwrap().count(), 0);

        let _ = fs::remove_dir_all(&ws);
        let _ = fs::remove_dir_all(&ext);
    }

    #[test]
    fn redteam_markdown_export_cjk_emoji_and_large_scrollback_bounded() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let ws = std::env::temp_dir().join(format!("qcin_rt_exp_ws_{ts}"));
        let ext = std::env::temp_dir().join(format!("qcin_rt_exp_ext_{ts}"));
        fs::create_dir_all(&ws).unwrap();
        fs::create_dir_all(&ext).unwrap();

        // Session name with path traversal / CJK / Emoji / Windows-illegal chars
        let item = SessionItem {
            meta: SessionMeta {
                name: "../测试:项目*🚀?\\evil".into(),
                title: "红队🚀极限导出".into(),
                harness: "codex".into(),
                created_at: 1,
                last_active_at: 2,
                pinned: false,
                custom_path: Some(ext.to_string_lossy().into_owned()),
                external_session_id: None,
            },
            path: ext.clone(),
            runtime: None,
            cached_status: SessionStatus::Dormant,
            has_unread: false,
        };

        let sb: Vec<ScrollbackLine> = (0..2000)
            .map(|i| ScrollbackLine {
                line_no: i + 1,
                text: format!("line {i:04}: 🚀 中文测试 0123456789"),
                scrollback_offset: 0,
                osc8_uris: Vec::new(),
            })
            .collect();
        let t0 = std::time::Instant::now();
        let md = format_session_markdown(&item, &sb, &[], Some("feat/redteam"), 1700000001);
        assert!(t0.elapsed().as_millis() < 200);
        assert!(md.contains("line 1999: 🚀 中文测试"));

        let out = export_session_markdown(&item, &ws).unwrap();
        assert!(out.starts_with(ws.join("exports")));
        let fname = out.file_name().unwrap().to_string_lossy();
        assert!(!fname.contains(".."));
        assert!(!fname.contains(':'));
        assert!(!fname.contains('*'));
        assert_eq!(fs::read_dir(&ext).unwrap().count(), 0);

        let _ = fs::remove_dir_all(&ws);
        let _ = fs::remove_dir_all(&ext);
    }

    #[test]
    fn collect_project_files_skips_heavy_dirs_and_normalizes_paths() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("qcin_file_picker_{ts}"));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(root.join(".git/objects")).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\n").unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("target/debug/qcin"), "bin").unwrap();
        fs::write(root.join("node_modules/pkg/index.js"), "js").unwrap();
        fs::write(root.join(".git/objects/aa"), "git").unwrap();

        let files = collect_project_files(&root);
        assert_eq!(files, vec!["Cargo.toml", "src/main.rs"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn redteam_collect_project_files_symlink_loop_deep_tree_and_cjk_bounded() {
        let tmp = std::env::temp_dir().join(format!(
            "qcin_redteam_files_{}_{}",
            std::process::id(),
            now_secs()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("中文目录/子目录🚀")).unwrap();
        fs::write(tmp.join("中文目录/子目录🚀/说明.md"), "ok").unwrap();
        // Create deep nesting beyond MAX_DEPTH (7)
        let mut deep = tmp.clone();
        for i in 0..12 {
            deep = deep.join(format!("d{i}"));
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("too_deep.rs"), "deep").unwrap();
        // Create symlink loop on Unix
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(&tmp, tmp.join("loop_back"));
        }

        let files = collect_project_files(&tmp);
        assert!(files.iter().any(|f| f == "中文目录/子目录🚀/说明.md"));
        assert!(!files.iter().any(|f| f.ends_with("too_deep.rs")));
        assert!(!files.iter().any(|f| f.contains("loop_back")));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extract_code_blocks_parses_fenced_and_shell_fallback_newest_first() {
        let mk = |arr: &[&str]| -> Vec<ScrollbackLine> {
            arr.iter()
                .enumerate()
                .map(|(i, s)| ScrollbackLine {
                    line_no: i + 1,
                    scrollback_offset: 0,
                    text: (*s).to_string(),
                    osc8_uris: Vec::new(),
                })
                .collect()
        };
        let fenced = mk(&[
            "Here is a command:",
            "```bash",
            "cargo test --release",
            "```",
            "│ ```rust",
            "│ fn 中文() { println!(\"ok\"); }",
            "│ ```",
            "```python",
            "unclosed_block_ignored()",
        ]);
        let blocks = extract_code_blocks_from_lines(&fenced);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].lang, "rust");
        assert!(blocks[0].body.contains("fn 中文()"));
        assert_eq!(blocks[1].lang, "bash");
        assert_eq!(blocks[1].body, "cargo test --release");

        let shell_only = mk(&["$ git status", "output...", "❯ cargo clippy"]);
        let sh_blocks = extract_code_blocks_from_lines(&shell_only);
        assert_eq!(sh_blocks.len(), 2);
        assert_eq!(sh_blocks[0].lang, "sh");
        assert_eq!(sh_blocks[0].body, "cargo clippy");
        assert_eq!(sh_blocks[1].body, "git status");
    }

    #[test]
    fn extract_code_blocks_handles_nested_fences_inline_backticks_and_large_scrollback() {
        let mk = |arr: &[&str]| -> Vec<ScrollbackLine> {
            arr.iter()
                .enumerate()
                .map(|(i, s)| ScrollbackLine {
                    line_no: i + 1,
                    scrollback_offset: 0,
                    text: (*s).to_string(),
                    osc8_uris: Vec::new(),
                })
                .collect()
        };
        let nested = mk(&[
            "```inline_span``` should not open a fence",
            "````markdown",
            "示例：中文🚀",
            "```rust",
            "fn inner() {}",
            "```",
            "````",
            "~~~sh",
            "echo ok",
            "~~~",
        ]);
        let blocks = extract_code_blocks_from_lines(&nested);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].lang, "sh");
        assert_eq!(blocks[0].body, "echo ok");
        assert_eq!(blocks[1].lang, "markdown");
        assert!(blocks[1].body.contains("fn inner() {}"));
        assert!(blocks[1].body.contains("示例：中文🚀"));

        let mut huge = Vec::with_capacity(5000);
        for i in 0..5000 {
            huge.push(ScrollbackLine {
                line_no: i + 1,
                scrollback_offset: 0,
                text: match i % 50 {
                    0 => "```rust".to_string(),
                    1 => format!("let v_{i} = \"中文🚀\";"),
                    2 => "```".to_string(),
                    _ => format!("plain log line {i}"),
                },
                            osc8_uris: Vec::new(),
            });
        }
        let extracted = extract_code_blocks_from_lines(&huge);
        assert_eq!(extracted.len(), 60);
    }

    #[test]
    fn osc133_scanner_parses_bel_st_split_chunks_exit_codes_and_caps_malformed_tail() {
        let mut sc = Osc133Scanner::default();
        // Split across chunks with BEL and ST terminators + extra params
        assert!(sc.feed(b"hello \x1b]133").is_empty());
        assert_eq!(
            sc.feed(b";C\x07running...\x1b]133;D;101;aid=42\x1b"),
            vec![Osc133Event::CommandStart]
        );
        assert_eq!(
            sc.feed(b"\\\x1b]133;A\x07\x1b]133;B\x1b\\\x1b]133;D;0\x07"),
            vec![
                Osc133Event::CommandDone(Some(101)),
                Osc133Event::PromptStart,
                Osc133Event::InputStart,
                Osc133Event::CommandDone(Some(0)),
            ]
        );
        // Overlong malformed unterminated OSC must not panic or retain unbounded tail
        let garbage = vec![b'x'; 256];
        let mut bad = b"\x1b]133;".to_vec();
        bad.extend_from_slice(&garbage);
        assert!(sc.feed(&bad).is_empty());
        assert!(sc.tail.len() <= Osc133Scanner::MAX_TAIL);
    }

    #[test]
    fn resolve_status_with_osc133_prioritizes_nonzero_exit_executing_and_zero_latency_done() {
        assert_eq!(
            resolve_status_with_osc133(OSC133_FAILED, 50, &["$ "]),
            SessionStatus::Blocked
        );
        assert_eq!(
            resolve_status_with_osc133(OSC133_EXECUTING, 9000, &["compiling..."]),
            SessionStatus::Working
        );
        assert_eq!(
            resolve_status_with_osc133(OSC133_READY, 200, &["$ "]),
            SessionStatus::Idle
        );
        assert_eq!(
            resolve_status_with_osc133(OSC133_NONE, 200, &["$ "]),
            SessionStatus::Working
        );
    }

    #[test]
    fn redteam_osc133_streaming_10k_chunks_and_adversarial_escapes() {
        let mut sc = Osc133Scanner::default();
        let plain = "普通中文日志🚀 pure ascii output line\n".as_bytes();
        let mut total_events = 0usize;
        for idx in 0..10_000usize {
            assert!(sc.feed(plain).is_empty());
            if idx % 250 == 0 {
                // Split OSC 133;C (ST) and OSC 133;D;2 (BEL) across chunks
                total_events += sc.feed(b"prefix\x1b]133").len();
                total_events += sc.feed(b";C\x1b").len();
                total_events += sc.feed(b"\\running\x1b]133;D;2\x07").len();
            } else if idx % 333 == 0 {
                // Adversarial nested ESC + overlong unterminated OSC
                let mut bad = b"\x1b\x1b]133;".to_vec();
                bad.extend_from_slice(&[b'Z'; 128]);
                assert!(sc.feed(&bad).is_empty());
            }
            assert!(sc.tail.len() <= Osc133Scanner::MAX_TAIL);
        }
        // 10_000 / 250 = 40 iterations, each emitting 2 events (C + D;2) = 80
        assert_eq!(total_events, 80);
    }

    #[test]
    fn redteam_terminal_query_replies_split_and_adversarial_escapes() {
        let mut tail = Vec::new();
        // Fast path: no ESC bytes at all
        for _ in 0..2_000 {
            assert!(collect_terminal_query_replies(&mut tail, "plain log output 中文\n".as_bytes(), (3, 7)).is_empty());
            assert!(tail.is_empty());
        }
        // Split DSR 6n + DEC 2026 query + OSC 10;? across chunk boundaries
        assert!(collect_terminal_query_replies(&mut tail, b"abc\x1b[6", (4, 9)).is_empty());
        let r1 = collect_terminal_query_replies(&mut tail, b"n\x1b[?2026$p\x1b]10;?", (4, 9));
        assert!(r1.starts_with(b"\x1b[5;10R\x1b[?2026;1$y"));
        let r2 = collect_terminal_query_replies(&mut tail, b"\x07", (4, 9));
        assert_eq!(r2, b"\x1b]10;rgb:ecec/f0f0/fafa\x1b\\");
        // Adversarial overlong unterminated CSI/OSC must not bloat tail
        let mut bad = b"\x1b[".to_vec();
        bad.extend_from_slice(&[b'1'; 256]);
        assert!(collect_terminal_query_replies(&mut tail, &bad, (0, 0)).is_empty());
        assert!(tail.len() <= 24);
    }

    #[test]
    fn build_handoff_prompt_packs_turns_files_and_respects_utf8_cap() {
        let dir = std::env::temp_dir().join(format!("qcin-handoff-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let jsonl = dir.join("sess.jsonl");
        let lines = [
            r#"{"type":"message","message":{"role":"user","content":"帮我排查登录超时"}}"#,
            r#"{"type":"message","message":{"role":"assistant","content":"已定位到连接池耗尽问题🚀，下一步补充重试逻辑。"}}"#,
        ];
        fs::write(&jsonl, lines.join("\n")).unwrap();
        let item = SessionItem {
            meta: SessionMeta {
                name: "login-timeout".to_string(),
                title: "登录超时排查".to_string(),
                harness: "pi".to_string(),
                created_at: 1,
                last_active_at: 2,
                pinned: false,
                custom_path: None,
                external_session_id: Some(jsonl.to_string_lossy().to_string()),
            },
            path: dir.clone(),
            runtime: None,
            cached_status: SessionStatus::Dormant,
            has_unread: false,
        };
        let files: Vec<String> = (0..15).map(|i| format!("src/mod_{i}.rs")).collect();
        let brief = build_handoff_prompt(&item, Some("feat/retry"), &files, 3500);
        assert!(brief.contains("[Qcin 上下文接力]"));
        assert!(brief.contains("登录超时排查"));
        assert!(brief.contains("feat/retry"));
        assert!(brief.contains("src/mod_0.rs"));
        assert!(brief.contains("... (+3)"));
        assert!(brief.contains("帮我排查登录超时"));
        assert!(brief.contains("请基于以上交接上下文继续推进任务"));

        // Safe UTF-8 truncation with CJK + emoji
        let short = build_handoff_prompt(&item, Some("main"), &files, 40);
        assert!(short.chars().count() <= 40);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_screen_tail_lines_matches_full_screen_contents() {
        let mut p = vt100::Parser::new(24, 60, 0);
        p.process(b"line-1\r\n\r\n\x1b[1;32mhello\x1b[0m world   \r\n");
        p.process("中文测试 🚀\r\n\r\n   \r\nfooter line".as_bytes());
        let screen = p.screen();
        let full_contents = screen.contents();
        let mut expected: Vec<&str> = full_contents
            .lines()
            .rev()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .take(3)
            .collect();
        expected.reverse();
        let fast = extract_screen_tail_lines(screen, 3);
        let fast_refs: Vec<&str> = fast.iter().map(String::as_str).collect();
        assert_eq!(fast_refs, expected);
    }

    #[test]
    fn redteam_import_filter_and_ascii_ci_cjk_stress() {
        let mut items = Vec::with_capacity(500);
        for i in 0..500usize {
            let harness = match i % 3 {
                0 => "pi",
                1 => "codex",
                _ => "claude",
            };
            items.push(ImportableConversation {
                harness: harness.to_string(),
                session_ref: format!("/tmp/sessions/conv_{i:04}.jsonl"),
                short_id: format!("id{i:04}"),
                title: if i % 5 == 0 {
                    format!("🔥 修复中文 Bug #{i}")
                } else {
                    format!("Refactor module {i}")
                },
                cwd: PathBuf::from(format!("/home/user/Repo_{i}")),
                updated_at: i as u64,
            });
        }
        let cjk_hits = filter_importable_conversations(&items, "修复中文 bug", None);
        assert_eq!(cjk_hits.len(), 100);
        let codex_hits = filter_importable_conversations(&items, "BUG", Some("codex"));
        assert!(codex_hits.iter().all(|c| c.harness == "codex"));
        assert_eq!(codex_hits.len(), 33);
        let path_hits = filter_importable_conversations(&items, "repo_499", None);
        assert_eq!(path_hits.len(), 1);
        assert_eq!(path_hits[0].short_id, "id0499");
    }

    #[test]
    fn osc8_and_stack_anchor_extraction_handles_files_urls_and_rejects_timestamps() {
        let mut log = VecDeque::new();
        let mut pending = String::new();
        let mut pending_osc8 = Vec::new();
        let raw = concat!(
            "\x1b]8;;file:///repo/src/main.rs#L142C9\x07main.rs\x1b]8;;\x07 failed\n",
            "\x1b]8;id=1;https://docs.rs/ratatui/latest\x1b\\ratatui docs\x1b]8;;\x1b\\\n",
            "  --> ./src/input.rs:88:12\n",
            "  File \"/repo/scripts/build.py\", line 42, in run\n",
            "2026-12-27 12:34:56 INFO server listening on 127.0.0.1:8080\n",
        );
        append_stripped_pty_lines_with_osc8(&mut log, &mut pending, &mut pending_osc8, raw.as_bytes());
        assert_eq!(log.len(), 5);
        assert_eq!(log[0].text, "main.rs failed");
        assert_eq!(log[0].osc8_uris, vec!["file:///repo/src/main.rs#L142C9"]);
        assert_eq!(log[1].osc8_uris, vec!["https://docs.rs/ratatui/latest"]);

        let root = Path::new("/repo");
        let a0 = extract_anchors_from_text(&log[0].text, &log[0].osc8_uris, Some(root));
        assert_eq!(a0.len(), 1);
        assert!(a0[0].from_osc8);
        assert_eq!(a0[0].file_location(), Some(("src/main.rs", Some(142))));
        assert_eq!(a0[0].inject_token(), "@src/main.rs:142");

        let a1 = extract_anchors_from_text(&log[1].text, &log[1].osc8_uris, Some(root));
        assert_eq!(a1.len(), 1);
        assert!(a1[0].is_url());
        assert_eq!(a1[0].inject_token(), "https://docs.rs/ratatui/latest");

        let a2 = extract_anchors_from_text(&log[2].text, &log[2].osc8_uris, Some(root));
        assert_eq!(a2.len(), 1);
        assert_eq!(a2[0].file_location(), Some(("src/input.rs", Some(88))));
        assert_eq!(a2[0].inject_token(), "@src/input.rs:88");

        let a3 = extract_anchors_from_text(&log[3].text, &log[3].osc8_uris, Some(root));
        assert_eq!(a3.len(), 1);
        assert_eq!(a3[0].file_location(), Some(("scripts/build.py", Some(42))));

        // Timestamps & plain IP:port must NOT be misclassified as file anchors
        let a4 = extract_anchors_from_text(&log[4].text, &log[4].osc8_uris, Some(root));
        assert!(a4.is_empty(), "Expected no anchors on timestamp/IP line, got {a4:?}");
    }

    #[test]
    fn filter_scrollback_lines_supports_only_anchors_and_osc8_query_matching() {
        let lines = vec![
            ScrollbackLine {
                line_no: 1,
                scrollback_offset: 10,
                text: "Compiling qcin v0.5.22".to_string(),
                osc8_uris: Vec::new(),
            },
            ScrollbackLine {
                line_no: 2,
                scrollback_offset: 5,
                text: "error[E0308]: mismatched types at src/ui.rs:6866:19".to_string(),
                osc8_uris: Vec::new(),
            },
            ScrollbackLine {
                line_no: 3,
                scrollback_offset: 0,
                text: "Click documentation".to_string(),
                osc8_uris: vec!["https://github.com/KFCheems/Qcin".to_string()],
            },
        ];
        let anchors_only = filter_scrollback_lines(&lines, "", true, None);
        assert_eq!(anchors_only.len(), 2);
        assert_eq!(anchors_only[0].line_no, 3);
        assert_eq!(anchors_only[1].line_no, 2);

        // Searching by hidden OSC 8 URL domain matches line 3
        let by_uri = filter_scrollback_lines(&lines, "kfcheems/qcin", true, None);
        assert_eq!(by_uri.len(), 1);
        assert_eq!(by_uri[0].line_no, 3);
    }

    #[test]
    fn extract_screen_row_text_handles_cjk_anchors_and_oob_rows() {
        let mut parser = vt100::Parser::new(4, 80, 0);
        parser.process("报错位置: src/main.rs:142:9 渲染异常\r\nhttps://github.com/KFCheems/Qcin\r\n".as_bytes());
        let r0 = extract_screen_row_text(parser.screen(), 0);
        assert!(r0.contains("src/main.rs:142:9"));
        assert!(r0.contains("渲染异常"));
        let a0 = extract_anchors_from_text(&r0, &[], None);
        assert_eq!(a0.len(), 1);
        assert_eq!(a0[0].file_location(), Some(("src/main.rs", Some(142))));

        let r1 = extract_screen_row_text(parser.screen(), 1);
        let a1 = extract_anchors_from_text(&r1, &[], None);
        assert_eq!(a1.len(), 1);
        assert!(a1[0].is_url());

        // Out-of-bounds row returns empty cleanly
        assert!(extract_screen_row_text(parser.screen(), 99).is_empty());
    }

    #[test]
    fn redteam_osc8_and_anchor_parser_adversarial_and_throughput() {
        // 1. Streaming 20k mixed OSC 0 / OSC 133 / OSC 8 / CJK / unterminated OSC stays bounded
        let mut log = VecDeque::with_capacity(256);
        let mut pending = String::new();
        let mut pending_osc8 = Vec::new();
        let batch = concat!(
            "\x1b]0;Qcin Window Title\x07\x1b]133;C\x07",
            "\x1b]8;;file:///C:/Users/dev/src/app.rs#L12\x07app.rs\x1b]8;;\x07 中文✅\n",
            "\x1b]8;;file:///repo/%E4%B8%AD%E6%96%87/mod.rs:9\x07mod\x1b]8;;\x07\n",
            "\x1b]133;D;0\x07plain fast line without colon\n",
        );
        for _ in 0..5000 {
            append_stripped_pty_lines_with_osc8(&mut log, &mut pending, &mut pending_osc8, batch.as_bytes());
        }
        assert!(log.len() <= 2000, "log exceeded cap: {}", log.len());

        // 2. Windows file:///C:/ and UTF-8 percent-encoded CJK paths
        let win = parse_osc8_uri("file:///C:/Users/dev/src/app.rs#L12C4", None, true).unwrap();
        assert_eq!(win.file_location(), Some(("C:/Users/dev/src/app.rs", Some(12))));
        let cjk = parse_osc8_uri("file:///repo/%E4%B8%AD%E6%96%87/mod.rs:9", Some(Path::new("/repo")), true).unwrap();
        assert_eq!(cjk.file_location(), Some(("中文/mod.rs", Some(9))));

        // 3. Malformed percent escapes, IPv6, timestamps, and 8KB garbage line never panic
        assert!(parse_osc8_uri("file:///tmp/bad%ZZ%2", None, true).is_some());
        assert!(extract_anchors_from_text("[::1]:8080 12:34:56 99:00", &[], None).is_empty());
        let garbage = "🔥".repeat(2048);
        assert!(extract_anchors_from_text(&garbage, &[], None).is_empty());

        // 4. Unterminated 4KB OSC 8 payload never bloats or panics
        let mut unterminated = b"\x1b]8;;https://example.com/".to_vec();
        unterminated.extend(std::iter::repeat_n(b'a', 4096));
        unterminated.push(b'\n');
        append_stripped_pty_lines_with_osc8(&mut log, &mut pending, &mut pending_osc8, &unterminated);
        assert!(log.len() <= 2000);
    }

    #[test]
    fn format_subshell_output_tail_keeps_newest_lines_and_truncates_utf8_safely() {
        assert!(format_subshell_output_tail(&[], 60, 4096).is_none());
        assert!(format_subshell_output_tail(&["   ".into(), String::new()], 60, 4096).is_none());

        let sample: Vec<String> = vec![
            String::new(),
            "old line 1".into(),
            "error[E0308]: mismatched types".into(),
            "  --> src/main.rs:42:9".into(),
            "   ".into(),
        ];
        let (tail, count) = format_subshell_output_tail(&sample, 2, 4096).unwrap();
        assert_eq!(count, 2);
        assert!(tail.starts_with("... (前文已截断)\n"));
        assert!(tail.contains("error[E0308]"));
        assert!(!tail.contains("old line 1"));

        // Oversized single 4-byte emoji line must truncate strictly on UTF-8 boundary
        let huge = vec![format!("🔥{}", "中文🚀".repeat(400))];
        let (cut, c2) = format_subshell_output_tail(&huge, 60, 256).unwrap();
        assert_eq!(c2, 1);
        assert!(cut.starts_with("... (前文已截断)\n"));
        assert!(cut.len() <= 300);
    }

    #[test]
    fn format_subshell_inject_prompt_formats_markdown_and_rejects_blank() {
        assert!(format_subshell_inject_prompt("~/qcin", &[String::new()]).is_none());
        let lines: Vec<String> = vec!["cargo test".into(), "FAILED: test_foo".into()];
        let (prompt, count) = format_subshell_inject_prompt("~/qcin", &lines).unwrap();
        assert_eq!(count, 2);
        assert!(prompt.contains("Alt+T · ~/qcin"));
        assert!(prompt.contains("```text\ncargo test\nFAILED: test_foo\n```"));
    }

    #[test]
    fn format_agent_handoff_prompt_formats_markdown_and_rejects_blank() {
        assert!(format_agent_handoff_prompt("backend-fix", "codex", &["   ".into()]).is_none());
        let lines: Vec<String> = vec![
            "Found root cause in auth.rs:42".into(),
            "Patch applied, 12 tests passed".into(),
        ];
        let (prompt, count) =
            format_agent_handoff_prompt("backend-fix", "codex", &lines).unwrap();
        assert_eq!(count, 2);
        assert!(prompt.contains("Agent「backend-fix」（codex）"));
        assert!(prompt.contains("```text\nFound root cause in auth.rs:42\nPatch applied, 12 tests passed\n```"));
    }

    #[test]
    fn format_agent_handoff_prompt_handles_empty_harness_and_utf8_truncation() {
        let lines: Vec<String> = (0..120)
            .map(|i| format!("第{i}行：这是跨 Agent 交接的长输出内容用于测试 UTF-8 截断安全性"))
            .collect();
        let (prompt, count) = format_agent_handoff_prompt("前端审查", "", &lines).unwrap();
        assert!(count > 0 && count <= 60);
        assert!(prompt.contains("Agent「前端审查」的最新输出"));
        assert!(prompt.contains("... (前文已截断)"));
        assert!(prompt.len() < 4600);
    }

    #[test]
    fn redteam_output_tail_leading_blanks_fence_breakout_and_throughput() {
        // 1. Leading blank lines beyond max_lines must NOT trigger false truncation banner
        let mut mostly_blank: Vec<String> = vec![String::new(); 200];
        mostly_blank.push("line-a".into());
        mostly_blank.push("line-b".into());
        let (tail, cnt) = format_subshell_output_tail(&mostly_blank, 60, 4096).unwrap();
        assert_eq!(cnt, 2);
        assert!(!tail.contains("前文已截断"));

        // 2. Nested triple backticks in Agent output must not break outer Markdown fence
        let fenced = vec![
            "Here is the patch:".into(),
            "```rust".into(),
            "fn ok() {}".into(),
            "```".into(),
        ];
        let (prompt, _) = format_agent_handoff_prompt("codex-a", "codex", &fenced).unwrap();
        assert!(prompt.contains("\n````text\n"));
        assert!(prompt.ends_with("\n````\n"));

        // 3. Oversized single emoji/CJK line must truncate cleanly on UTF-8 boundary
        let mega = vec!["🚀中文边界测试🔥".repeat(600)];
        let (cut, cnt2) = format_subshell_output_tail(&mega, 60, 256).unwrap();
        assert_eq!(cnt2, 1);
        assert!(cut.starts_with("... (前文已截断)\n"));
        assert!(cut.len() <= 300);

        // 4. 50,000-line streaming tail stress check
        let t0 = std::time::Instant::now();
        let big: Vec<String> = (0..50_000).map(|i| format!("log-line-{i}: ok")).collect();
        let (big_tail, big_cnt) = format_subshell_output_tail(&big, 60, 4096).unwrap();
        assert_eq!(big_cnt, 60);
        assert!(big_tail.contains("log-line-49999: ok"));
        assert!(
            t0.elapsed().as_millis() < 200,
            "50k tail formatting too slow: {:?}",
            t0.elapsed()
        );
    }

    #[test]
    fn osc94_progress_scanner_parses_all_states_split_chunks_and_clamps_percent() {
        let mut sc = Osc133Scanner::default();
        // Normal progress with BEL, Error with ST, Indeterminate without pct, Paused clamped >100, Hidden
        let evs1 = sc.feed(b"compiling \x1b]9;4;1;42\x07\x1b]9;4;2;88\x1b\\\x1b]9;4;3\x07");
        assert_eq!(
            evs1,
            vec![
                Osc133Event::Progress(OscProgress::Normal(42)),
                Osc133Event::Progress(OscProgress::Error(88)),
                Osc133Event::Progress(OscProgress::Indeterminate),
            ]
        );
        // Split across chunk boundary right inside the 6-byte prefix & ST terminator
        assert!(sc.feed(b"foo \x1b]9;").is_empty());
        let evs2 = sc.feed(b"4;4;150\x1b");
        assert!(evs2.is_empty());
        let evs3 = sc.feed(b"\\done\x1b]9;4;0;0\x07");
        assert_eq!(
            evs3,
            vec![
                Osc133Event::Progress(OscProgress::Paused(100)),
                Osc133Event::Progress(OscProgress::Hidden),
            ]
        );
    }

    #[test]
    fn osc94_progress_pack_roundtrip_and_passthrough_sequence() {
        for p in [
            OscProgress::Hidden,
            OscProgress::Normal(0),
            OscProgress::Normal(67),
            OscProgress::Error(100),
            OscProgress::Indeterminate,
            OscProgress::Paused(25),
        ] {
            assert_eq!(OscProgress::from_packed(p.to_packed()), p);
        }
        assert_eq!(OscProgress::Normal(120).to_osc94_sequence(), "\x1b]9;4;1;100\x1b\\");
        assert_eq!(OscProgress::Hidden.to_osc94_sequence(), "\x1b]9;4;0;0\x1b\\");
    }
}
