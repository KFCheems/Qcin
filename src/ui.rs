use crate::config::{format_short_path, NamingMode, QcinConfig};
use crate::input::DraftInput;
use crate::session::{
    filter_importable_conversations, format_relative_time, search_scrollback_lines,
    ImportableConversation, ScrollbackLine, SessionItem, SessionRuntime, SessionStatus,
};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

// Vivid high-contrast dark palette (aligned with codex-vivid aesthetic)
const BG_PANEL: Color = Color::Rgb(16, 18, 26);
const BG_HEADER: Color = Color::Rgb(22, 26, 40);
const BG_SELECTED: Color = Color::Rgb(34, 42, 66);
const BORDER_DIM: Color = Color::Rgb(60, 68, 92);
const BORDER_ACTIVE: Color = Color::Rgb(56, 217, 255);
const ACCENT_CYAN: Color = Color::Rgb(56, 217, 255);
const ACCENT_VIOLET: Color = Color::Rgb(186, 130, 255);
const ACCENT_PINK: Color = Color::Rgb(255, 105, 180);
const STATUS_WORKING: Color = Color::Rgb(74, 242, 161);
const STATUS_BLOCKED: Color = Color::Rgb(255, 200, 64);
const STATUS_IDLE: Color = Color::Rgb(90, 190, 255);
const STATUS_DORMANT: Color = Color::Rgb(115, 125, 148);
const TEXT_MAIN: Color = Color::Rgb(236, 240, 250);
const TEXT_MUTED: Color = Color::Rgb(135, 145, 170);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPane {
    Sidebar,
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    Draft,
    Session(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    NewDraft,
    ImportConversation,
    ToggleSubshell,
    CycleHarness,
    CopyPath,
    CopyOutput,
    SearchScrollback,
    RestartActive,
    TogglePinActive,
    RenameActive,
    OpenActiveDir,
    ToggleSidebar,
    OpenSettings,
    OpenHelp,
    Quit,
    JumpSession(usize),
}

#[derive(Debug, Clone)]
pub struct PaletteEntry {
    pub label: String,
    pub hint: String,
    pub category: &'static str,
    pub action: PaletteAction,
}

#[derive(Debug, Clone)]
pub enum ModalState {
    None,
    Settings(SettingsModal),
    ContextMenu {
        idx: usize,
        x: u16,
        y: u16,
        selected: usize,
    },
    ConfirmDelete(usize),
    Rename { idx: usize, input: String },
    Help,
    CommandPalette {
        query: String,
        selected: usize,
        scroll: usize,
    },
    ScrollbackSearch {
        query: String,
        selected: usize,
        scroll: usize,
        hover_copy: bool,
    },
    ImportConversation {
        query: String,
        /// 0 = 全部, 1 = pi, 2 = codex, 3 = claude
        harness_filter: usize,
        selected: usize,
        scroll: usize,
        /// Some(0..=3) = filter pill hover, Some(10) = import btn, Some(11) = cancel btn
        hover_target: Option<u8>,
    },
}

pub const IMPORT_FILTER_LABELS: [&str; 4] = ["全部", "pi", "codex", "claude"];

pub fn import_filter_harness(idx: usize) -> Option<&'static str> {
    match idx {
        1 => Some("pi"),
        2 => Some("codex"),
        3 => Some("claude"),
        _ => None,
    }
}

pub fn import_modal_rects(frame: Rect) -> (Rect, Rect, [Rect; 4], Rect, Rect, Rect) {
    let w: u16 = 86.min(frame.width.saturating_sub(4)).max(46.min(frame.width));
    let h: u16 = 22.min(frame.height.saturating_sub(2)).max(11.min(frame.height));
    let x = frame.x + frame.width.saturating_sub(w) / 2;
    let y = frame.y + (frame.height.saturating_sub(h) / 3);
    let modal = Rect::new(x, y, w, h);
    let input_rect = Rect::new(modal.x + 1, modal.y + 1, modal.width.saturating_sub(2), 1);

    let tab_y = modal.y + 2;
    let mut tabs = [Rect::default(); 4];
    let mut tx = modal.x + 2;
    let tab_widths: [u16; 4] = [8, 6, 9, 10];
    for i in 0..4 {
        let tw = tab_widths[i];
        if tx + tw <= modal.x + modal.width.saturating_sub(1) {
            tabs[i] = Rect::new(tx, tab_y, tw, 1);
            tx += tw + 1;
        }
    }

    let list_rect = Rect::new(
        modal.x + 1,
        modal.y + 4,
        modal.width.saturating_sub(2),
        modal.height.saturating_sub(6),
    );
    let btn_y = modal.y + modal.height.saturating_sub(2);
    let cancel_w = 12u16.min(modal.width.saturating_sub(4));
    let import_w = 16u16.min(modal.width.saturating_sub(cancel_w + 5));
    let cancel_btn = Rect::new(
        modal.x + modal.width.saturating_sub(cancel_w + 1),
        btn_y,
        cancel_w,
        1,
    );
    let import_btn = Rect::new(
        cancel_btn.x.saturating_sub(import_w + 1),
        btn_y,
        import_w,
        1,
    );
    (modal, input_rect, tabs, list_rect, import_btn, cancel_btn)
}

pub fn scrollback_modal_rects(frame: Rect) -> (Rect, Rect, Rect, Rect) {
    let w: u16 = 80.min(frame.width.saturating_sub(4)).max(42.min(frame.width));
    let h: u16 = 20.min(frame.height.saturating_sub(2)).max(9.min(frame.height));
    let x = frame.x + frame.width.saturating_sub(w) / 2;
    let y = frame.y + (frame.height.saturating_sub(h) / 3);
    let modal = Rect::new(x, y, w, h);
    let input_rect = Rect::new(modal.x + 1, modal.y + 1, modal.width.saturating_sub(2), 1);
    let list_rect = Rect::new(
        modal.x + 1,
        modal.y + 3,
        modal.width.saturating_sub(2),
        modal.height.saturating_sub(5),
    );
    let copy_w = 17u16.min(modal.width.saturating_sub(4));
    let copy_btn = Rect::new(
        modal.x + modal.width.saturating_sub(copy_w + 1),
        modal.y + modal.height.saturating_sub(2),
        copy_w,
        1,
    );
    (modal, input_rect, list_rect, copy_btn)
}

pub fn palette_modal_rects(frame: Rect) -> (Rect, Rect, Rect) {
    let w: u16 = 66.min(frame.width.saturating_sub(4)).max(36.min(frame.width));
    let h: u16 = 18.min(frame.height.saturating_sub(2)).max(8.min(frame.height));
    let x = frame.x + frame.width.saturating_sub(w) / 2;
    let y = frame.y + (frame.height.saturating_sub(h) / 3);
    let modal = Rect::new(x, y, w, h);
    let input_rect = Rect::new(modal.x + 1, modal.y + 1, modal.width.saturating_sub(2), 1);
    let list_rect = Rect::new(
        modal.x + 1,
        modal.y + 3,
        modal.width.saturating_sub(2),
        modal.height.saturating_sub(5),
    );
    (modal, input_rect, list_rect)
}

fn fuzzy_score(haystack: &str, needle: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(100);
    }
    let h = haystack.to_ascii_lowercase();
    let n = needle.to_ascii_lowercase();
    if h.starts_with(&n) {
        return Some(100);
    }
    if h.contains(&n) {
        return Some(80);
    }
    // Subsequence fuzzy match
    let mut n_chars = n.chars().peekable();
    for ch in h.chars() {
        if let Some(&nc) = n_chars.peek() {
            if ch == nc {
                n_chars.next();
            }
        } else {
            break;
        }
    }
    if n_chars.peek().is_none() {
        Some(50)
    } else {
        None
    }
}

pub fn filter_palette_entries(
    sessions: &[SessionItem],
    active_session: Option<usize>,
    query: &str,
) -> Vec<PaletteEntry> {
    let mut all: Vec<PaletteEntry> = vec![
        PaletteEntry {
            label: "新建草稿会话 (New Session)".to_string(),
            hint: "Alt+N".to_string(),
            category: "操作",
            action: PaletteAction::NewDraft,
        },
        PaletteEntry {
            label: "导入已有对话 (Import Conversation)".to_string(),
            hint: "Alt+I".to_string(),
            category: "操作",
            action: PaletteAction::ImportConversation,
        },
        PaletteEntry {
            label: "弹出 / 关闭当前目录临时终端 (Shell)".to_string(),
            hint: "Alt+T".to_string(),
            category: "操作",
            action: PaletteAction::ToggleSubshell,
        },
        PaletteEntry {
            label: "切换默认 Harness (Cycle Harness)".to_string(),
            hint: "Alt+M".to_string(),
            category: "操作",
            action: PaletteAction::CycleHarness,
        },
        PaletteEntry {
            label: "折叠 / 展开左侧栏 (Toggle Sidebar)".to_string(),
            hint: "Alt+B".to_string(),
            category: "操作",
            action: PaletteAction::ToggleSidebar,
        },
        PaletteEntry {
            label: "打开设置浮层 (Settings)".to_string(),
            hint: "Alt+,".to_string(),
            category: "操作",
            action: PaletteAction::OpenSettings,
        },
        PaletteEntry {
            label: "打开快捷键速查 (Help)".to_string(),
            hint: "Alt+?".to_string(),
            category: "操作",
            action: PaletteAction::OpenHelp,
        },
    ];

    if let Some(idx) = active_session {
        if let Some(item) = sessions.get(idx) {
            let pin_label = if item.meta.pinned {
                "取消置顶当前会话 (Unpin)"
            } else {
                "置顶当前会话 (Pin)"
            };
            all.push(PaletteEntry {
                label: "复制当前会话目录路径 (Copy Path)".to_string(),
                hint: "Alt+C".to_string(),
                category: "当前",
                action: PaletteAction::CopyPath,
            });
            all.push(PaletteEntry {
                label: "复制当前终端画面内容 (Copy Output)".to_string(),
                hint: "OSC52".to_string(),
                category: "当前",
                action: PaletteAction::CopyOutput,
            });
            all.push(PaletteEntry {
                label: "搜索当前会话终端回滚输出 (Find)".to_string(),
                hint: "Alt+F".to_string(),
                category: "当前",
                action: PaletteAction::SearchScrollback,
            });
            all.push(PaletteEntry {
                label: pin_label.to_string(),
                hint: "Pin".to_string(),
                category: "当前",
                action: PaletteAction::TogglePinActive,
            });
            all.push(PaletteEntry {
                label: "重命名当前会话标题 (Rename)".to_string(),
                hint: "Rename".to_string(),
                category: "当前",
                action: PaletteAction::RenameActive,
            });
            all.push(PaletteEntry {
                label: "在文件管理器打开当前目录 (Open Dir)".to_string(),
                hint: "Open".to_string(),
                category: "当前",
                action: PaletteAction::OpenActiveDir,
            });
            all.push(PaletteEntry {
                label: "重启当前会话进程 (Restart)".to_string(),
                hint: "Restart".to_string(),
                category: "当前",
                action: PaletteAction::RestartActive,
            });
        }
    }

    for (i, item) in sessions.iter().enumerate() {
        let st_icon = match item.cached_status {
            SessionStatus::Working => "●",
            SessionStatus::Blocked => "◐",
            SessionStatus::Idle => "○",
            SessionStatus::Dormant => "·",
            SessionStatus::Exited => "×",
        };
        all.push(PaletteEntry {
            label: format!("{st_icon} {}", item.meta.display_title()),
            hint: format!("{} · {}", item.meta.harness, item.meta.name),
            category: "会话",
            action: PaletteAction::JumpSession(i),
        });
    }

    all.push(PaletteEntry {
        label: "退出 Qcin (Quit)".to_string(),
        hint: "Alt+Q".to_string(),
        category: "操作",
        action: PaletteAction::Quit,
    });

    let q = query.trim();
    if q.is_empty() {
        return all;
    }

    let mut scored: Vec<(u8, usize, PaletteEntry)> = all
        .into_iter()
        .enumerate()
        .filter_map(|(ord, entry)| {
            let combined = format!("{} {} {}", entry.label, entry.hint, entry.category);
            let score = fuzzy_score(&entry.label, q)
                .or_else(|| fuzzy_score(&combined, q))?;
            Some((score, ord, entry))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, e)| e).collect()
}

pub const CONTEXT_MENU_COUNT: usize = 7;

pub fn context_menu_labels(pinned: bool, is_external: bool) -> [&'static str; CONTEXT_MENU_COUNT] {
    [
        if pinned {
            "取消置顶 (Unpin)"
        } else {
            "置顶会话 (Pin)"
        },
        "重命名标题 (Rename)",
        "复制目录路径 (Copy Path)",
        "复制终端内容 (Copy Output)",
        "打开目录 (Open Dir)",
        "重启会话 (Restart)",
        if is_external {
            "从列表移除 (Unlink)"
        } else {
            "删除对话及内容 (Delete)"
        },
    ]
}

pub fn context_menu_rect(x: u16, y: u16, frame: Rect) -> Rect {
    let w: u16 = 31;
    let h: u16 = (CONTEXT_MENU_COUNT as u16) + 2;
    let rx = x.min(frame.width.saturating_sub(w));
    let ry = y.min(frame.height.saturating_sub(h));
    Rect::new(rx, ry, w.min(frame.width), h.min(frame.height))
}

pub fn rename_modal_rects(frame: Rect) -> (Rect, Rect, Rect) {
    let w: u16 = 54.min(frame.width);
    let h: u16 = 8.min(frame.height);
    let x = frame.x + frame.width.saturating_sub(w) / 2;
    let y = frame.y + frame.height.saturating_sub(h) / 2;
    let modal = Rect::new(x, y, w, h);
    let btn_y = modal.y + modal.height.saturating_sub(2);
    let save_btn = Rect::new(modal.x + 4, btn_y, 17.min(modal.width.saturating_sub(6)), 1);
    let cancel_btn = Rect::new(
        save_btn.x + save_btn.width + 4,
        btn_y,
        15.min(modal.width.saturating_sub(save_btn.width + 8)),
        1,
    );
    (modal, save_btn, cancel_btn)
}

pub fn help_modal_rects(frame: Rect) -> (Rect, Rect) {
    let modal = centered_rect(74, 72, frame);
    let btn_y = modal.y + modal.height.saturating_sub(2);
    let close_btn = Rect::new(
        modal.x + modal.width.saturating_sub(17) / 2,
        btn_y,
        17.min(modal.width.saturating_sub(4)),
        1,
    );
    (modal, close_btn)
}

pub fn confirm_delete_rects(frame: Rect) -> (Rect, Rect, Rect) {
    let w: u16 = 56.min(frame.width);
    let h: u16 = 9.min(frame.height);
    let x = frame.x + frame.width.saturating_sub(w) / 2;
    let y = frame.y + frame.height.saturating_sub(h) / 2;
    let modal = Rect::new(x, y, w, h);

    let btn_y = modal.y + modal.height.saturating_sub(3);
    let confirm_btn = Rect::new(modal.x + 4, btn_y, 19.min(modal.width.saturating_sub(6)), 1);
    let cancel_btn = Rect::new(
        confirm_btn.x + confirm_btn.width + 4,
        btn_y,
        15.min(modal.width.saturating_sub(confirm_btn.width + 8)),
        1,
    );
    (modal, confirm_btn, cancel_btn)
}

pub fn settings_modal_rects(frame: Rect) -> (Rect, [Rect; 6], Rect, Rect) {
    let modal = centered_rect(76, 66, frame);
    let inner_x = modal.x + 1;
    let inner_w = modal.width.saturating_sub(2);
    let mut fields = [Rect::default(); 6];
    for (i, slot) in fields.iter_mut().enumerate() {
        let fy = modal.y + 2 + (i as u16) * 2;
        if fy < modal.y + modal.height.saturating_sub(3) {
            *slot = Rect::new(inner_x, fy, inner_w, 1);
        }
    }
    let btn_y = modal.y + modal.height.saturating_sub(2);
    let save_btn = Rect::new(modal.x + 3, btn_y, 17.min(inner_w), 1);
    let cancel_btn = Rect::new(save_btn.x + save_btn.width + 3, btn_y, 15.min(inner_w), 1);
    (modal, fields, save_btn, cancel_btn)
}

#[derive(Debug, Clone)]
pub struct SettingsModal {
    pub field: usize,
    pub workspace_dir: String,
    pub default_harness: String,
    pub naming_mode: NamingMode,
    pub custom_base_url: String,
    pub custom_model: String,
    pub custom_api_key_env: String,
}

impl SettingsModal {
    pub fn from_config(cfg: &QcinConfig) -> Self {
        Self {
            field: 0,
            workspace_dir: cfg.workspace_dir.clone(),
            default_harness: cfg.default_harness.clone(),
            naming_mode: cfg.naming.mode.clone(),
            custom_base_url: cfg.naming.custom_base_url.clone(),
            custom_model: cfg.naming.custom_model.clone(),
            custom_api_key_env: cfg.naming.custom_api_key_env.clone(),
        }
    }

    pub fn field_count() -> usize {
        6
    }
}

pub struct SubshellRender<'a> {
    pub title: &'a str,
    pub dir_display: &'a str,
    pub runtime: &'a SessionRuntime,
    pub close_hovered: bool,
}

pub fn subshell_modal_rects(main_pane: Rect) -> (Rect, Rect, Rect) {
    let w = ((main_pane.width as u32 * 88) / 100) as u16;
    let w = w.max(40.min(main_pane.width)).min(main_pane.width.saturating_sub(2).max(1));
    let h = ((main_pane.height as u32 * 74) / 100) as u16;
    let h = h.max(10.min(main_pane.height)).min(main_pane.height.saturating_sub(2).max(1));
    let x = main_pane.x + main_pane.width.saturating_sub(w) / 2;
    let y = main_pane.y + main_pane.height.saturating_sub(h) / 2;
    let modal = Rect::new(x, y, w, h);
    let close_w = 10u16.min(modal.width.saturating_sub(4));
    let close_btn = Rect::new(
        modal.x + modal.width.saturating_sub(close_w + 1),
        modal.y,
        close_w,
        1,
    );
    let inner = Rect::new(
        modal.x + 1,
        modal.y + 1,
        modal.width.saturating_sub(2),
        modal.height.saturating_sub(2),
    );
    (modal, close_btn, inner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtySelection {
    pub start_row: u16,
    pub start_col: u16,
    pub end_row: u16,
    pub end_col: u16,
    pub dragging: bool,
}

impl PtySelection {
    pub fn ordered(&self) -> ((u16, u16), (u16, u16)) {
        if (self.start_row, self.start_col) <= (self.end_row, self.end_col) {
            ((self.start_row, self.start_col), (self.end_row, self.end_col))
        } else {
            ((self.end_row, self.end_col), (self.start_row, self.start_col))
        }
    }

    pub fn is_empty(&self) -> bool {
        self.start_row == self.end_row && self.start_col == self.end_col
    }

    pub fn contains(&self, row: u16, col: u16) -> bool {
        if self.is_empty() {
            return false;
        }
        let ((r0, c0), (r1, c1)) = self.ordered();
        if row < r0 || row > r1 {
            return false;
        }
        if r0 == r1 {
            col >= c0 && col <= c1
        } else if row == r0 {
            col >= c0
        } else if row == r1 {
            col <= c1
        } else {
            true
        }
    }
}

pub struct RenderState<'a> {
    pub config: &'a QcinConfig,
    pub sessions: &'a [SessionItem],
    pub visible_indices: &'a [usize],
    pub search_active: bool,
    pub search_query: &'a str,
    pub active_view: ActiveView,
    pub focus: FocusPane,
    pub sidebar_visible: bool,
    pub sidebar_width: u16,
    pub sidebar_scroll: usize,
    pub draft: &'a DraftInput,
    pub draft_harness: &'a str,
    pub draft_history_len: usize,
    pub draft_history_pos: Option<(usize, usize)>,
    pub draft_hover_btn: Option<u8>,
    pub header_shell_hovered: bool,
    pub subshell: Option<SubshellRender<'a>>,
    pub pty_selection: Option<PtySelection>,
    pub scrollback_lines: &'a [ScrollbackLine],
    pub import_candidates: &'a [ImportableConversation],
    pub naming_in_progress: Option<u128>,
    pub status_toast: Option<&'a str>,
    pub modal: &'a ModalState,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LayoutAreas {
    pub sidebar: Rect,
    pub sidebar_border_x: u16,
    pub sidebar_new_btn: Rect,
    pub sidebar_list_area: Rect,
    pub sidebar_import_btn: Rect,
    pub sidebar_settings_btn: Rect,
    pub sidebar_help_btn: Rect,
    pub main_pane: Rect,
    pub header_toggle_btn: Rect,
    pub header_shell_btn: Rect,
    pub draft_harness_btn: Rect,
    pub draft_hist_prev_btn: Rect,
    pub draft_hist_next_btn: Rect,
    pub draft_submit_btn: Rect,
    pub pty_area: Rect,
}

pub fn compute_layout(
    total: Rect,
    sidebar_visible: bool,
    sidebar_width: u16,
    search_active: bool,
) -> LayoutAreas {
    let clamped_w = sidebar_width.clamp(20, 52).min(total.width.saturating_sub(30).max(20));
    let (sidebar, main_pane) = if sidebar_visible && total.width >= 60 {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(clamped_w), Constraint::Min(30)])
            .split(total);
        (chunks[0], chunks[1])
    } else {
        (Rect::default(), total)
    };

    let sidebar_border_x = if sidebar.width > 0 {
        sidebar.x + sidebar.width.saturating_sub(1)
    } else {
        0
    };

    let (
        sidebar_new_btn,
        sidebar_list_area,
        sidebar_import_btn,
        sidebar_settings_btn,
        sidebar_help_btn,
    ) = if sidebar.width > 2 && sidebar.height > 6 {
        let inner = Rect::new(
            sidebar.x + 1,
            sidebar.y + 1,
            sidebar.width - 2,
            sidebar.height - 2,
        );
        let new_btn = Rect::new(inner.x, inner.y, inner.width, 1);
        let search_h: u16 = if search_active { 1 } else { 0 };
        let footer_h: u16 = 2;
        let list_y = inner.y + 1 + search_h;
        let list_h = inner.height.saturating_sub(1 + search_h + footer_h);
        let list_area = Rect::new(inner.x, list_y, inner.width, list_h);
        let fy = inner.y + inner.height - 1;
        let import_btn = Rect::new(inner.x, fy, 9.min(inner.width), 1);
        let settings_btn = Rect::new(
            inner.x + 9.min(inner.width),
            fy,
            9.min(inner.width.saturating_sub(9)),
            1,
        );
        let help_btn = Rect::new(
            inner.x + 18.min(inner.width),
            fy,
            8.min(inner.width.saturating_sub(18)),
            1,
        );
        (new_btn, list_area, import_btn, settings_btn, help_btn)
    } else {
        (
            Rect::default(),
            Rect::default(),
            Rect::default(),
            Rect::default(),
            Rect::default(),
        )
    };

    let header_toggle_btn = if main_pane.width >= 4 && main_pane.height >= 1 {
        Rect::new(main_pane.x, main_pane.y, 3, 1)
    } else {
        Rect::default()
    };

    let header_shell_btn = if main_pane.width >= 32 && main_pane.height >= 1 {
        Rect::new(main_pane.x + main_pane.width - 12, main_pane.y, 12, 1)
    } else {
        Rect::default()
    };

    let pty_area = if main_pane.height > 1 {
        Rect {
            x: main_pane.x,
            y: main_pane.y + 1,
            width: main_pane.width,
            height: main_pane.height - 1,
        }
    } else {
        main_pane
    };

    // Draft action buttons positioned below the centered input card
    let draft_mid = if main_pane.height > 3 {
        Rect::new(main_pane.x, main_pane.y + 1, main_pane.width, main_pane.height - 3)
    } else {
        main_pane
    };
    let card = centered_rect(86, 62, draft_mid);
    let btn_y = (card.y + card.height).min(main_pane.y + main_pane.height.saturating_sub(3));
    let draft_harness_btn = Rect::new(card.x, btn_y, 20.min(card.width), 1);
    let (draft_hist_prev_btn, draft_hist_next_btn) = if card.width >= 54 {
        let hx = card.x + 21;
        let prev_w = 14u16;
        let next_w = 5u16;
        if hx + prev_w + 1 + next_w + 17 <= card.x + card.width {
            (
                Rect::new(hx, btn_y, prev_w, 1),
                Rect::new(hx + prev_w + 1, btn_y, next_w, 1),
            )
        } else {
            (Rect::default(), Rect::default())
        }
    } else {
        (Rect::default(), Rect::default())
    };
    let draft_submit_btn = Rect::new(
        card.x + card.width.saturating_sub(16),
        btn_y,
        16.min(card.width),
        1,
    );

    LayoutAreas {
        sidebar,
        sidebar_border_x,
        sidebar_new_btn,
        sidebar_list_area,
        sidebar_import_btn,
        sidebar_settings_btn,
        sidebar_help_btn,
        main_pane,
        header_toggle_btn,
        header_shell_btn,
        draft_harness_btn,
        draft_hist_prev_btn,
        draft_hist_next_btn,
        draft_submit_btn,
        pty_area,
    }
}

pub fn draw(frame: &mut Frame, state: &RenderState) -> LayoutAreas {
    let areas = compute_layout(
        frame.area(),
        state.sidebar_visible,
        state.sidebar_width,
        state.search_active,
    );

    if state.sidebar_visible && areas.sidebar.width > 0 {
        draw_sidebar(frame, areas, state);
    }

    match state.active_view {
        ActiveView::Draft => draw_draft(frame, areas, state),
        ActiveView::Session(idx) => draw_session(frame, areas, idx, state),
    }

    if let Some(ref sub) = state.subshell {
        draw_subshell_overlay(frame, areas.main_pane, sub, matches!(state.modal, ModalState::None));
    }

    match state.modal {
        ModalState::None => {}
        ModalState::Settings(sm) => draw_settings_modal(frame, sm),
        ModalState::ContextMenu { idx, x, y, selected } => {
            if let Some(item) = state.sessions.get(*idx) {
                draw_context_menu(
                    frame,
                    item.meta.display_title(),
                    item.meta.pinned,
                    item.is_external(),
                    *x,
                    *y,
                    *selected,
                );
            }
        }
        ModalState::ConfirmDelete(idx) => {
            if let Some(item) = state.sessions.get(*idx) {
                draw_confirm_delete(
                    frame,
                    item.meta.display_title(),
                    &item.meta.name,
                    item.is_external(),
                );
            }
        }
        ModalState::Rename { input, .. } => draw_rename_modal(frame, input),
        ModalState::Help => draw_help_modal(frame),
        ModalState::CommandPalette {
            query,
            selected,
            scroll,
        } => {
            let active_session = match state.active_view {
                ActiveView::Session(i) => Some(i),
                ActiveView::Draft => None,
            };
            draw_command_palette(
                frame,
                state.sessions,
                active_session,
                query,
                *selected,
                *scroll,
            );
        }
        ModalState::ScrollbackSearch {
            query,
            selected,
            scroll,
            hover_copy,
        } => {
            draw_scrollback_search(
                frame,
                state.scrollback_lines,
                query,
                *selected,
                *scroll,
                *hover_copy,
            );
        }
        ModalState::ImportConversation {
            query,
            harness_filter,
            selected,
            scroll,
            hover_target,
        } => {
            draw_import_modal(
                frame,
                state.import_candidates,
                query,
                *harness_filter,
                *selected,
                *scroll,
                *hover_target,
            );
        }
    }

    areas
}

fn draw_sidebar(frame: &mut Frame, areas: LayoutAreas, state: &RenderState) {
    let area = areas.sidebar;
    let border_color = if state.focus == FocusPane::Sidebar {
        BORDER_ACTIVE
    } else {
        BORDER_DIM
    };
    let ws_name = state
        .config
        .resolved_workspace_dir()
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("QcinSpace")
        .to_string();

    let working_cnt = state
        .sessions
        .iter()
        .filter(|s| s.cached_status == SessionStatus::Working)
        .count();
    let blocked_cnt = state
        .sessions
        .iter()
        .filter(|s| s.cached_status == SessionStatus::Blocked)
        .count();

    let mut title_spans = vec![
        Span::styled(
            " QCIN ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {ws_name} "), Style::default().fg(TEXT_MUTED)),
    ];
    if working_cnt > 0 {
        title_spans.push(Span::styled(
            format!("●{working_cnt} "),
            Style::default()
                .fg(STATUS_WORKING)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if blocked_cnt > 0 {
        title_spans.push(Span::styled(
            format!("◐{blocked_cnt} "),
            Style::default()
                .fg(STATUS_BLOCKED)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(BG_PANEL))
        .title(Line::from(title_spans));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 4 {
        return;
    }

    // Pinned [+ New Session] row
    let is_draft = state.active_view == ActiveView::Draft;
    let new_style = if is_draft {
        Style::default()
            .fg(ACCENT_CYAN)
            .bg(BG_SELECTED)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(ACCENT_VIOLET)
            .add_modifier(Modifier::BOLD)
    };
    let new_line = Line::from(vec![
        Span::styled(" + New Session", new_style),
        Span::styled("   Alt+N", Style::default().fg(TEXT_MUTED)),
    ]);
    frame.render_widget(
        Paragraph::new(new_line).style(new_style),
        areas.sidebar_new_btn,
    );

    // Optional live search bar
    if state.search_active {
        let search_area = Rect::new(inner.x, inner.y + 1, inner.width, 1);
        let search_line = Line::from(vec![
            Span::styled(" / ", Style::default().fg(ACCENT_CYAN).add_modifier(Modifier::BOLD)),
            Span::styled(state.search_query, Style::default().fg(TEXT_MAIN)),
            Span::styled("▏", Style::default().fg(ACCENT_CYAN)),
        ]);
        frame.render_widget(
            Paragraph::new(search_line).style(Style::default().bg(Color::Rgb(26, 32, 50))),
            search_area,
        );
    }

    // Session list
    let list_area = areas.sidebar_list_area;
    let list_h = list_area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    let max_name_w = (list_area.width as usize).saturating_sub(11);

    for &real_idx in state
        .visible_indices
        .iter()
        .skip(state.sidebar_scroll)
        .take(list_h)
    {
        let Some(item) = state.sessions.get(real_idx) else {
            continue;
        };
        let selected = state.active_view == ActiveView::Session(real_idx);
        let (dot, dot_color) = if item.meta.pinned && item.cached_status == SessionStatus::Dormant {
            ("★", STATUS_BLOCKED)
        } else {
            match item.cached_status {
                SessionStatus::Working => ("●", STATUS_WORKING),
                SessionStatus::Blocked => ("◐", STATUS_BLOCKED),
                SessionStatus::Idle => ("○", STATUS_IDLE),
                SessionStatus::Dormant => ("·", STATUS_DORMANT),
                SessionStatus::Exited => ("×", ACCENT_PINK),
            }
        };

        let mut prefix_title = String::new();
        if item.meta.pinned && item.cached_status != SessionStatus::Dormant {
            prefix_title.push('★');
        }
        if item.is_external() {
            prefix_title.push('↗');
        }
        prefix_title.push_str(item.meta.display_title());

        let (display_title, used_w) = truncate_display_width(&prefix_title, max_name_w);
        let pad = max_name_w.saturating_sub(used_w);
        let rel = format_relative_time(item.meta.last_active_at);
        let tag = short_harness_tag(&item.meta.harness);

        let row_bg = if selected { BG_SELECTED } else { BG_PANEL };
        let name_fg = if selected {
            TEXT_MAIN
        } else if item.has_unread {
            STATUS_BLOCKED
        } else {
            Color::Rgb(195, 202, 220)
        };
        let dot_display = if item.has_unread && !selected { "!" } else { dot };
        let dot_fg = if item.has_unread && !selected {
            STATUS_BLOCKED
        } else {
            dot_color
        };

        lines.push(Line::from(vec![
            Span::styled(
                format!(" {dot_display} "),
                Style::default()
                    .fg(dot_fg)
                    .bg(row_bg)
                    .add_modifier(if item.has_unread {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(
                display_title,
                Style::default()
                    .fg(name_fg)
                    .bg(row_bg)
                    .add_modifier(if selected || item.has_unread {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(" ".repeat(pad + 1), Style::default().bg(row_bg)),
            Span::styled(
                tag.to_string(),
                Style::default().fg(ACCENT_VIOLET).bg(row_bg),
            ),
            Span::styled(
                format!(" {rel:>3}"),
                Style::default().fg(TEXT_MUTED).bg(row_bg),
            ),
        ]));
    }

    if state.visible_indices.is_empty() {
        let empty_msg = if state.search_active && !state.search_query.is_empty() {
            "  (无匹配会话)"
        } else {
            "  (暂无会话)"
        };
        lines.push(Line::from(Span::styled(
            empty_msg,
            Style::default().fg(TEXT_MUTED),
        )));
    }

    frame.render_widget(Paragraph::new(lines), list_area);

    // Footer keybinds + clickable Settings button
    let footer_area = Rect::new(inner.x, inner.y + inner.height - 2, inner.width, 2);
    let footer = vec![
        Line::from(vec![
            Span::styled("右键", Style::default().fg(ACCENT_CYAN)),
            Span::styled(" 菜单  ", Style::default().fg(TEXT_MUTED)),
            Span::styled("Alt+/", Style::default().fg(ACCENT_CYAN)),
            Span::styled(" 搜索", Style::default().fg(TEXT_MUTED)),
        ]),
        Line::from(vec![
            Span::styled(
                " [↓ 导入]",
                Style::default()
                    .fg(STATUS_WORKING)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " [⚙ 设置]",
                Style::default()
                    .fg(ACCENT_VIOLET)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " [? 帮助]",
                Style::default()
                    .fg(ACCENT_CYAN)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
    ];
    frame.render_widget(Paragraph::new(footer), footer_area);
}

fn draw_draft(frame: &mut Frame, areas: LayoutAreas, state: &RenderState) {
    let area = areas.main_pane;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);

    let ws_short = format_short_path(&state.config.resolved_workspace_dir());
    let naming_info = state
        .config
        .resolve_naming_endpoint(state.draft_harness)
        .map(|e| e.source_label)
        .unwrap_or_else(|| "local-fallback".to_string());

    let toggle_icon = if state.sidebar_visible { " ◀ " } else { " ▶ " };
    let top = Line::from(vec![
        Span::styled(toggle_icon, Style::default().fg(ACCENT_CYAN).bg(BG_HEADER)),
        Span::styled(
            " NEW ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(STATUS_WORKING)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {ws_short}/<auto>  "),
            Style::default().fg(TEXT_MAIN),
        ),
        Span::styled(
            format!("[{}]", state.draft_harness),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  Alt+M 切换", Style::default().fg(TEXT_MUTED)),
    ]);
    frame.render_widget(Paragraph::new(top).style(Style::default().bg(BG_HEADER)), chunks[0]);

    // Center input card
    let center = centered_rect(86, 62, chunks[1]);
    let border_color = if state.focus == FocusPane::Main {
        BORDER_ACTIVE
    } else {
        BORDER_DIM
    };

    let title = format!(" Qcin — 输入任务并回车 0ms 秒启 ({}) ", state.draft_harness);

    let input_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(BG_PANEL))
        .title(Span::styled(
            title,
            Style::default().fg(ACCENT_CYAN).add_modifier(Modifier::BOLD),
        ));

    let inner = input_block.inner(center);
    frame.render_widget(input_block, center);

    if state.draft.text.is_empty() {
        let placeholder = vec![
            Line::from(Span::styled(
                "直接输入你的任务指令，回车 0ms 秒启 CLI，后台自动 AI 命名...",
                Style::default().fg(TEXT_MUTED),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("Enter", Style::default().fg(ACCENT_CYAN)),
                Span::styled(" 发送启动   ", Style::default().fg(TEXT_MUTED)),
                Span::styled("Shift/Alt+Enter", Style::default().fg(ACCENT_CYAN)),
                Span::styled(" 换行   ", Style::default().fg(TEXT_MUTED)),
                Span::styled("Alt+M", Style::default().fg(ACCENT_VIOLET)),
                Span::styled(" 切换 Harness   ", Style::default().fg(TEXT_MUTED)),
                Span::styled("Alt+↑/↓", Style::default().fg(ACCENT_CYAN)),
                Span::styled(" 翻阅历史", Style::default().fg(TEXT_MUTED)),
            ]),
        ];
        frame.render_widget(
            Paragraph::new(placeholder).wrap(Wrap { trim: false }),
            inner,
        );
    } else {
        let para = Paragraph::new(state.draft.text.as_str())
            .style(Style::default().fg(TEXT_MAIN))
            .wrap(Wrap { trim: false });
        frame.render_widget(para, inner);
    }

    // Clickable Harness pill, Draft History buttons & Submit button right below card
    if areas.draft_harness_btn.width > 4 {
        let h_bg = if state.draft_hover_btn == Some(0) {
            Color::Rgb(42, 54, 84)
        } else {
            BG_SELECTED
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!(" Harness: {} ▾ ", state.draft_harness),
                Style::default()
                    .fg(ACCENT_CYAN)
                    .bg(h_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            areas.draft_harness_btn,
        );
    }
    if state.draft_history_len > 0 && areas.draft_hist_prev_btn.width > 4 {
        let prev_label = match state.draft_history_pos {
            Some((cur, tot)) => format!(" ◀ 历史 {cur}/{tot} "),
            None => format!(" ◀ 历史 ({}) ", state.draft_history_len),
        };
        let prev_bg = if state.draft_hover_btn == Some(1) {
            Color::Rgb(42, 54, 84)
        } else {
            BG_SELECTED
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                prev_label,
                Style::default()
                    .fg(ACCENT_VIOLET)
                    .bg(prev_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            areas.draft_hist_prev_btn,
        );
        if areas.draft_hist_next_btn.width >= 3 {
            let next_active = state.draft_history_pos.is_some();
            let next_bg = if state.draft_hover_btn == Some(2) && next_active {
                Color::Rgb(42, 54, 84)
            } else {
                BG_SELECTED
            };
            let next_fg = if next_active {
                ACCENT_VIOLET
            } else {
                TEXT_MUTED
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "  ▶  ",
                    Style::default()
                        .fg(next_fg)
                        .bg(next_bg)
                        .add_modifier(Modifier::BOLD),
                ))),
                areas.draft_hist_next_btn,
            );
        }
    }
    if areas.draft_submit_btn.width > 4 {
        let submit_bg = if state.draft.is_empty() {
            Color::Rgb(48, 54, 72)
        } else if state.draft_hover_btn == Some(3) {
            Color::Rgb(110, 255, 190)
        } else {
            STATUS_WORKING
        };
        let submit_fg = if state.draft.is_empty() {
            TEXT_MUTED
        } else {
            Color::Rgb(12, 14, 22)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  [ 发送启动 ↵ ] ",
                Style::default()
                    .fg(submit_fg)
                    .bg(submit_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            areas.draft_submit_btn,
        );
    }

    if state.focus == FocusPane::Main
        && matches!(state.modal, ModalState::None)
        && !state.search_active
        && inner.width > 0
        && inner.height > 0
    {
        let (line, col) = state.draft.cursor_line_col();
        let cx = inner.x + (col as u16).min(inner.width.saturating_sub(1));
        let cy = inner.y + (line as u16).min(inner.height.saturating_sub(1));
        frame.set_cursor_position((cx, cy));
    }

    // Bottom info bar
    let toast = state.status_toast.unwrap_or("");
    let bottom = vec![
        Line::from(vec![
            Span::styled(" 命名模型: ", Style::default().fg(TEXT_MUTED)),
            Span::styled(naming_info, Style::default().fg(ACCENT_VIOLET)),
            Span::styled("  (Alt+, 修改)", Style::default().fg(TEXT_MUTED)),
        ]),
        Line::from(Span::styled(
            format!(" {toast}"),
            Style::default().fg(STATUS_BLOCKED),
        )),
    ];
    frame.render_widget(Paragraph::new(bottom), chunks[2]);
}

fn draw_session(frame: &mut Frame, areas: LayoutAreas, idx: usize, state: &RenderState) {
    let Some(item) = state.sessions.get(idx) else {
        return;
    };

    let (st_label, st_color) = match item.cached_status {
        SessionStatus::Working => ("WORKING", STATUS_WORKING),
        SessionStatus::Blocked => ("WAITING", STATUS_BLOCKED),
        SessionStatus::Idle => ("READY", STATUS_IDLE),
        SessionStatus::Dormant => ("DORMANT", STATUS_DORMANT),
        SessionStatus::Exited => ("EXITED", ACCENT_PINK),
    };

    let header_area = Rect {
        x: areas.main_pane.x,
        y: areas.main_pane.y,
        width: areas.main_pane.width,
        height: 1,
    };

    let toggle_icon = if state.sidebar_visible { " ◀ " } else { " ▶ " };
    let extra_hint = if let Some(toast) = state.status_toast {
        toast.to_string()
    } else if item.cached_status == SessionStatus::Exited {
        "按 Enter 重新恢复会话".to_string()
    } else {
        "Alt+N 新建 · Alt+B 侧栏 · Alt+, 设置".to_string()
    };

    let mut header_spans = vec![
        Span::styled(toggle_icon, Style::default().fg(ACCENT_CYAN).bg(BG_HEADER)),
        Span::styled(
            format!(" {st_label} "),
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(st_color)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {} ", item.meta.display_title()),
            Style::default().fg(TEXT_MAIN).add_modifier(Modifier::BOLD),
        ),
    ];
    if let Some(ms) = state.naming_in_progress {
        header_spans.push(Span::styled(
            format!("✦ AI命名中({ms}ms) "),
            Style::default().fg(ACCENT_VIOLET),
        ));
    }
    header_spans.extend([
        Span::styled(
            format!("({}) ", item.meta.name),
            Style::default().fg(TEXT_MUTED),
        ),
        Span::styled(
            format!("[{}] ", item.meta.harness),
            Style::default().fg(ACCENT_CYAN),
        ),
        Span::styled(extra_hint, Style::default().fg(TEXT_MUTED)),
    ]);
    let header = Line::from(header_spans);
    frame.render_widget(
        Paragraph::new(header).style(Style::default().bg(BG_HEADER)),
        header_area,
    );

    if areas.header_shell_btn.width >= 10 {
        let active_sub = state.subshell.is_some();
        let sh_bg = if active_sub {
            ACCENT_VIOLET
        } else if state.header_shell_hovered {
            Color::Rgb(42, 54, 84)
        } else {
            BG_SELECTED
        };
        let sh_fg = if active_sub {
            Color::Rgb(12, 14, 22)
        } else {
            ACCENT_CYAN
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ >_Shell ]",
                Style::default()
                    .fg(sh_fg)
                    .bg(sh_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            areas.header_shell_btn,
        );
    }

    let pty_area = areas.pty_area;
    let Some(ref rt) = item.runtime else {
        let msg = Paragraph::new("会话已休眠，按 Enter 恢复...")
            .style(Style::default().fg(TEXT_MUTED));
        frame.render_widget(msg, pty_area);
        return;
    };

    if let Ok(parser) = rt.parser.lock() {
        let screen = parser.screen();
        let buf = frame.buffer_mut();
        let max_rows = pty_area.height.min(screen.size().0);
        let max_cols = pty_area.width.min(screen.size().1);

        let sel_style = Style::default()
            .fg(Color::Rgb(248, 250, 255))
            .bg(Color::Rgb(56, 128, 220));
        for r in 0..max_rows {
            for c in 0..max_cols {
                if let Some(cell) = screen.cell(r, c) {
                    let x = pty_area.x + c;
                    let y = pty_area.y + r;
                    if let Some(dst) = buf.cell_mut((x, y)) {
                        let contents = cell.contents();
                        if contents.is_empty() {
                            dst.set_symbol(" ");
                        } else {
                            dst.set_symbol(&contents);
                        }
                        let selected = state
                            .pty_selection
                            .map(|s| s.contains(r, c))
                            .unwrap_or(false);
                        dst.set_style(if selected {
                            sel_style
                        } else {
                            vt_cell_style(cell)
                        });
                    }
                }
            }
        }

        if state.focus == FocusPane::Main
            && matches!(state.modal, ModalState::None)
            && state.subshell.is_none()
            && !state.search_active
            && !screen.hide_cursor()
        {
            let (cr, cc) = screen.cursor_position();
            if cr < pty_area.height && cc < pty_area.width {
                frame.set_cursor_position((pty_area.x + cc, pty_area.y + cr));
            }
        }
    }
}

fn draw_subshell_overlay(
    frame: &mut Frame,
    main_pane: Rect,
    sub: &SubshellRender,
    has_focus: bool,
) {
    let (modal, close_btn, inner) = subshell_modal_rects(main_pane);
    frame.render_widget(Clear, modal);

    let title = format!(" >_ 临时终端 · {} ({}) · Alt+T 关闭 ", sub.title, sub.dir_display);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(Color::Rgb(11, 13, 20)))
        .title(Span::styled(
            title,
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    if close_btn.width >= 6 {
        let close_bg = if sub.close_hovered {
            ACCENT_PINK
        } else {
            Color::Rgb(42, 48, 68)
        };
        let close_fg = if sub.close_hovered {
            Color::Rgb(12, 14, 22)
        } else {
            TEXT_MAIN
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [✕ 关闭] ",
                Style::default()
                    .fg(close_fg)
                    .bg(close_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            close_btn,
        );
    }

    if let Ok(parser) = sub.runtime.parser.lock() {
        let screen = parser.screen();
        let buf = frame.buffer_mut();
        let max_rows = inner.height.min(screen.size().0);
        let max_cols = inner.width.min(screen.size().1);

        for r in 0..max_rows {
            for c in 0..max_cols {
                if let Some(cell) = screen.cell(r, c) {
                    let x = inner.x + c;
                    let y = inner.y + r;
                    if let Some(dst) = buf.cell_mut((x, y)) {
                        let contents = cell.contents();
                        if contents.is_empty() {
                            dst.set_symbol(" ");
                        } else {
                            dst.set_symbol(&contents);
                        }
                        dst.set_style(vt_cell_style(cell));
                    }
                }
            }
        }

        if has_focus && !screen.hide_cursor() {
            let (cr, cc) = screen.cursor_position();
            if cr < inner.height && cc < inner.width {
                frame.set_cursor_position((inner.x + cc, inner.y + cr));
            }
        }
    }
}

fn draw_settings_modal(frame: &mut Frame, sm: &SettingsModal) {
    let (area, field_rects, save_btn, cancel_btn) = settings_modal_rects(frame.area());
    frame.render_widget(Clear, area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_VIOLET))
        .style(Style::default().bg(Color::Rgb(20, 22, 34)))
        .title(Span::styled(
            " Qcin 设置 (鼠标点击或 ↑/↓ 切换 · Enter 保存 · Esc 取消) ",
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, area);

    let mode_str = match sm.naming_mode {
        NamingMode::Inherit => "inherit (复用当前对话默认模型) [点击/Space切换]",
        NamingMode::Custom => "custom (使用下方独立命名模型) [点击/Space切换]",
    };

    let rows = [
        ("Workspace Dir", sm.workspace_dir.as_str()),
        ("Default Harness (点击/Space)", sm.default_harness.as_str()),
        ("Naming Mode", mode_str),
        ("Custom Base URL", sm.custom_base_url.as_str()),
        ("Custom Model", sm.custom_model.as_str()),
        ("Custom API Key Env", sm.custom_api_key_env.as_str()),
    ];

    for (i, (label, val)) in rows.iter().enumerate() {
        let r = field_rects[i];
        if r.height == 0 {
            continue;
        }
        let active = sm.field == i;
        let prefix = if active { " ▶ " } else { "   " };
        let lstyle = if active {
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(TEXT_MUTED)
        };
        let vstyle = if active {
            Style::default().fg(TEXT_MAIN).bg(BG_SELECTED)
        } else {
            Style::default().fg(TEXT_MAIN)
        };
        let line = Line::from(vec![
            Span::styled(format!("{prefix}{label}: "), lstyle),
            Span::styled(format!(" {val} "), vstyle),
        ]);
        frame.render_widget(Paragraph::new(line), r);
    }

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 保存 (Enter) ] ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(STATUS_WORKING)
                .add_modifier(Modifier::BOLD),
        ))),
        save_btn,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 取消 (Esc) ] ",
            Style::default()
                .fg(TEXT_MAIN)
                .bg(Color::Rgb(54, 60, 82))
                .add_modifier(Modifier::BOLD),
        ))),
        cancel_btn,
    );
}

fn draw_context_menu(
    frame: &mut Frame,
    title: &str,
    pinned: bool,
    is_external: bool,
    x: u16,
    y: u16,
    selected: usize,
) {
    let area = context_menu_rect(x, y, frame.area());
    frame.render_widget(Clear, area);

    let (short_title, _) = truncate_display_width(title, 23);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(BG_HEADER))
        .title(Span::styled(
            format!(" {short_title} "),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let labels = context_menu_labels(pinned, is_external);
    let lines: Vec<Line> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let is_sel = i == selected;
            let is_danger = i == CONTEXT_MENU_COUNT - 1;
            let fg = if is_danger {
                ACCENT_PINK
            } else if is_sel {
                TEXT_MAIN
            } else {
                Color::Rgb(195, 202, 220)
            };
            let bg = if is_sel { BG_SELECTED } else { BG_HEADER };
            let prefix = if is_sel { " ▶ " } else { "   " };
            Line::from(Span::styled(
                format!("{prefix}{label:<26}"),
                Style::default()
                    .fg(fg)
                    .bg(bg)
                    .add_modifier(if is_sel || is_danger {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ))
        })
        .collect();

    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_confirm_delete(frame: &mut Frame, title: &str, slug: &str, is_external: bool) {
    let (area, confirm_btn, cancel_btn) = confirm_delete_rects(frame.area());
    frame.render_widget(Clear, area);
    let (border_fg, bg, modal_title, desc, btn_label) = if is_external {
        (
            STATUS_BLOCKED,
            Color::Rgb(24, 24, 34),
            " 从列表移除外部项目 ",
            "  仅从 Qcin 侧栏移除，不会删除外部项目目录内任何文件。",
            "  [ 确认移除 (Y) ] ",
        )
    } else {
        (
            ACCENT_PINK,
            Color::Rgb(28, 18, 28),
            " 删除对话及全部内容 ",
            "  将同时删除工作目录内全部文件与会话记录。",
            "  [ 确认删除 (Y) ] ",
        )
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_fg))
        .style(Style::default().bg(bg))
        .title(modal_title);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  确认操作 ", Style::default().fg(TEXT_MAIN)),
            Span::styled(
                format!("{title} ({slug})"),
                Style::default()
                    .fg(border_fg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" ?", Style::default().fg(TEXT_MAIN)),
        ]),
        Line::from(Span::styled(desc, Style::default().fg(TEXT_MUTED))),
    ];
    frame.render_widget(Paragraph::new(text), inner);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            btn_label,
            Style::default()
                .fg(Color::Rgb(16, 12, 18))
                .bg(border_fg)
                .add_modifier(Modifier::BOLD),
        ))),
        confirm_btn,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 取消 (N) ] ",
            Style::default()
                .fg(TEXT_MAIN)
                .bg(Color::Rgb(54, 60, 82))
                .add_modifier(Modifier::BOLD),
        ))),
        cancel_btn,
    );
}

fn draw_rename_modal(frame: &mut Frame, input: &str) {
    let (area, save_btn, cancel_btn) = rename_modal_rects(frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(Color::Rgb(20, 24, 36)))
        .title(" 修改会话标题 ");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  新标题: ", Style::default().fg(TEXT_MUTED)),
            Span::styled(
                format!(" {input}▏"),
                Style::default().fg(TEXT_MAIN).bg(BG_SELECTED),
            ),
        ]),
    ];
    frame.render_widget(Paragraph::new(text), inner);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 保存 (Enter) ] ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(STATUS_WORKING)
                .add_modifier(Modifier::BOLD),
        ))),
        save_btn,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 取消 (Esc) ] ",
            Style::default()
                .fg(TEXT_MAIN)
                .bg(Color::Rgb(54, 60, 82))
                .add_modifier(Modifier::BOLD),
        ))),
        cancel_btn,
    );
}

fn draw_help_modal(frame: &mut Frame) {
    let (area, close_btn) = help_modal_rects(frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(Color::Rgb(18, 21, 32)))
        .title(Span::styled(
            format!(" ⚡ Qcin 快捷键与鼠标速查 (v{}) ", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows: &[(&str, &str)] = &[
        ("Alt+P", "打开全局命令面板（模糊搜全部操作与会话）"),
        ("Alt+I / [↓ 导入]", "导入已有 Pi / Codex / Claude 对话或粘贴路径/会话 ID"),
        ("Alt+T", "弹出 / 关闭当前会话目录临时终端子 Shell"),
        ("Alt+F", "搜索当前会话终端回滚输出并一键跳转/复制"),
        ("Enter / Shift+Enter", "草稿态 0ms 秒启 / 多行换行（Alt+↑/↓ 翻历史）"),
        ("Alt+N", "新建草稿会话（旧会话在后台继续运行）"),
        ("Alt+1 ~ Alt+9", "数字键一键直达左侧第 1~9 个会话"),
        ("Alt+Tab / Alt+`", "在最近两个活跃会话之间极速闪切 (MRU)"),
        ("Alt+J / Alt+K", "上下切换会话"),
        ("Alt+M", "草稿态切换 Harness (pi/codex/claude/opencode)"),
        ("Alt+/", "实时搜索过滤会话（标题 / 目录 / Harness）"),
        ("Alt+C", "OSC 52 一键复制当前会话目录路径（支持 SSH）"),
        ("Alt+B / 拖拽边框", "折叠侧栏 / 鼠标拖拽侧栏右边框实时调宽"),
        ("Alt+, / [⚙ 设置]", "打开可视化设置浮层"),
        ("Alt+? / F1", "打开或关闭本快捷键帮助页"),
        ("右键会话", "置顶 / 重命名 / 复制路径 / 复制输出 / 打开 / 重启 / 删除"),
        ("Alt+Q", "退出 Qcin（所有 Ctrl+* / Esc / Tab 均原生透传给 CLI）"),
    ];

    let mut lines: Vec<Line> = vec![Line::from("")];
    for (k, desc) in rows {
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {k:<20}"),
                Style::default()
                    .fg(ACCENT_CYAN)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(*desc, Style::default().fg(TEXT_MAIN)),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), inner);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 关闭 (Esc) ] ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ))),
        close_btn,
    );
}

fn draw_command_palette(
    frame: &mut Frame,
    sessions: &[SessionItem],
    active_session: Option<usize>,
    query: &str,
    selected: usize,
    scroll: usize,
) {
    let (modal, input_rect, list_rect) = palette_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let entries = filter_palette_entries(sessions, active_session, query);
    let total = entries.len();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(Color::Rgb(16, 20, 32)))
        .title(Span::styled(
            format!(" ⚡ 命令面板 ({total}) · ↑↓/鼠标选择 · Enter 执行 · Esc 关闭 "),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    // Search input line
    let input_line = Line::from(vec![
        Span::styled(
            " ❯ ",
            Style::default()
                .fg(STATUS_WORKING)
                .add_modifier(Modifier::BOLD),
        ),
        if query.is_empty() {
            Span::styled("输入命令或会话关键词...", Style::default().fg(TEXT_MUTED))
        } else {
            Span::styled(query, Style::default().fg(TEXT_MAIN))
        },
        Span::styled("▏", Style::default().fg(ACCENT_CYAN)),
    ]);
    frame.render_widget(
        Paragraph::new(input_line).style(Style::default().bg(Color::Rgb(24, 30, 48))),
        input_rect,
    );

    // Subtle divider
    if modal.height > 4 {
        let div_rect = Rect::new(modal.x + 1, modal.y + 2, modal.width.saturating_sub(2), 1);
        let div = "─".repeat(div_rect.width as usize);
        frame.render_widget(
            Paragraph::new(Span::styled(div, Style::default().fg(BORDER_DIM))),
            div_rect,
        );
    }

    // Filtered list
    let list_h = list_rect.height as usize;
    let inner_w = list_rect.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    for (rel_idx, entry) in entries.iter().skip(scroll).take(list_h).enumerate() {
        let abs_idx = scroll + rel_idx;
        let is_sel = abs_idx == selected;
        let row_bg = if is_sel { BG_SELECTED } else { Color::Rgb(16, 20, 32) };
        let cat_fg = match entry.category {
            "当前" => STATUS_WORKING,
            "会话" => ACCENT_VIOLET,
            _ => ACCENT_CYAN,
        };
        let hint_max = 22usize.min(inner_w / 3);
        let (hint_txt, hint_w) = truncate_display_width(&entry.hint, hint_max);
        let label_max = inner_w.saturating_sub(10 + hint_w);
        let (label_txt, label_w) = truncate_display_width(&entry.label, label_max);
        let pad = inner_w.saturating_sub(9 + label_w + hint_w);
        let prefix = if is_sel { " ▶ " } else { "   " };

        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().fg(ACCENT_CYAN).bg(row_bg)),
            Span::styled(
                format!("[{}] ", entry.category),
                Style::default().fg(cat_fg).bg(row_bg),
            ),
            Span::styled(
                label_txt,
                Style::default()
                    .fg(if is_sel { TEXT_MAIN } else { Color::Rgb(205, 212, 230) })
                    .bg(row_bg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(" ".repeat(pad.max(1)), Style::default().bg(row_bg)),
            Span::styled(hint_txt, Style::default().fg(TEXT_MUTED).bg(row_bg)),
        ]));
    }

    if entries.is_empty() {
        lines.push(Line::from(Span::styled(
            "   (未找到匹配的命令或会话)",
            Style::default().fg(TEXT_MUTED),
        )));
    }
    frame.render_widget(Paragraph::new(lines), list_rect);

    // Bottom hint line
    if modal.height > 5 {
        let foot = Rect::new(
            modal.x + 1,
            modal.y + modal.height - 2,
            modal.width.saturating_sub(2),
            1,
        );
        frame.render_widget(
            Paragraph::new(Span::styled(
                "  支持中文/英文子串与首字母模糊匹配 · 滚轮翻页 · 点击即执行",
                Style::default().fg(TEXT_MUTED),
            )),
            foot,
        );
    }
}

fn draw_scrollback_search(
    frame: &mut Frame,
    all_lines: &[ScrollbackLine],
    query: &str,
    selected: usize,
    scroll: usize,
    hover_copy: bool,
) {
    let (modal, input_rect, list_rect, copy_btn) = scrollback_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let matches = search_scrollback_lines(all_lines, query);
    let selected = selected.min(matches.len().saturating_sub(1));
    let count_badge = if query.trim().is_empty() {
        format!("共 {} 行", matches.len())
    } else {
        format!("{} / {} 命中", matches.len(), all_lines.len())
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(Color::Rgb(16, 20, 32)))
        .title(Span::styled(
            format!(" ⌕ 会话回滚搜索 ({count_badge} · Enter 跳转 · Esc 关闭) "),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    // Search input line
    let input_line = Line::from(vec![
        Span::styled(" ⌕ ", Style::default().fg(ACCENT_VIOLET).add_modifier(Modifier::BOLD)),
        if query.is_empty() {
            Span::styled("输入关键词搜索 2000 行终端输出...", Style::default().fg(TEXT_MUTED))
        } else {
            Span::styled(query, Style::default().fg(TEXT_MAIN).add_modifier(Modifier::BOLD))
        },
    ]);
    frame.render_widget(
        Paragraph::new(input_line).style(Style::default().bg(Color::Rgb(22, 27, 44))),
        input_rect,
    );

    // Cursor in search box
    if input_rect.width > 4 {
        let q_w = unicode_width::UnicodeWidthStr::width(query) as u16;
        let cx = (input_rect.x + 3 + q_w).min(input_rect.x + input_rect.width.saturating_sub(1));
        frame.set_cursor_position((cx, input_rect.y));
    }

    // Divider
    if modal.height > 4 {
        let div = Rect::new(modal.x + 1, modal.y + 2, modal.width.saturating_sub(2), 1);
        frame.render_widget(
            Paragraph::new("─".repeat(div.width as usize)).style(Style::default().fg(BORDER_DIM)),
            div,
        );
    }

    // Matched lines
    let list_h = list_rect.height as usize;
    let inner_w = list_rect.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    for (rel_idx, item) in matches.iter().skip(scroll).take(list_h).enumerate() {
        let abs_idx = scroll + rel_idx;
        let is_sel = abs_idx == selected;
        let row_bg = if is_sel { BG_SELECTED } else { Color::Rgb(16, 20, 32) };
        let prefix = if is_sel { " ▶ " } else { "   " };
        let ln_tag = format!("L{:>4} ", item.line_no);
        let text_max = inner_w.saturating_sub(10);
        let (preview, _) = truncate_display_width(&item.text, text_max);
        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().fg(ACCENT_CYAN).bg(row_bg)),
            Span::styled(ln_tag, Style::default().fg(ACCENT_VIOLET).bg(row_bg)),
            Span::styled(
                preview,
                Style::default()
                    .fg(if is_sel { TEXT_MAIN } else { Color::Rgb(205, 212, 230) })
                    .bg(row_bg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ]));
    }
    if matches.is_empty() {
        lines.push(Line::from(Span::styled(
            "   (未找到匹配的终端输出行)",
            Style::default().fg(TEXT_MUTED),
        )));
    }
    frame.render_widget(Paragraph::new(lines), list_rect);

    // Bottom hint + clickable Copy Match button
    if modal.height > 5 {
        let foot = Rect::new(
            modal.x + 1,
            modal.y + modal.height - 2,
            modal.width.saturating_sub(copy_btn.width + 3),
            1,
        );
        frame.render_widget(
            Paragraph::new(Span::styled(
                "  ↑/↓/滚轮 选择 · Enter/点击 定位回滚位置 · Alt+C 复制",
                Style::default().fg(TEXT_MUTED),
            )),
            foot,
        );
        let copy_bg = if matches.is_empty() {
            Color::Rgb(42, 46, 62)
        } else if hover_copy {
            STATUS_WORKING
        } else {
            BG_SELECTED
        };
        let copy_fg = if matches.is_empty() {
            TEXT_MUTED
        } else if hover_copy {
            Color::Rgb(12, 14, 22)
        } else {
            ACCENT_CYAN
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ⎘ 复制选中行 ] ",
                Style::default()
                    .fg(copy_fg)
                    .bg(copy_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            copy_btn,
        );
    }
}

fn draw_import_modal(
    frame: &mut Frame,
    candidates: &[ImportableConversation],
    query: &str,
    harness_filter: usize,
    selected: usize,
    scroll: usize,
    hover_target: Option<u8>,
) {
    let (modal, input_rect, tabs, list_rect, import_btn, cancel_btn) =
        import_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let hf = import_filter_harness(harness_filter);
    let matches = filter_importable_conversations(candidates, query, hf);
    let selected = selected.min(matches.len().saturating_sub(1));

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(STATUS_WORKING))
        .style(Style::default().bg(Color::Rgb(16, 20, 32)))
        .title(Span::styled(
            format!(
                " ↓ 导入指定对话 ({} 条可导入 · Tab 切来源 · Enter 导入 · Esc 关闭) ",
                matches.len()
            ),
            Style::default()
                .fg(STATUS_WORKING)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    // Search / direct path or session ID input
    let input_line = Line::from(vec![
        Span::styled(
            " ❯ ",
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        if query.is_empty() {
            Span::styled(
                "搜索标题/目录/ID，或直接粘贴 .jsonl 路径 / 会话 UUID 回车导入...",
                Style::default().fg(TEXT_MUTED),
            )
        } else {
            Span::styled(
                query,
                Style::default().fg(TEXT_MAIN).add_modifier(Modifier::BOLD),
            )
        },
    ]);
    frame.render_widget(
        Paragraph::new(input_line).style(Style::default().bg(Color::Rgb(22, 27, 44))),
        input_rect,
    );
    if input_rect.width > 4 {
        let q_w = unicode_width::UnicodeWidthStr::width(query) as u16;
        let cx = (input_rect.x + 3 + q_w).min(input_rect.x + input_rect.width.saturating_sub(1));
        frame.set_cursor_position((cx, input_rect.y));
    }

    // Harness filter pills
    for (i, label) in IMPORT_FILTER_LABELS.iter().enumerate() {
        if tabs[i].width == 0 {
            continue;
        }
        let active = i == harness_filter;
        let hovered = hover_target == Some(i as u8);
        let (fg, bg) = if active {
            (Color::Rgb(12, 14, 22), STATUS_WORKING)
        } else if hovered {
            (TEXT_MAIN, BG_SELECTED)
        } else {
            (TEXT_MUTED, Color::Rgb(24, 29, 44))
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!(" [{label}] "),
                Style::default()
                    .fg(fg)
                    .bg(bg)
                    .add_modifier(if active { Modifier::BOLD } else { Modifier::empty() }),
            ))),
            tabs[i],
        );
    }

    // Divider
    if modal.height > 5 {
        let div = Rect::new(modal.x + 1, modal.y + 3, modal.width.saturating_sub(2), 1);
        frame.render_widget(
            Paragraph::new(Span::styled(
                "─".repeat(div.width as usize),
                Style::default().fg(BORDER_DIM),
            )),
            div,
        );
    }

    // Candidate list
    let list_h = list_rect.height as usize;
    let inner_w = list_rect.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    for (rel_idx, conv) in matches.iter().skip(scroll).take(list_h).enumerate() {
        let abs_idx = scroll + rel_idx;
        let is_sel = abs_idx == selected;
        let row_bg = if is_sel { BG_SELECTED } else { Color::Rgb(16, 20, 32) };
        let prefix = if is_sel { " ▶ " } else { "   " };
        let tag = short_harness_tag(&conv.harness);
        let rel_t = format_relative_time(conv.updated_at);
        let short_dir = format_short_path(&conv.cwd);
        let right_meta = format!(" {} · {}", short_dir, rel_t);
        let right_max = (inner_w / 3).max(14);
        let (right_txt, right_w) = truncate_display_width(&right_meta, right_max);
        let title_max = inner_w.saturating_sub(9 + right_w);
        let (title_txt, title_w) = truncate_display_width(&conv.title, title_max);
        let pad = inner_w.saturating_sub(9 + title_w + right_w);

        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().fg(STATUS_WORKING).bg(row_bg)),
            Span::styled(
                format!("[{tag}] "),
                Style::default()
                    .fg(ACCENT_VIOLET)
                    .bg(row_bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                title_txt,
                Style::default()
                    .fg(if is_sel {
                        TEXT_MAIN
                    } else {
                        Color::Rgb(208, 215, 232)
                    })
                    .bg(row_bg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(" ".repeat(pad.max(1)), Style::default().bg(row_bg)),
            Span::styled(right_txt, Style::default().fg(TEXT_MUTED).bg(row_bg)),
        ]));
    }

    if matches.is_empty() {
        let msg = if query.trim().is_empty() {
            "   (未扫描到本机 Pi/Codex/Claude 对话；可直接粘贴 .jsonl 路径或会话 ID 回车导入)"
        } else {
            "   (无匹配扫描项 — 按 Enter 将直接把输入内容作为路径/会话 ID 导入)"
        };
        lines.push(Line::from(Span::styled(msg, Style::default().fg(TEXT_MUTED))));
    }
    frame.render_widget(Paragraph::new(lines), list_rect);

    // Bottom hint + Import / Cancel buttons
    if modal.height > 6 {
        let foot_w = modal
            .width
            .saturating_sub(import_btn.width + cancel_btn.width + 4);
        let foot = Rect::new(modal.x + 1, modal.y + modal.height - 2, foot_w, 1);
        frame.render_widget(
            Paragraph::new(Span::styled(
                "  ↑/↓/滚轮 选择 · 点击直接导入 · 删除外部导入仅移出侧栏不删原文件",
                Style::default().fg(TEXT_MUTED),
            )),
            foot,
        );

        let can_import = !matches.is_empty() || !query.trim().is_empty();
        let imp_hover = hover_target == Some(10);
        let (imp_fg, imp_bg) = if !can_import {
            (TEXT_MUTED, Color::Rgb(42, 46, 62))
        } else if imp_hover {
            (Color::Rgb(12, 14, 22), ACCENT_CYAN)
        } else {
            (Color::Rgb(12, 14, 22), STATUS_WORKING)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ↵ 导入选中 ] ",
                Style::default()
                    .fg(imp_fg)
                    .bg(imp_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            import_btn,
        );

        let can_hover = hover_target == Some(11);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ✕ 取消 ] ",
                Style::default()
                    .fg(if can_hover { TEXT_MAIN } else { TEXT_MUTED })
                    .bg(if can_hover {
                        Color::Rgb(60, 68, 92)
                    } else {
                        Color::Rgb(28, 33, 50)
                    }),
            ))),
            cancel_btn,
        );
    }
}

fn truncate_display_width(s: &str, max_w: usize) -> (String, usize) {
    use unicode_width::UnicodeWidthChar;
    let total_w: usize = s.chars().map(|c| c.width().unwrap_or(0)).sum();
    if total_w <= max_w {
        return (s.to_string(), total_w);
    }
    let mut out = String::new();
    let mut w = 0usize;
    let limit = max_w.saturating_sub(1);
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if w + cw > limit {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    (out, w + 1)
}

fn vt_cell_style(cell: &vt100::Cell) -> Style {
    let mut style = Style::default()
        .fg(vt_color(cell.fgcolor()))
        .bg(vt_color(cell.bgcolor()));
    let mut mods = Modifier::empty();
    if cell.bold() {
        mods |= Modifier::BOLD;
    }
    if cell.italic() {
        mods |= Modifier::ITALIC;
    }
    if cell.underline() {
        mods |= Modifier::UNDERLINED;
    }
    if cell.inverse() {
        mods |= Modifier::REVERSED;
    }
    style = style.add_modifier(mods);
    style
}

fn vt_color(c: vt100::Color) -> Color {
    match c {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn short_harness_tag(name: &str) -> &str {
    match name {
        "pi" => "pi",
        "codex" => "cdx",
        "claude" => "cld",
        "opencode" => "oc",
        other => &other[..other.len().min(3)],
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(v[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionMeta;
    use std::path::PathBuf;

    fn mock_session(name: &str, title: &str, harness: &str) -> SessionItem {
        SessionItem {
            meta: SessionMeta {
                name: name.to_string(),
                title: title.to_string(),
                harness: harness.to_string(),
                created_at: 100,
                last_active_at: 100,
                pinned: false,
                custom_path: None,
                external_session_id: None,
            },
            path: PathBuf::from(format!("/tmp/{name}")),
            runtime: None,
            cached_status: SessionStatus::Idle,
            has_unread: false,
        }
    }

    #[test]
    fn palette_filters_chinese_and_fuzzy_queries() {
        let sessions = vec![
            mock_session("gateway-timeout", "排查网关超时", "pi"),
            mock_session("rust-pty-fix", "修复PTY防闪烁", "codex"),
        ];
        // Active session exposes session-scoped actions
        let all = filter_palette_entries(&sessions, Some(0), "");
        assert!(all.iter().any(|e| e.action == PaletteAction::CopyOutput));
        assert!(all.iter().any(|e| e.action == PaletteAction::JumpSession(1)));

        // Draft mode hides session-scoped actions
        let draft_only = filter_palette_entries(&sessions, None, "");
        assert!(!draft_only.iter().any(|e| e.action == PaletteAction::CopyOutput));

        // Chinese substring match finds session directly
        let cn = filter_palette_entries(&sessions, Some(0), "网关");
        assert_eq!(cn.len(), 1);
        assert_eq!(cn[0].action, PaletteAction::JumpSession(0));

        // Fuzzy subsequence match finds Restart action ("rst" -> "Restart")
        let fz = filter_palette_entries(&sessions, Some(0), "rst");
        assert!(fz.iter().any(|e| e.action == PaletteAction::RestartActive));
    }

    #[test]
    fn fuzzy_score_ranks_prefix_over_substring_over_subsequence() {
        let s_prefix = fuzzy_score("Restart Session", "res").unwrap();
        let s_sub = fuzzy_score("Open Restart", "res").unwrap();
        let s_fuzzy = fuzzy_score("Rust Engine Start", "res").unwrap();
        assert!(s_prefix > s_sub);
        assert!(s_sub > s_fuzzy);
        assert_eq!(fuzzy_score("hello", "xyz"), None);
    }

    #[test]
    fn subshell_modal_rects_fits_inside_main_pane() {
        let pane = Rect::new(28, 0, 100, 40);
        let (modal, close_btn, inner) = subshell_modal_rects(pane);
        assert!(modal.x >= pane.x && modal.x + modal.width <= pane.x + pane.width);
        assert!(modal.y >= pane.y && modal.y + modal.height <= pane.y + pane.height);
        assert!(inner.width >= 20 && inner.height >= 5);
        assert!(close_btn.x >= modal.x && close_btn.x + close_btn.width <= modal.x + modal.width);
    }
}
