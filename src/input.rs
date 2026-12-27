use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::fs;
use std::path::Path;
use unicode_width::UnicodeWidthChar;

const MAX_DRAFT_HISTORY: usize = 50;

/// Persistent ring-like history of submitted draft prompts with scratch preservation.
#[derive(Debug, Default, Clone)]
pub struct DraftHistory {
    entries: Vec<String>,
    cursor: Option<usize>,
    scratch: String,
}

impl DraftHistory {
    pub fn load(path: &Path) -> Self {
        let entries = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default();
        Self {
            entries,
            cursor: None,
            scratch: String::new(),
        }
    }

    pub fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.entries) {
            let _ = fs::write(path, json);
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_browsing(&self) -> bool {
        self.cursor.is_some()
    }

    /// Returns `(1-based current index, total)` when actively browsing history.
    pub fn browse_position(&self) -> Option<(usize, usize)> {
        self.cursor.map(|i| (i + 1, self.entries.len()))
    }

    pub fn push(&mut self, prompt: &str) {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.entries.last().map(std::string::String::as_str) != Some(trimmed) {
            self.entries.push(trimmed.to_string());
            if self.entries.len() > MAX_DRAFT_HISTORY {
                let excess = self.entries.len() - MAX_DRAFT_HISTORY;
                self.entries.drain(0..excess);
            }
        }
        self.reset_browse();
    }

    pub fn reset_browse(&mut self) {
        self.cursor = None;
        self.scratch.clear();
    }

    pub fn browse_prev(&mut self, draft: &mut DraftInput) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        match self.cursor {
            None => {
                self.scratch = draft.text.clone();
                let idx = self.entries.len() - 1;
                self.cursor = Some(idx);
                draft.set_text(&self.entries[idx]);
                true
            }
            Some(0) => false,
            Some(i) => {
                let idx = i - 1;
                self.cursor = Some(idx);
                draft.set_text(&self.entries[idx]);
                true
            }
        }
    }

    pub fn browse_next(&mut self, draft: &mut DraftInput) -> bool {
        match self.cursor {
            None => false,
            Some(i) if i + 1 < self.entries.len() => {
                let idx = i + 1;
                self.cursor = Some(idx);
                draft.set_text(&self.entries[idx]);
                true
            }
            Some(_) => {
                let restored = std::mem::take(&mut self.scratch);
                self.cursor = None;
                draft.set_text(&restored);
                true
            }
        }
    }
}

/// Multi-line UTF-8 safe draft prompt editor.
#[derive(Debug, Default, Clone)]
pub struct DraftInput {
    pub text: String,
    /// Cursor position in Unicode scalar values (chars), NOT bytes.
    pub cursor: usize,
}

impl DraftInput {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    pub fn set_text(&mut self, s: &str) {
        self.text = s.replace("\r\n", "\n").replace('\r', "\n");
        self.cursor = self.char_len();
    }

    pub fn is_on_first_line(&self) -> bool {
        self.cursor_line_col().0 == 0
    }

    pub fn is_on_last_line(&self) -> bool {
        let (line, _) = self.cursor_line_col();
        let line_count = self.text.chars().filter(|&c| c == '\n').count() + 1;
        line + 1 >= line_count
    }

    fn byte_index(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(i, _)| i)
            .unwrap_or(self.text.len())
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn insert_char(&mut self, c: char) {
        let idx = self.byte_index(self.cursor);
        self.text.insert(idx, c);
        self.cursor += 1;
    }

    pub fn insert_str(&mut self, s: &str) {
        let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
        let idx = self.byte_index(self.cursor);
        self.text.insert_str(idx, &normalized);
        self.cursor += normalized.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let end = self.byte_index(self.cursor);
        let start = self.byte_index(self.cursor - 1);
        self.text.replace_range(start..end, "");
        self.cursor -= 1;
    }

    pub fn delete(&mut self) {
        let len = self.char_len();
        if self.cursor >= len {
            return;
        }
        let start = self.byte_index(self.cursor);
        let end = self.byte_index(self.cursor + 1);
        self.text.replace_range(start..end, "");
    }

    pub fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        let len = self.char_len();
        if self.cursor < len {
            self.cursor += 1;
        }
    }

    pub fn move_home(&mut self) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = self.cursor;
        while i > 0 && chars[i - 1] != '\n' {
            i -= 1;
        }
        self.cursor = i;
    }

    pub fn move_end(&mut self) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = self.cursor;
        while i < chars.len() && chars[i] != '\n' {
            i += 1;
        }
        self.cursor = i;
    }

    pub fn move_up(&mut self) {
        let (target_line, target_col) = self.cursor_line_col();
        if target_line == 0 {
            self.cursor = 0;
            return;
        }
        self.set_cursor_line_col(target_line - 1, target_col);
    }

    pub fn move_down(&mut self) {
        let (target_line, target_col) = self.cursor_line_col();
        let line_count = self.text.chars().filter(|&c| c == '\n').count() + 1;
        if target_line + 1 >= line_count {
            self.cursor = self.char_len();
            return;
        }
        self.set_cursor_line_col(target_line + 1, target_col);
    }

    fn set_cursor_line_col(&mut self, target_line: usize, target_col: usize) {
        let mut line = 0usize;
        let mut col = 0usize;
        for (i, ch) in self.text.chars().enumerate() {
            if line == target_line {
                if ch == '\n' || col >= target_col {
                    self.cursor = i;
                    return;
                }
                col += ch.width().unwrap_or(0);
            } else if ch == '\n' {
                line += 1;
            }
        }
        self.cursor = self.char_len();
    }

    /// Return (line_index, column_display_width) for cursor rendering.
    pub fn cursor_line_col(&self) -> (usize, usize) {
        let mut line = 0usize;
        let mut col = 0usize;
        for (i, ch) in self.text.chars().enumerate() {
            if i == self.cursor {
                break;
            }
            if ch == '\n' {
                line += 1;
                col = 0;
            } else {
                col += ch.width().unwrap_or(0);
            }
        }
        (line, col)
    }
}

/// Kitty Keyboard Protocol: push `DISAMBIGUATE_ESCAPE_CODES` (flag = 1) onto the terminal stack.
pub const KITTY_KBD_PUSH_DISAMBIGUATE: &[u8] = b"\x1b[>1u";
/// Kitty Keyboard Protocol: pop 1 flag entry off the terminal stack (safe restore on FocusLost / exit).
pub const KITTY_KBD_POP: &[u8] = b"\x1b[<u";

/// Determine whether the host terminal natively supports Kitty Keyboard Protocol (`CSI > 1 u`).
/// Deliberately skips tmux/screen multiplexers and legacy/dumb terminals to avoid escape artifacts.
pub fn supports_kitty_keyboard_from_env(
    term: Option<&str>,
    term_program: Option<&str>,
    kitty_window_id: Option<&str>,
    wezterm_pane: Option<&str>,
    ghostty_resources: Option<&str>,
    inside_multiplexer: bool,
) -> bool {
    if inside_multiplexer {
        return false;
    }
    if kitty_window_id.is_some_and(|v| !v.is_empty())
        || wezterm_pane.is_some_and(|v| !v.is_empty())
        || ghostty_resources.is_some_and(|v| !v.is_empty())
    {
        return true;
    }
    if let Some(tp) = term_program {
        if tp.eq_ignore_ascii_case("ghostty")
            || tp.eq_ignore_ascii_case("WezTerm")
            || tp.eq_ignore_ascii_case("Alacritty")
            || tp.eq_ignore_ascii_case("rio")
            || tp.eq_ignore_ascii_case("iTerm.app")
            || tp.eq_ignore_ascii_case("kitty")
        {
            return true;
        }
    }
    if let Some(t) = term {
        let t = t.trim();
        if t.eq_ignore_ascii_case("xterm-kitty")
            || t.eq_ignore_ascii_case("xterm-ghostty")
            || t.eq_ignore_ascii_case("alacritty")
            || t.eq_ignore_ascii_case("foot")
            || t.starts_with("foot-")
            || t.starts_with("alacritty-")
        {
            return true;
        }
    }
    false
}

/// Probe current process environment for Kitty Keyboard Protocol support.
pub fn supports_kitty_keyboard() -> bool {
    let inside_mux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty())
        || std::env::var_os("STY").is_some_and(|v| !v.is_empty());
    let term = std::env::var("TERM").ok();
    let term_program = std::env::var("TERM_PROGRAM").ok();
    let kitty_window_id = std::env::var("KITTY_WINDOW_ID").ok();
    let wezterm_pane = std::env::var("WEZTERM_PANE").ok();
    let ghostty_resources = std::env::var("GHOSTTY_RESOURCES_DIR").ok();
    supports_kitty_keyboard_from_env(
        term.as_deref(),
        term_program.as_deref(),
        kitty_window_id.as_deref(),
        wezterm_pane.as_deref(),
        ghostty_resources.as_deref(),
        inside_mux,
    )
}

/// Convert a crossterm KeyEvent into standard xterm VT byte sequences for PTY forwarding.
pub fn key_event_to_vt_bytes(key: KeyEvent) -> Option<Vec<u8>> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

    let mut out = Vec::new();
    match key.code {
        KeyCode::Char(c) => {
            if ctrl {
                let lc = c.to_ascii_lowercase();
                let b = match lc {
                    'a'..='z' => (lc as u8) - b'a' + 1,
                    '[' | '3' => 27,
                    '\\' | '4' => 28,
                    ']' | '5' => 29,
                    '^' | '6' => 30,
                    '_' | '7' => 31,
                    '@' | '2' | ' ' => 0,
                    _ => return None,
                };
                if alt {
                    out.push(0x1b);
                }
                out.push(b);
            } else {
                if alt {
                    out.push(0x1b);
                }
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
        KeyCode::Enter => {
            if alt {
                out.extend_from_slice(b"\x1b\r");
            } else if ctrl && shift {
                out.extend_from_slice(b"\x1b[13;6u");
            } else if ctrl {
                out.extend_from_slice(b"\x1b[13;5u");
            } else if shift {
                out.extend_from_slice(b"\x1b[13;2u");
            } else {
                out.push(b'\r');
            }
        }
        KeyCode::Backspace => {
            if alt {
                out.push(0x1b);
            }
            out.push(if ctrl { 0x08 } else { 0x7f });
        }
        KeyCode::Tab => {
            out.push(b'\t');
        }
        KeyCode::BackTab => {
            out.extend_from_slice(b"\x1b[Z");
        }
        KeyCode::Esc => {
            out.push(0x1b);
        }
        KeyCode::Up => out.extend_from_slice(modified_csi(b'A', shift, alt, ctrl).as_bytes()),
        KeyCode::Down => out.extend_from_slice(modified_csi(b'B', shift, alt, ctrl).as_bytes()),
        KeyCode::Right => out.extend_from_slice(modified_csi(b'C', shift, alt, ctrl).as_bytes()),
        KeyCode::Left => out.extend_from_slice(modified_csi(b'D', shift, alt, ctrl).as_bytes()),
        KeyCode::Home => out.extend_from_slice(b"\x1b[H"),
        KeyCode::End => out.extend_from_slice(b"\x1b[F"),
        KeyCode::Insert => out.extend_from_slice(b"\x1b[2~"),
        KeyCode::Delete => out.extend_from_slice(b"\x1b[3~"),
        KeyCode::PageUp => out.extend_from_slice(b"\x1b[5~"),
        KeyCode::PageDown => out.extend_from_slice(b"\x1b[6~"),
        KeyCode::F(n) => {
            let seq = match n {
                1 => "\x1bOP",
                2 => "\x1bOQ",
                3 => "\x1bOR",
                4 => "\x1bOS",
                5 => "\x1b[15~",
                6 => "\x1b[17~",
                7 => "\x1b[18~",
                8 => "\x1b[19~",
                9 => "\x1b[20~",
                10 => "\x1b[21~",
                11 => "\x1b[23~",
                12 => "\x1b[24~",
                _ => return None,
            };
            out.extend_from_slice(seq.as_bytes());
        }
        _ => return None,
    }
    Some(out)
}

fn modified_csi(final_byte: u8, shift: bool, alt: bool, ctrl: bool) -> String {
    let mut m = 1u8;
    if shift {
        m += 1;
    }
    if alt {
        m += 2;
    }
    if ctrl {
        m += 4;
    }
    if m == 1 {
        format!("\x1b[{}", final_byte as char)
    } else {
        format!("\x1b[1;{}{}", m, final_byte as char)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_cjk_and_multiline_navigation() {
        let mut d = DraftInput::default();
        d.insert_str("你好世界\nRust工具");
        assert_eq!(d.cursor_line_col(), (1, 8));
        d.move_up();
        assert_eq!(d.cursor_line_col(), (0, 8));
        d.backspace();
        assert_eq!(d.text, "你好世\nRust工具");
        d.move_down();
        assert_eq!(d.cursor_line_col().0, 1);
    }

    #[test]
    fn vt_key_encoding() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(key_event_to_vt_bytes(ctrl_c), Some(vec![3]));
        let shift_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT);
        assert_eq!(
            key_event_to_vt_bytes(shift_enter),
            Some(b"\x1b[13;2u".to_vec())
        );
    }

    #[test]
    fn draft_history_browse_prev_next_and_restore_scratch() {
        let mut hist = DraftHistory::default();
        let mut draft = DraftInput::default();

        hist.push("第一个任务");
        hist.push("第一个任务"); // consecutive duplicate ignored
        hist.push("第二个任务");
        assert_eq!(hist.len(), 2);

        draft.set_text("正在写一半的草稿");
        assert!(hist.browse_prev(&mut draft));
        assert_eq!(draft.text, "第二个任务");
        assert_eq!(hist.browse_position(), Some((2, 2)));

        assert!(hist.browse_prev(&mut draft));
        assert_eq!(draft.text, "第一个任务");
        assert_eq!(hist.browse_position(), Some((1, 2)));

        // Already at oldest
        assert!(!hist.browse_prev(&mut draft));

        // Step forward back to newest, then back to unsaved scratch
        assert!(hist.browse_next(&mut draft));
        assert_eq!(draft.text, "第二个任务");
        assert!(hist.browse_next(&mut draft));
        assert_eq!(draft.text, "正在写一半的草稿");
        assert_eq!(hist.browse_position(), None);
        assert!(!hist.browse_next(&mut draft));
    }

    #[test]
    fn draft_history_persists_and_caps_at_50() {
        let tmp = std::env::temp_dir().join(format!("qcin-hist-test-{}.json", std::process::id()));
        let _ = fs::remove_file(&tmp);

        let mut hist = DraftHistory::default();
        for i in 1..=60 {
            hist.push(&format!("prompt-{i}"));
        }
        assert_eq!(hist.len(), MAX_DRAFT_HISTORY);
        hist.save(&tmp);

        let loaded = DraftHistory::load(&tmp);
        assert_eq!(loaded.len(), MAX_DRAFT_HISTORY);
        let mut d = DraftInput::default();
        let mut loaded_mut = loaded;
        assert!(loaded_mut.browse_prev(&mut d));
        assert_eq!(d.text, "prompt-60");
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn kitty_keyboard_detection_respects_supported_terminals_and_multiplexers() {
        assert!(supports_kitty_keyboard_from_env(
            Some("xterm-kitty"),
            None,
            Some("1"),
            None,
            None,
            false
        ));
        assert!(supports_kitty_keyboard_from_env(
            Some("xterm-256color"),
            Some("ghostty"),
            None,
            None,
            None,
            false
        ));
        assert!(supports_kitty_keyboard_from_env(
            Some("foot-extra"),
            None,
            None,
            None,
            None,
            false
        ));
        assert!(supports_kitty_keyboard_from_env(
            None,
            Some("WezTerm"),
            None,
            Some("0"),
            None,
            false
        ));
        // Multiplexers (tmux/screen) must suppress raw CSI > 1 u
        assert!(!supports_kitty_keyboard_from_env(
            Some("xterm-kitty"),
            Some("ghostty"),
            Some("1"),
            None,
            None,
            true
        ));
        // Legacy / dumb terminals must stay standard
        assert!(!supports_kitty_keyboard_from_env(
            Some("xterm-256color"),
            None,
            None,
            None,
            None,
            false
        ));
        assert!(!supports_kitty_keyboard_from_env(
            Some("dumb"),
            None,
            None,
            None,
            None,
            false
        ));
    }

    #[test]
    fn key_event_to_vt_bytes_disambiguates_shift_ctrl_alt_enter() {
        assert_eq!(
            key_event_to_vt_bytes(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            key_event_to_vt_bytes(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT)),
            Some(b"\x1b[13;2u".to_vec())
        );
        assert_eq!(
            key_event_to_vt_bytes(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL)),
            Some(b"\x1b[13;5u".to_vec())
        );
        assert_eq!(
            key_event_to_vt_bytes(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(b"\x1b[13;6u".to_vec())
        );
        assert_eq!(
            key_event_to_vt_bytes(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)),
            Some(b"\x1b\r".to_vec())
        );
    }
}
