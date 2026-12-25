use crate::config::{format_short_path, normalize_theme_id, NamingMode, QcinConfig};
use crate::input::DraftInput;
use crate::media::{format_bytes_short, MediaCandidate};
use crate::session::{
    filter_importable_conversations, format_relative_time, search_scrollback_lines,
    ImportableConversation, PreviewTurn, ScrollbackLine, SessionItem, SessionRuntime,
    SessionStatus,
};
use crate::swarm::{filter_swarm_entries, SwarmEntry, SWARM_FILTER_LABELS};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;
use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub bg_panel: Color,
    pub bg_header: Color,
    pub bg_selected: Color,
    pub border_dim: Color,
    pub border_active: Color,
    pub accent_cyan: Color,
    pub accent_violet: Color,
    pub accent_pink: Color,
    pub status_working: Color,
    pub status_blocked: Color,
    pub status_idle: Color,
    pub status_dormant: Color,
    pub text_main: Color,
    pub text_muted: Color,
}

impl ThemePalette {
    pub const fn vivid() -> Self {
        Self {
            bg_panel: Color::Rgb(16, 18, 26),
            bg_header: Color::Rgb(22, 26, 40),
            bg_selected: Color::Rgb(34, 42, 66),
            border_dim: Color::Rgb(60, 68, 92),
            border_active: Color::Rgb(56, 217, 255),
            accent_cyan: Color::Rgb(56, 217, 255),
            accent_violet: Color::Rgb(186, 130, 255),
            accent_pink: Color::Rgb(255, 105, 180),
            status_working: Color::Rgb(74, 242, 161),
            status_blocked: Color::Rgb(255, 200, 64),
            status_idle: Color::Rgb(90, 190, 255),
            status_dormant: Color::Rgb(115, 125, 148),
            text_main: Color::Rgb(236, 240, 250),
            text_muted: Color::Rgb(135, 145, 170),
        }
    }

    pub const fn tokyo() -> Self {
        Self {
            bg_panel: Color::Rgb(26, 27, 38),
            bg_header: Color::Rgb(36, 40, 59),
            bg_selected: Color::Rgb(47, 53, 73),
            border_dim: Color::Rgb(65, 72, 104),
            border_active: Color::Rgb(122, 162, 247),
            accent_cyan: Color::Rgb(125, 207, 255),
            accent_violet: Color::Rgb(187, 154, 247),
            accent_pink: Color::Rgb(247, 118, 142),
            status_working: Color::Rgb(158, 206, 106),
            status_blocked: Color::Rgb(224, 175, 104),
            status_idle: Color::Rgb(122, 162, 247),
            status_dormant: Color::Rgb(86, 95, 137),
            text_main: Color::Rgb(192, 202, 245),
            text_muted: Color::Rgb(120, 129, 168),
        }
    }

    pub const fn catppuccin() -> Self {
        Self {
            bg_panel: Color::Rgb(30, 30, 46),
            bg_header: Color::Rgb(24, 24, 37),
            bg_selected: Color::Rgb(49, 50, 68),
            border_dim: Color::Rgb(88, 91, 112),
            border_active: Color::Rgb(137, 220, 235),
            accent_cyan: Color::Rgb(137, 220, 235),
            accent_violet: Color::Rgb(203, 166, 247),
            accent_pink: Color::Rgb(243, 139, 168),
            status_working: Color::Rgb(166, 227, 161),
            status_blocked: Color::Rgb(249, 226, 175),
            status_idle: Color::Rgb(137, 180, 250),
            status_dormant: Color::Rgb(127, 132, 156),
            text_main: Color::Rgb(205, 214, 244),
            text_muted: Color::Rgb(147, 153, 178),
        }
    }

    pub const fn gruvbox() -> Self {
        Self {
            bg_panel: Color::Rgb(40, 40, 40),
            bg_header: Color::Rgb(29, 32, 33),
            bg_selected: Color::Rgb(60, 56, 54),
            border_dim: Color::Rgb(102, 92, 84),
            border_active: Color::Rgb(131, 165, 152),
            accent_cyan: Color::Rgb(131, 165, 152),
            accent_violet: Color::Rgb(211, 134, 155),
            accent_pink: Color::Rgb(251, 73, 52),
            status_working: Color::Rgb(184, 187, 38),
            status_blocked: Color::Rgb(250, 189, 47),
            status_idle: Color::Rgb(142, 192, 124),
            status_dormant: Color::Rgb(146, 131, 116),
            text_main: Color::Rgb(235, 219, 178),
            text_muted: Color::Rgb(168, 153, 132),
        }
    }

    pub const fn solarized() -> Self {
        Self {
            bg_panel: Color::Rgb(253, 246, 227),
            bg_header: Color::Rgb(238, 232, 213),
            bg_selected: Color::Rgb(217, 210, 190),
            border_dim: Color::Rgb(147, 161, 161),
            border_active: Color::Rgb(42, 161, 152),
            accent_cyan: Color::Rgb(42, 161, 152),
            accent_violet: Color::Rgb(108, 113, 196),
            accent_pink: Color::Rgb(220, 50, 47),
            status_working: Color::Rgb(133, 153, 0),
            status_blocked: Color::Rgb(181, 137, 0),
            status_idle: Color::Rgb(38, 139, 210),
            status_dormant: Color::Rgb(131, 148, 150),
            text_main: Color::Rgb(7, 54, 66),
            text_muted: Color::Rgb(88, 110, 117),
        }
    }
}

pub fn theme_palette(name: &str) -> ThemePalette {
    match normalize_theme_id(name) {
        "tokyo" => ThemePalette::tokyo(),
        "catppuccin" => ThemePalette::catppuccin(),
        "gruvbox" => ThemePalette::gruvbox(),
        "solarized" => ThemePalette::solarized(),
        _ => ThemePalette::vivid(),
    }
}

pub fn theme_display_name(name: &str) -> &'static str {
    match normalize_theme_id(name) {
        "tokyo" => "tokyo (Tokyo Night 东京夜)",
        "catppuccin" => "catppuccin (Catppuccin Mocha 摩卡)",
        "gruvbox" => "gruvbox (Gruvbox Dark 复古暖暗)",
        "solarized" => "solarized (Solarized Light 日光浅色)",
        _ => "vivid (Vivid Dark 默认高对比)",
    }
}

thread_local! {
    static ACTIVE_THEME: Cell<ThemePalette> = const { Cell::new(ThemePalette::vivid()) };
}

#[inline]
fn pal() -> ThemePalette {
    ACTIVE_THEME.with(|c| c.get())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPane {
    Sidebar,
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionFilter {
    #[default]
    All,
    Active,
    Pinned,
}

impl SessionFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Active,
            Self::Active => Self::Pinned,
            Self::Pinned => Self::All,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Active,
            2 => Self::Pinned,
            _ => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Active => "活跃",
            Self::Pinned => "置顶",
        }
    }

    pub fn matches(self, item: &SessionItem) -> bool {
        match self {
            Self::All => true,
            Self::Active => {
                matches!(
                    item.cached_status,
                    SessionStatus::Working | SessionStatus::Blocked | SessionStatus::Idle
                ) || item.has_unread
            }
            Self::Pinned => item.meta.pinned,
        }
    }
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
    OpenSwarm,
    JumpNextUrgent,
    OpenMediaPreview,
    ToggleSubshell,
    CycleHarness,
    CycleTheme,
    CycleSessionFilter,
    ReloadConfig,
    CopyPath,
    CopyOutput,
    SearchScrollback,
    RestartActive,
    SleepActive,
    SleepAllIdle,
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
    SwarmMonitor {
        /// 0 = 全部, 1 = 运行中, 2 = 待确认, 3 = 外部发现
        filter: usize,
        selected: usize,
        scroll: usize,
        /// Some(0..=3) = filter pill, Some(10) = takeover btn, Some(11) = refresh btn, Some(12) = close btn
        hover_target: Option<u8>,
    },
    MediaPreview {
        selected: usize,
        scroll: usize,
        /// Some(10) = screenshot btn, Some(11) = refresh btn, Some(12) = close btn
        hover_target: Option<u8>,
        kitty_supported: bool,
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
            label: "打开多 Agent Swarm 并发控制面 (Swarm)".to_string(),
            hint: "Alt+W".to_string(),
            category: "操作",
            action: PaletteAction::OpenSwarm,
        },
        PaletteEntry {
            label: "跳到下一个待确认 / 未读 Agent (Urgent)".to_string(),
            hint: "Alt+U".to_string(),
            category: "操作",
            action: PaletteAction::JumpNextUrgent,
        },
        PaletteEntry {
            label: "终端内联图片预览 (Kitty Graphics)".to_string(),
            hint: "Alt+V".to_string(),
            category: "操作",
            action: PaletteAction::OpenMediaPreview,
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
            label: "切换配色主题 (Cycle Color Theme)".to_string(),
            hint: "Theme".to_string(),
            category: "操作",
            action: PaletteAction::CycleTheme,
        },
        PaletteEntry {
            label: "切换会话筛选分组 (全部/活跃/置顶)".to_string(),
            hint: "Alt+G".to_string(),
            category: "操作",
            action: PaletteAction::CycleSessionFilter,
        },
        PaletteEntry {
            label: "热重载配置文件 (Reload Config)".to_string(),
            hint: "TOML".to_string(),
            category: "操作",
            action: PaletteAction::ReloadConfig,
        },
        PaletteEntry {
            label: "一键休眠全部空闲会话 (Sleep Idle)".to_string(),
            hint: "RAM".to_string(),
            category: "操作",
            action: PaletteAction::SleepAllIdle,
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
            if item.runtime.is_some() {
                all.push(PaletteEntry {
                    label: "休眠当前会话释放内存 (Sleep)".to_string(),
                    hint: "Alt+Z".to_string(),
                    category: "当前",
                    action: PaletteAction::SleepActive,
                });
            }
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

pub const CONTEXT_MENU_COUNT: usize = 8;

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
        "休眠释放内存 (Sleep · Z)",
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
    let modal = centered_rect(76, 82, frame);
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

pub fn settings_modal_rects(frame: Rect) -> (Rect, [Rect; 7], Rect, Rect) {
    let modal = centered_rect(78, 72, frame);
    let inner_x = modal.x + 1;
    let inner_w = modal.width.saturating_sub(2);
    let mut fields = [Rect::default(); 7];
    let step: u16 = if modal.height >= 19 { 2 } else { 1 };
    for (i, slot) in fields.iter_mut().enumerate() {
        let fy = modal.y + 2 + (i as u16) * step;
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
    pub theme: String,
    /// Some(0..=6) = field row hover, Some(10) = save btn, Some(11) = cancel btn
    pub hover_target: Option<u8>,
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
            theme: normalize_theme_id(&cfg.theme).to_string(),
            hover_target: None,
        }
    }

    pub fn field_count() -> usize {
        7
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
    pub session_filter: SessionFilter,
    pub sidebar_filter_hover: Option<u8>,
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
    pub header_sleep_hovered: bool,
    pub header_urgent_hovered: bool,
    pub dormant_wake_hovered: bool,
    pub active_git_branch: Option<&'a str>,
    pub subshell: Option<SubshellRender<'a>>,
    pub pty_selection: Option<PtySelection>,
    pub scrollback_lines: &'a [ScrollbackLine],
    pub import_candidates: &'a [ImportableConversation],
    pub swarm_entries: &'a [SwarmEntry],
    pub media_candidates: &'a [MediaCandidate],
    pub dormant_preview: &'a [PreviewTurn],
    pub naming_in_progress: Option<u128>,
    pub status_toast: Option<&'a str>,
    pub modal: &'a ModalState,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LayoutAreas {
    pub sidebar: Rect,
    pub sidebar_border_x: u16,
    pub sidebar_new_btn: Rect,
    pub sidebar_filter_btns: [Rect; 3],
    pub sidebar_list_area: Rect,
    pub sidebar_import_btn: Rect,
    pub sidebar_settings_btn: Rect,
    pub sidebar_help_btn: Rect,
    pub main_pane: Rect,
    pub header_toggle_btn: Rect,
    pub header_urgent_btn: Rect,
    pub header_sleep_btn: Rect,
    pub header_shell_btn: Rect,
    pub draft_harness_btn: Rect,
    pub draft_hist_prev_btn: Rect,
    pub draft_hist_next_btn: Rect,
    pub draft_submit_btn: Rect,
    pub pty_area: Rect,
    /// Clickable wake button inside the dormant session preview card.
    pub dormant_wake_btn: Rect,
    /// When the active PTY hides the hardware cursor (`ESC[?25l`, used by Pi/Codex/Claude/OpenCode
    /// which draw a software cursor), `main.rs` moves the hidden hardware cursor here right after
    /// `terminal.draw()` so OS IME pre-edit & candidate popups anchor at the right-pane input box
    /// instead of top-left `(0, 0)`.
    pub ime_anchor: Option<(u16, u16)>,
    /// Inner viewport rect for Kitty Graphics inline PNG preview when `ModalState::MediaPreview` is open.
    pub kitty_preview_rect: Option<Rect>,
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
        sidebar_filter_btns,
        sidebar_list_area,
        sidebar_import_btn,
        sidebar_settings_btn,
        sidebar_help_btn,
    ) = if sidebar.width > 2 && sidebar.height > 7 {
        let inner = Rect::new(
            sidebar.x + 1,
            sidebar.y + 1,
            sidebar.width - 2,
            sidebar.height - 2,
        );
        let new_btn = Rect::new(inner.x, inner.y, inner.width, 1);
        let filter_y = inner.y + 1;
        let third = (inner.width / 3).max(1);
        let f0 = Rect::new(inner.x, filter_y, third.min(inner.width), 1);
        let f1 = Rect::new(
            inner.x + f0.width,
            filter_y,
            third.min(inner.width.saturating_sub(f0.width)),
            1,
        );
        let f2 = Rect::new(
            inner.x + f0.width + f1.width,
            filter_y,
            inner.width.saturating_sub(f0.width + f1.width),
            1,
        );
        let search_h: u16 = if search_active { 1 } else { 0 };
        let footer_h: u16 = 2;
        let list_y = inner.y + 2 + search_h;
        let list_h = inner.height.saturating_sub(2 + search_h + footer_h);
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
        (new_btn, [f0, f1, f2], list_area, import_btn, settings_btn, help_btn)
    } else {
        (
            Rect::default(),
            [Rect::default(); 3],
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

    let header_sleep_btn = if main_pane.width >= 48 && main_pane.height >= 1 {
        Rect::new(header_shell_btn.x.saturating_sub(11), main_pane.y, 11, 1)
    } else {
        Rect::default()
    };

    let header_urgent_btn = if main_pane.width >= 64 && main_pane.height >= 1 {
        Rect::new(header_sleep_btn.x.saturating_sub(15), main_pane.y, 15, 1)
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
        sidebar_filter_btns,
        sidebar_list_area,
        sidebar_import_btn,
        sidebar_settings_btn,
        sidebar_help_btn,
        main_pane,
        header_toggle_btn,
        header_urgent_btn,
        header_sleep_btn,
        header_shell_btn,
        draft_harness_btn,
        draft_hist_prev_btn,
        draft_hist_next_btn,
        draft_submit_btn,
        pty_area,
        ime_anchor: None,
        kitty_preview_rect: None,
        dormant_wake_btn: Rect::default(),
    }
}

pub fn dormant_card_rect(pty_area: Rect) -> Rect {
    if pty_area.width < 20 || pty_area.height < 6 {
        return Rect::default();
    }
    let card_w = (pty_area.width * 88 / 100)
        .clamp(24.min(pty_area.width), 88.min(pty_area.width.saturating_sub(2)).max(24.min(pty_area.width)));
    let card_h = (pty_area.height * 82 / 100)
        .clamp(8.min(pty_area.height), 22.min(pty_area.height.saturating_sub(2)).max(8.min(pty_area.height)));
    let cx = pty_area.x + pty_area.width.saturating_sub(card_w) / 2;
    let cy = pty_area.y + pty_area.height.saturating_sub(card_h) / 2;
    Rect::new(cx, cy, card_w, card_h)
}

pub fn dormant_wake_btn_rect(pty_area: Rect) -> Rect {
    let card = dormant_card_rect(pty_area);
    if card.width < 12 || card.height < 6 {
        return Rect::default();
    }
    let btn_w = 24.min(card.width.saturating_sub(4));
    let btn_x = card.x + card.width.saturating_sub(btn_w) / 2;
    let btn_y = card.y + card.height.saturating_sub(3);
    Rect::new(btn_x, btn_y, btn_w, 1)
}

pub fn swarm_modal_rects(frame: Rect) -> (Rect, [Rect; 4], Rect, Rect, Rect, Rect) {
    let modal = centered_rect(84, 78, frame);
    let inner_x = modal.x.saturating_add(1);
    let inner_w = modal.width.saturating_sub(2);
    let filter_y = modal.y.saturating_add(1).min(modal.y + modal.height.saturating_sub(1));
    let mut pills = [Rect::default(); 4];
    let mut px = inner_x.saturating_add(1);
    let widths: [u16; 4] = [8, 10, 10, 12];
    for i in 0..4 {
        let avail = (inner_x + inner_w).saturating_sub(px);
        let w = widths[i].min(avail);
        pills[i] = Rect::new(px, filter_y, w, if w > 0 { 1 } else { 0 });
        px = px.saturating_add(w + 1);
    }
    let list_y = modal.y.saturating_add(3);
    let list_h = modal.height.saturating_sub(6);
    let list_rect = Rect::new(inner_x, list_y, inner_w, list_h);
    let btn_y = modal.y + modal.height.saturating_sub(2);
    let takeover_btn = Rect::new(inner_x.saturating_add(1), btn_y, 16.min(inner_w), 1);
    let refresh_x = takeover_btn.x.saturating_add(takeover_btn.width + 2);
    let refresh_btn = Rect::new(
        refresh_x,
        btn_y,
        12.min((inner_x + inner_w).saturating_sub(refresh_x)),
        1,
    );
    let close_w = 12.min(inner_w);
    let close_btn = Rect::new(
        (inner_x + inner_w).saturating_sub(close_w + 1),
        btn_y,
        close_w,
        1,
    );
    (modal, pills, list_rect, takeover_btn, refresh_btn, close_btn)
}

pub fn media_modal_rects(frame: Rect) -> (Rect, Rect, Rect, Rect, Rect, Rect) {
    let modal = centered_rect(88, 84, frame);
    let inner_x = modal.x.saturating_add(1);
    let inner_y = modal.y.saturating_add(1);
    let inner_w = modal.width.saturating_sub(2);
    let inner_h = modal.height.saturating_sub(4);
    let left_w = (inner_w / 3).clamp(18.min(inner_w), 34.min(inner_w));
    let list_rect = Rect::new(inner_x, inner_y, left_w, inner_h);
    let right_x = inner_x.saturating_add(left_w + 1);
    let right_w = inner_w.saturating_sub(left_w + 1);
    // Reserve 2 header lines above the Kitty Graphics image viewport for metadata
    let img_y = inner_y.saturating_add(2);
    let img_h = inner_h.saturating_sub(2);
    let preview_rect = Rect::new(right_x, img_y, right_w, img_h);
    let btn_y = modal.y + modal.height.saturating_sub(2);
    let shot_btn = Rect::new(inner_x.saturating_add(1), btn_y, 16.min(inner_w), 1);
    let refresh_x = shot_btn.x.saturating_add(shot_btn.width + 2);
    let refresh_btn = Rect::new(
        refresh_x,
        btn_y,
        12.min((inner_x + inner_w).saturating_sub(refresh_x)),
        1,
    );
    let close_w = 12.min(inner_w);
    let close_btn = Rect::new(
        (inner_x + inner_w).saturating_sub(close_w + 1),
        btn_y,
        close_w,
        1,
    );
    (modal, list_rect, preview_rect, shot_btn, refresh_btn, close_btn)
}

/// Locate the best terminal coordinate `(x, y)` to anchor the hidden hardware cursor for OS IME
/// composition when a Coding Agent CLI hides the real cursor (`ESC[?25l`) and draws a software cursor.
pub fn locate_hidden_ime_cursor(screen: &vt100::Screen, area: Rect) -> Option<(u16, u16)> {
    if area.width == 0 || area.height == 0 {
        return None;
    }
    let (srows, scols) = screen.size();
    let max_rows = area.height.min(srows);
    let max_cols = area.width.min(scols);
    if max_rows == 0 || max_cols == 0 {
        return None;
    }

    // 1. Scan bottom-up for a 1–2 cell inverse-video software cursor (skipping full-width inverted bars)
    for r in (0..max_rows).rev() {
        let mut inv_count = 0u16;
        let mut first_inv_col: Option<u16> = None;
        for c in 0..max_cols {
            if let Some(cell) = screen.cell(r, c) {
                if cell.inverse() {
                    inv_count += 1;
                    if first_inv_col.is_none() {
                        first_inv_col = Some(c);
                    }
                    if inv_count > 2 {
                        break;
                    }
                }
            }
        }
        if inv_count > 0 && inv_count <= 2 {
            if let Some(c) = first_inv_col {
                return Some((area.x + c, area.y + r));
            }
        }
    }

    // 2. Fallback: non-zero VT100 cursor position inside the pane
    let (cr, cc) = screen.cursor_position();
    if (cr != 0 || cc != 0) && cr < max_rows && cc < max_cols {
        return Some((area.x + cc, area.y + cr));
    }

    // 3. Fallback: bottom-most prompt line (`❯`, `›`, `> `)
    let scan_top = max_rows.saturating_sub(10);
    for r in (scan_top..max_rows).rev() {
        let mut row_text = String::new();
        for c in 0..max_cols {
            if let Some(cell) = screen.cell(r, c) {
                if !cell.is_wide_continuation() {
                    let s = cell.contents();
                    if s.is_empty() {
                        row_text.push(' ');
                    } else {
                        row_text.push_str(&s);
                    }
                }
            }
        }
        let trimmed = row_text.trim_end();
        let lead = trimmed.trim_start();
        if lead.starts_with('❯') || lead.starts_with('›') || lead.starts_with("> ") || lead == ">" {
            let col = unicode_width::UnicodeWidthStr::width(trimmed)
                .min(max_cols.saturating_sub(1) as usize) as u16;
            return Some((area.x + col, area.y + r));
        }
    }

    // 4. Final fallback: inside the bottom-left of the right pane (never top-left sidebar)
    Some((
        area.x + 2.min(max_cols.saturating_sub(1)),
        area.y + max_rows.saturating_sub(3),
    ))
}

pub fn draw(frame: &mut Frame, state: &RenderState) -> LayoutAreas {
    let preview_theme = match state.modal {
        ModalState::Settings(sm) => sm.theme.as_str(),
        _ => state.config.theme.as_str(),
    };
    ACTIVE_THEME.with(|c| c.set(theme_palette(preview_theme)));

    let mut areas = compute_layout(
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
        ActiveView::Session(idx) => {
            if state
                .sessions
                .get(idx)
                .map(|s| s.runtime.is_none())
                .unwrap_or(false)
            {
                areas.dormant_wake_btn = dormant_wake_btn_rect(areas.pty_area);
            }
            areas.ime_anchor = draw_session(frame, areas, idx, state);
        }
    }

    if let Some(ref sub) = state.subshell {
        if let Some(anchor) = draw_subshell_overlay(
            frame,
            areas.main_pane,
            sub,
            matches!(state.modal, ModalState::None),
        ) {
            areas.ime_anchor = Some(anchor);
        }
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
        ModalState::SwarmMonitor {
            filter,
            selected,
            scroll,
            hover_target,
        } => {
            draw_swarm_modal(
                frame,
                state.swarm_entries,
                *filter,
                *selected,
                *scroll,
                *hover_target,
            );
        }
        ModalState::MediaPreview {
            selected,
            scroll,
            hover_target,
            kitty_supported,
        } => {
            areas.kitty_preview_rect = draw_media_modal(
                frame,
                state.media_candidates,
                *selected,
                *scroll,
                *hover_target,
                *kitty_supported,
            );
        }
    }

    areas
}

fn draw_sidebar(frame: &mut Frame, areas: LayoutAreas, state: &RenderState) {
    let area = areas.sidebar;
    let border_color = if state.focus == FocusPane::Sidebar {
        pal().border_active
    } else {
        pal().border_dim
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
                .bg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {ws_name} "), Style::default().fg(pal().text_muted)),
    ];
    if working_cnt > 0 {
        title_spans.push(Span::styled(
            format!("●{working_cnt} "),
            Style::default()
                .fg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if blocked_cnt > 0 {
        title_spans.push(Span::styled(
            format!("◐{blocked_cnt} "),
            Style::default()
                .fg(pal().status_blocked)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(pal().bg_panel))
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
            .fg(pal().accent_cyan)
            .bg(pal().bg_selected)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(pal().accent_violet)
            .add_modifier(Modifier::BOLD)
    };
    let new_line = Line::from(vec![
        Span::styled(" + New Session", new_style),
        Span::styled("   Alt+N", Style::default().fg(pal().text_muted)),
    ]);
    frame.render_widget(
        Paragraph::new(new_line).style(new_style),
        areas.sidebar_new_btn,
    );

    // Filter pill bar: 全部 / 活跃 / 置顶 (keyboard Alt+G + mouse click/hover)
    let active_cnt = state
        .sessions
        .iter()
        .filter(|s| SessionFilter::Active.matches(s))
        .count();
    let pinned_cnt = state.sessions.iter().filter(|s| s.meta.pinned).count();
    let filter_pills = [
        (SessionFilter::All, format!(" 全部{}", state.sessions.len())),
        (SessionFilter::Active, format!(" 活跃{active_cnt}")),
        (SessionFilter::Pinned, format!(" 置顶{pinned_cnt}")),
    ];
    for (i, (flt, text)) in filter_pills.iter().enumerate() {
        let r = areas.sidebar_filter_btns[i];
        if r.width == 0 || r.height == 0 {
            continue;
        }
        let is_active = state.session_filter == *flt;
        let is_hover = state.sidebar_filter_hover == Some(i as u8);
        let style = if is_active {
            Style::default()
                .fg(pal().accent_cyan)
                .bg(pal().bg_selected)
                .add_modifier(Modifier::BOLD)
        } else if is_hover {
            Style::default()
                .fg(pal().accent_violet)
                .bg(pal().bg_header)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().text_muted).bg(pal().bg_panel)
        };
        frame.render_widget(Paragraph::new(Line::from(Span::styled(text.as_str(), style))).style(style), r);
    }

    // Optional live search bar
    if state.search_active {
        let search_area = Rect::new(inner.x, inner.y + 2, inner.width, 1);
        let search_line = Line::from(vec![
            Span::styled(" / ", Style::default().fg(pal().accent_cyan).add_modifier(Modifier::BOLD)),
            Span::styled(state.search_query, Style::default().fg(pal().text_main)),
            Span::styled("▏", Style::default().fg(pal().accent_cyan)),
        ]);
        frame.render_widget(
            Paragraph::new(search_line).style(Style::default().bg(Color::Rgb(26, 32, 50))),
            search_area,
        );
        if matches!(state.modal, ModalState::None) && state.subshell.is_none() {
            let q_w = unicode_width::UnicodeWidthStr::width(state.search_query) as u16;
            let cx = (search_area.x + 3 + q_w).min(search_area.x + search_area.width.saturating_sub(1));
            frame.set_cursor_position((cx, search_area.y));
        }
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
            ("★", pal().status_blocked)
        } else {
            match item.cached_status {
                SessionStatus::Working => ("●", pal().status_working),
                SessionStatus::Blocked => ("◐", pal().status_blocked),
                SessionStatus::Idle => ("○", pal().status_idle),
                SessionStatus::Dormant => ("·", pal().status_dormant),
                SessionStatus::Exited => ("×", pal().accent_pink),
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

        let row_bg = if selected { pal().bg_selected } else { pal().bg_panel };
        let name_fg = if selected {
            pal().text_main
        } else if item.has_unread {
            pal().status_blocked
        } else {
            Color::Rgb(195, 202, 220)
        };
        let dot_display = if item.has_unread && !selected { "!" } else { dot };
        let dot_fg = if item.has_unread && !selected {
            pal().status_blocked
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
                Style::default().fg(pal().accent_violet).bg(row_bg),
            ),
            Span::styled(
                format!(" {rel:>3}"),
                Style::default().fg(pal().text_muted).bg(row_bg),
            ),
        ]));
    }

    if state.visible_indices.is_empty() {
        let empty_msg = if state.search_active && !state.search_query.is_empty() {
            "  (无匹配会话)"
        } else if state.session_filter != SessionFilter::All {
            "  (当前分组无会话 Alt+G)"
        } else {
            "  (暂无会话)"
        };
        lines.push(Line::from(Span::styled(
            empty_msg,
            Style::default().fg(pal().text_muted),
        )));
    }

    frame.render_widget(Paragraph::new(lines), list_area);

    // Footer keybinds + clickable Settings button
    let footer_area = Rect::new(inner.x, inner.y + inner.height - 2, inner.width, 2);
    let footer = vec![
        Line::from(vec![
            Span::styled("右键", Style::default().fg(pal().accent_cyan)),
            Span::styled(" 菜单  ", Style::default().fg(pal().text_muted)),
            Span::styled("Alt+/", Style::default().fg(pal().accent_cyan)),
            Span::styled(" 搜索", Style::default().fg(pal().text_muted)),
        ]),
        Line::from(vec![
            Span::styled(
                " [↓ 导入]",
                Style::default()
                    .fg(pal().status_working)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " [⚙ 设置]",
                Style::default()
                    .fg(pal().accent_violet)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " [? 帮助]",
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
    ];
    frame.render_widget(Paragraph::new(footer), footer_area);
}

pub fn count_urgent_sessions(sessions: &[SessionItem], active_view: ActiveView) -> usize {
    let active_idx = match active_view {
        ActiveView::Session(i) => Some(i),
        ActiveView::Draft => None,
    };
    sessions
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            Some(*i) != active_idx && (s.cached_status == SessionStatus::Blocked || s.has_unread)
        })
        .count()
}

fn draw_header_urgent_btn(frame: &mut Frame, area: Rect, count: usize, hovered: bool) {
    if count == 0 || area.width < 13 || area.height == 0 {
        return;
    }
    let bg = if hovered {
        pal().accent_pink
    } else {
        pal().status_blocked
    };
    let label = format!(" [ 🔔 {count} 待处理 ]");
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            label,
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        ))),
        area,
    );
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
        Span::styled(toggle_icon, Style::default().fg(pal().accent_cyan).bg(pal().bg_header)),
        Span::styled(
            " NEW ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {ws_short}/<auto>  "),
            Style::default().fg(pal().text_main),
        ),
        Span::styled(
            format!("[{}]", state.draft_harness),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  Alt+M 切换", Style::default().fg(pal().text_muted)),
    ]);
    frame.render_widget(Paragraph::new(top).style(Style::default().bg(pal().bg_header)), chunks[0]);
    let urgent_cnt = count_urgent_sessions(state.sessions, state.active_view);
    draw_header_urgent_btn(
        frame,
        areas.header_urgent_btn,
        urgent_cnt,
        state.header_urgent_hovered,
    );

    // Center input card
    let center = centered_rect(86, 62, chunks[1]);
    let border_color = if state.focus == FocusPane::Main {
        pal().border_active
    } else {
        pal().border_dim
    };

    let title = format!(" Qcin — 输入任务并回车 0ms 秒启 ({}) ", state.draft_harness);

    let input_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(pal().bg_panel))
        .title(Span::styled(
            title,
            Style::default().fg(pal().accent_cyan).add_modifier(Modifier::BOLD),
        ));

    let inner = input_block.inner(center);
    frame.render_widget(input_block, center);

    if state.draft.text.is_empty() {
        let placeholder = vec![
            Line::from(Span::styled(
                "直接输入你的任务指令，回车 0ms 秒启 CLI，后台自动 AI 命名...",
                Style::default().fg(pal().text_muted),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("Enter", Style::default().fg(pal().accent_cyan)),
                Span::styled(" 发送启动   ", Style::default().fg(pal().text_muted)),
                Span::styled("Shift/Alt+Enter", Style::default().fg(pal().accent_cyan)),
                Span::styled(" 换行   ", Style::default().fg(pal().text_muted)),
                Span::styled("Alt+M", Style::default().fg(pal().accent_violet)),
                Span::styled(" 切换 Harness   ", Style::default().fg(pal().text_muted)),
                Span::styled("Alt+↑/↓", Style::default().fg(pal().accent_cyan)),
                Span::styled(" 翻阅历史", Style::default().fg(pal().text_muted)),
            ]),
        ];
        frame.render_widget(
            Paragraph::new(placeholder).wrap(Wrap { trim: false }),
            inner,
        );
    } else {
        let para = Paragraph::new(state.draft.text.as_str())
            .style(Style::default().fg(pal().text_main))
            .wrap(Wrap { trim: false });
        frame.render_widget(para, inner);
    }

    // Clickable Harness pill, Draft History buttons & Submit button right below card
    if areas.draft_harness_btn.width > 4 {
        let h_bg = if state.draft_hover_btn == Some(0) {
            Color::Rgb(42, 54, 84)
        } else {
            pal().bg_selected
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!(" Harness: {} ▾ ", state.draft_harness),
                Style::default()
                    .fg(pal().accent_cyan)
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
            pal().bg_selected
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                prev_label,
                Style::default()
                    .fg(pal().accent_violet)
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
                pal().bg_selected
            };
            let next_fg = if next_active {
                pal().accent_violet
            } else {
                pal().text_muted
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
            pal().status_working
        };
        let submit_fg = if state.draft.is_empty() {
            pal().text_muted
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
            Span::styled(" 命名模型: ", Style::default().fg(pal().text_muted)),
            Span::styled(naming_info, Style::default().fg(pal().accent_violet)),
            Span::styled("  (Alt+, 修改)", Style::default().fg(pal().text_muted)),
        ]),
        Line::from(Span::styled(
            format!(" {toast}"),
            Style::default().fg(pal().status_blocked),
        )),
    ];
    frame.render_widget(Paragraph::new(bottom), chunks[2]);
}

fn draw_session(
    frame: &mut Frame,
    areas: LayoutAreas,
    idx: usize,
    state: &RenderState,
) -> Option<(u16, u16)> {
    let item = state.sessions.get(idx)?;

    let (st_label, st_color) = match item.cached_status {
        SessionStatus::Working => ("WORKING", pal().status_working),
        SessionStatus::Blocked => ("WAITING", pal().status_blocked),
        SessionStatus::Idle => ("READY", pal().status_idle),
        SessionStatus::Dormant => ("DORMANT", pal().status_dormant),
        SessionStatus::Exited => ("EXITED", pal().accent_pink),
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
        Span::styled(toggle_icon, Style::default().fg(pal().accent_cyan).bg(pal().bg_header)),
        Span::styled(
            format!(" {st_label} "),
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(st_color)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {} ", item.meta.display_title()),
            Style::default().fg(pal().text_main).add_modifier(Modifier::BOLD),
        ),
    ];
    if let Some(ms) = state.naming_in_progress {
        header_spans.push(Span::styled(
            format!("✦ AI命名中({ms}ms) "),
            Style::default().fg(pal().accent_violet),
        ));
    }
    header_spans.extend([
        Span::styled(
            format!("({}) ", item.meta.name),
            Style::default().fg(pal().text_muted),
        ),
        Span::styled(
            format!("[{}] ", item.meta.harness),
            Style::default().fg(pal().accent_cyan),
        ),
    ]);
    if let Some(branch) = state.active_git_branch {
        header_spans.push(Span::styled(
            format!("⎇ {branch} "),
            Style::default()
                .fg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        ));
    }
    header_spans.push(Span::styled(extra_hint, Style::default().fg(pal().text_muted)));
    let header = Line::from(header_spans);
    frame.render_widget(
        Paragraph::new(header).style(Style::default().bg(pal().bg_header)),
        header_area,
    );

    let urgent_cnt = count_urgent_sessions(state.sessions, state.active_view);
    draw_header_urgent_btn(
        frame,
        areas.header_urgent_btn,
        urgent_cnt,
        state.header_urgent_hovered,
    );

    if areas.header_sleep_btn.width >= 10 {
        let is_running = item.runtime.is_some();
        let (sl_label, sl_fg, sl_bg) = if is_running {
            let bg = if state.header_sleep_hovered {
                Color::Rgb(48, 42, 74)
            } else {
                pal().bg_selected
            };
            (" [ ☾ 休眠 ]", pal().status_blocked, bg)
        } else {
            let bg = if state.header_sleep_hovered {
                pal().accent_cyan
            } else {
                pal().status_working
            };
            (" [ ▶ 唤醒 ]", Color::Rgb(12, 14, 22), bg)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                sl_label,
                Style::default()
                    .fg(sl_fg)
                    .bg(sl_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            areas.header_sleep_btn,
        );
    }

    if areas.header_shell_btn.width >= 10 {
        let active_sub = state.subshell.is_some();
        let sh_bg = if active_sub {
            pal().accent_violet
        } else if state.header_shell_hovered {
            Color::Rgb(42, 54, 84)
        } else {
            pal().bg_selected
        };
        let sh_fg = if active_sub {
            Color::Rgb(12, 14, 22)
        } else {
            pal().accent_cyan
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
        let card = dormant_card_rect(pty_area);
        if card.width >= 20 && card.height >= 6 {
            let card_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(pal().border_dim))
                .style(Style::default().bg(pal().bg_panel))
                .title(Span::styled(
                    " · 会话已休眠（零内存占用 · 只读预览） ",
                    Style::default()
                        .fg(pal().status_idle)
                        .add_modifier(Modifier::BOLD),
                ));
            let inner = card_block.inner(card);
            frame.render_widget(card_block, card);

            let dir_short = format_short_path(&item.path);
            let rel = format_relative_time(item.meta.last_active_at);
            let max_text_w = (inner.width as usize).saturating_sub(10).max(8);
            let (title_disp, _) = truncate_display_width(item.meta.display_title(), max_text_w);
            let (dir_disp, _) = truncate_display_width(&dir_short, max_text_w);

            let mut engine_spans = vec![
                Span::styled("  引擎: ", Style::default().fg(pal().text_muted)),
                Span::styled(
                    format!("[{}]", item.meta.harness),
                    Style::default().fg(pal().accent_cyan),
                ),
            ];
            if let Some(branch) = state.active_git_branch {
                engine_spans.push(Span::styled(
                    format!("   ⎇ {branch}"),
                    Style::default()
                        .fg(pal().status_working)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            engine_spans.push(Span::styled(
                format!("   上次活跃: {rel}"),
                Style::default().fg(pal().text_muted),
            ));
            let mut info_lines = vec![
                Line::from(vec![
                    Span::styled("  标题: ", Style::default().fg(pal().text_muted)),
                    Span::styled(
                        title_disp,
                        Style::default()
                            .fg(pal().text_main)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("  目录: ", Style::default().fg(pal().text_muted)),
                    Span::styled(dir_disp, Style::default().fg(pal().text_main)),
                ]),
                Line::from(engine_spans),
            ];
            if let Some(ref sid) = item.meta.external_session_id {
                let short_sid: String = sid.chars().take(32).collect();
                info_lines.push(Line::from(vec![
                    Span::styled("  上下文: ", Style::default().fg(pal().text_muted)),
                    Span::styled(short_sid, Style::default().fg(pal().accent_violet)),
                ]));
            }

            let content_h = inner.height.saturating_sub(3) as usize;
            if content_h > info_lines.len() + 1 {
                info_lines.push(Line::from(Span::styled(
                    if state.dormant_preview.is_empty() {
                        "  ── 暂无本地历史摘要（按 Enter 启动新对话） ──"
                    } else {
                        "  ── 最近对话预览（未启动子进程） ──"
                    },
                    Style::default().fg(pal().border_dim),
                )));
                let avail_turns = content_h.saturating_sub(info_lines.len());
                let turn_max_w = (inner.width as usize).saturating_sub(8).max(8);
                let skip_n = state.dormant_preview.len().saturating_sub(avail_turns);
                for turn in state.dormant_preview.iter().skip(skip_n) {
                    let role_color = if turn.role == "你" {
                        pal().accent_cyan
                    } else {
                        pal().accent_violet
                    };
                    let (snippet, _) = truncate_display_width(&turn.text, turn_max_w);
                    info_lines.push(Line::from(vec![
                        Span::styled(
                            format!("  {}: ", turn.role),
                            Style::default().fg(role_color).add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(snippet, Style::default().fg(pal().text_main)),
                    ]));
                }
            }

            if inner.height >= 2 {
                let text_rect = Rect::new(
                    inner.x,
                    inner.y,
                    inner.width,
                    inner.height.saturating_sub(3).max(1),
                );
                frame.render_widget(Paragraph::new(info_lines), text_rect);
            }

            let btn = areas.dormant_wake_btn;
            if btn.width > 0 && btn.height > 0 {
                let btn_style = if state.dormant_wake_hovered {
                    Style::default()
                        .fg(Color::Rgb(12, 14, 22))
                        .bg(pal().accent_cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(Color::Rgb(12, 14, 22))
                        .bg(pal().status_working)
                        .add_modifier(Modifier::BOLD)
                };
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        " ▶ 唤醒并继续 (Enter) ",
                        btn_style,
                    )))
                    .style(btn_style),
                    btn,
                );
            }
            if inner.height >= 2 {
                let hint_rect = Rect::new(
                    inner.x,
                    inner.y + inner.height.saturating_sub(1),
                    inner.width,
                    1,
                );
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        "  运行中按 Alt+Z 随时休眠释放内存，保留侧栏与对话上下文",
                        Style::default().fg(pal().text_muted),
                    ))),
                    hint_rect,
                );
            }
        } else {
            let msg = Paragraph::new("会话已休眠，按 Enter 恢复...")
                .style(Style::default().fg(pal().text_muted));
            frame.render_widget(msg, pty_area);
        }
        return None;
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
        {
            if !screen.hide_cursor() {
                let (cr, cc) = screen.cursor_position();
                if cr < pty_area.height && cc < pty_area.width {
                    frame.set_cursor_position((pty_area.x + cc, pty_area.y + cr));
                }
            } else {
                return locate_hidden_ime_cursor(screen, pty_area);
            }
        }
    }
    None
}

fn draw_subshell_overlay(
    frame: &mut Frame,
    main_pane: Rect,
    sub: &SubshellRender,
    has_focus: bool,
) -> Option<(u16, u16)> {
    let (modal, close_btn, inner) = subshell_modal_rects(main_pane);
    frame.render_widget(Clear, modal);

    let title = format!(" >_ 临时终端 · {} ({}) · Alt+T 关闭 ", sub.title, sub.dir_display);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(Color::Rgb(11, 13, 20)))
        .title(Span::styled(
            title,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    if close_btn.width >= 6 {
        let close_bg = if sub.close_hovered {
            pal().accent_pink
        } else {
            Color::Rgb(42, 48, 68)
        };
        let close_fg = if sub.close_hovered {
            Color::Rgb(12, 14, 22)
        } else {
            pal().text_main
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

        if has_focus {
            if !screen.hide_cursor() {
                let (cr, cc) = screen.cursor_position();
                if cr < inner.height && cc < inner.width {
                    frame.set_cursor_position((inner.x + cc, inner.y + cr));
                }
            } else {
                return locate_hidden_ime_cursor(screen, inner);
            }
        }
    }
    None
}

fn draw_settings_modal(frame: &mut Frame, sm: &SettingsModal) {
    let (area, field_rects, save_btn, cancel_btn) = settings_modal_rects(frame.area());
    frame.render_widget(Clear, area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(pal().accent_violet))
        .style(Style::default().bg(pal().bg_header))
        .title(Span::styled(
            " Qcin 设置 (鼠标点击或 ↑/↓ 切换 · Enter 保存 · Esc 取消) ",
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, area);

    let mode_str = match sm.naming_mode {
        NamingMode::Inherit => "inherit (复用当前对话默认模型) [点击/Space切换]",
        NamingMode::Custom => "custom (使用下方独立命名模型) [点击/Space切换]",
    };
    let theme_str = format!("{} [点击/Space/←→实时预览]", theme_display_name(&sm.theme));

    let rows = [
        ("Workspace Dir", sm.workspace_dir.as_str()),
        ("Default Harness (点击/Space)", sm.default_harness.as_str()),
        ("Naming Mode", mode_str),
        ("Custom Base URL", sm.custom_base_url.as_str()),
        ("Custom Model", sm.custom_model.as_str()),
        ("Custom API Key Env", sm.custom_api_key_env.as_str()),
        ("Color Theme", theme_str.as_str()),
    ];

    for (i, (label, val)) in rows.iter().enumerate() {
        let r = field_rects[i];
        if r.height == 0 {
            continue;
        }
        let active = sm.field == i;
        let hovered = sm.hover_target == Some(i as u8);
        let prefix = if active {
            " ▶ "
        } else if hovered {
            " · "
        } else {
            "   "
        };
        let lstyle = if active {
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD)
        } else if hovered {
            Style::default().fg(pal().accent_violet)
        } else {
            Style::default().fg(pal().text_muted)
        };
        let vstyle = if active || hovered {
            Style::default().fg(pal().text_main).bg(pal().bg_selected)
        } else {
            Style::default().fg(pal().text_main)
        };
        let line = Line::from(vec![
            Span::styled(format!("{prefix}{label}: "), lstyle),
            Span::styled(format!(" {val} "), vstyle),
        ]);
        frame.render_widget(Paragraph::new(line), r);
    }

    let save_hover = sm.hover_target == Some(10);
    let cancel_hover = sm.hover_target == Some(11);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 保存 (Enter) ] ",
            Style::default()
                .fg(pal().bg_panel)
                .bg(if save_hover {
                    pal().accent_cyan
                } else {
                    pal().status_working
                })
                .add_modifier(Modifier::BOLD),
        ))),
        save_btn,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 取消 (Esc) ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if cancel_hover {
                    pal().accent_pink
                } else {
                    pal().bg_selected
                })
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
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(pal().bg_header))
        .title(Span::styled(
            format!(" {short_title} "),
            Style::default()
                .fg(pal().accent_cyan)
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
                pal().accent_pink
            } else if is_sel {
                pal().text_main
            } else {
                Color::Rgb(195, 202, 220)
            };
            let bg = if is_sel { pal().bg_selected } else { pal().bg_header };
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
            pal().status_blocked,
            Color::Rgb(24, 24, 34),
            " 从列表移除外部项目 ",
            "  仅从 Qcin 侧栏移除，不会删除外部项目目录内任何文件。",
            "  [ 确认移除 (Y) ] ",
        )
    } else {
        (
            pal().accent_pink,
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
            Span::styled("  确认操作 ", Style::default().fg(pal().text_main)),
            Span::styled(
                format!("{title} ({slug})"),
                Style::default()
                    .fg(border_fg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" ?", Style::default().fg(pal().text_main)),
        ]),
        Line::from(Span::styled(desc, Style::default().fg(pal().text_muted))),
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
                .fg(pal().text_main)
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
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(Color::Rgb(20, 24, 36)))
        .title(" 修改会话标题 ");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  新标题: ", Style::default().fg(pal().text_muted)),
            Span::styled(
                format!(" {input}▏"),
                Style::default().fg(pal().text_main).bg(pal().bg_selected),
            ),
        ]),
    ];
    frame.render_widget(Paragraph::new(text), inner);
    let in_w = unicode_width::UnicodeWidthStr::width(input) as u16;
    let cx = (inner.x + 11 + in_w).min(inner.x + inner.width.saturating_sub(1));
    let cy = (inner.y + 1).min(inner.y + inner.height.saturating_sub(1));
    frame.set_cursor_position((cx, cy));

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 保存 (Enter) ] ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        ))),
        save_btn,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 取消 (Esc) ] ",
            Style::default()
                .fg(pal().text_main)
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
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(Color::Rgb(18, 21, 32)))
        .title(Span::styled(
            format!(" ⚡ Qcin 快捷键与鼠标速查 (v{}) ", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows: &[(&str, &str)] = &[
        ("Alt+P", "打开全局命令面板（模糊搜全部操作与会话）"),
        ("Alt+W", "打开多 Agent Swarm 并发控制面（一键接管/休眠）"),
        ("Alt+U", "一键跳到下一个待确认 / 未读后台 Agent (Urgent)"),
        ("Alt+V", "打开 Kitty Graphics 终端内联图片预览与桌面截屏"),
        ("Alt+Z", "一键休眠当前会话释放内存（保留侧栏与上下文）"),
        ("Alt+I / [↓ 导入]", "导入已有 Pi / Codex / Claude 对话或粘贴路径/会话 ID"),
        ("Alt+T", "弹出 / 关闭当前会话目录临时终端子 Shell"),
        ("Alt+F", "搜索当前会话终端回滚输出并一键跳转/复制"),
        ("Enter / Shift+Enter", "草稿态 0ms 秒启 / 休眠态唤醒 / 多行换行"),
        ("Alt+N", "新建草稿会话（旧会话在后台继续运行）"),
        ("Alt+1 ~ Alt+9", "数字键一键直达左侧第 1~9 个会话"),
        ("Alt+Tab / Alt+`", "在最近两个活跃会话之间极速闪切 (MRU)"),
        ("Alt+J / Alt+K", "上下切换会话（休眠会话仅预览不启动进程）"),
        ("Alt+G / Alt+/", "切换会话筛选（全部/活跃/置顶）/ 实时搜索"),
        ("Alt+M", "草稿态切换 Harness (pi/codex/claude/opencode)"),
        ("Alt+C", "OSC 52 一键复制当前会话目录路径（支持 SSH）"),
        ("Alt+B / 拖拽边框", "折叠侧栏 / 鼠标拖拽侧栏右边框实时调宽"),
        ("Alt+, / Alt+?", "打开可视化设置浮层 / 打开本快捷键帮助页"),
        ("右键会话", "置顶 / 重命名 / 复制 / 打开 / 重启 / 休眠 / 删除"),
        ("Alt+Q", "退出 Qcin（所有 Ctrl+* / Esc / Tab 均原生透传给 CLI）"),
    ];

    let mut lines: Vec<Line> = vec![Line::from("")];
    for (k, desc) in rows {
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {k:<20}"),
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(*desc, Style::default().fg(pal().text_main)),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), inner);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 关闭 (Esc) ] ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(pal().accent_cyan)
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
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(Color::Rgb(16, 20, 32)))
        .title(Span::styled(
            format!(" ⚡ 命令面板 ({total}) · ↑↓/鼠标选择 · Enter 执行 · Esc 关闭 "),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    // Search input line
    let input_line = Line::from(vec![
        Span::styled(
            " ❯ ",
            Style::default()
                .fg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        ),
        if query.is_empty() {
            Span::styled("输入命令或会话关键词...", Style::default().fg(pal().text_muted))
        } else {
            Span::styled(query, Style::default().fg(pal().text_main))
        },
        Span::styled("▏", Style::default().fg(pal().accent_cyan)),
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
            Paragraph::new(Span::styled(div, Style::default().fg(pal().border_dim))),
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
        let row_bg = if is_sel { pal().bg_selected } else { Color::Rgb(16, 20, 32) };
        let cat_fg = match entry.category {
            "当前" => pal().status_working,
            "会话" => pal().accent_violet,
            _ => pal().accent_cyan,
        };
        let hint_max = 22usize.min(inner_w / 3);
        let (hint_txt, hint_w) = truncate_display_width(&entry.hint, hint_max);
        let label_max = inner_w.saturating_sub(10 + hint_w);
        let (label_txt, label_w) = truncate_display_width(&entry.label, label_max);
        let pad = inner_w.saturating_sub(9 + label_w + hint_w);
        let prefix = if is_sel { " ▶ " } else { "   " };

        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().fg(pal().accent_cyan).bg(row_bg)),
            Span::styled(
                format!("[{}] ", entry.category),
                Style::default().fg(cat_fg).bg(row_bg),
            ),
            Span::styled(
                label_txt,
                Style::default()
                    .fg(if is_sel { pal().text_main } else { Color::Rgb(205, 212, 230) })
                    .bg(row_bg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(" ".repeat(pad.max(1)), Style::default().bg(row_bg)),
            Span::styled(hint_txt, Style::default().fg(pal().text_muted).bg(row_bg)),
        ]));
    }

    if entries.is_empty() {
        lines.push(Line::from(Span::styled(
            "   (未找到匹配的命令或会话)",
            Style::default().fg(pal().text_muted),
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
                Style::default().fg(pal().text_muted),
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
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(Color::Rgb(16, 20, 32)))
        .title(Span::styled(
            format!(" ⌕ 会话回滚搜索 ({count_badge} · Enter 跳转 · Esc 关闭) "),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    // Search input line
    let input_line = Line::from(vec![
        Span::styled(" ⌕ ", Style::default().fg(pal().accent_violet).add_modifier(Modifier::BOLD)),
        if query.is_empty() {
            Span::styled("输入关键词搜索 2000 行终端输出...", Style::default().fg(pal().text_muted))
        } else {
            Span::styled(query, Style::default().fg(pal().text_main).add_modifier(Modifier::BOLD))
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
            Paragraph::new("─".repeat(div.width as usize)).style(Style::default().fg(pal().border_dim)),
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
        let row_bg = if is_sel { pal().bg_selected } else { Color::Rgb(16, 20, 32) };
        let prefix = if is_sel { " ▶ " } else { "   " };
        let ln_tag = format!("L{:>4} ", item.line_no);
        let text_max = inner_w.saturating_sub(10);
        let (preview, _) = truncate_display_width(&item.text, text_max);
        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().fg(pal().accent_cyan).bg(row_bg)),
            Span::styled(ln_tag, Style::default().fg(pal().accent_violet).bg(row_bg)),
            Span::styled(
                preview,
                Style::default()
                    .fg(if is_sel { pal().text_main } else { Color::Rgb(205, 212, 230) })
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
            Style::default().fg(pal().text_muted),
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
                Style::default().fg(pal().text_muted),
            )),
            foot,
        );
        let copy_bg = if matches.is_empty() {
            Color::Rgb(42, 46, 62)
        } else if hover_copy {
            pal().status_working
        } else {
            pal().bg_selected
        };
        let copy_fg = if matches.is_empty() {
            pal().text_muted
        } else if hover_copy {
            Color::Rgb(12, 14, 22)
        } else {
            pal().accent_cyan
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
        .border_style(Style::default().fg(pal().status_working))
        .style(Style::default().bg(Color::Rgb(16, 20, 32)))
        .title(Span::styled(
            format!(
                " ↓ 导入指定对话 ({} 条可导入 · Tab 切来源 · Enter 导入 · Esc 关闭) ",
                matches.len()
            ),
            Style::default()
                .fg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    // Search / direct path or session ID input
    let input_line = Line::from(vec![
        Span::styled(
            " ❯ ",
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        if query.is_empty() {
            Span::styled(
                "搜索标题/目录/ID，或直接粘贴 .jsonl 路径 / 会话 UUID 回车导入...",
                Style::default().fg(pal().text_muted),
            )
        } else {
            Span::styled(
                query,
                Style::default().fg(pal().text_main).add_modifier(Modifier::BOLD),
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
            (Color::Rgb(12, 14, 22), pal().status_working)
        } else if hovered {
            (pal().text_main, pal().bg_selected)
        } else {
            (pal().text_muted, Color::Rgb(24, 29, 44))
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
                Style::default().fg(pal().border_dim),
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
        let row_bg = if is_sel { pal().bg_selected } else { Color::Rgb(16, 20, 32) };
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
            Span::styled(prefix, Style::default().fg(pal().status_working).bg(row_bg)),
            Span::styled(
                format!("[{tag}] "),
                Style::default()
                    .fg(pal().accent_violet)
                    .bg(row_bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                title_txt,
                Style::default()
                    .fg(if is_sel {
                        pal().text_main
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
            Span::styled(right_txt, Style::default().fg(pal().text_muted).bg(row_bg)),
        ]));
    }

    if matches.is_empty() {
        let msg = if query.trim().is_empty() {
            "   (未扫描到本机 Pi/Codex/Claude 对话；可直接粘贴 .jsonl 路径或会话 ID 回车导入)"
        } else {
            "   (无匹配扫描项 — 按 Enter 将直接把输入内容作为路径/会话 ID 导入)"
        };
        lines.push(Line::from(Span::styled(msg, Style::default().fg(pal().text_muted))));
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
                Style::default().fg(pal().text_muted),
            )),
            foot,
        );

        let can_import = !matches.is_empty() || !query.trim().is_empty();
        let imp_hover = hover_target == Some(10);
        let (imp_fg, imp_bg) = if !can_import {
            (pal().text_muted, Color::Rgb(42, 46, 62))
        } else if imp_hover {
            (Color::Rgb(12, 14, 22), pal().accent_cyan)
        } else {
            (Color::Rgb(12, 14, 22), pal().status_working)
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
                    .fg(if can_hover { pal().text_main } else { pal().text_muted })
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

fn draw_swarm_modal(
    frame: &mut Frame,
    entries: &[SwarmEntry],
    filter: usize,
    selected: usize,
    scroll: usize,
    hover_target: Option<u8>,
) {
    let (modal, pills, list_rect, takeover_btn, refresh_btn, close_btn) =
        swarm_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let working_n = entries
        .iter()
        .filter(|e| e.status == SessionStatus::Working)
        .count();
    let blocked_n = entries
        .iter()
        .filter(|e| e.status == SessionStatus::Blocked)
        .count();
    let ext_n = entries.iter().filter(|e| e.is_external()).count();
    let title = format!(
        " ⚡ 多 Agent Swarm 控制面 · 运行 {working_n} · 待确认 {blocked_n} · 外部 {ext_n} (Enter 接管 · z 休眠 · r 刷新 · Esc 关闭) "
    );
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(pal().bg_header))
        .title(Span::styled(
            title,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    for (i, label) in SWARM_FILTER_LABELS.iter().enumerate() {
        let r = pills[i];
        if r.width == 0 || r.height == 0 {
            continue;
        }
        let is_active = filter == i;
        let is_hover = hover_target == Some(i as u8);
        let style = if is_active {
            Style::default()
                .fg(pal().bg_panel)
                .bg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD)
        } else if is_hover {
            Style::default()
                .fg(pal().accent_violet)
                .bg(pal().bg_selected)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().text_muted).bg(pal().bg_panel)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(format!(" {label} "), style))).style(style),
            r,
        );
    }

    let filtered = filter_swarm_entries(entries, filter);
    let list_h = list_rect.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    let row_w = list_rect.width as usize;

    for (vis_idx, entry) in filtered.iter().enumerate().skip(scroll).take(list_h) {
        let is_sel = vis_idx == selected;
        let bg = if is_sel { pal().bg_selected } else { pal().bg_header };
        let (dot, dot_fg) = match entry.status {
            SessionStatus::Working => ("●", pal().status_working),
            SessionStatus::Blocked => ("◐", pal().status_blocked),
            SessionStatus::Idle => ("○", pal().status_idle),
            SessionStatus::Dormant => ("·", pal().status_dormant),
            SessionStatus::Exited => ("×", pal().accent_pink),
        };
        let badge = if entry.is_external() { "EXT" } else { "QCN" };
        let badge_fg = if entry.is_external() {
            pal().accent_pink
        } else {
            pal().accent_violet
        };
        let (t_str, t_w) = truncate_display_width(&entry.title, 24.min(row_w.saturating_sub(20)));
        let snip_budget = row_w.saturating_sub(t_w + 18);
        let (s_str, _) = truncate_display_width(&entry.live_snippet, snip_budget);
        let prefix = if is_sel { " ▶ " } else { "   " };
        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().fg(pal().accent_cyan).bg(bg)),
            Span::styled(format!("{dot} "), Style::default().fg(dot_fg).bg(bg)),
            Span::styled(
                format!("[{badge}:{}] ", short_harness_tag(&entry.harness)),
                Style::default().fg(badge_fg).bg(bg).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                t_str,
                Style::default()
                    .fg(pal().text_main)
                    .bg(bg)
                    .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
            ),
            Span::styled(format!("  {s_str}"), Style::default().fg(pal().text_muted).bg(bg)),
        ]));
    }
    if filtered.is_empty() {
        lines.push(Line::from(Span::styled(
            "   (当前筛选下暂无 Agent 流 · 按 Tab/点击标签切换筛选或按 r 刷新)",
            Style::default().fg(pal().text_muted),
        )));
    }
    frame.render_widget(Paragraph::new(lines), list_rect);

    let tk_hover = hover_target == Some(10);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ↵ 一键接管 ] ",
            Style::default()
                .fg(pal().bg_panel)
                .bg(if tk_hover { pal().accent_cyan } else { pal().status_working })
                .add_modifier(Modifier::BOLD),
        ))),
        takeover_btn,
    );
    let rf_hover = hover_target == Some(11);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ↻ 刷新 ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if rf_hover { pal().accent_violet } else { pal().bg_selected })
                .add_modifier(Modifier::BOLD),
        ))),
        refresh_btn,
    );
    let cl_hover = hover_target == Some(12);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ✕ 关闭 ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if cl_hover { pal().accent_pink } else { pal().bg_selected }),
        ))),
        close_btn,
    );
}

fn draw_media_modal(
    frame: &mut Frame,
    candidates: &[MediaCandidate],
    selected: usize,
    scroll: usize,
    hover_target: Option<u8>,
    kitty_supported: bool,
) -> Option<Rect> {
    let (modal, list_rect, preview_rect, shot_btn, refresh_btn, close_btn) =
        media_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let proto_tag = if kitty_supported {
        "Kitty Graphics 已就绪"
    } else {
        "非 Kitty 终端（元信息模式）"
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(pal().accent_violet))
        .style(Style::default().bg(pal().bg_header))
        .title(Span::styled(
            format!(" 🖼 终端内联视觉预览 · {proto_tag} (↑/↓ 切换 · s 截屏 · r 刷新 · Esc 关闭) "),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    // Left list of discovered PNG candidates
    let mut list_lines: Vec<Line> = Vec::new();
    let list_h = list_rect.height as usize;
    let lw = list_rect.width as usize;
    for (idx, cand) in candidates.iter().enumerate().skip(scroll).take(list_h) {
        let is_sel = idx == selected;
        let bg = if is_sel { pal().bg_selected } else { pal().bg_header };
        let (name_s, _) = truncate_display_width(&cand.name, lw.saturating_sub(12));
        let prefix = if is_sel { " ▶ " } else { "   " };
        list_lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().fg(pal().accent_cyan).bg(bg)),
            Span::styled(
                name_s,
                Style::default()
                    .fg(pal().text_main)
                    .bg(bg)
                    .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
            ),
            Span::styled(
                format!(" [{}]", cand.source),
                Style::default().fg(pal().text_muted).bg(bg),
            ),
        ]));
    }
    if candidates.is_empty() {
        list_lines.push(Line::from(Span::styled(
            "  (暂无 PNG 图片)",
            Style::default().fg(pal().text_muted),
        )));
        list_lines.push(Line::from(Span::styled(
            "  按 s 或点下方截屏",
            Style::default().fg(pal().accent_cyan),
        )));
    }
    frame.render_widget(Paragraph::new(list_lines), list_rect);

    // Right metadata header (2 lines above preview_rect)
    let mut active_vp: Option<Rect> = None;
    if let Some(cand) = candidates.get(selected) {
        if preview_rect.width >= 8 && preview_rect.y >= 2 {
            let meta_rect = Rect::new(preview_rect.x, preview_rect.y - 2, preview_rect.width, 2);
            let dim_str = cand
                .dimensions
                .map(|(w, h)| format!("{w}×{h}"))
                .unwrap_or_else(|| "未知尺寸".to_string());
            let path_s = format_short_path(&cand.path);
            let (short_p, _) = truncate_display_width(&path_s, preview_rect.width as usize);
            let meta_lines = vec![
                Line::from(vec![
                    Span::styled(
                        format!("{} ", cand.name),
                        Style::default()
                            .fg(pal().accent_cyan)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("({dim_str} · {} · {})", format_bytes_short(cand.size_bytes), cand.source),
                        Style::default().fg(pal().text_muted),
                    ),
                ]),
                Line::from(Span::styled(short_p, Style::default().fg(pal().text_muted))),
            ];
            frame.render_widget(Paragraph::new(meta_lines), meta_rect);
        }

        if preview_rect.width >= 6 && preview_rect.height >= 3 {
            if kitty_supported {
                active_vp = Some(preview_rect);
            } else {
                frame.render_widget(
                    Paragraph::new(vec![
                        Line::from(""),
                        Line::from(Span::styled(
                            "  当前终端未声明 Kitty Graphics 协议支持。",
                            Style::default().fg(pal().status_blocked),
                        )),
                        Line::from(Span::styled(
                            "  在 Kitty / Ghostty / WezTerm / Konsole 中打开 Qcin 即可原生内联渲染此 PNG。",
                            Style::default().fg(pal().text_muted),
                        )),
                    ]),
                    preview_rect,
                );
            }
        }
    }

    let sh_hover = hover_target == Some(10);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ 📷 截取桌面 ] ",
            Style::default()
                .fg(pal().bg_panel)
                .bg(if sh_hover { pal().accent_cyan } else { pal().status_working })
                .add_modifier(Modifier::BOLD),
        ))),
        shot_btn,
    );
    let rf_hover = hover_target == Some(11);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ↻ 刷新 ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if rf_hover { pal().accent_violet } else { pal().bg_selected })
                .add_modifier(Modifier::BOLD),
        ))),
        refresh_btn,
    );
    let cl_hover = hover_target == Some(12);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ✕ 关闭 ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if cl_hover { pal().accent_pink } else { pal().bg_selected }),
        ))),
        close_btn,
    );

    active_vp
}

fn truncate_display_width(s: &str, max_w: usize) -> (String, usize) {
    use unicode_width::UnicodeWidthChar;
    if max_w == 0 {
        return (String::new(), 0);
    }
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

    #[test]
    fn all_five_themes_have_distinct_palettes_and_settings_layout_fits() {
        let ids = crate::config::THEME_IDS;
        let palettes: Vec<ThemePalette> = ids.iter().map(|id| theme_palette(id)).collect();
        for i in 0..palettes.len() {
            for j in (i + 1)..palettes.len() {
                assert_ne!(palettes[i], palettes[j], "themes {} and {} collided", ids[i], ids[j]);
            }
            assert!(!theme_display_name(ids[i]).is_empty());
        }
        assert_eq!(theme_palette("nonexistent"), ThemePalette::vivid());

        let frame = Rect::new(0, 0, 100, 32);
        let (modal, fields, save_btn, cancel_btn) = settings_modal_rects(frame);
        assert_eq!(fields.len(), SettingsModal::field_count());
        assert!(fields.iter().all(|r| r.height == 1 && r.y < save_btn.y));
        assert!(cancel_btn.x + cancel_btn.width <= modal.x + modal.width);

        let entries = filter_palette_entries(&[], None, "theme");
        assert!(entries.iter().any(|e| e.action == PaletteAction::CycleTheme));
        let reload_entries = filter_palette_entries(&[], None, "reload");
        assert!(reload_entries.iter().any(|e| e.action == PaletteAction::ReloadConfig));
    }

    #[test]
    fn session_filter_matches_and_sidebar_layout_allocates_pills() {
        let mut s_work = mock_session("work", "工作中", "pi");
        s_work.cached_status = SessionStatus::Working;
        let mut s_pin = mock_session("pin", "已置顶", "codex");
        s_pin.cached_status = SessionStatus::Dormant;
        s_pin.meta.pinned = true;
        let mut s_unread = mock_session("unread", "未读", "claude");
        s_unread.cached_status = SessionStatus::Exited;
        s_unread.has_unread = true;
        let mut s_dormant = mock_session("idle0", "休眠", "pi");
        s_dormant.cached_status = SessionStatus::Dormant;

        assert!(SessionFilter::All.matches(&s_dormant));
        assert!(SessionFilter::Active.matches(&s_work));
        assert!(SessionFilter::Active.matches(&s_unread));
        assert!(!SessionFilter::Active.matches(&s_dormant));
        assert!(SessionFilter::Pinned.matches(&s_pin));
        assert!(!SessionFilter::Pinned.matches(&s_work));
        assert_eq!(SessionFilter::All.next().next().next(), SessionFilter::All);

        let areas = compute_layout(Rect::new(0, 0, 120, 36), true, 28, false);
        assert_eq!(areas.sidebar_filter_btns[0].y, areas.sidebar_new_btn.y + 1);
        assert!(areas.sidebar_filter_btns[0].x + areas.sidebar_filter_btns[0].width <= areas.sidebar_filter_btns[1].x);
        assert!(areas.sidebar_filter_btns[1].x + areas.sidebar_filter_btns[1].width <= areas.sidebar_filter_btns[2].x);
        assert_eq!(areas.sidebar_list_area.y, areas.sidebar_filter_btns[0].y + 1);

        let entries = filter_palette_entries(&[], None, "筛选");
        assert!(entries.iter().any(|e| e.action == PaletteAction::CycleSessionFilter));
    }

    #[test]
    fn locate_hidden_ime_cursor_tracks_inverse_software_cursor_and_prompt() {
        let pty_area = Rect::new(28, 1, 80, 20);
        // 1. Inverse software cursor (Pi/Codex/Claude style) + full-width inverted status bar below
        let mut p = vt100::Parser::new(20, 80, 0);
        p.process(b"\x1b[?25l\x1b[18;1H> hello \x1b[7m \x1b[0m\x1b[20;1H\x1b[7m   STATUS BAR FULL WIDTH   \x1b[0m");
        let pos = locate_hidden_ime_cursor(p.screen(), pty_area);
        assert_eq!(pos, Some((28 + 8, 1 + 17)));

        // 2. Prompt line fallback when no inverse cell and hardware cursor is parked at (0,0)
        let mut p2 = vt100::Parser::new(20, 80, 0);
        p2.process(b"\x1b[?25l\x1b[19;1H> test\x1b[1;1H");
        let pos2 = locate_hidden_ime_cursor(p2.screen(), pty_area);
        assert_eq!(pos2, Some((28 + 6, 1 + 18)));
    }

    #[test]
    fn redteam_narrow_screen_and_cjk_emoji_truncation_never_panics() {
        for (w, h) in [(0, 0), (1, 1), (10, 4), (24, 6), (59, 12), (60, 10), (80, 24)] {
            let frame = Rect::new(0, 0, w, h);
            let areas = compute_layout(frame, true, 28, true);
            assert!(areas.main_pane.x + areas.main_pane.width <= w);
            assert!(areas.main_pane.y + areas.main_pane.height <= h);
            if areas.header_sleep_btn.width > 0 && areas.header_shell_btn.width > 0 {
                assert!(
                    areas.header_sleep_btn.x + areas.header_sleep_btn.width
                        <= areas.header_shell_btn.x
                );
            }
            if areas.header_urgent_btn.width > 0 && areas.header_sleep_btn.width > 0 {
                assert!(
                    areas.header_urgent_btn.x + areas.header_urgent_btn.width
                        <= areas.header_sleep_btn.x
                );
            }
            let (sm, _, _, _) = settings_modal_rects(frame);
            assert!(sm.x + sm.width <= w && sm.y + sm.height <= h);
            let (im, _, _, _, _, _) = import_modal_rects(frame);
            assert!(im.x + im.width <= w && im.y + im.height <= h);
            let (pm, _, _) = palette_modal_rects(frame);
            assert!(pm.x + pm.width <= w && pm.y + pm.height <= h);
            let (sb, _, _, _) = scrollback_modal_rects(frame);
            assert!(sb.x + sb.width <= w && sb.y + sb.height <= h);
            let (sub, _, _) = subshell_modal_rects(areas.main_pane);
            assert!(sub.x + sub.width <= w && sub.y + sub.height <= h);
            let (cd, _, _) = confirm_delete_rects(frame);
            assert!(cd.x + cd.width <= w && cd.y + cd.height <= h);
            let (rn, _, _) = rename_modal_rects(frame);
            assert!(rn.x + rn.width <= w && rn.y + rn.height <= h);
            let (hp, _) = help_modal_rects(frame);
            assert!(hp.x + hp.width <= w && hp.y + hp.height <= h);
            let (sw, _, _, _, _, _) = swarm_modal_rects(frame);
            assert!(sw.x + sw.width <= w && sw.y + sw.height <= h);
            let (md, _, _, _, _, _) = media_modal_rects(frame);
            assert!(md.x + md.width <= w && md.y + md.height <= h);
            let dc = dormant_card_rect(areas.pty_area);
            assert!(dc.x + dc.width <= w && dc.y + dc.height <= h);
            let wb = dormant_wake_btn_rect(areas.pty_area);
            assert!(wb.x + wb.width <= w && wb.y + wb.height <= h);
        }

        let swarm_p = filter_palette_entries(&[], None, "swarm");
        assert!(swarm_p.iter().any(|e| e.action == PaletteAction::OpenSwarm));
        let urgent_p = filter_palette_entries(&[], None, "urgent");
        assert!(urgent_p.iter().any(|e| e.action == PaletteAction::JumpNextUrgent));
        let media_p = filter_palette_entries(&[], None, "kitty");
        assert!(media_p.iter().any(|e| e.action == PaletteAction::OpenMediaPreview));

        let sample = "🚀✨中文测试Mixed🔥边界";
        for max_w in 0..=24 {
            let (out, used) = truncate_display_width(sample, max_w);
            assert!(used <= max_w, "width overflow at max_w={max_w}: {out:?} ({used})");
            assert_eq!(unicode_width::UnicodeWidthStr::width(out.as_str()), used);
        }
    }
}
