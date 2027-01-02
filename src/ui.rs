use crate::changelog::{self, ChangeKind};
use crate::config::{
    filter_workspace_profiles, format_short_path, normalize_theme_id, parse_hex_rgb,
    CustomThemeConfig, NamingMode, PromptSnippet, QcinConfig, WorkspaceProfile,
};
use crate::gitdiff::{GitCommitEntry, GitDiffSnapshot};
use crate::harness::{filter_slash_commands, HarnessProfile};
use crate::input::DraftInput;
use crate::media::{
    fit_kitty_dims, format_bytes_short, DraftAttachment, HalfBlockGrid, MediaCandidate,
    RenderedBanner,
};
use crate::notify::format_duration_short;
use crate::queue::QueuedPrompt;
use crate::session::{
    expand_tilde_path, filter_importable_conversations, format_relative_time,
    extract_first_anchor_from_block, extract_first_anchor_from_line, filter_scrollback_lines,
    DirCandidate, ExtractedCodeBlock, ImportableConversation,
    OscProgress, PreviewTurn, ScrollbackLine, SessionItem, SessionRuntime, SessionStatus,
};
use crate::swarm::{filter_swarm_entries, SwarmEntry, SWARM_FILTER_LABELS};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub bg_panel: Color,
    pub bg_surface: Color,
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
            bg_surface: Color::Rgb(24, 28, 42),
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
            bg_surface: Color::Rgb(31, 35, 53),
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
            bg_surface: Color::Rgb(36, 39, 58),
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
            bg_surface: Color::Rgb(50, 48, 47),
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
            bg_surface: Color::Rgb(238, 232, 213),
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

    pub const fn cyberpunk() -> Self {
        Self {
            bg_panel: Color::Rgb(11, 10, 20),
            bg_surface: Color::Rgb(22, 16, 36),
            bg_header: Color::Rgb(17, 13, 29),
            bg_selected: Color::Rgb(44, 24, 66),
            border_dim: Color::Rgb(86, 46, 118),
            border_active: Color::Rgb(255, 220, 0),
            accent_cyan: Color::Rgb(0, 245, 212),
            accent_violet: Color::Rgb(191, 90, 242),
            accent_pink: Color::Rgb(255, 42, 133),
            status_working: Color::Rgb(0, 245, 160),
            status_blocked: Color::Rgb(255, 214, 10),
            status_idle: Color::Rgb(0, 194, 255),
            status_dormant: Color::Rgb(120, 100, 148),
            text_main: Color::Rgb(245, 244, 255),
            text_muted: Color::Rgb(154, 138, 184),
        }
    }

    pub const fn matrix() -> Self {
        Self {
            bg_panel: Color::Rgb(6, 12, 8),
            bg_surface: Color::Rgb(10, 22, 14),
            bg_header: Color::Rgb(8, 17, 11),
            bg_selected: Color::Rgb(18, 46, 26),
            border_dim: Color::Rgb(28, 76, 42),
            border_active: Color::Rgb(57, 255, 120),
            accent_cyan: Color::Rgb(57, 255, 120),
            accent_violet: Color::Rgb(0, 214, 143),
            accent_pink: Color::Rgb(255, 92, 92),
            status_working: Color::Rgb(118, 255, 122),
            status_blocked: Color::Rgb(218, 255, 92),
            status_idle: Color::Rgb(52, 211, 153),
            status_dormant: Color::Rgb(64, 110, 78),
            text_main: Color::Rgb(206, 255, 216),
            text_muted: Color::Rgb(92, 156, 112),
        }
    }

    pub const fn sakura() -> Self {
        Self {
            bg_panel: Color::Rgb(26, 18, 26),
            bg_surface: Color::Rgb(38, 26, 38),
            bg_header: Color::Rgb(32, 22, 33),
            bg_selected: Color::Rgb(62, 40, 60),
            border_dim: Color::Rgb(104, 72, 98),
            border_active: Color::Rgb(255, 154, 194),
            accent_cyan: Color::Rgb(255, 154, 194),
            accent_violet: Color::Rgb(216, 160, 255),
            accent_pink: Color::Rgb(255, 107, 150),
            status_working: Color::Rgb(152, 232, 186),
            status_blocked: Color::Rgb(255, 214, 153),
            status_idle: Color::Rgb(166, 206, 255),
            status_dormant: Color::Rgb(142, 118, 138),
            text_main: Color::Rgb(252, 238, 246),
            text_muted: Color::Rgb(178, 148, 172),
        }
    }

    pub const fn nord() -> Self {
        Self {
            bg_panel: Color::Rgb(46, 52, 64),
            bg_surface: Color::Rgb(59, 66, 82),
            bg_header: Color::Rgb(42, 47, 58),
            bg_selected: Color::Rgb(67, 76, 94),
            border_dim: Color::Rgb(76, 86, 106),
            border_active: Color::Rgb(136, 192, 208),
            accent_cyan: Color::Rgb(136, 192, 208),
            accent_violet: Color::Rgb(180, 142, 173),
            accent_pink: Color::Rgb(191, 97, 106),
            status_working: Color::Rgb(163, 190, 140),
            status_blocked: Color::Rgb(235, 203, 139),
            status_idle: Color::Rgb(129, 161, 193),
            status_dormant: Color::Rgb(108, 118, 138),
            text_main: Color::Rgb(236, 239, 244),
            text_muted: Color::Rgb(160, 170, 188),
        }
    }

    pub const fn monochrome() -> Self {
        Self {
            bg_panel: Color::Rgb(14, 14, 14),
            bg_surface: Color::Rgb(26, 26, 26),
            bg_header: Color::Rgb(20, 20, 20),
            bg_selected: Color::Rgb(44, 44, 44),
            border_dim: Color::Rgb(68, 68, 68),
            border_active: Color::Rgb(220, 220, 220),
            accent_cyan: Color::Rgb(232, 232, 232),
            accent_violet: Color::Rgb(176, 176, 176),
            accent_pink: Color::Rgb(240, 112, 112),
            status_working: Color::Rgb(152, 224, 152),
            status_blocked: Color::Rgb(238, 206, 122),
            status_idle: Color::Rgb(168, 192, 218),
            status_dormant: Color::Rgb(102, 102, 102),
            text_main: Color::Rgb(240, 240, 240),
            text_muted: Color::Rgb(132, 132, 132),
        }
    }

    pub fn is_light(&self) -> bool {
        let (r, g, b) = color_to_rgb(self.bg_panel);
        ((r as u32) * 299 + (g as u32) * 587 + (b as u32) * 114) / 1000 >= 140
    }

    pub fn fg_on_accent(&self) -> Color {
        if self.is_light() {
            Color::Rgb(255, 255, 255)
        } else {
            self.bg_panel
        }
    }

    pub fn bg_modal(&self) -> Color {
        self.bg_header
    }

    pub fn bg_input(&self) -> Color {
        self.bg_surface
    }

    pub fn bg_button(&self) -> Color {
        self.bg_selected
    }

    pub fn text_secondary(&self) -> Color {
        let (mr, mg, mb) = color_to_rgb(self.text_main);
        let (dr, dg, db) = color_to_rgb(self.text_muted);
        Color::Rgb(
            ((mr as u16 * 3 + dr as u16) / 4) as u8,
            ((mg as u16 * 3 + dg as u16) / 4) as u8,
            ((mb as u16 * 3 + db as u16) / 4) as u8,
        )
    }

    pub fn selection_colors(&self) -> (Color, Color) {
        (self.fg_on_accent(), self.border_active)
    }
}

pub fn theme_palette(name: &str) -> ThemePalette {
    match normalize_theme_id(name) {
        "tokyo" => ThemePalette::tokyo(),
        "catppuccin" => ThemePalette::catppuccin(),
        "gruvbox" => ThemePalette::gruvbox(),
        "solarized" => ThemePalette::solarized(),
        "cyberpunk" => ThemePalette::cyberpunk(),
        "matrix" => ThemePalette::matrix(),
        "sakura" => ThemePalette::sakura(),
        "nord" => ThemePalette::nord(),
        "monochrome" => ThemePalette::monochrome(),
        _ => ThemePalette::vivid(),
    }
}

pub fn theme_display_name(name: &str) -> &'static str {
    match normalize_theme_id(name) {
        "tokyo" => "tokyo (Tokyo Night 东京夜)",
        "catppuccin" => "catppuccin (Catppuccin Mocha 摩卡)",
        "gruvbox" => "gruvbox (Gruvbox Dark 复古暖暗)",
        "solarized" => "solarized (Solarized Light 日光浅色)",
        "cyberpunk" => "cyberpunk (赛博霓虹 2077)",
        "matrix" => "matrix (黑客帝国磷光绿)",
        "sakura" => "sakura (夜樱微光)",
        "nord" => "nord (北欧冰霜)",
        "monochrome" => "monochrome (极简禅意黑白)",
        _ => "vivid (Vivid Dark 默认高对比)",
    }
}

pub fn resolve_theme_palette(
    name: &str,
    custom: &BTreeMap<String, CustomThemeConfig>,
) -> ThemePalette {
    let key = name.trim().to_ascii_lowercase();
    let Some(ct) = custom.get(&key) else {
        return theme_palette(name);
    };
    let mut p = theme_palette(ct.base.as_deref().unwrap_or("vivid"));
    let apply = |slot: &mut Color, raw: &Option<String>| {
        if let Some(s) = raw.as_deref() {
            if let Some((r, g, b)) = parse_hex_rgb(s) {
                *slot = Color::Rgb(r, g, b);
            }
        }
    };
    apply(&mut p.bg_panel, &ct.bg_panel);
    apply(&mut p.bg_surface, &ct.bg_surface);
    apply(&mut p.bg_header, &ct.bg_header);
    apply(&mut p.bg_selected, &ct.bg_selected);
    apply(&mut p.border_dim, &ct.border_dim);
    apply(&mut p.border_active, &ct.border_active);
    apply(&mut p.accent_cyan, &ct.accent_cyan);
    apply(&mut p.accent_violet, &ct.accent_violet);
    apply(&mut p.accent_pink, &ct.accent_pink);
    apply(&mut p.status_working, &ct.status_working);
    apply(&mut p.status_blocked, &ct.status_blocked);
    apply(&mut p.status_idle, &ct.status_idle);
    apply(&mut p.status_dormant, &ct.status_dormant);
    apply(&mut p.text_main, &ct.text_main);
    apply(&mut p.text_muted, &ct.text_muted);
    p
}

pub fn color_to_rgb(c: Color) -> (u8, u8, u8) {
    match c {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => (16, 18, 26),
    }
}

pub fn resolve_theme_display_name(
    name: &str,
    custom: &BTreeMap<String, CustomThemeConfig>,
) -> String {
    let key = name.trim().to_ascii_lowercase();
    if let Some(ct) = custom.get(&key) {
        if let Some(ref label) = ct.name {
            let trimmed = label.trim();
            if !trimmed.is_empty() {
                return format!("{key} ({trimmed})");
            }
        }
        return format!("{key} (DIY 自定义)");
    }
    theme_display_name(name).to_string()
}

thread_local! {
    static ACTIVE_THEME: Cell<ThemePalette> = const { Cell::new(ThemePalette::vivid()) };
}

#[inline]
fn pal() -> ThemePalette {
    ACTIVE_THEME.with(std::cell::Cell::get)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    NewDraft,
    AttachFolder,
    ImportConversation,
    OpenSwarm,
    JumpNextUrgent,
    OpenMediaPreview,
    OpenGitDiff,
    OpenFilePicker,
    OpenSnippets,
    OpenProfiles,
    OpenBroadcast,
    ForkActive,
    OpenCodeBlocks,
    OpenScrollbackAnchors,
    ToggleSubshell,
    ToggleSplitView,
    SwapSplitPanes,
    RelaySplitOutput,
    OpenPromptQueue,
    HandoffActive,
    ToggleNotifications,
    CycleHarness,
    CycleTheme,
    CreateDiyTheme,
    CycleBannerPreset,
    CycleWallpaperPreset,
    PickWallpaperFile,
    CycleWallpaperOpacity,
    SelfUpdate,
    CycleSessionFilter,
    ReloadConfig,
    CopyPath,
    CopyOutput,
    ExportMarkdown,
    SearchScrollback,
    RestartActive,
    SleepActive,
    SleepAllIdle,
    TogglePinActive,
    RenameActive,
    OpenActiveDir,
    ToggleSidebar,
    ResetLayout,
    OpenSettings,
    OpenHelp,
    OpenChangelog,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitDiscardTarget {
    File(String),
    Hunk { path: String, scroll: usize },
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
        only_anchors: bool,
        selected: usize,
        scroll: usize,
        /// Some(10)=copy, 11=inject line, 12=inject @anchor, 13=jump Diff, 14=toggle anchors-only
        hover_target: Option<u8>,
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
        /// Some(0..=3) = filter pill, Some(10) = takeover btn, Some(11) = refresh btn, Some(12) = close btn, Some(13) = split btn, Some(14) = handoff btn
        hover_target: Option<u8>,
    },
    MediaPreview {
        selected: usize,
        scroll: usize,
        /// Some(10) = screenshot btn, Some(11) = refresh btn, Some(12) = close btn
        hover_target: Option<u8>,
        kitty_supported: bool,
    },
    GitDiff {
        selected: usize,
        file_scroll: usize,
        diff_scroll: usize,
        /// false = Working Tree Changes, true = Recent Commit History (`git log`)
        log_mode: bool,
        /// Some(draft_msg) when inline commit message bar is active
        commit_input: Option<String>,
        /// Some(target) when inline two-step discard confirmation bar is active
        discard_confirm: Option<GitDiscardTarget>,
        /// Some(10)=refresh, 11=copy, 12=close, 13=inject, 14=stage, 15=commit/confirm, 16=cancel, 17=log_toggle, 18=discard, 19=prev_hunk, 20=next_hunk, 21=review_hunk, 22=stage_hunk, 23=discard_hunk, 24=draft_pr
        hover_target: Option<u8>,
    },
    AttachFolder {
        input: String,
        selected: usize,
        scroll: usize,
        /// Some(10) = attach btn, Some(11) = cancel btn
        hover_target: Option<u8>,
    },
    FilePicker {
        query: String,
        selected: usize,
        scroll: usize,
        /// Multi-selected relative file paths (order-preserved) for batch `@` context injection.
        picked: Vec<String>,
        /// Some(10) = inject btn, Some(11) = copy path btn, Some(12) = close btn
        hover_target: Option<u8>,
    },
    SnippetPicker {
        query: String,
        selected: usize,
        scroll: usize,
        creating: bool,
        draft_title: String,
        draft_body: String,
        /// 0 = title field, 1 = body field
        draft_focus: u8,
        /// Some(10) = inject/save, Some(11) = copy, Some(12) = close/cancel,
        /// Some(13) = queue, Some(14) = broadcast, Some(15) = new, Some(16) = delete
        hover_target: Option<u8>,
    },
    Broadcast {
        prompt: String,
        /// Session IDs selected as broadcast targets
        targets: Vec<String>,
        /// Whether to append `\r` after injecting prompt into each target PTY
        auto_submit: bool,
        /// When true, Working/Blocked targets receive the prompt via their Prompt Queue instead of interrupting their active turn
        queue_if_busy: bool,
        selected: usize,
        scroll: usize,
        /// Some(0..=2) = quick target pills, Some(3) = auto_submit toggle, Some(4) = queue_if_busy toggle,
        /// Some(10) = send btn, Some(11) = close btn, Some(12) = fill active output btn
        hover_target: Option<u8>,
    },
    ForkSession {
        src_idx: usize,
        harnesses: Vec<String>,
        selected: usize,
        /// true = create isolated Git Worktree (`git worktree add`), false = shared directory
        use_worktree: bool,
        /// true = carry source session context brief into the forked harness
        carry_context: bool,
        /// true = keep source visible and open forked session in right split pane
        open_in_split: bool,
        /// Whether the source session directory is inside a Git repo
        is_git_repo: bool,
        /// Some(10) = fork btn, Some(11) = cancel btn, Some(12) = worktree toggle,
        /// Some(13) = handoff toggle, Some(14) = split toggle, Some(15) = prune orphan WT
        hover_target: Option<u8>,
    },
    PromptQueue {
        session_name: String,
        input: String,
        selected: usize,
        scroll: usize,
        /// When `Some(id)`, the input bar edits the queued prompt with that ID in-place.
        editing_id: Option<u64>,
        /// Some(10) = enqueue/save, Some(11) = send now, Some(12) = pause/resume,
        /// Some(13) = delete, Some(14) = close, Some(15) = edit/cancel
        hover_target: Option<u8>,
    },
    CodeBlocks {
        selected: usize,
        scroll: usize,
        preview_scroll: usize,
        /// Some(10) = copy btn, Some(11) = send to subshell btn, Some(12) = close btn
        hover_target: Option<u8>,
    },
    Changelog {
        query: String,
        selected: usize,
        list_scroll: usize,
        detail_scroll: usize,
        /// Some(10) = close btn, Some(11) = copy btn
        hover_target: Option<u8>,
    },
    WorkspaceProfiles {
        query: String,
        selected: usize,
        scroll: usize,
        saving: bool,
        draft_name: String,
        /// Some(10) = restore/save, Some(11) = new save, Some(12) = overwrite update,
        /// Some(13) = delete, Some(14) = close/cancel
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
    let x = frame.x.saturating_add(frame.width.saturating_sub(w) / 2);
    let y = frame.y.saturating_add(frame.height.saturating_sub(h) / 3);
    let modal = Rect::new(x, y, w, h);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);

    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom && inner_w > 0 { 1 } else { 0 };
    let input_rect = Rect::new(inner_x, input_y, inner_w, input_h);

    let tab_y = modal.y.saturating_add(2).min(modal_bottom);
    let tab_h = if tab_y < modal_bottom { 1 } else { 0 };
    let mut tabs = [Rect::default(); 4];
    let mut tx = modal.x.saturating_add(2).min(right_edge);
    let tab_widths: [u16; 4] = [8, 6, 9, 10];
    for i in 0..4 {
        let tw = tab_widths[i];
        if tab_h > 0 && tx.saturating_add(tw) <= right_edge {
            tabs[i] = Rect::new(tx, tab_y, tw, 1);
            tx = tx.saturating_add(tw + 1);
        }
    }

    let list_y = modal.y.saturating_add(4).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(2));
    let list_rect = Rect::new(inner_x, list_y, inner_w, list_h);

    let btn_y = modal
        .y
        .saturating_add(modal.height.saturating_sub(2))
        .min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 {
        1
    } else {
        0
    };
    let cancel_w = 12u16.min(inner_w);
    let cancel_x = right_edge
        .saturating_sub(cancel_w + 1)
        .max(inner_x)
        .min(right_edge);
    let cancel_w = cancel_w.min(right_edge.saturating_sub(cancel_x));
    let cancel_btn = Rect::new(
        cancel_x,
        btn_y,
        cancel_w,
        if cancel_w > 0 { btn_h } else { 0 },
    );
    let import_limit = cancel_x.saturating_sub(1);
    let import_avail = import_limit.saturating_sub(inner_x);
    let import_w = 16u16.min(import_avail);
    let import_x = import_limit.saturating_sub(import_w);
    let import_btn = Rect::new(
        import_x,
        btn_y,
        import_w,
        if import_w > 0 { btn_h } else { 0 },
    );
    (modal, input_rect, tabs, list_rect, import_btn, cancel_btn)
}

#[derive(Debug, Clone, Copy)]
pub struct ScrollbackModalRects {
    pub modal: Rect,
    pub input: Rect,
    pub anchor_filter_btn: Rect,
    pub list: Rect,
    pub diff_btn: Rect,
    pub anchor_inject_btn: Rect,
    pub inject_btn: Rect,
    pub copy_btn: Rect,
}

pub fn scrollback_modal_rects(frame: Rect) -> ScrollbackModalRects {
    let w: u16 = 86.min(frame.width.saturating_sub(4)).max(42.min(frame.width));
    let h: u16 = 21.min(frame.height.saturating_sub(2)).max(9.min(frame.height));
    let x = frame.x.saturating_add(frame.width.saturating_sub(w) / 2);
    let y = frame.y.saturating_add(frame.height.saturating_sub(h) / 3);
    let modal = Rect::new(x, y, w, h);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom && inner_w > 0 { 1 } else { 0 };
    let filter_w = if inner_w >= 26 { 12u16 } else { 0 };
    let filter_x = right_edge.saturating_sub(filter_w);
    let anchor_filter_btn = Rect::new(
        filter_x,
        input_y,
        filter_w,
        if filter_w > 0 { input_h } else { 0 },
    );
    let input_w = if filter_w > 0 {
        filter_x.saturating_sub(inner_x).saturating_sub(1)
    } else {
        inner_w
    };
    let input = Rect::new(inner_x, input_y, input_w, if input_w > 0 { input_h } else { 0 });

    let list_y = modal.y.saturating_add(3).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(2));
    let list = Rect::new(inner_x, list_y, inner_w, list_h);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 { 1 } else { 0 };

    let mut cur_right = right_edge.saturating_sub(1).max(inner_x);
    let mut alloc_right = |want: u16| -> Rect {
        let avail = cur_right.saturating_sub(inner_x);
        let bw = want.min(avail);
        let bx = cur_right.saturating_sub(bw);
        cur_right = bx.saturating_sub(1).max(inner_x);
        Rect::new(bx, btn_y, bw, if bw > 0 { btn_h } else { 0 })
    };
    let copy_btn = alloc_right(10);
    let inject_btn = alloc_right(10);
    let anchor_inject_btn = alloc_right(10);
    let diff_btn = alloc_right(10);

    ScrollbackModalRects {
        modal,
        input,
        anchor_filter_btn,
        list,
        diff_btn,
        anchor_inject_btn,
        inject_btn,
        copy_btn,
    }
}

/// Split `text` into `(slice, is_match)` segments using ASCII case-insensitive matching
/// (exact 1-to-1 semantics with `search_scrollback_lines`, preserving UTF-8 char boundaries).
pub fn split_ascii_ci_highlights<'a>(text: &'a str, needle: &str) -> Vec<(&'a str, bool)> {
    let q = needle.trim();
    if q.is_empty() || text.is_empty() {
        return vec![(text, false)];
    }
    let q_len = q.len();
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while cursor < text.len() {
        let Some(rel) = crate::session::find_ascii_ci(&text[cursor..], q) else {
            break;
        };
        let start = cursor + rel;
        let end = start + q_len;
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            break;
        }
        if start > cursor {
            out.push((&text[cursor..start], false));
        }
        out.push((&text[start..end], true));
        cursor = end;
    }
    if cursor < text.len() {
        out.push((&text[cursor..], false));
    }
    if out.is_empty() {
        out.push((text, false));
    }
    out
}

pub fn palette_modal_rects(frame: Rect) -> (Rect, Rect, Rect) {
    let w: u16 = 66.min(frame.width.saturating_sub(4)).max(36.min(frame.width));
    let h: u16 = 18.min(frame.height.saturating_sub(2)).max(8.min(frame.height));
    let x = frame.x.saturating_add(frame.width.saturating_sub(w) / 2);
    let y = frame.y.saturating_add(frame.height.saturating_sub(h) / 3);
    let modal = Rect::new(x, y, w, h);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom { 1 } else { 0 };
    let input_rect = Rect::new(inner_x, input_y, inner_w, input_h);
    let list_y = modal.y.saturating_add(3).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(2));
    let list_rect = Rect::new(inner_x, list_y, inner_w, list_h);
    (modal, input_rect, list_rect)
}

fn fuzzy_score(haystack: &str, needle: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(100);
    }
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if hb.len() >= nb.len() && hb[..nb.len()].eq_ignore_ascii_case(nb) {
        return Some(100);
    }
    if crate::session::contains_ascii_ci(haystack, needle) {
        return Some(80);
    }
    // Zero-allocation ASCII case-insensitive subsequence fuzzy match
    let mut n_chars = needle.chars().map(|c| c.to_ascii_lowercase()).peekable();
    for ch in haystack.chars().map(|c| c.to_ascii_lowercase()) {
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

/// Record an executed command palette action in MRU order (most recent first, capped at 8).
/// Skips volatile session-index jumps and `Quit`.
pub fn record_palette_mru(mru: &mut Vec<PaletteAction>, action: PaletteAction) {
    if matches!(action, PaletteAction::JumpSession(_) | PaletteAction::Quit) {
        return;
    }
    if let Some(pos) = mru.iter().position(|a| *a == action) {
        mru.remove(pos);
    }
    mru.insert(0, action);
    if mru.len() > 8 {
        mru.truncate(8);
    }
}

#[cfg(test)]
pub fn filter_palette_entries(
    sessions: &[SessionItem],
    active_session: Option<usize>,
    query: &str,
) -> Vec<PaletteEntry> {
    filter_palette_entries_with_mru(sessions, active_session, query, &[])
}

pub fn filter_palette_entries_with_mru(
    sessions: &[SessionItem],
    active_session: Option<usize>,
    query: &str,
    mru: &[PaletteAction],
) -> Vec<PaletteEntry> {
    let mut all: Vec<PaletteEntry> = vec![
        PaletteEntry {
            label: "新建草稿会话 (New Session)".to_string(),
            hint: "Alt+N".to_string(),
            category: "操作",
            action: PaletteAction::NewDraft,
        },
        PaletteEntry {
            label: "挂载本地项目目录 (Attach Folder)".to_string(),
            hint: "Alt+O".to_string(),
            category: "操作",
            action: PaletteAction::AttachFolder,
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
            label: "Git 变更与彩色 Diff 审查".to_string(),
            hint: "Alt+D".to_string(),
            category: "操作",
            action: PaletteAction::OpenGitDiff,
        },
        PaletteEntry {
            label: "项目文件模糊定位与 @引用 (File Picker)".to_string(),
            hint: "Alt+A".to_string(),
            category: "操作",
            action: PaletteAction::OpenFilePicker,
        },
        PaletteEntry {
            label: "快捷 Prompt 模板库 (Snippets)".to_string(),
            hint: "Alt+S".to_string(),
            category: "操作",
            action: PaletteAction::OpenSnippets,
        },
        PaletteEntry {
            label: "工作区多 Agent 阵型快照 (Workspace Profiles)".to_string(),
            hint: "Alt+0".to_string(),
            category: "协作",
            action: PaletteAction::OpenProfiles,
        },
        PaletteEntry {
            label: "多 Agent 并行群发指令 (Broadcast)".to_string(),
            hint: "Alt+X".to_string(),
            category: "操作",
            action: PaletteAction::OpenBroadcast,
        },
        PaletteEntry {
            label: "同目录分叉新 Agent (Fork Harness)".to_string(),
            hint: "Alt+Y".to_string(),
            category: "操作",
            action: PaletteAction::ForkActive,
        },
        PaletteEntry {
            label: "提取终端代码块 / 命令 (Code Blocks)".to_string(),
            hint: "Alt+R".to_string(),
            category: "操作",
            action: PaletteAction::OpenCodeBlocks,
        },
        PaletteEntry {
            label: "终端锚点与报错定位 (OSC 8 / file:line)".to_string(),
            hint: "Alt+F·L".to_string(),
            category: "操作",
            action: PaletteAction::OpenScrollbackAnchors,
        },
        PaletteEntry {
            label: "弹出 / 后台挂起当前目录临时终端 (Shell)".to_string(),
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
            label: "生成 DIY 自定义主题模板 (Create DIY Theme)".to_string(),
            hint: "TOML".to_string(),
            category: "操作",
            action: PaletteAction::CreateDiyTheme,
        },
        PaletteEntry {
            label: "切换启动图预设 (Banner: cat/crab/bolt/none)".to_string(),
            hint: "Banner".to_string(),
            category: "操作",
            action: PaletteAction::CycleBannerPreset,
        },
        PaletteEntry {
            label: "切换壁纸预设 (Wallpaper: nebula/wave/sakura/none)".to_string(),
            hint: "Wallpaper".to_string(),
            category: "操作",
            action: PaletteAction::CycleWallpaperPreset,
        },
        PaletteEntry {
            label: "开启 / 关闭双栏分屏对比 (Toggle Split View)".to_string(),
            hint: "Alt+\\".to_string(),
            category: "操作",
            action: PaletteAction::ToggleSplitView,
        },
        PaletteEntry {
            label: "交换左右分屏会话 (Swap Split Panes)".to_string(),
            hint: "Split".to_string(),
            category: "操作",
            action: PaletteAction::SwapSplitPanes,
        },
        PaletteEntry {
            label: "双栏分屏互传最新输出 (Relay Split Output)".to_string(),
            hint: "Alt+.".to_string(),
            category: "操作",
            action: PaletteAction::RelaySplitOutput,
        },
        PaletteEntry {
            label: "打开会话自动排队队列 (Prompt Queue)".to_string(),
            hint: "Alt+;".to_string(),
            category: "操作",
            action: PaletteAction::OpenPromptQueue,
        },
        PaletteEntry {
            label: "跨引擎上下文接力分叉 (Handoff to Another Harness)".to_string(),
            hint: "Handoff".to_string(),
            category: "操作",
            action: PaletteAction::HandoffActive,
        },
        PaletteEntry {
            label: "开启 / 关闭桌面完成通知 (Toggle Desktop Notifications)".to_string(),
            hint: "Notify".to_string(),
            category: "操作",
            action: PaletteAction::ToggleNotifications,
        },
        PaletteEntry {
            label: "从文件管理器选择壁纸 (Browse Wallpaper Image)".to_string(),
            hint: "Open".to_string(),
            category: "操作",
            action: PaletteAction::PickWallpaperFile,
        },
        PaletteEntry {
            label: "调节壁纸融合度 (Wallpaper Opacity 35/55/75/90%)".to_string(),
            hint: "WP %".to_string(),
            category: "操作",
            action: PaletteAction::CycleWallpaperOpacity,
        },
        PaletteEntry {
            label: "检查并自动更新 Qcin (Self Update)".to_string(),
            hint: "qcin up".to_string(),
            category: "操作",
            action: PaletteAction::SelfUpdate,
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
            label: "重置工作区布局 (Reset Layout: 侧栏/分屏比例)".to_string(),
            hint: "28 / 50%".to_string(),
            category: "操作",
            action: PaletteAction::ResetLayout,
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
        PaletteEntry {
            label: "查看版本更新日志 (Changelog / What's New)".to_string(),
            hint: format!("v{} · log", env!("CARGO_PKG_VERSION")),
            category: "操作",
            action: PaletteAction::OpenChangelog,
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
                label: "导出会话实录为 Markdown (Export MD)".to_string(),
                hint: "Alt+E".to_string(),
                category: "当前",
                action: PaletteAction::ExportMarkdown,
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
        if mru.is_empty() {
            return all;
        }
        let mut promoted: Vec<PaletteEntry> = Vec::with_capacity(all.len());
        let mut used = vec![false; all.len()];
        for &act in mru {
            if let Some((idx, entry)) = all
                .iter()
                .enumerate()
                .find(|(i, e)| !used[*i] && e.action == act)
            {
                used[idx] = true;
                let mut e = entry.clone();
                e.category = "最近";
                promoted.push(e);
            }
        }
        for (i, entry) in all.into_iter().enumerate() {
            if !used[i] {
                promoted.push(entry);
            }
        }
        return promoted;
    }

    let mut scored: Vec<(u8, usize, usize, PaletteEntry)> = all
        .into_iter()
        .enumerate()
        .filter_map(|(ord, mut entry)| {
            let combined = format!("{} {} {}", entry.label, entry.hint, entry.category);
            let score = fuzzy_score(&entry.label, q)
                .or_else(|| fuzzy_score(&combined, q))?;
            let mru_rank = mru
                .iter()
                .position(|a| *a == entry.action)
                .inspect(|_| {
                    entry.category = "最近";
                })
                .unwrap_or(usize::MAX);
            Some((score, mru_rank, ord, entry))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    scored.into_iter().map(|(_, _, _, e)| e).collect()
}

/// Fuzzy-filter and rank project file paths, prioritizing exact basename matches over path matches.
pub fn filter_project_files<'a>(files: &'a [String], query: &str) -> Vec<&'a str> {
    let q = query.trim();
    if q.is_empty() {
        return files.iter().map(std::string::String::as_str).collect();
    }
    let mut scored: Vec<(u8, usize, &str)> = files
        .iter()
        .enumerate()
        .filter_map(|(ord, path)| {
            let base = path.rsplit('/').next().unwrap_or(path);
            let base_score = fuzzy_score(base, q).map(|s| s.saturating_add(1));
            let full_score = fuzzy_score(path, q);
            let best = match (base_score, full_score) {
                (Some(a), Some(b)) => a.max(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => return None,
            };
            Some((best, ord, path.as_str()))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.2.len().cmp(&b.2.len()))
            .then_with(|| a.1.cmp(&b.1))
    });
    scored.into_iter().map(|(_, _, p)| p).collect()
}

/// Toggle a relative file path in the FilePicker multi-selection list, preserving insertion order.
/// Returns `true` if added, `false` if removed.
pub fn toggle_picked_file(picked: &mut Vec<String>, rel: &str) -> bool {
    if let Some(pos) = picked.iter().position(|p| p == rel) {
        picked.remove(pos);
        false
    } else {
        picked.push(rel.to_string());
        true
    }
}

/// Format one or more relative file paths as Coding Agent `@` context references (`@a @b `),
/// quoting paths that contain whitespace (`@"dir/my file.rs"`).
pub fn format_file_refs_for_inject(rels: &[String]) -> String {
    if rels.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for rel in rels {
        if rel.chars().any(char::is_whitespace) {
            out.push_str("@\"");
            out.push_str(rel);
            out.push_str("\" ");
        } else {
            out.push('@');
            out.push_str(rel);
            out.push(' ');
        }
    }
    out
}

pub fn filter_snippets<'a>(snippets: &'a [PromptSnippet], query: &str) -> Vec<&'a PromptSnippet> {
    let q = query.trim();
    if q.is_empty() {
        return snippets.iter().collect();
    }
    let mut scored: Vec<(u8, usize, &PromptSnippet)> = snippets
        .iter()
        .enumerate()
        .filter_map(|(ord, s)| {
            let t_score = fuzzy_score(&s.title, q).map(|v| v.saturating_add(1));
            let b_score = fuzzy_score(&s.body, q);
            let best = match (t_score, b_score) {
                (Some(a), Some(b)) => a.max(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => return None,
            };
            Some((best, ord, s))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, s)| s).collect()
}

pub const CONTEXT_MENU_COUNT: usize = 11;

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
        "导出为 Markdown (Export · E)",
        "同目录分叉新 Agent (Fork · F)",
        "分屏对比打开 (Split · V)",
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
    let x = frame.x.saturating_add(frame.width.saturating_sub(w) / 2);
    let y = frame.y.saturating_add(frame.height.saturating_sub(h) / 2);
    let modal = Rect::new(x, y, w, h);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom { 1 } else { 0 };
    let save_x = modal.x.saturating_add(4).min(modal_right);
    let save_w = 17.min(modal.width.saturating_sub(6)).min(modal_right.saturating_sub(save_x));
    let save_btn = Rect::new(save_x, btn_y, save_w, if save_w > 0 { btn_h } else { 0 });
    let cancel_x = save_btn.x.saturating_add(save_btn.width).saturating_add(4).min(modal_right);
    let cancel_w = 15
        .min(modal.width.saturating_sub(save_btn.width.saturating_add(8)))
        .min(modal_right.saturating_sub(cancel_x));
    let cancel_btn = Rect::new(cancel_x, btn_y, cancel_w, if cancel_w > 0 { btn_h } else { 0 });
    (modal, save_btn, cancel_btn)
}

pub fn help_modal_rects(frame: Rect) -> (Rect, Rect, Rect) {
    let modal = centered_rect(76, 82, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom { 1 } else { 0 };
    let avail_w = modal.width.saturating_sub(4);
    let gap = if avail_w >= 40 { 3 } else { 1 };
    let log_w = 21.min(avail_w);
    let close_w = 16.min(avail_w.saturating_sub(log_w + gap));
    let group_w = log_w + gap + close_w;
    let start_x = modal
        .x
        .saturating_add(modal.width.saturating_sub(group_w) / 2)
        .min(modal_right);
    let log_w = log_w.min(modal_right.saturating_sub(start_x));
    let changelog_btn = Rect::new(start_x, btn_y, log_w, if log_w > 0 { btn_h } else { 0 });
    let close_x = start_x.saturating_add(log_w + gap).min(modal_right);
    let close_w = close_w.min(modal_right.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });
    (modal, changelog_btn, close_btn)
}

#[derive(Debug, Clone, Copy)]
pub struct ChangelogModalRects {
    pub modal: Rect,
    pub search: Rect,
    pub list: Rect,
    pub detail: Rect,
    pub copy_btn: Rect,
    pub close_btn: Rect,
}

pub fn changelog_modal_rects(frame: Rect) -> ChangelogModalRects {
    let modal = centered_rect(86, 82, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);

    let search_y = modal.y.saturating_add(1).min(modal_bottom);
    let search_h = if search_y < modal_bottom { 1 } else { 0 };
    let search = Rect::new(inner_x, search_y, inner_w, search_h);

    let body_y = search_y.saturating_add(search_h + 1).min(modal_bottom);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let body_bottom = btn_y.saturating_sub(1).max(body_y);
    let body_h = body_bottom.saturating_sub(body_y);

    let (list, detail) = if inner_w >= 62 {
        let left_w = ((inner_w as u32 * 30) / 100) as u16;
        let left_w = left_w.clamp(22.min(inner_w), 28.min(inner_w));
        let lr = Rect::new(inner_x, body_y, left_w, body_h);
        let dx = inner_x.saturating_add(left_w + 1).min(right_edge);
        let dw = right_edge.saturating_sub(dx);
        let dr = Rect::new(dx, body_y, dw, body_h);
        (lr, dr)
    } else {
        let top_h = (body_h / 3).max(2.min(body_h));
        let lr = Rect::new(inner_x, body_y, inner_w, top_h);
        let dy = body_y.saturating_add(top_h + 1).min(body_bottom);
        let dh = body_bottom.saturating_sub(dy);
        let dr = Rect::new(inner_x, dy, inner_w, dh);
        (lr, dr)
    };

    let btn_h = if btn_y < modal_bottom { 1 } else { 0 };
    let copy_x = inner_x.saturating_add(1).min(right_edge);
    let copy_w = 24.min(right_edge.saturating_sub(copy_x));
    let copy_btn = Rect::new(copy_x, btn_y, copy_w, if copy_w > 0 { btn_h } else { 0 });

    let min_close_x = copy_x.saturating_add(copy_w + 1).min(right_edge);
    let close_w = 14.min(right_edge.saturating_sub(min_close_x));
    let close_x = right_edge.saturating_sub(close_w + 1).max(min_close_x);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });

    ChangelogModalRects {
        modal,
        search,
        list,
        detail,
        copy_btn,
        close_btn,
    }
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

pub struct SettingsModalRects {
    pub modal: Rect,
    pub tabs: [Rect; 3],
    pub fields: [Rect; 11],
    pub reset_btns: [Rect; 11],
    pub preview_bar: Rect,
    pub banner_browse_btn: Rect,
    pub wallpaper_browse_btn: Rect,
    pub save_btn: Rect,
    pub cancel_btn: Rect,
}

#[cfg(test)]
pub fn settings_modal_rects(frame: Rect) -> SettingsModalRects {
    settings_modal_rects_for_tab(frame, 0)
}

#[cfg(test)]
pub fn settings_modal_rects_for_tab(frame: Rect, tab: usize) -> SettingsModalRects {
    settings_modal_rects_ex(frame, tab, [false; 11])
}

pub fn settings_modal_rects_for_modal(frame: Rect, sm: &SettingsModal) -> SettingsModalRects {
    settings_modal_rects_ex(frame, sm.tab, sm.modified_mask())
}

fn settings_modal_rects_ex(
    frame: Rect,
    tab: usize,
    modified: [bool; 11],
) -> SettingsModalRects {
    let modal = centered_rect(78, 78, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);

    let tab_y = modal.y.saturating_add(1).min(modal_bottom);
    let tab_h = if tab_y < modal_bottom && modal.height >= 6 {
        1
    } else {
        0
    };
    let mut tabs = [Rect::default(); 3];
    let mut tx = inner_x.saturating_add(1);
    for (i, label) in SettingsModal::TAB_LABELS.iter().enumerate() {
        let tw = (unicode_width::UnicodeWidthStr::width(*label) as u16 + 8)
            .min(right_edge.saturating_sub(tx));
        if tw >= 4 && tab_h > 0 {
            tabs[i] = Rect::new(tx, tab_y, tw, tab_h);
            tx = tx.saturating_add(tw + 1);
        }
    }

    let mut fields = [Rect::default(); 11];
    let mut reset_btns = [Rect::default(); 11];
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let content_top = tab_y.saturating_add(if tab_h > 0 { 2 } else { 1 }).min(modal_bottom);
    let step: u16 = if btn_y.saturating_sub(content_top) >= 10 {
        2
    } else {
        1
    };
    let active_fields = SettingsModal::tab_fields(tab);
    let mut last_fy = content_top;
    for (row_idx, &fi) in active_fields.iter().enumerate() {
        let fy = content_top.saturating_add((row_idx as u16) * step);
        if fy < btn_y.saturating_sub(1) {
            let r = Rect::new(inner_x, fy, inner_w, 1);
            fields[fi] = r;
            let min_w = if fi == 7 || fi == 8 { 46 } else { 30 };
            if modified[fi] && r.width >= min_w {
                let rw: u16 = 10;
                let rx = r.x.saturating_add(r.width.saturating_sub(rw + 1));
                reset_btns[fi] = Rect::new(rx, r.y, rw, 1);
            }
            last_fy = fy;
        }
    }

    let preview_bar = if tab == 1 && last_fy.saturating_add(2) < btn_y && inner_w >= 20 {
        Rect::new(
            inner_x.saturating_add(2).min(right_edge),
            last_fy.saturating_add(2),
            inner_w.saturating_sub(4),
            1,
        )
    } else {
        Rect::default()
    };

    let browse_rect = |r: Rect, reset_r: Rect| -> Rect {
        if r.height > 0 && r.width >= 32 {
            let bw: u16 = 14;
            let anchor_right = if reset_r.width > 0 {
                reset_r.x.saturating_sub(1)
            } else {
                r.x.saturating_add(r.width.saturating_sub(1))
            };
            let bx = anchor_right.saturating_sub(bw);
            if bx > r.x + 12 {
                Rect::new(bx, r.y, bw, 1)
            } else {
                Rect::default()
            }
        } else {
            Rect::default()
        }
    };
    let banner_browse_btn = browse_rect(fields[7], reset_btns[7]);
    let wallpaper_browse_btn = browse_rect(fields[8], reset_btns[8]);
    let btn_h = if btn_y < modal_bottom && inner_w > 0 {
        1
    } else {
        0
    };
    let save_x = modal.x.saturating_add(3).min(right_edge);
    let save_w = 17.min(right_edge.saturating_sub(save_x));
    let save_btn = Rect::new(save_x, btn_y, save_w, if save_w > 0 { btn_h } else { 0 });
    let cancel_x = save_x.saturating_add(save_w + 2).min(right_edge);
    let cancel_w = 15.min(right_edge.saturating_sub(cancel_x));
    let cancel_btn = Rect::new(
        cancel_x,
        btn_y,
        cancel_w,
        if cancel_w > 0 { btn_h } else { 0 },
    );
    SettingsModalRects {
        modal,
        tabs,
        fields,
        reset_btns,
        preview_bar,
        banner_browse_btn,
        wallpaper_browse_btn,
        save_btn,
        cancel_btn,
    }
}

#[derive(Debug, Clone)]
pub struct SettingsModal {
    pub tab: usize,
    pub field: usize,
    pub workspace_dir: String,
    pub default_harness: String,
    pub naming_mode: NamingMode,
    pub custom_base_url: String,
    pub custom_model: String,
    pub custom_api_key_env: String,
    pub theme: String,
    pub banner_image: String,
    pub wallpaper_image: String,
    pub wallpaper_opacity: u8,
    pub desktop_notifications: bool,
    /// Some(0..=10) = field row hover, Some(20) = save, Some(21) = cancel,
    /// Some(22) = banner browse btn, Some(23) = wallpaper browse btn,
    /// Some(30..=32) = tab hover, Some(40..=50) = per-field reset btn hover
    pub hover_target: Option<u8>,
}

impl SettingsModal {
    pub const TAB_LABELS: [&'static str; 3] = ["常规", "外观与壁纸", "引擎与命名"];

    pub fn tab_fields(tab: usize) -> &'static [usize] {
        match tab % 3 {
            0 => &[0, 1, 10],
            1 => &[6, 7, 8, 9],
            _ => &[2, 3, 4, 5],
        }
    }

    pub fn set_tab(&mut self, tab: usize) {
        self.tab = tab % 3;
        let active = Self::tab_fields(self.tab);
        if !active.contains(&self.field) {
            self.field = active[0];
        }
    }

    pub fn step_field(&mut self, delta: isize) {
        let active = Self::tab_fields(self.tab);
        let pos = active.iter().position(|&f| f == self.field).unwrap_or(0) as isize;
        let len = active.len() as isize;
        let next = ((pos + delta).rem_euclid(len)) as usize;
        self.field = active[next];
    }

    pub fn is_field_modified(&self, field: usize) -> bool {
        let def = QcinConfig::default();
        match field {
            0 => self.workspace_dir.trim() != def.workspace_dir.trim(),
            1 => self.default_harness.trim() != def.default_harness.trim(),
            2 => self.naming_mode != def.naming.mode,
            3 => self.custom_base_url.trim() != def.naming.custom_base_url.trim(),
            4 => self.custom_model.trim() != def.naming.custom_model.trim(),
            5 => self.custom_api_key_env.trim() != def.naming.custom_api_key_env.trim(),
            6 => !self.theme.trim().eq_ignore_ascii_case(def.theme.trim()),
            7 => self.banner_image.trim() != def.banner_image.trim(),
            8 => self.wallpaper_image.trim() != def.wallpaper_image.trim(),
            9 => self.wallpaper_opacity != def.wallpaper_opacity,
            10 => self.desktop_notifications != def.desktop_notifications,
            _ => false,
        }
    }

    pub fn reset_field_to_default(&mut self, field: usize) -> &'static str {
        let def = QcinConfig::default();
        match field {
            0 => {
                self.workspace_dir = def.workspace_dir;
                "工作目录"
            }
            1 => {
                self.default_harness = def.default_harness;
                "默认引擎"
            }
            2 => {
                self.naming_mode = def.naming.mode;
                "命名模式"
            }
            3 => {
                self.custom_base_url = def.naming.custom_base_url;
                "自定义地址"
            }
            4 => {
                self.custom_model = def.naming.custom_model;
                "自定义模型"
            }
            5 => {
                self.custom_api_key_env = def.naming.custom_api_key_env;
                "API Key 环境变量"
            }
            6 => {
                self.theme = def.theme;
                "配色主题"
            }
            7 => {
                self.banner_image = def.banner_image;
                "启动图"
            }
            8 => {
                self.wallpaper_image = def.wallpaper_image;
                "背景壁纸"
            }
            9 => {
                self.wallpaper_opacity = def.wallpaper_opacity;
                "壁纸融合度"
            }
            10 => {
                self.desktop_notifications = def.desktop_notifications;
                "桌面通知"
            }
            _ => "选项",
        }
    }

    pub fn modified_mask(&self) -> [bool; 11] {
        let mut mask = [false; 11];
        for (i, slot) in mask.iter_mut().enumerate() {
            *slot = self.is_field_modified(i);
        }
        mask
    }

    pub fn tab_has_modifications(&self, tab: usize) -> bool {
        Self::tab_fields(tab).iter().any(|&fi| self.is_field_modified(fi))
    }

    pub fn from_config(cfg: &QcinConfig) -> Self {
        Self {
            tab: 0,
            field: 0,
            workspace_dir: cfg.workspace_dir.clone(),
            default_harness: cfg.default_harness.clone(),
            naming_mode: cfg.naming.mode.clone(),
            custom_base_url: cfg.naming.custom_base_url.clone(),
            custom_model: cfg.naming.custom_model.clone(),
            custom_api_key_env: cfg.naming.custom_api_key_env.clone(),
            theme: cfg.theme.clone(),
            banner_image: cfg.banner_image.clone(),
            wallpaper_image: cfg.wallpaper_image.clone(),
            wallpaper_opacity: cfg.wallpaper_opacity,
            desktop_notifications: cfg.desktop_notifications,
            hover_target: None,
        }
    }

    #[cfg(test)]
    pub fn field_count() -> usize {
        11
    }
}

pub struct SubshellRender<'a> {
    pub title: &'a str,
    pub dir_display: &'a str,
    pub runtime: &'a SessionRuntime,
    /// Some(1)=kill, Some(2)=inject to agent, Some(3)=copy output, Some(4)=hide to background
    pub hover_btn: Option<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct SubshellModalRects {
    pub modal: Rect,
    pub copy_btn: Rect,
    pub inject_btn: Rect,
    pub hide_btn: Rect,
    pub close_btn: Rect,
    pub inner: Rect,
}

pub fn subshell_modal_rects(main_pane: Rect) -> SubshellModalRects {
    let w = ((main_pane.width as u32 * 88) / 100) as u16;
    let w = w.max(40.min(main_pane.width)).min(main_pane.width.saturating_sub(2).max(1));
    let h = ((main_pane.height as u32 * 74) / 100) as u16;
    let h = h.max(10.min(main_pane.height)).min(main_pane.height.saturating_sub(2).max(1));
    let x = main_pane.x + main_pane.width.saturating_sub(w) / 2;
    let y = main_pane.y + main_pane.height.saturating_sub(h) / 2;
    let modal = Rect::new(x, y, w, h);
    let btn_h = if modal.height > 0 { 1 } else { 0 };
    let modal_right = modal.x.saturating_add(modal.width);
    let left_floor = modal.x.saturating_add(1).min(modal_right);

    let close_w = 10u16.min(modal.width.saturating_sub(2));
    let close_x = modal_right.saturating_sub(close_w + 1).max(left_floor);
    let close_w = close_w.min(modal_right.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, modal.y, close_w, if close_w >= 6 { btn_h } else { 0 });

    let hide_limit = close_x.saturating_sub(1).max(left_floor);
    let hide_w = 10u16.min(hide_limit.saturating_sub(left_floor));
    let hide_x = hide_limit.saturating_sub(hide_w).max(left_floor);
    let hide_btn = Rect::new(hide_x, modal.y, hide_w, if hide_w >= 8 { btn_h } else { 0 });

    let inject_limit = hide_x.saturating_sub(1).max(left_floor);
    let inject_w = 14u16.min(inject_limit.saturating_sub(left_floor));
    let inject_x = inject_limit.saturating_sub(inject_w).max(left_floor);
    let inject_btn = Rect::new(inject_x, modal.y, inject_w, if inject_w >= 10 { btn_h } else { 0 });

    let copy_limit = inject_x.saturating_sub(1).max(left_floor);
    let copy_w = 12u16.min(copy_limit.saturating_sub(left_floor));
    let copy_x = copy_limit.saturating_sub(copy_w).max(left_floor);
    let copy_btn = Rect::new(copy_x, modal.y, copy_w, if copy_w >= 10 { btn_h } else { 0 });

    let inner = Rect::new(
        modal.x.saturating_add(1).min(modal_right),
        modal.y.saturating_add(1).min(modal.y.saturating_add(modal.height)),
        modal.width.saturating_sub(2),
        modal.height.saturating_sub(2),
    );
    SubshellModalRects {
        modal,
        copy_btn,
        inject_btn,
        hide_btn,
        close_btn,
        inner,
    }
}

pub fn scrollback_jump_label(offset: usize) -> String {
    format!(" ↑{offset}行 · ↓回底 ")
}

/// Bottom-right floating HUD pill shown when a live PTY or subshell is scrolled up into history.
pub fn scrollback_jump_pill_rect(area: Rect, offset: usize) -> Rect {
    if offset == 0 || area.width < 16 || area.height < 2 {
        return Rect::default();
    }
    let label = scrollback_jump_label(offset);
    let w = (unicode_width::UnicodeWidthStr::width(label.as_str()) as u16).min(area.width);
    if w < 10 {
        return Rect::default();
    }
    let x = area
        .x
        .saturating_add(area.width.saturating_sub(w.saturating_add(1)))
        .max(area.x);
    let y = area.y.saturating_add(area.height.saturating_sub(1));
    Rect::new(x, y, w.min(area.x + area.width - x), 1)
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
    pub custom_themes: &'a BTreeMap<String, CustomThemeConfig>,
    pub sessions: &'a [SessionItem],
    pub visible_indices: &'a [usize],
    pub session_filter: SessionFilter,
    pub sidebar_filter_hover: Option<u8>,
    pub sidebar_footer_hover: Option<u8>,
    pub search_active: bool,
    pub search_query: &'a str,
    pub active_view: ActiveView,
    pub focus: FocusPane,
    pub sidebar_visible: bool,
    pub sidebar_width: u16,
    pub sidebar_scroll: usize,
    pub draft: &'a DraftInput,
    pub draft_attachments: &'a [DraftAttachment],
    pub draft_banner: &'a RenderedBanner,
    pub wallpaper_grid: Option<&'a HalfBlockGrid>,
    pub use_kitty_wallpaper: bool,
    pub draft_harness: &'a str,
    pub harness_profile: &'a HarnessProfile,
    pub slash_query: Option<&'a str>,
    pub slash_selected: usize,
    pub slash_scroll: usize,
    pub draft_history_pos: Option<(usize, usize)>,
    pub draft_hover_btn: Option<u8>,
    pub header_shell_hovered: bool,
    pub header_sleep_hovered: bool,
    pub header_urgent_hovered: bool,
    pub header_diff_hovered: bool,
    pub header_queue_hovered: bool,
    pub header_profile_hovered: bool,
    pub active_profile: Option<&'a str>,
    pub dormant_wake_hovered: bool,
    pub split_session: Option<usize>,
    pub split_focus_secondary: bool,
    pub split_ratio_pct: u8,
    pub split_close_hovered: bool,
    pub split_relay_hovered: bool,
    pub split_dormant_wake_hovered: bool,
    pub session_elapsed: &'a HashMap<String, u64>,
    pub queue_badges: &'a HashMap<String, (usize, bool)>,
    pub queue_items: &'a [QueuedPrompt],
    pub queue_paused: bool,
    pub queue_pause_reason: Option<&'a str>,
    pub active_git_branch: Option<&'a str>,
    pub subshell: Option<SubshellRender<'a>>,
    pub subshell_bg_running: bool,
    /// 0 = none, 1 = primary PTY, 2 = secondary split PTY, 3 = subshell
    pub scrollback_jump_hovered: u8,
    pub pty_selection: Option<PtySelection>,
    pub scrollback_lines: &'a [ScrollbackLine],
    pub import_candidates: &'a [ImportableConversation],
    pub swarm_entries: &'a [SwarmEntry],
    pub media_candidates: &'a [MediaCandidate],
    pub media_halfblock: Option<&'a HalfBlockGrid>,
    pub git_diff: &'a GitDiffSnapshot,
    pub git_commits: &'a [GitCommitEntry],
    pub git_diff_lines: &'a [String],
    pub dir_candidates: &'a [DirCandidate],
    pub project_files: &'a [String],
    pub recent_palette_actions: &'a [PaletteAction],
    pub snippets: &'a [PromptSnippet],
    pub custom_snippets: &'a [PromptSnippet],
    pub profiles: &'a [WorkspaceProfile],
    pub code_blocks: &'a [ExtractedCodeBlock],
    pub dormant_preview: &'a [PreviewTurn],
    pub naming_in_progress: Option<u128>,
    pub status_toast: Option<&'a str>,
    pub has_unseen_changelog: bool,
    pub modal: &'a ModalState,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DraftGeometry {
    pub top_bar: Rect,
    pub bottom_bar: Rect,
    pub banner_area: Option<Rect>,
    pub title_row: Option<Rect>,
    pub card: Rect,
    pub text_area: Rect,
    pub attachments_row: Option<Rect>,
    pub footer_area: Rect,
    pub harness_btn: Rect,
    pub hist_prev_btn: Rect,
    pub hist_next_btn: Rect,
    pub submit_btn: Rect,
    pub hint_row: Rect,
    pub slash_popup: Option<Rect>,
    pub slash_list_area: Option<Rect>,
}

#[cfg(test)]
pub fn compute_draft_geometry(
    main_pane: Rect,
    visual_text_lines: usize,
    history_browsing: bool,
    slash_item_count: Option<usize>,
) -> DraftGeometry {
    compute_draft_geometry_ex(
        main_pane,
        visual_text_lines,
        history_browsing,
        slash_item_count,
        0,
        false,
    )
}

pub fn compute_draft_geometry_ex(
    main_pane: Rect,
    visual_text_lines: usize,
    history_browsing: bool,
    slash_item_count: Option<usize>,
    banner_rows: u16,
    has_attachments: bool,
) -> DraftGeometry {
    let top_bar = Rect::new(
        main_pane.x,
        main_pane.y,
        main_pane.width,
        1u16.min(main_pane.height),
    );
    let bottom_bar = if main_pane.height >= 3 {
        Rect::new(
            main_pane.x,
            main_pane.y + main_pane.height - 1,
            main_pane.width,
            1,
        )
    } else {
        Rect::default()
    };

    let body_y = main_pane.y + top_bar.height;
    let body_h = main_pane.height.saturating_sub(top_bar.height + bottom_bar.height);
    let body = Rect::new(main_pane.x, body_y, main_pane.width, body_h);
    if body.width == 0 || body.height == 0 {
        return DraftGeometry {
            top_bar,
            bottom_bar,
            ..DraftGeometry::default()
        };
    }

    let card_w = ((body.width as u32 * 84) / 100) as u16;
    let card_w = card_w
        .min(84)
        .max(36u16.min(body.width.saturating_sub(2)))
        .min(body.width)
        .max(1);
    let card_x = body.x + body.width.saturating_sub(card_w) / 2;

    let (top_pad, gap, bottom_pad) = if body.height >= 12 {
        (1u16, 1u16, 1u16)
    } else if body.height >= 8 {
        (1, 0, 0)
    } else {
        (0, 0, 0)
    };
    let attach_h: u16 = if has_attachments && body.height >= 6 {
        1
    } else {
        0
    };
    let footer_h = 1u16;
    let chrome = top_pad + gap + attach_h + footer_h + bottom_pad;
    let max_text_rows = body.height.saturating_sub(chrome + 3).clamp(1, 7);
    let text_rows = (visual_text_lines as u16).clamp(2u16.min(max_text_rows), max_text_rows);
    let card_h = (text_rows + chrome).min(body.height.saturating_sub(1).max(1));

    let show_banner = banner_rows > 0 && body.height >= card_h + banner_rows + 4;
    let avail_y = if show_banner {
        body.height.saturating_sub(card_h + banner_rows + 2)
    } else {
        body.height.saturating_sub(card_h + 1)
    };
    let (banner_area, card_y) = if show_banner {
        let top_margin = avail_y * 35 / 100;
        let by = body.y + top_margin;
        let cy = by + banner_rows + 1;
        (Some(Rect::new(card_x, by, card_w, banner_rows)), cy)
    } else {
        let cy = body.y + (avail_y * 36 / 100);
        (None, cy)
    };
    let card = Rect::new(card_x, card_y, card_w, card_h);

    let title_row = if banner_area.is_none() && card_y >= body.y + 2 && card_w >= 4 {
        Some(Rect::new(card_x, card_y - 2, card_w, 1))
    } else {
        None
    };

    let pad_l = 2u16.min(card_w.saturating_sub(1));
    let pad_r = 1u16.min(card_w.saturating_sub(pad_l));
    let inner_x = card_x + pad_l;
    let inner_w = card_w.saturating_sub(pad_l + pad_r);

    let footer_y = card_y + card_h.saturating_sub(1 + bottom_pad);
    let footer_area = if inner_w > 0 && footer_y >= card_y && footer_y < card_y + card_h {
        Rect::new(inner_x, footer_y, inner_w, 1)
    } else {
        Rect::default()
    };

    let attachments_row = if attach_h > 0 && inner_w > 0 && footer_y > card_y {
        Some(Rect::new(inner_x, footer_y - 1, inner_w, 1))
    } else {
        None
    };

    let text_y = (card_y + top_pad).min(card_y + card_h.saturating_sub(1));
    let avail_text_h = (card_y + card_h)
        .saturating_sub(text_y + attach_h + footer_h + bottom_pad)
        .max(1);
    let text_area = if inner_w > 0 && card_h > 0 {
        Rect::new(inner_x, text_y, inner_w, text_rows.min(avail_text_h))
    } else {
        Rect::default()
    };

    let harness_w = 16u16.min(footer_area.width);
    let harness_btn = Rect::new(footer_area.x, footer_area.y, harness_w, footer_area.height);
    let submit_w = 8u16.min(footer_area.width);
    let submit_btn = Rect::new(
        footer_area.x + footer_area.width.saturating_sub(submit_w),
        footer_area.y,
        submit_w,
        footer_area.height,
    );
    let (hist_prev_btn, hist_next_btn) =
        if history_browsing && footer_area.width >= harness_w + submit_w + 14 {
            let right_end = submit_btn.x.saturating_sub(1);
            let next_btn = Rect::new(right_end.saturating_sub(3), footer_area.y, 3, 1);
            let prev_btn = Rect::new(next_btn.x.saturating_sub(11), footer_area.y, 3, 1);
            (prev_btn, next_btn)
        } else {
            (Rect::default(), Rect::default())
        };

    let hint_row = if card_y + card_h < body.y + body.height {
        Rect::new(card_x, card_y + card_h, card_w, 1)
    } else {
        Rect::default()
    };

    let (slash_popup, slash_list_area) = if let Some(n) = slash_item_count {
        let desired_h: u16 = if n == 0 {
            3
        } else {
            (n.min(8) as u16) + 2
        };
        let below_y = card_y + card_h;
        let avail_below = (body.y + body.height).saturating_sub(below_y);
        let avail_above = card_y.saturating_sub(body.y);
        let pop = if avail_below >= 4 {
            let h = desired_h.min(avail_below);
            Some(Rect::new(card_x, below_y, card_w, h))
        } else if avail_above >= 4 {
            let h = desired_h.min(avail_above);
            Some(Rect::new(card_x, card_y - h, card_w, h))
        } else {
            None
        };
        let list = pop.map(|p| Rect::new(p.x, p.y + 1, p.width, p.height.saturating_sub(2)));
        (pop, list)
    } else {
        (None, None)
    };

    DraftGeometry {
        top_bar,
        bottom_bar,
        banner_area,
        title_row,
        card,
        text_area,
        attachments_row,
        footer_area,
        harness_btn,
        hist_prev_btn,
        hist_next_btn,
        submit_btn,
        hint_row,
        slash_popup,
        slash_list_area,
    }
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
    pub header_profile_btn: Rect,
    pub header_queue_btn: Rect,
    pub header_diff_btn: Rect,
    pub header_urgent_btn: Rect,
    pub header_sleep_btn: Rect,
    pub header_shell_btn: Rect,
    pub split_divider_x: u16,
    pub split_header: Rect,
    pub split_relay_btn: Rect,
    pub split_close_btn: Rect,
    pub split_pty_area: Rect,
    pub split_dormant_wake_btn: Rect,
    pub draft_card: Rect,
    pub draft_harness_btn: Rect,
    pub draft_hist_prev_btn: Rect,
    pub draft_hist_next_btn: Rect,
    pub draft_submit_btn: Rect,
    pub draft_version_btn: Rect,
    pub draft_attach_btns: [Rect; 6],
    pub draft_slash_popup: Rect,
    pub draft_slash_list: Rect,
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
    /// Viewport rect for Kitty Graphics DIY start-screen banner in Draft view.
    pub kitty_banner_rect: Option<Rect>,
    /// Viewport rect for native Kitty/Ghostty HD wallpaper layer (`z = -1073741825`).
    pub kitty_wallpaper_rect: Option<Rect>,
}

pub fn compute_split_areas(main_pane: Rect, split_ratio_pct: u8) -> Option<(Rect, u16, Rect)> {
    if main_pane.width < 60 || main_pane.height < 4 {
        return None;
    }
    let pct = split_ratio_pct.clamp(25, 75) as u32;
    let max_left = main_pane.width.saturating_sub(27) as u32;
    let left_w = ((main_pane.width as u32 * pct) / 100).clamp(26, max_left.max(26)) as u16;
    let divider_x = main_pane.x.saturating_add(left_w);
    let right_x = divider_x.saturating_add(1);
    let right_w = main_pane.x.saturating_add(main_pane.width).saturating_sub(right_x);
    if right_w < 20 {
        return None;
    }
    Some((
        Rect::new(main_pane.x, main_pane.y, left_w, main_pane.height),
        divider_x,
        Rect::new(right_x, main_pane.y, right_w, main_pane.height),
    ))
}

fn compute_pane_header_and_pty(pane: Rect) -> (Rect, Rect, Rect, Rect, Rect, Rect, Rect) {
    let header_toggle_btn = if pane.width >= 4 && pane.height >= 1 {
        Rect::new(pane.x, pane.y, 3, 1)
    } else {
        Rect::default()
    };
    let header_shell_btn = if pane.width >= 32 && pane.height >= 1 {
        Rect::new(pane.x + pane.width - 10, pane.y, 10, 1)
    } else {
        Rect::default()
    };
    let header_sleep_btn = if pane.width >= 48 && pane.height >= 1 {
        Rect::new(header_shell_btn.x.saturating_sub(9), pane.y, 9, 1)
    } else {
        Rect::default()
    };
    let header_urgent_btn = if pane.width >= 64 && pane.height >= 1 {
        Rect::new(header_sleep_btn.x.saturating_sub(12), pane.y, 12, 1)
    } else {
        Rect::default()
    };
    let header_diff_btn = if pane.width >= 76 && pane.height >= 1 {
        Rect::new(header_urgent_btn.x.saturating_sub(8), pane.y, 8, 1)
    } else {
        Rect::default()
    };
    let header_queue_btn = if pane.width >= 86 && pane.height >= 1 {
        Rect::new(header_diff_btn.x.saturating_sub(8), pane.y, 8, 1)
    } else if pane.width >= 56 && pane.height >= 1 && header_diff_btn.width == 0 {
        Rect::new(header_urgent_btn.x.saturating_sub(8).max(pane.x + 12), pane.y, 8, 1)
    } else {
        Rect::default()
    };
    let pty_area = if pane.height > 1 {
        Rect {
            x: pane.x,
            y: pane.y + 1,
            width: pane.width,
            height: pane.height - 1,
        }
    } else {
        pane
    };
    (
        header_toggle_btn,
        header_queue_btn,
        header_diff_btn,
        header_urgent_btn,
        header_sleep_btn,
        header_shell_btn,
        pty_area,
    )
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
    ) = if sidebar.width >= 3 && sidebar.height >= 6 {
        let inner_x = sidebar.x;
        let inner_w = sidebar.width - 1;
        let new_btn = Rect::new(inner_x, sidebar.y + 1, inner_w, 1);
        let filter_y = sidebar.y + 2;
        let third = (inner_w / 3).max(1);
        let f0 = Rect::new(inner_x, filter_y, third.min(inner_w), 1);
        let f1 = Rect::new(
            inner_x + f0.width,
            filter_y,
            third.min(inner_w.saturating_sub(f0.width)),
            1,
        );
        let f2 = Rect::new(
            inner_x + f0.width + f1.width,
            filter_y,
            inner_w.saturating_sub(f0.width + f1.width),
            1,
        );
        let search_h: u16 = if search_active { 1 } else { 0 };
        let list_y = sidebar.y + 3 + search_h;
        let fy = sidebar.y + sidebar.height - 1;
        let list_bottom = if sidebar.height >= 8 { fy - 1 } else { fy };
        let list_h = list_bottom.saturating_sub(list_y);
        let list_area = Rect::new(inner_x, list_y, inner_w, list_h);
        let fw0 = third.min(inner_w);
        let fw1 = third.min(inner_w.saturating_sub(fw0));
        let fw2 = inner_w.saturating_sub(fw0 + fw1);
        let import_btn = Rect::new(inner_x, fy, fw0, 1);
        let settings_btn = Rect::new(inner_x + fw0, fy, fw1, 1);
        let help_btn = Rect::new(inner_x + fw0 + fw1, fy, fw2, 1);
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

    let (
        header_toggle_btn,
        header_queue_btn,
        header_diff_btn,
        header_urgent_btn,
        header_sleep_btn,
        header_shell_btn,
        pty_area,
    ) = compute_pane_header_and_pty(main_pane);

    let dg = compute_draft_geometry_ex(main_pane, 2, false, None, 0, false);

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
        header_profile_btn: Rect::default(),
        header_queue_btn,
        header_diff_btn,
        header_urgent_btn,
        header_sleep_btn,
        header_shell_btn,
        split_divider_x: 0,
        split_header: Rect::default(),
        split_relay_btn: Rect::default(),
        split_close_btn: Rect::default(),
        split_pty_area: Rect::default(),
        split_dormant_wake_btn: Rect::default(),
        draft_card: dg.card,
        draft_harness_btn: dg.harness_btn,
        draft_hist_prev_btn: dg.hist_prev_btn,
        draft_hist_next_btn: dg.hist_next_btn,
        draft_submit_btn: dg.submit_btn,
        draft_version_btn: Rect::default(),
        draft_attach_btns: [Rect::default(); 6],
        draft_slash_popup: dg.slash_popup.unwrap_or_default(),
        draft_slash_list: dg.slash_list_area.unwrap_or_default(),
        pty_area,
        ime_anchor: None,
        kitty_preview_rect: None,
        kitty_banner_rect: None,
        kitty_wallpaper_rect: None,
        dormant_wake_btn: Rect::default(),
    }
}

pub fn dormant_card_rect(pty_area: Rect) -> Rect {
    if pty_area.width < 20 || pty_area.height < 6 {
        return Rect::default();
    }
    let card_w = (pty_area.width * 84 / 100)
        .clamp(
            24.min(pty_area.width),
            80.min(pty_area.width.saturating_sub(2))
                .max(24.min(pty_area.width)),
        );
    let card_h = (pty_area.height * 76 / 100)
        .clamp(
            6.min(pty_area.height),
            18.min(pty_area.height.saturating_sub(2))
                .max(6.min(pty_area.height)),
        );
    let cx = pty_area.x + pty_area.width.saturating_sub(card_w) / 2;
    let cy = pty_area.y + pty_area.height.saturating_sub(card_h) / 2;
    Rect::new(cx, cy, card_w, card_h)
}

pub fn dormant_wake_btn_rect(pty_area: Rect) -> Rect {
    let card = dormant_card_rect(pty_area);
    if card.width < 12 || card.height < 5 {
        return Rect::default();
    }
    let btn_w = 22.min(card.width.saturating_sub(4));
    let btn_x = card.x + 2.min(card.width.saturating_sub(btn_w));
    let btn_y = card.y + card.height.saturating_sub(2);
    Rect::new(btn_x, btn_y, btn_w, 1)
}

/// Compute `(relay_btn, close_btn)` rects inside a right-hand split pane header row without overlap.
pub fn split_header_btn_rects(right_pane: Rect) -> (Rect, Rect) {
    if right_pane.width == 0 || right_pane.height == 0 {
        return (Rect::default(), Rect::default());
    }
    let close_w = 5u16.min(right_pane.width);
    let close_x = right_pane
        .x
        .saturating_add(right_pane.width.saturating_sub(close_w));
    let close_btn = Rect::new(close_x, right_pane.y, close_w, 1);
    let relay_w = 9u16;
    let relay_btn = if right_pane.width >= close_w.saturating_add(relay_w).saturating_add(9) {
        Rect::new(close_x.saturating_sub(relay_w), right_pane.y, relay_w, 1)
    } else {
        Rect::default()
    };
    (relay_btn, close_btn)
}

/// Resolve `(source_idx, target_idx)` when relaying peer output into the currently focused split pane.
pub fn resolve_split_relay_pair(
    primary: usize,
    secondary: usize,
    focus_secondary: bool,
) -> (usize, usize) {
    if focus_secondary {
        (primary, secondary)
    } else {
        (secondary, primary)
    }
}

pub struct SwarmModalRects {
    pub modal: Rect,
    pub pills: [Rect; 4],
    pub list: Rect,
    pub takeover_btn: Rect,
    pub split_btn: Rect,
    pub handoff_btn: Rect,
    pub refresh_btn: Rect,
    pub close_btn: Rect,
}

pub fn swarm_modal_rects(frame: Rect) -> SwarmModalRects {
    let modal = centered_rect(84, 78, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let filter_y = modal.y.saturating_add(1).min(modal_bottom);
    let filter_h = if filter_y < modal_bottom { 1 } else { 0 };
    let mut pills = [Rect::default(); 4];
    let mut px = inner_x.saturating_add(1).min(right_edge);
    let widths: [u16; 4] = [8, 10, 10, 12];
    for i in 0..4 {
        let avail = right_edge.saturating_sub(px);
        let w = widths[i].min(avail);
        pills[i] = Rect::new(px, filter_y, w, if w > 0 { filter_h } else { 0 });
        px = px.saturating_add(w.saturating_add(1)).min(right_edge);
    }
    let list_y = modal.y.saturating_add(3).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(3));
    let list = Rect::new(inner_x, list_y, inner_w, list_h);
    let btn_y = modal
        .y
        .saturating_add(modal.height.saturating_sub(2))
        .min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 {
        1
    } else {
        0
    };
    let close_w = 12.min(inner_w);
    let close_x = right_edge
        .saturating_sub(close_w + 1)
        .max(inner_x)
        .min(right_edge);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });

    let left_limit = close_x.saturating_sub(1);
    let takeover_x = inner_x.saturating_add(1).min(left_limit);
    let takeover_w = 12.min(left_limit.saturating_sub(takeover_x));
    let takeover_btn = Rect::new(
        takeover_x,
        btn_y,
        takeover_w,
        if takeover_w > 0 { btn_h } else { 0 },
    );
    let split_x = takeover_x
        .saturating_add(takeover_w.saturating_add(1))
        .min(left_limit);
    let split_w = 12.min(left_limit.saturating_sub(split_x));
    let split_btn = Rect::new(
        split_x,
        btn_y,
        split_w,
        if split_w > 0 { btn_h } else { 0 },
    );
    let handoff_x = split_x
        .saturating_add(split_w.saturating_add(1))
        .min(left_limit);
    let handoff_w = 12.min(left_limit.saturating_sub(handoff_x));
    let handoff_btn = Rect::new(
        handoff_x,
        btn_y,
        handoff_w,
        if handoff_w > 0 { btn_h } else { 0 },
    );
    let refresh_x = handoff_x
        .saturating_add(handoff_w.saturating_add(1))
        .min(left_limit);
    let refresh_w = 12.min(left_limit.saturating_sub(refresh_x));
    let refresh_btn = Rect::new(
        refresh_x,
        btn_y,
        refresh_w,
        if refresh_w > 0 { btn_h } else { 0 },
    );
    SwarmModalRects {
        modal,
        pills,
        list,
        takeover_btn,
        split_btn,
        handoff_btn,
        refresh_btn,
        close_btn,
    }
}

pub struct MediaModalRects {
    pub modal: Rect,
    pub list: Rect,
    pub preview: Rect,
    pub shot_btn: Rect,
    pub wallpaper_btn: Rect,
    pub banner_btn: Rect,
    pub refresh_btn: Rect,
    pub close_btn: Rect,
}

pub fn media_modal_rects(frame: Rect) -> MediaModalRects {
    let modal = centered_rect(88, 84, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_y = modal.y.saturating_add(1).min(modal_bottom);
    let inner_w = modal.width.saturating_sub(2);
    let inner_h = modal.height.saturating_sub(4);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let left_w = (inner_w / 3).clamp(18.min(inner_w), 34.min(inner_w));
    let list = Rect::new(inner_x, inner_y, left_w, inner_h);
    let right_x = inner_x.saturating_add(left_w + 1).min(right_edge);
    let right_w = right_edge.saturating_sub(right_x);
    let img_y = inner_y.saturating_add(2).min(modal_bottom);
    let img_h = inner_h.saturating_sub(2);
    let preview = Rect::new(right_x, img_y, right_w, img_h);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom { 1 } else { 0 };
    let shot_x = inner_x.saturating_add(1).min(right_edge);
    let shot_w = 12.min(right_edge.saturating_sub(shot_x));
    let shot_btn = Rect::new(shot_x, btn_y, shot_w, if shot_w > 0 { btn_h } else { 0 });
    let wp_x = shot_x.saturating_add(shot_w + 1).min(right_edge);
    let wp_w = 13.min(right_edge.saturating_sub(wp_x));
    let wallpaper_btn = Rect::new(wp_x, btn_y, wp_w, if wp_w > 0 { btn_h } else { 0 });
    let bn_x = wp_x.saturating_add(wp_w + 1).min(right_edge);
    let bn_w = 13.min(right_edge.saturating_sub(bn_x));
    let banner_btn = Rect::new(bn_x, btn_y, bn_w, if bn_w > 0 { btn_h } else { 0 });
    let rf_x = bn_x.saturating_add(bn_w + 1).min(right_edge);
    let rf_w = 10.min(right_edge.saturating_sub(rf_x));
    let refresh_btn = Rect::new(rf_x, btn_y, rf_w, if rf_w > 0 { btn_h } else { 0 });
    let min_cl_x = rf_x.saturating_add(rf_w + 1).min(right_edge);
    let cl_w = 10.min(right_edge.saturating_sub(min_cl_x));
    let cl_x = right_edge.saturating_sub(cl_w + 1).max(min_cl_x);
    let cl_w = cl_w.min(right_edge.saturating_sub(cl_x));
    let close_btn = Rect::new(cl_x, btn_y, cl_w, if cl_w > 0 { btn_h } else { 0 });
    MediaModalRects {
        modal,
        list,
        preview,
        shot_btn,
        wallpaper_btn,
        banner_btn,
        refresh_btn,
        close_btn,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GitDiffModalRects {
    pub modal: Rect,
    pub list: Rect,
    pub diff_header: Rect,
    pub discard_hunk_btn: Rect,
    pub stage_hunk_btn: Rect,
    pub review_hunk_btn: Rect,
    pub prev_hunk_btn: Rect,
    pub next_hunk_btn: Rect,
    pub diff: Rect,
    pub log_toggle_btn: Rect,
    pub stage_btn: Rect,
    pub commit_btn: Rect,
    pub draft_pr_btn: Rect,
    pub discard_btn: Rect,
    pub inject_btn: Rect,
    pub refresh_btn: Rect,
    pub copy_btn: Rect,
    pub close_btn: Rect,
    pub commit_input_bar: Rect,
    pub commit_confirm_btn: Rect,
    pub commit_cancel_btn: Rect,
}

pub fn git_diff_modal_rects(frame: Rect) -> GitDiffModalRects {
    let modal = centered_rect(88, 84, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_y = modal.y.saturating_add(1).min(modal_bottom);
    let inner_w = modal.width.saturating_sub(2);
    let inner_h = modal.height.saturating_sub(3);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let (list, raw_diff) = if inner_w >= 64 {
        let left_w = ((inner_w as u32 * 32) / 100) as u16;
        let left_w = left_w.clamp(20.min(inner_w), 36.min(inner_w));
        let list_r = Rect::new(inner_x, inner_y, left_w, inner_h);
        let right_x = inner_x.saturating_add(left_w + 1).min(right_edge);
        let right_w = right_edge.saturating_sub(right_x);
        let diff_r = Rect::new(right_x, inner_y, right_w, inner_h);
        (list_r, diff_r)
    } else {
        let top_h = (inner_h / 3).max(3.min(inner_h));
        let list_r = Rect::new(inner_x, inner_y, inner_w, top_h);
        let bot_y = inner_y.saturating_add(top_h + 1).min(modal_bottom);
        let bot_h = modal_bottom.saturating_sub(bot_y.saturating_add(2));
        let diff_r = Rect::new(inner_x, bot_y, inner_w, bot_h);
        (list_r, diff_r)
    };
    let (diff_header, discard_hunk_btn, stage_hunk_btn, review_hunk_btn, prev_hunk_btn, next_hunk_btn, diff) =
        if raw_diff.height >= 3 && raw_diff.width > 0 {
            let hdr_y = raw_diff.y;
            let hdr_right = raw_diff.x.saturating_add(raw_diff.width);
            let next_w = 10.min(raw_diff.width);
            let next_x = hdr_right.saturating_sub(next_w).max(raw_diff.x);
            let next_btn = Rect::new(next_x, hdr_y, next_w, if next_w >= 6 { 1 } else { 0 });
            let prev_limit = next_x.saturating_sub(1).max(raw_diff.x);
            let prev_w = 10.min(prev_limit.saturating_sub(raw_diff.x));
            let prev_x = prev_limit.saturating_sub(prev_w).max(raw_diff.x);
            let prev_btn = Rect::new(prev_x, hdr_y, prev_w, if prev_w >= 6 { 1 } else { 0 });
            let review_limit = prev_x.saturating_sub(1).max(raw_diff.x);
            let review_w = 12.min(review_limit.saturating_sub(raw_diff.x));
            let review_x = review_limit.saturating_sub(review_w).max(raw_diff.x);
            let review_btn = Rect::new(review_x, hdr_y, review_w, if review_w >= 8 { 1 } else { 0 });
            let stage_limit = review_x.saturating_sub(1).max(raw_diff.x);
            let stage_w = 12.min(stage_limit.saturating_sub(raw_diff.x));
            let stage_x = stage_limit.saturating_sub(stage_w).max(raw_diff.x);
            let stage_btn = Rect::new(stage_x, hdr_y, stage_w, if stage_w >= 8 { 1 } else { 0 });
            let discard_limit = stage_x.saturating_sub(1).max(raw_diff.x);
            let discard_w = 10.min(discard_limit.saturating_sub(raw_diff.x));
            let discard_x = discard_limit.saturating_sub(discard_w).max(raw_diff.x);
            let discard_btn = Rect::new(discard_x, hdr_y, discard_w, if discard_w >= 8 { 1 } else { 0 });
            let hdr_w = discard_x.saturating_sub(raw_diff.x).saturating_sub(1);
            let hdr = Rect::new(raw_diff.x, hdr_y, hdr_w, if hdr_w > 0 { 1 } else { 0 });
            let body = Rect::new(
                raw_diff.x,
                raw_diff.y.saturating_add(1),
                raw_diff.width,
                raw_diff.height.saturating_sub(1),
            );
            (hdr, discard_btn, stage_btn, review_btn, prev_btn, next_btn, body)
        } else {
            (
                Rect::default(),
                Rect::default(),
                Rect::default(),
                Rect::default(),
                Rect::default(),
                Rect::default(),
                raw_diff,
            )
        };
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom { 1 } else { 0 };
    // Reserve close_btn on the right first so left-side action buttons never collide with it on narrow/80-col frames.
    let close_w = 11.min(inner_w);
    let close_x = right_edge.saturating_sub(close_w + 1).max(inner_x).min(right_edge);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });
    let left_limit = close_x.saturating_sub(1).max(inner_x);

    let log_x = inner_x.saturating_add(1).min(left_limit);
    let log_w = 14.min(left_limit.saturating_sub(log_x));
    let log_toggle_btn = Rect::new(log_x, btn_y, log_w, if log_w > 0 { btn_h } else { 0 });
    let stage_x = log_x.saturating_add(log_w + 1).min(left_limit);
    let stage_w = 15.min(left_limit.saturating_sub(stage_x));
    let stage_btn = Rect::new(stage_x, btn_y, stage_w, if stage_w > 0 { btn_h } else { 0 });
    let commit_x = stage_x.saturating_add(stage_w + 1).min(left_limit);
    let commit_w = 14.min(left_limit.saturating_sub(commit_x));
    let commit_btn = Rect::new(commit_x, btn_y, commit_w, if commit_w > 0 { btn_h } else { 0 });
    let draft_x = commit_x.saturating_add(commit_w + 1).min(left_limit);
    let draft_w = 13.min(left_limit.saturating_sub(draft_x));
    let draft_pr_btn = Rect::new(draft_x, btn_y, draft_w, if draft_w >= 8 { btn_h } else { 0 });
    let discard_x = draft_x.saturating_add(draft_w + 1).min(left_limit);
    let discard_w = 14.min(left_limit.saturating_sub(discard_x));
    let discard_btn = Rect::new(discard_x, btn_y, discard_w, if discard_w > 0 { btn_h } else { 0 });
    let inject_x = discard_x.saturating_add(discard_w + 1).min(left_limit);
    let inject_w = 12.min(left_limit.saturating_sub(inject_x));
    let inject_btn = Rect::new(inject_x, btn_y, inject_w, if inject_w > 0 { btn_h } else { 0 });
    let refresh_x = inject_x.saturating_add(inject_w + 1).min(left_limit);
    let refresh_w = 11.min(left_limit.saturating_sub(refresh_x));
    let refresh_btn = Rect::new(refresh_x, btn_y, refresh_w, if refresh_w > 0 { btn_h } else { 0 });
    let copy_x = refresh_x.saturating_add(refresh_w + 1).min(left_limit);
    let copy_w = 11.min(left_limit.saturating_sub(copy_x));
    let copy_btn = Rect::new(copy_x, btn_y, copy_w, if copy_w > 0 { btn_h } else { 0 });

    // Inline commit bar layout (occupies the same footer row when commit_input is active)
    let cancel_w = 14.min(inner_w);
    let cancel_x = right_edge.saturating_sub(cancel_w + 1).max(inner_x).min(right_edge);
    let cancel_w = cancel_w.min(right_edge.saturating_sub(cancel_x));
    let commit_cancel_btn = Rect::new(cancel_x, btn_y, cancel_w, if cancel_w > 0 { btn_h } else { 0 });

    let confirm_w = 16.min(cancel_x.saturating_sub(inner_x.saturating_add(1)));
    let confirm_x = cancel_x.saturating_sub(confirm_w + 1).max(inner_x).min(cancel_x);
    let confirm_w = confirm_w.min(cancel_x.saturating_sub(confirm_x));
    let commit_confirm_btn = Rect::new(confirm_x, btn_y, confirm_w, if confirm_w > 0 { btn_h } else { 0 });

    let input_x = inner_x.saturating_add(1).min(confirm_x);
    let input_w = confirm_x.saturating_sub(input_x.saturating_add(1));
    let commit_input_bar = Rect::new(input_x, btn_y, input_w, if input_w > 0 { btn_h } else { 0 });

    GitDiffModalRects {
        modal,
        list,
        diff_header,
        discard_hunk_btn,
        stage_hunk_btn,
        review_hunk_btn,
        prev_hunk_btn,
        next_hunk_btn,
        diff,
        log_toggle_btn,
        stage_btn,
        commit_btn,
        draft_pr_btn,
        discard_btn,
        inject_btn,
        refresh_btn,
        copy_btn,
        close_btn,
        commit_input_bar,
        commit_confirm_btn,
        commit_cancel_btn,
    }
}

pub fn attach_folder_modal_rects(frame: Rect) -> (Rect, Rect, Rect, Rect, Rect) {
    let modal = centered_rect(76, 74, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom && inner_w > 0 {
        1.min(modal.height.saturating_sub(2))
    } else {
        0
    };
    let input_rect = Rect::new(inner_x, input_y, inner_w, input_h);
    let list_y = modal.y.saturating_add(3).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(3));
    let list_rect = Rect::new(inner_x, list_y, inner_w, list_h);
    let btn_y = modal
        .y
        .saturating_add(modal.height.saturating_sub(2))
        .min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 {
        1
    } else {
        0
    };
    let cancel_w = 18.min(inner_w);
    let cancel_x = right_edge
        .saturating_sub(cancel_w + 1)
        .max(inner_x)
        .min(right_edge);
    let cancel_w = cancel_w.min(right_edge.saturating_sub(cancel_x));
    let cancel_btn = Rect::new(
        cancel_x,
        btn_y,
        cancel_w,
        if cancel_w > 0 { btn_h } else { 0 },
    );
    let left_limit = cancel_x.saturating_sub(1);
    let attach_x = inner_x.saturating_add(1).min(left_limit);
    let attach_w = 25.min(left_limit.saturating_sub(attach_x));
    let attach_btn = Rect::new(
        attach_x,
        btn_y,
        attach_w,
        if attach_w > 0 { btn_h } else { 0 },
    );
    (modal, input_rect, list_rect, attach_btn, cancel_btn)
}

pub fn file_picker_modal_rects(frame: Rect) -> (Rect, Rect, Rect, Rect, Rect, Rect) {
    let modal = centered_rect(78, 76, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom && inner_w > 0 {
        1.min(modal.height.saturating_sub(2))
    } else {
        0
    };
    let input_rect = Rect::new(inner_x, input_y, inner_w, input_h);
    let list_y = modal.y.saturating_add(3).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(3));
    let list_rect = Rect::new(inner_x, list_y, inner_w, list_h);
    let btn_y = modal
        .y
        .saturating_add(modal.height.saturating_sub(2))
        .min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 {
        1
    } else {
        0
    };
    let close_w = 12.min(inner_w);
    let close_x = right_edge
        .saturating_sub(close_w + 1)
        .max(inner_x)
        .min(right_edge);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });

    let left_limit = close_x.saturating_sub(1);
    let inject_x = inner_x.saturating_add(1).min(left_limit);
    let inject_w = 22.min(left_limit.saturating_sub(inject_x));
    let inject_btn = Rect::new(
        inject_x,
        btn_y,
        inject_w,
        if inject_w > 0 { btn_h } else { 0 },
    );
    let copy_x = inject_x
        .saturating_add(inject_w.saturating_add(2))
        .min(left_limit);
    let copy_w = 16.min(left_limit.saturating_sub(copy_x));
    let copy_btn = Rect::new(copy_x, btn_y, copy_w, if copy_w > 0 { btn_h } else { 0 });
    (modal, input_rect, list_rect, inject_btn, copy_btn, close_btn)
}

#[derive(Debug, Clone, Copy)]
pub struct SnippetModalRects {
    pub modal: Rect,
    pub input: Rect,
    pub new_btn: Rect,
    pub delete_btn: Rect,
    pub list: Rect,
    pub preview: Rect,
    pub inject_btn: Rect,
    pub queue_btn: Rect,
    pub broadcast_btn: Rect,
    pub copy_btn: Rect,
    pub close_btn: Rect,
}

pub struct ProfileModalRects {
    pub modal: Rect,
    pub input: Rect,
    pub list: Rect,
    pub preview: Rect,
    pub restore_btn: Rect,
    pub save_btn: Rect,
    pub update_btn: Rect,
    pub delete_btn: Rect,
    pub close_btn: Rect,
}

pub fn profile_modal_rects(frame: Rect) -> ProfileModalRects {
    let modal = centered_rect(82, 78, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom {
        1.min(modal.height.saturating_sub(2))
    } else {
        0
    };
    let input = Rect::new(inner_x, input_y, inner_w, input_h);

    let body_y = modal.y.saturating_add(3).min(modal_bottom);
    let body_h = modal_bottom.saturating_sub(body_y.saturating_add(3));
    let (list, preview) = if inner_w >= 62 {
        let left_w = ((inner_w as u32 * 40) / 100) as u16;
        let left_w = left_w.clamp(22.min(inner_w), 38.min(inner_w));
        let lr = Rect::new(inner_x, body_y, left_w, body_h);
        let rx = inner_x.saturating_add(left_w + 1).min(right_edge);
        let rw = right_edge.saturating_sub(rx);
        let pr = Rect::new(rx, body_y, rw, body_h);
        (lr, pr)
    } else {
        let top_h = (body_h / 2).max(3.min(body_h));
        let lr = Rect::new(inner_x, body_y, inner_w, top_h);
        let by = body_y.saturating_add(top_h + 1).min(modal_bottom);
        let bh = body_h.saturating_sub(top_h + 1);
        let pr = Rect::new(inner_x, by, inner_w, bh);
        (lr, pr)
    };

    let btn_y = modal
        .y
        .saturating_add(modal.height.saturating_sub(2))
        .min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 {
        1
    } else {
        0
    };
    let close_w = 10.min(inner_w);
    let close_x = right_edge
        .saturating_sub(close_w + 1)
        .max(inner_x)
        .min(right_edge);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });

    let left_limit = close_x.saturating_sub(1);
    let mut cx = inner_x.saturating_add(1).min(left_limit);
    let mut next_btn = |want: u16| -> Rect {
        let avail = left_limit.saturating_sub(cx);
        let w = want.min(avail);
        let r = Rect::new(cx, btn_y, w, if w > 0 { btn_h } else { 0 });
        cx = cx.saturating_add(w.saturating_add(1)).min(left_limit);
        r
    };
    let restore_btn = next_btn(12);
    let save_btn = next_btn(14);
    let update_btn = next_btn(12);
    let delete_btn = next_btn(10);

    ProfileModalRects {
        modal,
        input,
        list,
        preview,
        restore_btn,
        save_btn,
        update_btn,
        delete_btn,
        close_btn,
    }
}

pub fn snippet_modal_rects(frame: Rect) -> SnippetModalRects {
    let modal = centered_rect(82, 78, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom {
        1.min(modal.height.saturating_sub(2))
    } else {
        0
    };
    let (input, new_btn, delete_btn) = if input_h > 0 && inner_w >= 34 {
        let del_w = 8u16;
        let del_x = right_edge.saturating_sub(del_w + 1).max(inner_x);
        let new_w = 10u16;
        let new_x = del_x.saturating_sub(new_w + 1).max(inner_x);
        let in_w = new_x.saturating_sub(inner_x.saturating_add(1));
        (
            Rect::new(inner_x, input_y, in_w, input_h),
            Rect::new(new_x, input_y, new_w, input_h),
            Rect::new(del_x, input_y, del_w, input_h),
        )
    } else {
        (
            Rect::new(inner_x, input_y, inner_w, input_h),
            Rect::default(),
            Rect::default(),
        )
    };
    let body_y = modal.y.saturating_add(3).min(modal_bottom);
    let body_h = modal_bottom.saturating_sub(body_y.saturating_add(3));
    let (list, preview) = if inner_w >= 62 {
        let left_w = ((inner_w as u32 * 40) / 100) as u16;
        let left_w = left_w.clamp(22.min(inner_w), 38.min(inner_w));
        let lr = Rect::new(inner_x, body_y, left_w, body_h);
        let rx = inner_x.saturating_add(left_w + 1).min(right_edge);
        let rw = right_edge.saturating_sub(rx);
        let pr = Rect::new(rx, body_y, rw, body_h);
        (lr, pr)
    } else {
        let top_h = (body_h / 2).max(3.min(body_h));
        let lr = Rect::new(inner_x, body_y, inner_w, top_h);
        let by = body_y.saturating_add(top_h + 1).min(modal_bottom);
        let bh = body_h.saturating_sub(top_h + 1);
        let pr = Rect::new(inner_x, by, inner_w, bh);
        (lr, pr)
    };
    let btn_y = modal
        .y
        .saturating_add(modal.height.saturating_sub(2))
        .min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 {
        1
    } else {
        0
    };
    let close_w = 10.min(inner_w);
    let close_x = right_edge
        .saturating_sub(close_w + 1)
        .max(inner_x)
        .min(right_edge);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });

    let left_limit = close_x.saturating_sub(1);
    let mut cx = inner_x.saturating_add(1).min(left_limit);
    let mut next_btn = |want: u16| -> Rect {
        let avail = left_limit.saturating_sub(cx);
        let w = want.min(avail);
        let r = Rect::new(cx, btn_y, w, if w > 0 { btn_h } else { 0 });
        cx = cx.saturating_add(w.saturating_add(1)).min(left_limit);
        r
    };
    let inject_btn = next_btn(10);
    let queue_btn = next_btn(10);
    let broadcast_btn = next_btn(10);
    let copy_btn = next_btn(10);

    SnippetModalRects {
        modal,
        input,
        new_btn,
        delete_btn,
        list,
        preview,
        inject_btn,
        queue_btn,
        broadcast_btn,
        copy_btn,
        close_btn,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BroadcastModalRects {
    pub modal: Rect,
    pub input: Rect,
    pub pills: [Rect; 3],
    pub queue_toggle: Rect,
    pub submit_toggle: Rect,
    pub list: Rect,
    pub send_btn: Rect,
    pub fill_output_btn: Rect,
    pub close_btn: Rect,
}

/// Format a single-line preview for the Broadcast input bar so multi-line prompts
/// (e.g. filled via `Alt+O` from active Agent output) stay clean on one row.
pub fn format_broadcast_input_preview(prompt: &str) -> std::borrow::Cow<'_, str> {
    if !prompt.contains('\n') {
        return std::borrow::Cow::Borrowed(prompt);
    }
    let line_count = prompt.lines().count().max(1);
    let first = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    std::borrow::Cow::Owned(format!("[多行 · {line_count}行] {first}"))
}

pub fn broadcast_modal_rects(frame: Rect) -> BroadcastModalRects {
    let modal = centered_rect(80, 76, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < modal_bottom { 1 } else { 0 };
    let input = Rect::new(inner_x, input_y, inner_w, input_h);
    let bar_y = modal.y.saturating_add(3).min(modal_bottom);
    let bar_h = if bar_y < modal_bottom { 1 } else { 0 };
    let pill_widths = [10u16, 10u16, 6u16];
    let mut pills = [Rect::default(); 3];
    let mut cx = inner_x.saturating_add(1).min(right_edge);
    for (i, w) in pill_widths.iter().enumerate() {
        let avail = right_edge.saturating_sub(cx);
        let pw = (*w).min(avail);
        pills[i] = Rect::new(cx, bar_y, pw, if pw > 0 { bar_h } else { 0 });
        cx = cx.saturating_add(pw + 1).min(right_edge);
    }
    let toggle_w = 18.min(right_edge.saturating_sub(cx));
    let submit_x = right_edge.saturating_sub(toggle_w + 1).max(cx).min(right_edge);
    let submit_w = toggle_w.min(right_edge.saturating_sub(submit_x));
    let submit_toggle = Rect::new(
        submit_x,
        bar_y,
        submit_w,
        if bar_h > 0 && submit_w >= 8 { 1 } else { 0 },
    );
    let q_avail = submit_x.saturating_sub(cx.saturating_add(1));
    let q_w = 18.min(q_avail);
    let q_x = submit_x.saturating_sub(q_w + 1).max(cx).min(submit_x);
    let queue_toggle = Rect::new(
        q_x,
        bar_y,
        q_w,
        if bar_h > 0 && q_w >= 8 { 1 } else { 0 },
    );
    let list_y = modal.y.saturating_add(5).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(2));
    let list = Rect::new(inner_x, list_y, inner_w, list_h);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom { 1 } else { 0 };
    let close_w = 12.min(inner_w);
    let close_x = right_edge.saturating_sub(close_w + 1).max(inner_x).min(right_edge);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });
    let left_limit = close_x.saturating_sub(1).max(inner_x);
    let send_x = inner_x.saturating_add(1).min(left_limit);
    let send_w = 20.min(left_limit.saturating_sub(send_x));
    let send_btn = Rect::new(send_x, btn_y, send_w, if send_w > 0 { btn_h } else { 0 });
    let fill_x = send_x
        .saturating_add(send_w.saturating_add(1))
        .min(left_limit);
    let fill_w = 21.min(left_limit.saturating_sub(fill_x));
    let fill_output_btn = Rect::new(
        fill_x,
        btn_y,
        fill_w,
        if fill_w >= 8 { btn_h } else { 0 },
    );
    BroadcastModalRects {
        modal,
        input,
        pills,
        queue_toggle,
        submit_toggle,
        list,
        send_btn,
        fill_output_btn,
        close_btn,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ForkModalRects {
    pub modal: Rect,
    pub worktree_toggle_btn: Rect,
    pub handoff_toggle_btn: Rect,
    pub split_toggle_btn: Rect,
    pub list: Rect,
    pub fork_btn: Rect,
    pub prune_wt_btn: Rect,
    pub cancel_btn: Rect,
}

pub fn fork_modal_rects(frame: Rect) -> ForkModalRects {
    let w = 68u16.min(frame.width);
    let h = 18u16.min(frame.height);
    let x = frame.x.saturating_add(frame.width.saturating_sub(w) / 2);
    let y = frame.y.saturating_add(frame.height.saturating_sub(h) / 2);
    let modal = Rect::new(x, y, w, h);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let wt_y = modal.y.saturating_add(3).min(modal_bottom);
    let wt_h = if wt_y < modal_bottom.saturating_sub(2) && inner_w > 0 { 1 } else { 0 };
    let worktree_toggle_btn = Rect::new(inner_x, wt_y, inner_w, wt_h);
    let opts_y = modal.y.saturating_add(4).min(modal_bottom);
    let opts_h = if opts_y < modal_bottom.saturating_sub(2) && inner_w >= 4 { 1 } else { 0 };
    let half_w = inner_w / 2;
    let handoff_toggle_btn = Rect::new(inner_x, opts_y, half_w.saturating_sub(1), opts_h);
    let split_x = inner_x.saturating_add(half_w).min(right_edge);
    let split_w = right_edge.saturating_sub(split_x);
    let split_toggle_btn = Rect::new(split_x, opts_y, split_w, opts_h);
    let list_y = modal.y.saturating_add(6).min(modal_bottom);
    let list_h = modal_bottom.saturating_sub(list_y.saturating_add(2));
    let list = Rect::new(inner_x, list_y, inner_w, list_h);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom { 1 } else { 0 };
    let cancel_w = 12.min(inner_w);
    let cancel_x = right_edge.saturating_sub(cancel_w + 1).max(inner_x).min(right_edge);
    let cancel_w = cancel_w.min(right_edge.saturating_sub(cancel_x));
    let cancel_btn = Rect::new(cancel_x, btn_y, cancel_w, if cancel_w > 0 { btn_h } else { 0 });

    let fork_x = inner_x.saturating_add(1).min(cancel_x);
    let fork_w = 18.min(cancel_x.saturating_sub(fork_x));
    let fork_btn = Rect::new(fork_x, btn_y, fork_w, if fork_w > 0 { btn_h } else { 0 });

    let prune_x = fork_x.saturating_add(fork_w + 1).min(cancel_x);
    let prune_w = 18.min(cancel_x.saturating_sub(prune_x.saturating_add(1)));
    let prune_wt_btn = Rect::new(prune_x, btn_y, prune_w, if prune_w > 0 { btn_h } else { 0 });

    ForkModalRects {
        modal,
        worktree_toggle_btn,
        handoff_toggle_btn,
        split_toggle_btn,
        list,
        fork_btn,
        prune_wt_btn,
        cancel_btn,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PromptQueueModalRects {
    pub modal: Rect,
    pub input: Rect,
    pub status_bar: Rect,
    pub list: Rect,
    pub enqueue_btn: Rect,
    pub send_now_btn: Rect,
    pub pause_btn: Rect,
    pub edit_btn: Rect,
    pub delete_btn: Rect,
    pub close_btn: Rect,
}

pub fn prompt_queue_modal_rects(frame: Rect) -> PromptQueueModalRects {
    let modal = centered_rect(80, 76, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && inner_w > 0 { 1 } else { 0 };
    let input_y = modal.y.saturating_add(1).min(modal_bottom);
    let input_h = if input_y < btn_y && inner_w > 0 { 1 } else { 0 };
    let input = Rect::new(inner_x, input_y, inner_w, input_h);
    let status_y = modal.y.saturating_add(3).min(modal_bottom);
    let status_h = if status_y < btn_y && inner_w > 0 { 1 } else { 0 };
    let status_bar = Rect::new(inner_x, status_y, inner_w, status_h);
    let list_y = modal.y.saturating_add(5).min(modal_bottom);
    let list_h = btn_y.saturating_sub(list_y);
    let list = Rect::new(inner_x, list_y, inner_w, list_h);

    let enq_x = inner_x.saturating_add(1).min(right_edge);
    let enq_w = 13.min(right_edge.saturating_sub(enq_x));
    let enqueue_btn = Rect::new(enq_x, btn_y, enq_w, if enq_w > 0 { btn_h } else { 0 });

    let sn_x = enq_x.saturating_add(enq_w + 1).min(right_edge);
    let sn_w = 13.min(right_edge.saturating_sub(sn_x));
    let send_now_btn = Rect::new(sn_x, btn_y, sn_w, if sn_w > 0 { btn_h } else { 0 });

    let ps_x = sn_x.saturating_add(sn_w + 1).min(right_edge);
    let ps_w = 12.min(right_edge.saturating_sub(ps_x));
    let pause_btn = Rect::new(ps_x, btn_y, ps_w, if ps_w > 0 { btn_h } else { 0 });

    let ed_x = ps_x.saturating_add(ps_w + 1).min(right_edge);
    let ed_w = 11.min(right_edge.saturating_sub(ed_x));
    let edit_btn = Rect::new(ed_x, btn_y, ed_w, if ed_w > 0 { btn_h } else { 0 });

    let dl_x = ed_x.saturating_add(ed_w + 1).min(right_edge);
    let dl_w = 11.min(right_edge.saturating_sub(dl_x));
    let delete_btn = Rect::new(dl_x, btn_y, dl_w, if dl_w > 0 { btn_h } else { 0 });

    let min_cl_x = dl_x.saturating_add(dl_w + 1).min(right_edge);
    let cl_w = 10.min(right_edge.saturating_sub(min_cl_x));
    let cl_x = right_edge.saturating_sub(cl_w + 1).max(min_cl_x);
    let cl_w = cl_w.min(right_edge.saturating_sub(cl_x));
    let close_btn = Rect::new(cl_x, btn_y, cl_w, if cl_w > 0 { btn_h } else { 0 });

    PromptQueueModalRects {
        modal,
        input,
        status_bar,
        list,
        enqueue_btn,
        send_now_btn,
        pause_btn,
        edit_btn,
        delete_btn,
        close_btn,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CodeBlocksModalRects {
    pub modal: Rect,
    pub list: Rect,
    pub preview: Rect,
    pub copy_btn: Rect,
    pub shell_btn: Rect,
    pub inject_btn: Rect,
    pub save_btn: Rect,
    pub anchor_btn: Rect,
    pub close_btn: Rect,
}

pub fn code_blocks_modal_rects(frame: Rect) -> CodeBlocksModalRects {
    let modal = centered_rect(84, 78, frame);
    let modal_right = modal.x.saturating_add(modal.width);
    let modal_bottom = modal.y.saturating_add(modal.height);
    let inner_x = modal.x.saturating_add(1).min(modal_right);
    let inner_w = modal.width.saturating_sub(2);
    let right_edge = inner_x.saturating_add(inner_w).min(modal_right);
    let body_y = modal.y.saturating_add(1).min(modal_bottom);
    let body_h = modal_bottom.saturating_sub(body_y.saturating_add(3));
    let (list, preview) = if inner_w >= 64 {
        let left_w = ((inner_w as u32 * 38) / 100) as u16;
        let left_w = left_w.clamp(22.min(inner_w), 40.min(inner_w));
        let lr = Rect::new(inner_x, body_y, left_w, body_h);
        let rx = inner_x.saturating_add(left_w + 1).min(right_edge);
        let rw = right_edge.saturating_sub(rx);
        let pr = Rect::new(rx, body_y, rw, body_h);
        (lr, pr)
    } else {
        let top_h = (body_h / 2).max(2.min(body_h));
        let lr = Rect::new(inner_x, body_y, inner_w, top_h);
        let py = body_y.saturating_add(top_h + 1).min(modal_bottom);
        let ph = modal_bottom.saturating_sub(py.saturating_add(3));
        let pr = Rect::new(inner_x, py, inner_w, ph);
        (lr, pr)
    };
    let btn_y = modal.y.saturating_add(modal.height.saturating_sub(2)).min(modal_bottom);
    let btn_h = if btn_y < modal_bottom && modal.height >= 4 { 1 } else { 0 };
    let close_w = 10.min(inner_w);
    let close_x = right_edge.saturating_sub(close_w + 1).max(inner_x).min(right_edge);
    let close_w = close_w.min(right_edge.saturating_sub(close_x));
    let close_btn = Rect::new(close_x, btn_y, close_w, if close_w > 0 { btn_h } else { 0 });

    let left_limit = close_x.saturating_sub(1);
    let mut cx = inner_x.saturating_add(1).min(left_limit);
    let mut next_btn = |want: u16| -> Rect {
        let avail = left_limit.saturating_sub(cx);
        let w = want.min(avail);
        let r = Rect::new(cx, btn_y, w, if w > 0 { btn_h } else { 0 });
        cx = cx.saturating_add(w.saturating_add(1)).min(left_limit);
        r
    };
    let copy_btn = next_btn(10);
    let shell_btn = next_btn(10);
    let inject_btn = next_btn(10);
    let save_btn = next_btn(12);
    let anchor_btn = next_btn(10);
    CodeBlocksModalRects {
        modal,
        list,
        preview,
        copy_btn,
        shell_btn,
        inject_btn,
        save_btn,
        anchor_btn,
        close_btn,
    }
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
                if cell.is_wide_continuation() {
                    continue;
                }
                if !cell.has_contents() {
                    row_text.push(' ');
                    continue;
                }
                let s = cell.contents();
                if s.is_empty() {
                    row_text.push(' ');
                } else {
                    row_text.push_str(&s);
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

fn dim_rgb(c: Color, bg: (u8, u8, u8), keep_num: u16) -> Color {
    match c {
        Color::Rgb(r, g, b) => {
            let inv = 16 - keep_num;
            Color::Rgb(
                ((r as u16 * keep_num + bg.0 as u16 * inv) / 16) as u8,
                ((g as u16 * keep_num + bg.1 as u16 * inv) / 16) as u8,
                ((b as u16 * keep_num + bg.2 as u16 * inv) / 16) as u8,
            )
        }
        other => other,
    }
}

fn dim_backdrop(frame: &mut Frame) {
    let p = pal();
    let bg_rgb = color_to_rgb(p.bg_panel);
    let (fg_keep, bg_keep) = if p.is_light() { (8, 13) } else { (7, 9) };
    let area = frame.area();
    let buf = frame.buffer_mut();
    for y in area.y..area.y.saturating_add(area.height) {
        for x in area.x..area.x.saturating_add(area.width) {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.fg = match cell.fg {
                    Color::Rgb(..) => dim_rgb(cell.fg, bg_rgb, fg_keep),
                    other => {
                        cell.modifier.insert(Modifier::DIM);
                        other
                    }
                };
                if matches!(cell.bg, Color::Rgb(..)) {
                    cell.bg = dim_rgb(cell.bg, bg_rgb, bg_keep);
                }
            }
        }
    }
}

fn modal_block<'a>(title: impl Into<Line<'a>>, border_color: Color) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(pal().bg_modal()))
        .title(title)
}

fn draw_floating_toast(frame: &mut Frame, main_pane: Rect, toast: &str) {
    if main_pane.width < 12 || main_pane.height < 3 {
        return;
    }
    let max_w = main_pane.width.saturating_sub(4).min(68) as usize;
    let body_budget = max_w.saturating_sub(3);
    let (fit, fit_w) = truncate_display_width(toast, body_budget);
    let pill_w = (fit_w + 3).min(main_pane.width.saturating_sub(2) as usize) as u16;
    let px = main_pane
        .x
        .saturating_add(main_pane.width.saturating_sub(pill_w + 1));
    let py = main_pane.y.saturating_add(1);
    let rect = Rect::new(px, py, pill_w, 1);
    frame.render_widget(Clear, rect);
    let bg = pal().bg_modal();
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("▎ ", Style::default().fg(pal().status_blocked).bg(bg)),
            Span::styled(fit, Style::default().fg(pal().text_main).bg(bg)),
            Span::styled(" ", Style::default().bg(bg)),
        ])),
        rect,
    );
}

pub fn draw(frame: &mut Frame, state: &RenderState) -> LayoutAreas {
    let preview_theme = match state.modal {
        ModalState::Settings(sm) => sm.theme.as_str(),
        _ => state.config.theme.as_str(),
    };
    ACTIVE_THEME.with(|c| c.set(resolve_theme_palette(preview_theme, state.custom_themes)));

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
        ActiveView::Draft => draw_draft(frame, &mut areas, state),
        ActiveView::Session(idx) => {
            if let Some(sec_idx) = state.split_session.filter(|&s| s != idx && s < state.sessions.len()) {
                if let Some((left_pane, div_x, right_pane)) =
                    compute_split_areas(areas.main_pane, state.split_ratio_pct)
                {
                    let (ht, hq, hd, hu, hs, hsh, lpty) = compute_pane_header_and_pty(left_pane);
                    let mut left_areas = areas;
                    left_areas.main_pane = left_pane;
                    left_areas.header_toggle_btn = ht;
                    left_areas.header_queue_btn = hq;
                    left_areas.header_diff_btn = hd;
                    left_areas.header_urgent_btn = hu;
                    left_areas.header_sleep_btn = hs;
                    left_areas.header_shell_btn = hsh;
                    left_areas.pty_area = lpty;
                    if state
                        .sessions
                        .get(idx)
                        .map(|s| s.runtime.is_none())
                        .unwrap_or(false)
                    {
                        left_areas.dormant_wake_btn = dormant_wake_btn_rect(left_areas.pty_area);
                    }
                    areas.header_toggle_btn = ht;
                    areas.header_queue_btn = hq;
                    areas.header_diff_btn = hd;
                    areas.header_urgent_btn = hu;
                    areas.header_sleep_btn = hs;
                    areas.header_shell_btn = hsh;
                    areas.pty_area = lpty;
                    areas.dormant_wake_btn = left_areas.dormant_wake_btn;
                    areas.split_divider_x = div_x;
                    areas.split_header = Rect::new(right_pane.x, right_pane.y, right_pane.width, 1);
                    let (relay_btn, close_btn) = split_header_btn_rects(right_pane);
                    areas.split_relay_btn = relay_btn;
                    areas.split_close_btn = close_btn;
                    areas.split_pty_area = Rect::new(
                        right_pane.x,
                        right_pane.y.saturating_add(1),
                        right_pane.width,
                        right_pane.height.saturating_sub(1),
                    );
                    if state
                        .sessions
                        .get(sec_idx)
                        .map(|s| s.runtime.is_none())
                        .unwrap_or(false)
                    {
                        areas.split_dormant_wake_btn = dormant_wake_btn_rect(areas.split_pty_area);
                    }

                    let primary_anchor = draw_session(
                        frame,
                        &mut left_areas,
                        idx,
                        state,
                        !state.split_focus_secondary,
                    );
                    areas.header_toggle_btn = left_areas.header_toggle_btn;
                    areas.header_profile_btn = left_areas.header_profile_btn;
                    areas.header_queue_btn = left_areas.header_queue_btn;
                    areas.header_diff_btn = left_areas.header_diff_btn;
                    areas.header_urgent_btn = left_areas.header_urgent_btn;
                    areas.header_sleep_btn = left_areas.header_sleep_btn;
                    areas.header_shell_btn = left_areas.header_shell_btn;
                    let div_color = if state.split_focus_secondary {
                        pal().border_active
                    } else {
                        pal().border_dim
                    };
                    let buf = frame.buffer_mut();
                    for y in areas.main_pane.y..areas.main_pane.y.saturating_add(areas.main_pane.height) {
                        if let Some(cell) = buf.cell_mut((div_x, y)) {
                            cell.set_symbol("│");
                            cell.set_style(Style::default().fg(div_color).bg(pal().bg_panel));
                        }
                    }
                    let sec_anchor = draw_secondary_split_session(frame, &areas, sec_idx, state);
                    areas.ime_anchor = if state.split_focus_secondary {
                        sec_anchor
                    } else {
                        primary_anchor
                    };
                } else {
                    if state
                        .sessions
                        .get(idx)
                        .map(|s| s.runtime.is_none())
                        .unwrap_or(false)
                    {
                        areas.dormant_wake_btn = dormant_wake_btn_rect(areas.pty_area);
                    }
                    areas.ime_anchor = draw_session(frame, &mut areas, idx, state, true);
                }
            } else {
                if state
                    .sessions
                    .get(idx)
                    .map(|s| s.runtime.is_none())
                    .unwrap_or(false)
                {
                    areas.dormant_wake_btn = dormant_wake_btn_rect(areas.pty_area);
                }
                areas.ime_anchor = draw_session(frame, &mut areas, idx, state, true);
            }
        }
    }

    if let Some(toast) = state.status_toast {
        if matches!(state.active_view, ActiveView::Session(_))
            && matches!(state.modal, ModalState::None)
            && state.subshell.is_none()
        {
            draw_floating_toast(frame, areas.main_pane, toast);
        }
    }

    if let Some(ref sub) = state.subshell {
        if matches!(state.modal, ModalState::None) {
            dim_backdrop(frame);
        }
        if let Some(anchor) = draw_subshell_overlay(
            frame,
            areas.main_pane,
            sub,
            matches!(state.modal, ModalState::None),
            state.scrollback_jump_hovered == 3,
        ) {
            areas.ime_anchor = Some(anchor);
        }
    }

    if !matches!(state.modal, ModalState::None | ModalState::ContextMenu { .. }) {
        dim_backdrop(frame);
    }

    match state.modal {
        ModalState::None => {}
        ModalState::Settings(sm) => draw_settings_modal(frame, sm, state.custom_themes),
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
                state.recent_palette_actions,
                query,
                *selected,
                *scroll,
            );
        }
        ModalState::ScrollbackSearch {
            query,
            only_anchors,
            selected,
            scroll,
            hover_target,
        } => {
            draw_scrollback_search(
                frame,
                state.scrollback_lines,
                query,
                *only_anchors,
                *selected,
                *scroll,
                *hover_target,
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
                state.media_halfblock,
                *selected,
                *scroll,
                *hover_target,
                *kitty_supported,
            );
        }
        ModalState::GitDiff {
            selected,
            file_scroll,
            diff_scroll,
            log_mode,
            commit_input,
            discard_confirm,
            hover_target,
        } => {
            draw_git_diff_modal(
                frame,
                (state.git_diff, state.git_commits),
                state.git_diff_lines,
                *selected,
                (*file_scroll, *diff_scroll, *log_mode),
                (commit_input.as_deref(), discard_confirm.as_ref()),
                *hover_target,
            );
        }
        ModalState::AttachFolder {
            input,
            selected,
            scroll,
            hover_target,
        } => {
            draw_attach_folder_modal(
                frame,
                input,
                state.dir_candidates,
                *selected,
                *scroll,
                *hover_target,
            );
        }
        ModalState::FilePicker {
            query,
            selected,
            scroll,
            picked,
            hover_target,
        } => {
            draw_file_picker_modal(
                frame,
                query,
                state.project_files,
                *selected,
                *scroll,
                picked,
                *hover_target,
            );
        }
        ModalState::SnippetPicker {
            query,
            selected,
            scroll,
            creating,
            draft_title,
            draft_body,
            draft_focus,
            hover_target,
        } => {
            draw_snippet_modal(
                frame,
                query,
                state.snippets,
                state.custom_snippets,
                *selected,
                *scroll,
                *creating,
                draft_title,
                draft_body,
                *draft_focus,
                *hover_target,
            );
        }
        ModalState::Broadcast {
            prompt,
            targets,
            auto_submit,
            queue_if_busy,
            selected,
            scroll,
            hover_target,
        } => {
            draw_broadcast_modal(
                frame,
                prompt,
                targets,
                *auto_submit,
                *queue_if_busy,
                state.sessions,
                *selected,
                *scroll,
                *hover_target,
            );
        }
        ModalState::ForkSession {
            src_idx,
            harnesses,
            selected,
            use_worktree,
            carry_context,
            open_in_split,
            is_git_repo,
            hover_target,
        } => {
            draw_fork_modal(
                frame,
                state.sessions.get(*src_idx),
                harnesses,
                *selected,
                *use_worktree,
                *carry_context,
                *open_in_split,
                *is_git_repo,
                *hover_target,
            );
        }
        ModalState::PromptQueue {
            session_name,
            input,
            selected,
            scroll,
            editing_id,
            hover_target,
        } => {
            let title = state
                .sessions
                .iter()
                .find(|s| &s.meta.name == session_name)
                .map(|s| s.meta.display_title())
                .unwrap_or(session_name.as_str());
            draw_prompt_queue_modal(
                frame,
                title,
                input,
                state.queue_items,
                state.queue_paused,
                state.queue_pause_reason,
                *selected,
                *scroll,
                *editing_id,
                *hover_target,
            );
        }
        ModalState::CodeBlocks {
            selected,
            scroll,
            preview_scroll,
            hover_target,
        } => {
            draw_code_blocks_modal(
                frame,
                state.code_blocks,
                *selected,
                *scroll,
                *preview_scroll,
                *hover_target,
            );
        }
        ModalState::Changelog {
            query,
            selected,
            list_scroll,
            detail_scroll,
            hover_target,
        } => {
            draw_changelog_modal(
                frame,
                query,
                *selected,
                *list_scroll,
                *detail_scroll,
                *hover_target,
            );
        }
        ModalState::WorkspaceProfiles {
            query,
            selected,
            scroll,
            saving,
            draft_name,
            hover_target,
        } => {
            draw_workspace_profiles_modal(
                frame,
                query,
                state.profiles,
                state.active_profile,
                *selected,
                *scroll,
                *saving,
                draft_name,
                *hover_target,
            );
        }
    }

    areas
}

fn draw_sidebar(frame: &mut Frame, areas: LayoutAreas, state: &RenderState) {
    let area = areas.sidebar;
    if area.width < 3 || area.height < 4 {
        return;
    }
    let border_color = if state.focus == FocusPane::Sidebar {
        pal().border_active
    } else {
        pal().border_dim
    };
    let inner_w = area.width.saturating_sub(1);
    fill_rect_bg(frame, area, pal().bg_panel);
    let div_x = area.x + inner_w;
    {
        let buf = frame.buffer_mut();
        for y in area.y..area.y.saturating_add(area.height) {
            if let Some(cell) = buf.cell_mut((div_x, y)) {
                cell.set_symbol("│");
                cell.set_style(Style::default().fg(border_color).bg(pal().bg_panel));
            }
        }
    }

    let ws_dir = state.config.resolved_workspace_dir();
    let ws_name = ws_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("QcinSpace");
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
                .fg(pal().fg_on_accent())
                .bg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {ws_name} "),
            Style::default().fg(pal().text_muted).bg(pal().bg_panel),
        ),
    ];
    if working_cnt > 0 {
        title_spans.push(Span::styled(
            format!("●{working_cnt} "),
            Style::default()
                .fg(pal().status_working)
                .bg(pal().bg_panel)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if blocked_cnt > 0 {
        title_spans.push(Span::styled(
            format!("◐{blocked_cnt} "),
            Style::default()
                .fg(pal().status_blocked)
                .bg(pal().bg_panel)
                .add_modifier(Modifier::BOLD),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(title_spans)).style(Style::default().bg(pal().bg_panel)),
        Rect::new(area.x, area.y, inner_w, 1),
    );

    if area.height < 6 {
        return;
    }

    // Pinned [+ New] row with subtle left accent indicator when Draft view is active
    let is_draft = state.active_view == ActiveView::Draft;
    let new_bg = if is_draft {
        pal().bg_selected
    } else {
        pal().bg_panel
    };
    let new_style = if is_draft {
        Style::default()
            .fg(pal().accent_cyan)
            .bg(new_bg)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(pal().accent_violet)
            .bg(new_bg)
            .add_modifier(Modifier::BOLD)
    };
    let new_w = areas.sidebar_new_btn.width as usize;
    let mark = if is_draft { "▌" } else { " " };
    let left_lbl = "+ New";
    let right_lbl = "Alt+N ";
    let left_w = unicode_width::UnicodeWidthStr::width(left_lbl);
    let right_w = unicode_width::UnicodeWidthStr::width(right_lbl);
    let new_line = if new_w > left_w + right_w + 2 {
        Line::from(vec![
            Span::styled(mark, Style::default().fg(pal().accent_cyan).bg(new_bg)),
            Span::styled(format!(" {left_lbl}"), new_style),
            Span::styled(
                " ".repeat(new_w - left_w - right_w - 2),
                Style::default().bg(new_bg),
            ),
            Span::styled(right_lbl, Style::default().fg(pal().text_muted).bg(new_bg)),
        ])
    } else {
        Line::from(Span::styled(format!("{mark}{left_lbl}"), new_style))
    };
    frame.render_widget(
        Paragraph::new(new_line).style(Style::default().bg(new_bg)),
        areas.sidebar_new_btn,
    );

    // Filter pill bar: 全部 / 活跃 / 置顶 (keyboard Alt+G + mouse click/hover)
    let active_cnt = state
        .sessions
        .iter()
        .filter(|s| SessionFilter::Active.matches(s))
        .count();
    let pinned_cnt = state.sessions.iter().filter(|s| s.meta.pinned).count();
    let total_cnt = state.sessions.len();
    let filter_pills = [
        (
            SessionFilter::All,
            if total_cnt > 0 {
                format!(" 全部 {total_cnt}")
            } else {
                " 全部".to_string()
            },
        ),
        (
            SessionFilter::Active,
            if active_cnt > 0 {
                format!(" 活跃 {active_cnt}")
            } else {
                " 活跃".to_string()
            },
        ),
        (
            SessionFilter::Pinned,
            if pinned_cnt > 0 {
                format!(" 置顶 {pinned_cnt}")
            } else {
                " 置顶".to_string()
            },
        ),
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
        let search_area = Rect::new(area.x, area.y + 3, inner_w, 1);
        let search_line = Line::from(vec![
            Span::styled(
                " / ",
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(state.search_query, Style::default().fg(pal().text_main)),
            Span::styled("▏", Style::default().fg(pal().accent_cyan)),
        ]);
        frame.render_widget(
            Paragraph::new(search_line).style(Style::default().bg(pal().bg_input())),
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
        if state.split_session == Some(real_idx) {
            prefix_title.push('◫');
        }
        if item.is_external() {
            prefix_title.push('↗');
        }
        prefix_title.push_str(item.meta.display_title());

        let osc_prog = if item.cached_status == SessionStatus::Exited {
            OscProgress::Hidden
        } else {
            item.runtime
                .as_ref()
                .map(SessionRuntime::osc_progress)
                .unwrap_or(OscProgress::Hidden)
        };
        let prog_tag = format_osc_progress_badge(osc_prog, max_name_w < 20).unwrap_or_default();
        let prog_w = unicode_width::UnicodeWidthStr::width(prog_tag.as_str());
        let q_badge = state.queue_badges.get(&item.meta.name).copied();
        let q_tag = q_badge
            .map(|(cnt, paused)| {
                if paused {
                    format!(" ⏸{cnt}")
                } else {
                    format!(" ⏳{cnt}")
                }
            })
            .unwrap_or_default();
        let q_w = unicode_width::UnicodeWidthStr::width(q_tag.as_str());
        let name_budget = max_name_w.saturating_sub(q_w.saturating_add(prog_w));
        let (display_title, used_w) = truncate_display_width(&prefix_title, name_budget);
        let pad = name_budget.saturating_sub(used_w);
        let rel = format_relative_time(item.meta.last_active_at);
        let tag = short_harness_tag(&item.meta.harness);

        let row_bg = if selected { pal().bg_selected } else { pal().bg_panel };
        let name_fg = if selected {
            pal().text_main
        } else if item.has_unread {
            pal().status_blocked
        } else {
            pal().text_secondary()
        };
        let dot_display = if item.has_unread && !selected { "!" } else { dot };
        let dot_fg = if item.has_unread && !selected {
            pal().status_blocked
        } else {
            dot_color
        };

        let row_mark = if selected { "▌" } else { " " };
        let mut row_spans = vec![
            Span::styled(row_mark, Style::default().fg(pal().accent_cyan).bg(row_bg)),
            Span::styled(
                format!("{dot_display} "),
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
        ];
        if !prog_tag.is_empty() {
            let prog_fg = match osc_prog {
                OscProgress::Error(_) => pal().accent_pink,
                OscProgress::Paused(_) => pal().status_blocked,
                OscProgress::Indeterminate => pal().accent_cyan,
                OscProgress::Normal(_) | OscProgress::Hidden => pal().status_working,
            };
            row_spans.push(Span::styled(
                prog_tag,
                Style::default()
                    .fg(prog_fg)
                    .bg(row_bg)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if let Some((_, paused)) = q_badge {
            row_spans.push(Span::styled(
                q_tag,
                Style::default()
                    .fg(if paused {
                        pal().status_blocked
                    } else {
                        pal().accent_cyan
                    })
                    .bg(row_bg),
            ));
        }
        row_spans.push(Span::styled(
            tag.to_string(),
            Style::default().fg(pal().accent_violet).bg(row_bg),
        ));
        row_spans.push(Span::styled(
            format!(" {rel:>3}"),
            Style::default().fg(pal().text_muted).bg(row_bg),
        ));
        lines.push(Line::from(row_spans));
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

    // Subtle hairline separator above footer buttons
    if area.height >= 8 && inner_w > 0 {
        let sep_y = area.y + area.height - 2;
        frame.render_widget(
            Paragraph::new(Span::styled(
                "─".repeat(inner_w as usize),
                Style::default().fg(pal().border_dim).bg(pal().bg_panel),
            )),
            Rect::new(area.x, sep_y, inner_w, 1),
        );
    }

    // Compact 1-row footer split cleanly in thirds (no ambiguous-width emojis or brackets)
    let footer_btns = [
        (areas.sidebar_import_btn, " 导入 ", pal().status_working),
        (areas.sidebar_settings_btn, " 设置 ", pal().accent_violet),
        (areas.sidebar_help_btn, " 帮助 ", pal().accent_cyan),
    ];
    for (i, (rect, label, accent)) in footer_btns.iter().enumerate() {
        if rect.width == 0 || rect.height == 0 {
            continue;
        }
        let hovered = state.sidebar_footer_hover == Some(i as u8);
        let style = if hovered {
            Style::default()
                .fg(*accent)
                .bg(pal().bg_selected)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().text_muted).bg(pal().bg_panel)
        };
        let (lbl_fit, lbl_w) = truncate_display_width(label, rect.width as usize);
        let pad_l = (rect.width as usize).saturating_sub(lbl_w) / 2;
        let pad_r = (rect.width as usize).saturating_sub(lbl_w + pad_l);
        let text = format!("{}{lbl_fit}{}", " ".repeat(pad_l), " ".repeat(pad_r));
        frame.render_widget(Paragraph::new(Line::from(Span::styled(text, style))), *rect);
    }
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
    if count == 0 || area.width < 11 || area.height == 0 {
        return;
    }
    let bg = if hovered {
        pal().accent_pink
    } else {
        pal().status_blocked
    };
    let label = format!(" {count} 待处理 ");
    let (fit, _) = truncate_display_width(&label, area.width as usize);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            fit,
            Style::default()
                .fg(pal().bg_panel)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        ))),
        area,
    );
}

struct WrappedLine {
    text: String,
    start_char: usize,
}

fn wrap_draft_lines(
    text: &str,
    cursor_char_idx: usize,
    max_w: usize,
) -> (Vec<WrappedLine>, usize, usize) {
    use unicode_width::UnicodeWidthChar;
    let width = max_w.max(1);
    let mut lines: Vec<WrappedLine> = Vec::new();
    let mut cur_line = String::new();
    let mut cur_start = 0usize;
    let mut cur_w = 0usize;
    let mut vis_cur_row = 0usize;
    let mut vis_cur_col = 0usize;
    let mut cursor_placed = false;

    for (ci, ch) in text.chars().enumerate() {
        if ci == cursor_char_idx {
            vis_cur_row = lines.len();
            vis_cur_col = cur_w.min(width.saturating_sub(1));
            cursor_placed = true;
        }
        if ch == '\n' {
            lines.push(WrappedLine {
                text: std::mem::take(&mut cur_line),
                start_char: cur_start,
            });
            cur_start = ci + 1;
            cur_w = 0;
            continue;
        }
        let cw = ch.width().unwrap_or(0);
        if cur_w > 0 && cur_w + cw > width {
            lines.push(WrappedLine {
                text: std::mem::take(&mut cur_line),
                start_char: cur_start,
            });
            cur_start = ci;
            cur_w = 0;
            if ci == cursor_char_idx {
                vis_cur_row = lines.len();
                vis_cur_col = 0;
            }
        }
        cur_line.push(ch);
        cur_w += cw;
    }

    if !cursor_placed {
        if cur_w >= width && width > 0 {
            vis_cur_row = lines.len();
            vis_cur_col = width.saturating_sub(1);
        } else {
            vis_cur_row = lines.len();
            vis_cur_col = cur_w;
        }
    }

    lines.push(WrappedLine {
        text: cur_line,
        start_char: cur_start,
    });
    (lines, vis_cur_row, vis_cur_col)
}

fn fill_rect_bg(frame: &mut Frame, rect: Rect, bg: Color) {
    let buf = frame.buffer_mut();
    for y in rect.y..rect.y.saturating_add(rect.height) {
        for x in rect.x..rect.x.saturating_add(rect.width) {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_symbol(" ");
                cell.set_style(Style::default().bg(bg));
            }
        }
    }
}

fn paint_left_stripe(frame: &mut Frame, rect: Rect, fg: Color, bg: Color, ch: &str) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    let buf = frame.buffer_mut();
    for y in rect.y..rect.y.saturating_add(rect.height) {
        if let Some(cell) = buf.cell_mut((rect.x, y)) {
            cell.set_symbol(ch);
            cell.set_style(Style::default().fg(fg).bg(bg));
        }
    }
}

fn render_wallpaper_halfblock(frame: &mut Frame, area: Rect, grid: &HalfBlockGrid) {
    if area.width == 0 || area.height == 0 || grid.width == 0 || grid.height == 0 {
        return;
    }
    let buf = frame.buffer_mut();
    let max_rows = grid.height.min(area.height);
    let max_cols = grid.width.min(area.width);
    for r in 0..max_rows {
        for c in 0..max_cols {
            let idx = (r as usize) * (grid.width as usize) + (c as usize);
            let Some(&(top, bot)) = grid.cells.get(idx) else {
                continue;
            };
            let Some(cell) = buf.cell_mut((area.x + c, area.y + r)) else {
                continue;
            };
            match (top, bot) {
                (Some((tr, tg, tb)), Some((br, bg, bb))) => {
                    cell.set_symbol("▀");
                    cell.set_style(
                        Style::default()
                            .fg(Color::Rgb(tr, tg, tb))
                            .bg(Color::Rgb(br, bg, bb)),
                    );
                }
                (Some((tr, tg, tb)), None) => {
                    cell.set_symbol("▀");
                    cell.set_style(Style::default().fg(Color::Rgb(tr, tg, tb)));
                }
                (None, Some((br, bg, bb))) => {
                    cell.set_symbol("▄");
                    cell.set_style(Style::default().fg(Color::Rgb(br, bg, bb)));
                }
                (None, None) => {}
            }
        }
    }
}

fn alpha_over(fg: (u8, u8, u8), a: u8, bg: (u8, u8, u8)) -> (u8, u8, u8) {
    let af = a as u16;
    let inv = 255 - af;
    (
        ((fg.0 as u16 * af + bg.0 as u16 * inv + 127) / 255) as u8,
        ((fg.1 as u16 * af + bg.1 as u16 * inv + 127) / 255) as u8,
        ((fg.2 as u16 * af + bg.2 as u16 * inv + 127) / 255) as u8,
    )
}

fn color_or(c: Color, fallback: (u8, u8, u8)) -> (u8, u8, u8) {
    match c {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => fallback,
    }
}

fn render_halfblock_grid(frame: &mut Frame, area: Rect, grid: &HalfBlockGrid) {
    if area.width == 0 || area.height == 0 || grid.width == 0 || grid.height == 0 {
        return;
    }
    let fallback_bg = color_to_rgb(pal().bg_panel);
    let ox = area.x + area.width.saturating_sub(grid.width) / 2;
    let oy = area.y + area.height.saturating_sub(grid.height) / 2;
    let buf = frame.buffer_mut();
    let max_rows = grid.height.min(area.height);
    let max_cols = grid.width.min(area.width);
    let has_alphas = grid.alphas.len() == grid.cells.len();
    for r in 0..max_rows {
        for c in 0..max_cols {
            let idx = (r as usize) * (grid.width as usize) + (c as usize);
            let Some(&(top, bot)) = grid.cells.get(idx) else {
                continue;
            };
            let (ta, ba) = if has_alphas {
                grid.alphas[idx]
            } else {
                (255, 255)
            };
            if (top.is_none() || ta == 0) && (bot.is_none() || ba == 0) {
                continue;
            }
            let Some(cell) = buf.cell_mut((ox + c, oy + r)) else {
                continue;
            };
            if has_alphas {
                let (under_top, under_bot) = match cell.symbol() {
                    "▀" => (color_or(cell.fg, fallback_bg), color_or(cell.bg, fallback_bg)),
                    "▄" => (color_or(cell.bg, fallback_bg), color_or(cell.fg, fallback_bg)),
                    _ => {
                        let b = color_or(cell.bg, fallback_bg);
                        (b, b)
                    }
                };
                let out_top = match top {
                    Some(fg) if ta > 0 => alpha_over(fg, ta, under_top),
                    _ => under_top,
                };
                let out_bot = match bot {
                    Some(fg) if ba > 0 => alpha_over(fg, ba, under_bot),
                    _ => under_bot,
                };
                cell.set_symbol("▀");
                cell.set_style(
                    Style::default()
                        .fg(Color::Rgb(out_top.0, out_top.1, out_top.2))
                        .bg(Color::Rgb(out_bot.0, out_bot.1, out_bot.2)),
                );
            } else {
                match (top, bot) {
                    (Some((tr, tg, tb)), Some((br, bg, bb))) => {
                        cell.set_symbol("▀");
                        cell.set_style(
                            Style::default()
                                .fg(Color::Rgb(tr, tg, tb))
                                .bg(Color::Rgb(br, bg, bb)),
                        );
                    }
                    (Some((tr, tg, tb)), None) => {
                        cell.set_symbol("▀");
                        cell.set_style(Style::default().fg(Color::Rgb(tr, tg, tb)));
                    }
                    (None, Some((br, bg, bb))) => {
                        cell.set_symbol("▄");
                        cell.set_style(Style::default().fg(Color::Rgb(br, bg, bb)));
                    }
                    (None, None) => {}
                }
            }
        }
    }
}

/// Paint text spans directly over a frosted-glass half-block canvas without dark sticker boxes.
/// Any span without an explicit `bg` inherits the midpoint RGB of the underlying `▀`/`▄` cell.
fn paint_spans_over_canvas(frame: &mut Frame, rect: Rect, spans: &[Span<'_>]) {
    use unicode_width::UnicodeWidthChar;
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    let fallback_bg = color_to_rgb(pal().bg_panel);
    let buf = frame.buffer_mut();
    let max_x = rect.x.saturating_add(rect.width);
    let mut cx = rect.x;
    let cy = rect.y;
    let mut utf8_buf = [0u8; 4];
    for span in spans {
        for ch in span.content.chars() {
            let cw = ch.width().unwrap_or(0) as u16;
            if cw == 0 {
                continue;
            }
            if cx.saturating_add(cw) > max_x {
                return;
            }
            let Some(cell) = buf.cell_mut((cx, cy)) else {
                return;
            };
            let sampled_bg = match cell.symbol() {
                "▀" | "▄" => {
                    let top = color_or(cell.fg, fallback_bg);
                    let bot = color_or(cell.bg, fallback_bg);
                    Color::Rgb(
                        (top.0 as u16 + bot.0 as u16).div_ceil(2) as u8,
                        (top.1 as u16 + bot.1 as u16).div_ceil(2) as u8,
                        (top.2 as u16 + bot.2 as u16).div_ceil(2) as u8,
                    )
                }
                _ => cell.bg,
            };
            let mut st = span.style;
            st.bg = Some(st.bg.unwrap_or(sampled_bg));
            cell.set_symbol(ch.encode_utf8(&mut utf8_buf));
            cell.set_style(st);
            if cw == 2 {
                if let Some(cont) = buf.cell_mut((cx + 1, cy)) {
                    cont.set_symbol(" ");
                    cont.set_style(Style::default().bg(st.bg.unwrap_or(sampled_bg)));
                }
            }
            cx = cx.saturating_add(cw);
        }
    }
}

fn draw_draft(frame: &mut Frame, areas: &mut LayoutAreas, state: &RenderState) {
    let area = areas.main_pane;
    let slash_matches = state
        .slash_query
        .map(|q| filter_slash_commands(&state.harness_profile.commands, q));
    let slash_count = slash_matches.as_ref().map(std::vec::Vec::len);
    let has_attachments = !state.draft_attachments.is_empty();
    let banner_rows = match state.draft_banner {
        RenderedBanner::None => 0,
        RenderedBanner::HalfBlock(g) => g.height.min(10),
        RenderedBanner::KittyFile { rows, .. } | RenderedBanner::KittyPreset { rows, .. } => {
            (*rows).clamp(3, 10)
        }
        RenderedBanner::TextArt(lines) => (lines.len() as u16).clamp(1, 10),
    };

    // Compute preliminary geometry to get exact soft-wrap width, then refine with visual line count
    let prelim = compute_draft_geometry_ex(
        area,
        2,
        state.draft_history_pos.is_some(),
        slash_count,
        banner_rows,
        has_attachments,
    );
    let wrap_w = prelim.text_area.width.max(1) as usize;
    let (wrapped, vis_cur_row, vis_cur_col) =
        wrap_draft_lines(&state.draft.text, state.draft.cursor, wrap_w);
    let visual_lines = if state.draft.text.is_empty() {
        2
    } else {
        wrapped.len().max(2)
    };
    let geom = compute_draft_geometry_ex(
        area,
        visual_lines,
        state.draft_history_pos.is_some(),
        slash_count,
        banner_rows,
        has_attachments,
    );

    areas.draft_card = geom.card;
    areas.draft_version_btn = Rect::default();
    areas.draft_attach_btns = [Rect::default(); 6];
    areas.draft_slash_popup = geom.slash_popup.unwrap_or_default();
    areas.draft_slash_list = geom.slash_list_area.unwrap_or_default();
    areas.kitty_banner_rect = None;
    areas.kitty_wallpaper_rect = None;

    // Optional DIY wallpaper: native HD Kitty/Ghostty z-layer OR silky frosted-glass half-block diffusion
    let has_halfblock_wp = !state.use_kitty_wallpaper && state.wallpaper_grid.is_some();
    if state.use_kitty_wallpaper {
        if matches!(state.modal, ModalState::None | ModalState::Settings(_))
            && state.subshell.is_none()
            && !state.search_active
            && area.width >= 8
            && area.height >= 4
        {
            areas.kitty_wallpaper_rect = Some(area);
        }
    } else if let Some(wp) = state.wallpaper_grid {
        fill_rect_bg(frame, area, pal().bg_panel);
        render_wallpaper_halfblock(frame, area, wp);
    }

    // Minimal top bar: only the sidebar toggle glyph (plus urgent badge if a background session waits)
    if geom.top_bar.height > 0 && geom.top_bar.width > 0 {
        let toggle_icon = if state.sidebar_visible { " ◀ " } else { " ▶ " };
        if has_halfblock_wp {
            paint_spans_over_canvas(
                frame,
                geom.top_bar,
                &[Span::styled(toggle_icon, Style::default().fg(pal().text_muted))],
            );
        } else {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    toggle_icon,
                    Style::default().fg(pal().text_muted),
                ))),
                geom.top_bar,
            );
        }
        let urgent_cnt = count_urgent_sessions(state.sessions, state.active_view);
        draw_header_urgent_btn(
            frame,
            areas.header_urgent_btn,
            urgent_cnt,
            state.header_urgent_hovered,
        );
    }

    // Optional DIY start-screen banner OR quiet 1-line brand mark
    if let Some(ba) = geom.banner_area {
        match state.draft_banner {
            RenderedBanner::HalfBlock(grid) => render_halfblock_grid(frame, ba, grid),
            RenderedBanner::TextArt(lines) => {
                let text_lines: Vec<Line> = lines
                    .iter()
                    .take(ba.height as usize)
                    .map(|l| {
                        let (fit, w) = truncate_display_width(l, ba.width as usize);
                        let pad = (ba.width as usize).saturating_sub(w) / 2;
                        Line::from(Span::styled(
                            format!("{}{fit}", " ".repeat(pad)),
                            Style::default().fg(pal().accent_cyan),
                        ))
                    })
                    .collect();
                frame.render_widget(Paragraph::new(text_lines), ba);
            }
            RenderedBanner::KittyFile { cols, rows, .. }
            | RenderedBanner::KittyPreset { cols, rows, .. } => {
                let (fc, fr) = fit_kitty_dims(
                    *cols as u32,
                    (*rows as u32) * 2,
                    ba.width,
                    ba.height,
                );
                if matches!(state.modal, ModalState::None)
                    && state.subshell.is_none()
                    && !state.search_active
                {
                    let ox = ba.x + ba.width.saturating_sub(fc) / 2;
                    let oy = ba.y + ba.height.saturating_sub(fr) / 2;
                    areas.kitty_banner_rect = Some(Rect::new(ox, oy, fc, fr));
                }
            }
            RenderedBanner::None => {}
        }
    } else if let Some(title_row) = geom.title_row {
        if state.use_kitty_wallpaper {
            let badge_w = 6u16.min(title_row.width);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " qcin ",
                    Style::default()
                        .fg(pal().text_main)
                        .bg(pal().bg_panel)
                        .add_modifier(Modifier::BOLD),
                ))),
                Rect::new(title_row.x, title_row.y, badge_w, 1),
            );
        } else if has_halfblock_wp {
            paint_spans_over_canvas(
                frame,
                title_row,
                &[Span::styled(
                    "qcin",
                    Style::default()
                        .fg(pal().text_main)
                        .add_modifier(Modifier::BOLD),
                )],
            );
        } else {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "qcin",
                    Style::default()
                        .fg(pal().text_muted)
                        .add_modifier(Modifier::BOLD),
                ))),
                title_row,
            );
        }
    }

    // OpenCode-style elevated composer card with left accent bar
    let accent_color = if state.focus == FocusPane::Main {
        pal().border_active
    } else {
        pal().border_dim
    };
    fill_rect_bg(frame, geom.card, pal().bg_surface);
    paint_left_stripe(frame, geom.card, accent_color, pal().bg_surface, "▌");

    // Composer text / placeholder
    let text_h = geom.text_area.height as usize;
    let mut scroll_y = 0usize;
    if geom.text_area.width > 0 && text_h > 0 {
        if state.draft.text.is_empty() {
            let placeholder = format!("输入任务，或输入 / 使用 {} 斜杠命令…", state.draft_harness);
            let (fit, _) = truncate_display_width(&placeholder, geom.text_area.width as usize);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    fit,
                    Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                ))),
                geom.text_area,
            );
        } else {
            if vis_cur_row >= text_h {
                scroll_y = vis_cur_row + 1 - text_h;
            }
            let slash_token_end_char = if state.draft.text.starts_with('/') {
                state
                    .draft
                    .text
                    .chars()
                    .take_while(|c| !c.is_whitespace())
                    .count()
            } else {
                0
            };

            let render_lines: Vec<Line> = wrapped
                .iter()
                .skip(scroll_y)
                .take(text_h)
                .map(|wl| {
                    if slash_token_end_char == 0 || wl.start_char >= slash_token_end_char {
                        return Line::from(Span::styled(
                            wl.text.as_str(),
                            Style::default().fg(pal().text_main).bg(pal().bg_surface),
                        ));
                    }
                    let cmd_chars = slash_token_end_char.saturating_sub(wl.start_char);
                    let split_byte = wl
                        .text
                        .char_indices()
                        .nth(cmd_chars)
                        .map(|(b, _)| b)
                        .unwrap_or(wl.text.len());
                    let (head, tail) = wl.text.split_at(split_byte);
                    let mut spans = vec![Span::styled(
                        head,
                        Style::default()
                            .fg(pal().accent_cyan)
                            .bg(pal().bg_surface)
                            .add_modifier(Modifier::BOLD),
                    )];
                    if !tail.is_empty() {
                        spans.push(Span::styled(
                            tail,
                            Style::default().fg(pal().text_main).bg(pal().bg_surface),
                        ));
                    }
                    Line::from(spans)
                })
                .collect();

            frame.render_widget(Paragraph::new(render_lines), geom.text_area);
        }
    }

    // Removable attachment chips row (single-width ◆/◇ symbols, safe across Windows/Linux)
    if let Some(att_row) = geom.attachments_row {
        let mut cx = att_row.x;
        let max_x = att_row.x + att_row.width;
        let total = state.draft_attachments.len();
        for (i, att) in state.draft_attachments.iter().enumerate() {
            if i >= areas.draft_attach_btns.len() {
                let more = format!(" +{} ", total - i);
                let mw = more.len() as u16;
                if cx + mw <= max_x {
                    frame.render_widget(
                        Paragraph::new(Line::from(Span::styled(
                            more,
                            Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                        ))),
                        Rect::new(cx, att_row.y, mw, 1),
                    );
                }
                break;
            }
            let glyph = if att.is_image { "◆" } else { "◇" };
            let fg = if att.is_image {
                pal().accent_violet
            } else {
                pal().accent_cyan
            };
            let (short_name, _) = truncate_display_width(&att.name, 16);
            let label = format!(" {glyph} {short_name} · {} × ", format_bytes_short(att.size_bytes));
            let lw = unicode_width::UnicodeWidthStr::width(label.as_str()) as u16;
            let avail = max_x.saturating_sub(cx);
            if avail < 6 {
                break;
            }
            let cw = lw.min(avail);
            let (fit, _) = truncate_display_width(&label, cw as usize);
            let chip_rect = Rect::new(cx, att_row.y, cw, 1);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    fit,
                    Style::default().fg(fg).bg(pal().bg_selected),
                ))),
                chip_rect,
            );
            areas.draft_attach_btns[i] = chip_rect;
            cx = cx.saturating_add(cw + 1);
        }
    }

    // Integrated single-line composer footer: `<harness> ▾  model · detail      [‹ cur/tot ›]  ↵ 发送`
    areas.draft_harness_btn = Rect::default();
    areas.draft_hist_prev_btn = Rect::default();
    areas.draft_hist_next_btn = Rect::default();
    areas.draft_submit_btn = Rect::default();

    if geom.footer_area.width > 0 && geom.footer_area.height > 0 {
        let fa = geom.footer_area;
        let fw = fa.width as usize;

        // 1. Left: harness selector pill
        let h_label = format!("{} ▾", state.draft_harness);
        let h_w = unicode_width::UnicodeWidthStr::width(h_label.as_str()).min(fw);
        let h_bg = if state.draft_hover_btn == Some(0) {
            pal().bg_selected
        } else {
            pal().bg_surface
        };
        let (h_fit, h_used) = truncate_display_width(&h_label, h_w);
        let h_rect = Rect::new(fa.x, fa.y, h_used as u16, 1);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                h_fit,
                Style::default()
                    .fg(pal().accent_cyan)
                    .bg(h_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            h_rect,
        );
        areas.draft_harness_btn = h_rect;

        // 2. Right: submit cue
        let is_slash_prompt = state.draft.text.trim_start().starts_with('/');
        let submit_label = if state.draft.is_empty() {
            " ↵ "
        } else if is_slash_prompt {
            " ↵ 执行 "
        } else {
            " ↵ 发送 "
        };
        let sub_w = unicode_width::UnicodeWidthStr::width(submit_label).min(fw.saturating_sub(h_used));
        if sub_w > 0 {
            let sub_rect = Rect::new(
                fa.x + fa.width.saturating_sub(sub_w as u16),
                fa.y,
                sub_w as u16,
                1,
            );
            let sub_style = if state.draft.is_empty() {
                Style::default().fg(pal().text_muted).bg(pal().bg_surface)
            } else if state.draft_hover_btn == Some(3) {
                Style::default()
                    .fg(pal().bg_panel)
                    .bg(pal().status_working)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(pal().status_working)
                    .bg(pal().bg_surface)
                    .add_modifier(Modifier::BOLD)
            };
            let (s_fit, _) = truncate_display_width(submit_label, sub_w);
            frame.render_widget(Paragraph::new(Line::from(Span::styled(s_fit, sub_style))), sub_rect);
            areas.draft_submit_btn = sub_rect;
        }

        // 3. Optional compact history stepper (ONLY visible while browsing history)
        let mut right_limit_x = if areas.draft_submit_btn.width > 0 {
            areas.draft_submit_btn.x
        } else {
            fa.x + fa.width
        };
        if let Some((cur, tot)) = state.draft_history_pos {
            let mid_lbl = format!(" {cur}/{tot} ");
            let mid_w = unicode_width::UnicodeWidthStr::width(mid_lbl.as_str());
            let ctrl_total = 3 + mid_w + 3;
            let free_cols = right_limit_x.saturating_sub(h_rect.x + h_rect.width) as usize;
            if free_cols >= ctrl_total + 2 {
                let next_x = right_limit_x.saturating_sub(4);
                let next_rect = Rect::new(next_x, fa.y, 3, 1);
                let mid_x = next_x.saturating_sub(mid_w as u16);
                let mid_rect = Rect::new(mid_x, fa.y, mid_w as u16, 1);
                let prev_x = mid_x.saturating_sub(3);
                let prev_rect = Rect::new(prev_x, fa.y, 3, 1);

                let prev_bg = if state.draft_hover_btn == Some(1) {
                    pal().bg_selected
                } else {
                    pal().bg_surface
                };
                let next_bg = if state.draft_hover_btn == Some(2) {
                    pal().bg_selected
                } else {
                    pal().bg_surface
                };
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        " ‹ ",
                        Style::default().fg(pal().accent_violet).bg(prev_bg),
                    ))),
                    prev_rect,
                );
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        mid_lbl,
                        Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                    ))),
                    mid_rect,
                );
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        " › ",
                        Style::default().fg(pal().accent_violet).bg(next_bg),
                    ))),
                    next_rect,
                );
                areas.draft_hist_prev_btn = prev_rect;
                areas.draft_hist_next_btn = next_rect;
                right_limit_x = prev_x;
            }
        }

        // 4. Middle: live harness model/effort summary (strictly truncated, never wraps)
        let sum_start_x = h_rect.x + h_rect.width + 2;
        if right_limit_x > sum_start_x + 2 {
            let max_sum_w = (right_limit_x - sum_start_x - 1) as usize;
            let summary = state.harness_profile.display_summary();
            if !summary.is_empty() {
                let (fit, _) = truncate_display_width(&summary, max_sum_w);
                let sum_rect = Rect::new(sum_start_x, fa.y, max_sum_w as u16, 1);
                let styled_line = if let Some((model_part, detail_part)) = fit.split_once(" · ") {
                    Line::from(vec![
                        Span::styled(
                            model_part,
                            Style::default().fg(pal().text_main).bg(pal().bg_surface),
                        ),
                        Span::styled(
                            format!(" · {detail_part}"),
                            Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                        ),
                    ])
                } else {
                    Line::from(Span::styled(
                        fit,
                        Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                    ))
                };
                frame.render_widget(Paragraph::new(styled_line), sum_rect);
            }
        }
    }

    // Slash command autocomplete popup OR quiet 1-line OpenCode-style hint row
    if let (Some(q), Some(matches), Some(pop), Some(list_area)) = (
        state.slash_query,
        slash_matches.as_ref(),
        geom.slash_popup,
        geom.slash_list_area,
    ) {
        frame.render_widget(Clear, pop);
        fill_rect_bg(frame, pop, pal().bg_header);
        paint_left_stripe(frame, pop, pal().accent_cyan, pal().bg_header, "│");

        if pop.width > 1 {
            let div_rect = Rect::new(pop.x + 1, pop.y, pop.width - 1, 1);
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "─".repeat(div_rect.width as usize),
                    Style::default().fg(pal().border_dim).bg(pal().bg_header),
                )),
                div_rect,
            );
        }

        let list_h = list_area.height as usize;
        if matches.is_empty() {
            if list_h > 0 && list_area.width > 2 {
                let msg = format!(" 未匹配内置命令 · Enter 直接发送 /{q} 给 {}", state.draft_harness);
                let (fit, _) = truncate_display_width(&msg, list_area.width.saturating_sub(2) as usize);
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        fit,
                        Style::default().fg(pal().text_muted).bg(pal().bg_header),
                    ))),
                    Rect::new(list_area.x + 2, list_area.y, list_area.width - 2, 1),
                );
            }
        } else if list_h > 0 && list_area.width > 4 {
            let selected = state.slash_selected.min(matches.len().saturating_sub(1));
            let row_inner_x = list_area.x + 1;
            let row_inner_w = list_area.width.saturating_sub(1) as usize;
            let cmd_col_w = 22usize.min(row_inner_w / 2).max(10);

            let mut rows: Vec<Line> = Vec::with_capacity(list_h);
            for (rel, cmd) in matches.iter().skip(state.slash_scroll).take(list_h).enumerate() {
                let abs = state.slash_scroll + rel;
                let is_sel = abs == selected;
                let row_bg = if is_sel { pal().bg_selected } else { pal().bg_header };

                let cmd_name = format!(" /{}", cmd.name);
                let (cmd_fit, cmd_used) = truncate_display_width(&cmd_name, cmd_col_w);
                let badge = cmd.source.badge();
                let badge_txt = badge.map(|b| format!(" {b} ")).unwrap_or_default();
                let badge_w = unicode_width::UnicodeWidthStr::width(badge_txt.as_str());

                let arg_txt = cmd
                    .arg_hint
                    .as_deref()
                    .map(|a| format!(" {a}"))
                    .unwrap_or_default();
                let arg_budget = cmd_col_w.saturating_sub(cmd_used);
                let (arg_fit, arg_used) = if !arg_txt.is_empty() && arg_budget >= 4 {
                    truncate_display_width(&arg_txt, arg_budget)
                } else {
                    (String::new(), 0)
                };
                let left_pad = cmd_col_w.saturating_sub(cmd_used + arg_used);

                let desc_budget = row_inner_w.saturating_sub(cmd_col_w + 1 + badge_w + 1);
                let (desc_fit, desc_used) = truncate_display_width(&cmd.description, desc_budget);
                let mid_pad = row_inner_w.saturating_sub(cmd_col_w + 1 + desc_used + badge_w);

                let mut spans = vec![
                    Span::styled(
                        cmd_fit,
                        Style::default()
                            .fg(pal().accent_cyan)
                            .bg(row_bg)
                            .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
                    ),
                    Span::styled(
                        arg_fit,
                        Style::default().fg(pal().text_muted).bg(row_bg),
                    ),
                    Span::styled(" ".repeat(left_pad + 1), Style::default().bg(row_bg)),
                    Span::styled(
                        desc_fit,
                        Style::default()
                            .fg(if is_sel { pal().text_main } else { pal().text_muted })
                            .bg(row_bg),
                    ),
                    Span::styled(" ".repeat(mid_pad), Style::default().bg(row_bg)),
                ];
                if let Some(b) = badge {
                    let b_fg = match b {
                        "skill" => pal().accent_violet,
                        "ext" => pal().accent_cyan,
                        _ => pal().status_working,
                    };
                    spans.push(Span::styled(
                        badge_txt,
                        Style::default().fg(b_fg).bg(row_bg),
                    ));
                }
                rows.push(Line::from(spans));
            }
            frame.render_widget(
                Paragraph::new(rows),
                Rect::new(row_inner_x, list_area.y, list_area.width - 1, list_area.height),
            );
        }

        // Micro-footer inside popup
        if pop.height >= 2 && pop.width > 4 {
            let fy = pop.y + pop.height - 1;
            let foot_rect = Rect::new(pop.x + 1, fy, pop.width - 1, 1);
            let fw = foot_rect.width as usize;
            let right = format!(" {} ", matches.len());
            let right_w = right.len();
            let left_raw = " ↑↓ 选择  Tab 补全  Enter 执行  Esc 关闭";
            let (left_fit, left_w) = truncate_display_width(left_raw, fw.saturating_sub(right_w + 1));
            let gap = fw.saturating_sub(left_w + right_w);
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(left_fit, Style::default().fg(pal().text_muted).bg(pal().bg_header)),
                    Span::styled(" ".repeat(gap), Style::default().bg(pal().bg_header)),
                    Span::styled(right, Style::default().fg(pal().accent_cyan).bg(pal().bg_header)),
                ])),
                foot_rect,
            );
        }
    } else if geom.hint_row.height > 0 && geom.hint_row.width >= 20 {
        let hints: &[(&str, &str)] = if geom.hint_row.width >= 72 {
            &[
                ("/", "命令"),
                ("Ctrl+V", "贴图/文件"),
                ("Alt+M", "引擎"),
                ("Alt+↑", "历史"),
                ("Alt+P", "面板"),
            ]
        } else if geom.hint_row.width >= 60 {
            &[("/", "命令"), ("Alt+M", "引擎"), ("Alt+↑", "历史"), ("Alt+P", "面板")]
        } else if geom.hint_row.width >= 44 {
            &[("/", "命令"), ("Alt+M", "引擎"), ("Alt+P", "面板")]
        } else {
            &[("/", "命令"), ("Alt+P", "面板")]
        };
        let use_kitty_pill = state.use_kitty_wallpaper;
        let (key_style, lbl_style, sep_style) = if use_kitty_pill {
            (
                Style::default().fg(pal().text_main).bg(pal().bg_panel),
                Style::default().fg(pal().text_muted).bg(pal().bg_panel),
                Style::default().bg(pal().bg_panel),
            )
        } else {
            (
                Style::default().fg(pal().text_main),
                Style::default().fg(pal().text_muted),
                Style::default(),
            )
        };
        let mut spans: Vec<Span> = Vec::new();
        let mut total_w = 0usize;
        if use_kitty_pill {
            spans.push(Span::styled(" ", sep_style));
            total_w += 1;
        }
        for (i, (k, lbl)) in hints.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled("   ", sep_style));
                total_w += 3;
            }
            spans.push(Span::styled(*k, key_style));
            spans.push(Span::styled(" ", sep_style));
            spans.push(Span::styled(*lbl, lbl_style));
            total_w += unicode_width::UnicodeWidthStr::width(*k)
                + 1
                + unicode_width::UnicodeWidthStr::width(*lbl);
        }
        if use_kitty_pill {
            spans.push(Span::styled(" ", sep_style));
            total_w += 1;
        }
        let pill_w = total_w.min(geom.hint_row.width as usize) as u16;
        let pill_x = geom.hint_row.x + geom.hint_row.width.saturating_sub(pill_w);
        let hint_rect = Rect::new(pill_x, geom.hint_row.y, pill_w, 1);
        if has_halfblock_wp {
            paint_spans_over_canvas(frame, hint_rect, &spans);
        } else {
            frame.render_widget(Paragraph::new(Line::from(spans)), hint_rect);
        }
    }

    // Hardware cursor synced to soft-wrapped visual position
    if state.focus == FocusPane::Main
        && matches!(state.modal, ModalState::None)
        && !state.search_active
        && geom.text_area.width > 0
        && geom.text_area.height > 0
    {
        let rel_row = vis_cur_row.saturating_sub(scroll_y);
        let cx = geom.text_area.x + (vis_cur_col as u16).min(geom.text_area.width.saturating_sub(1));
        let cy = geom.text_area.y + (rel_row as u16).min(geom.text_area.height.saturating_sub(1));
        frame.set_cursor_position((cx, cy));
    }

    // OpenCode-style quiet 1-row bottom bar (toast coexists with clickable version badge)
    if geom.bottom_bar.height > 0 && geom.bottom_bar.width > 0 {
        let ver = if state.has_unseen_changelog {
            format!("● v{} ", env!("CARGO_PKG_VERSION"))
        } else {
            format!(" v{} ", env!("CARGO_PKG_VERSION"))
        };
        let ver_w = unicode_width::UnicodeWidthStr::width(ver.as_str());
        let ver_cols = (ver_w as u16).min(geom.bottom_bar.width);
        areas.draft_version_btn = Rect::new(
            geom.bottom_bar.x + geom.bottom_bar.width.saturating_sub(ver_cols),
            geom.bottom_bar.y,
            ver_cols,
            1,
        );
        let left_max = (geom.bottom_bar.width as usize).saturating_sub(ver_w + 2);
        let (left_fit, left_w, left_style) = if let Some(toast) = state.status_toast {
            let (fit, w) = truncate_display_width(&format!(" ▎ {toast}"), left_max);
            (fit, w, Style::default().fg(pal().status_blocked))
        } else {
            let ws_short = format_short_path(&state.config.resolved_workspace_dir());
            let (fit, w) = truncate_display_width(&format!(" {ws_short}"), left_max);
            (fit, w, Style::default().fg(pal().text_muted))
        };
        let gap = (geom.bottom_bar.width as usize).saturating_sub(left_w + ver_w);
        let ver_style = if state.draft_hover_btn == Some(4) {
            Style::default()
                .fg(pal().fg_on_accent())
                .bg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD)
        } else if state.has_unseen_changelog {
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().text_muted)
        };
        let bottom_spans = [
            Span::styled(left_fit, left_style),
            Span::raw(" ".repeat(gap)),
            Span::styled(ver, ver_style),
        ];
        if has_halfblock_wp {
            paint_spans_over_canvas(frame, geom.bottom_bar, &bottom_spans);
        } else {
            frame.render_widget(
                Paragraph::new(Line::from(bottom_spans.to_vec())),
                geom.bottom_bar,
            );
        }
    }
}

fn draw_session(
    frame: &mut Frame,
    areas: &mut LayoutAreas,
    idx: usize,
    state: &RenderState,
    pane_focused: bool,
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
    let hbg = if pane_focused {
        pal().bg_header
    } else {
        pal().bg_panel
    };

    // Reset header action buttons and pack ONLY visible buttons cleanly from right to left
    areas.header_profile_btn = Rect::default();
    areas.header_queue_btn = Rect::default();
    areas.header_diff_btn = Rect::default();
    areas.header_urgent_btn = Rect::default();
    areas.header_sleep_btn = Rect::default();
    areas.header_shell_btn = Rect::default();

    let urgent_cnt = count_urgent_sessions(state.sessions, state.active_view);
    let queue_info = state
        .queue_badges
        .get(&item.meta.name)
        .copied()
        .filter(|&(cnt, _)| cnt > 0);
    let is_running = item.runtime.is_some();
    let min_left_w = header_area.x.saturating_add(18);
    let mut right_x = header_area.x.saturating_add(header_area.width);
    let alloc_btn = |rx: &mut u16, w: u16| -> Option<Rect> {
        if *rx >= min_left_w.saturating_add(w + 1) {
            let x = rx.saturating_sub(w);
            *rx = x.saturating_sub(1);
            Some(Rect::new(x, header_area.y, w, 1))
        } else {
            None
        }
    };
    if let Some(r) = alloc_btn(&mut right_x, 10) {
        areas.header_shell_btn = r;
    }
    if let Some(r) = alloc_btn(&mut right_x, 8) {
        areas.header_sleep_btn = r;
    }
    if urgent_cnt > 0 {
        let lbl_w = unicode_width::UnicodeWidthStr::width(format!(" {urgent_cnt} 待处理 ").as_str())
            as u16;
        if let Some(r) = alloc_btn(&mut right_x, lbl_w.max(11)) {
            areas.header_urgent_btn = r;
        }
    }
    if state.active_git_branch.is_some() {
        if let Some(r) = alloc_btn(&mut right_x, 8) {
            areas.header_diff_btn = r;
        }
    }
    if let Some((cnt, _)) = queue_info {
        let lbl_w =
            unicode_width::UnicodeWidthStr::width(format!(" ⏳{cnt} ").as_str()).max(6) as u16;
        if let Some(r) = alloc_btn(&mut right_x, lbl_w) {
            areas.header_queue_btn = r;
        }
    }
    if let Some(prof) = state.active_profile {
        let (_, cw) = truncate_display_width(prof, 12);
        let lbl_w = (cw as u16).saturating_add(4).clamp(6, 16);
        if let Some(r) = alloc_btn(&mut right_x, lbl_w) {
            areas.header_profile_btn = r;
        }
    }

    // Paint solid header background first, then strictly clip left title region to `right_x`
    fill_rect_bg(frame, header_area, hbg);
    let left_w = right_x.saturating_sub(header_area.x);
    if left_w > 0 {
        let toggle_icon = if state.sidebar_visible { " ◀ " } else { " ▶ " };
        let mut header_spans = vec![
            Span::styled(toggle_icon, Style::default().fg(pal().accent_cyan).bg(hbg)),
            Span::styled(
                format!(" {st_label} "),
                Style::default()
                    .fg(pal().fg_on_accent())
                    .bg(st_color)
                    .add_modifier(Modifier::BOLD),
            ),
        ];
        let mut used = 3 + st_label.len() + 2;
        let budget = left_w as usize;
        if budget > used + 2 {
            let mut suffix = format!(" · {}", item.meta.harness);
            if item.cached_status == SessionStatus::Working {
                if let Some(&secs) = state.session_elapsed.get(&item.meta.name) {
                    if secs > 0 {
                        suffix.push_str(&format!("  ⏱ {}", format_duration_short(secs)));
                    }
                }
            }
            if state.naming_in_progress.is_some() {
                suffix.push_str("  ✦ 命名中…");
            }
            let branch_str = state
                .active_git_branch
                .map(|b| format!("  ⎇ {b}"))
                .unwrap_or_default();
            let exited_str = if item.cached_status == SessionStatus::Exited {
                "  Enter 恢复"
            } else {
                ""
            };
            let branch_w = unicode_width::UnicodeWidthStr::width(branch_str.as_str());
            let suffix_w = unicode_width::UnicodeWidthStr::width(suffix.as_str());
            let exited_w = unicode_width::UnicodeWidthStr::width(exited_str);
            let title_budget = budget
                .saturating_sub(used + 1)
                .min(budget.saturating_sub(used + 1 + suffix_w.min(18)));
            let (title_fit, title_w) =
                truncate_display_width(item.meta.display_title(), title_budget.max(4));
            header_spans.push(Span::styled(
                format!(" {title_fit}"),
                Style::default()
                    .fg(pal().text_main)
                    .bg(hbg)
                    .add_modifier(Modifier::BOLD),
            ));
            used += 1 + title_w;
            if used + suffix_w <= budget {
                header_spans.push(Span::styled(
                    suffix,
                    Style::default().fg(pal().text_muted).bg(hbg),
                ));
                used += suffix_w;
            }
            if !branch_str.is_empty() && used + branch_w <= budget {
                header_spans.push(Span::styled(
                    branch_str,
                    Style::default()
                        .fg(pal().status_working)
                        .bg(hbg)
                        .add_modifier(Modifier::BOLD),
                ));
                used += branch_w;
            }
            if !exited_str.is_empty() && used + exited_w <= budget {
                header_spans.push(Span::styled(
                    exited_str,
                    Style::default().fg(pal().text_muted).bg(hbg),
                ));
            }
        }
        frame.render_widget(
            Paragraph::new(Line::from(header_spans)).style(Style::default().bg(hbg)),
            Rect::new(header_area.x, header_area.y, left_w, 1),
        );
    }

    if areas.header_queue_btn.width >= 6 {
        if let Some((cnt, paused)) = queue_info {
            let q_bg = if state.header_queue_hovered {
                pal().bg_selected
            } else {
                hbg
            };
            let q_fg = if paused {
                pal().status_blocked
            } else {
                pal().accent_cyan
            };
            let lbl = if paused {
                format!(" ⏸{cnt} ")
            } else {
                format!(" ⏳{cnt} ")
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    lbl,
                    Style::default()
                        .fg(q_fg)
                        .bg(q_bg)
                        .add_modifier(Modifier::BOLD),
                ))),
                areas.header_queue_btn,
            );
        }
    }

    if areas.header_profile_btn.width >= 6 {
        if let Some(prof) = state.active_profile {
            let max_name = (areas.header_profile_btn.width as usize).saturating_sub(4);
            let (clipped, _) = truncate_display_width(prof, max_name.max(1));
            let (p_fg, p_bg) = if state.header_profile_hovered {
                (pal().fg_on_accent(), pal().accent_cyan)
            } else {
                (pal().accent_violet, pal().bg_selected)
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" ◈ {clipped} "),
                    Style::default()
                        .fg(p_fg)
                        .bg(p_bg)
                        .add_modifier(Modifier::BOLD),
                ))),
                areas.header_profile_btn,
            );
        }
    }

    if areas.header_diff_btn.width >= 8 {
        let df_bg = if state.header_diff_hovered {
            pal().bg_selected
        } else {
            hbg
        };
        let df_fg = if state.header_diff_hovered {
            pal().accent_cyan
        } else {
            pal().status_working
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " ± Diff ",
                Style::default()
                    .fg(df_fg)
                    .bg(df_bg)
                    .add_modifier(Modifier::BOLD),
            ))),
            areas.header_diff_btn,
        );
    }
    draw_header_urgent_btn(
        frame,
        areas.header_urgent_btn,
        urgent_cnt,
        state.header_urgent_hovered,
    );

    if areas.header_sleep_btn.width >= 8 {
        let (sl_label, sl_fg, sl_bg) = if is_running {
            let bg = if state.header_sleep_hovered {
                pal().bg_selected
            } else {
                hbg
            };
            let fg = if state.header_sleep_hovered {
                pal().status_blocked
            } else {
                pal().text_muted
            };
            (" ☾ 休眠 ", fg, bg)
        } else {
            let bg = if state.header_sleep_hovered {
                pal().accent_cyan
            } else {
                pal().status_working
            };
            (" ▶ 唤醒 ", pal().fg_on_accent(), bg)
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

    if areas.header_shell_btn.width >= 8 {
        let active_sub = state.subshell.is_some();
        let bg_sub = !active_sub && state.subshell_bg_running;
        let (sh_label, sh_fg, sh_bg) = if active_sub {
            (" >_ Shell ", pal().fg_on_accent(), pal().accent_violet)
        } else if bg_sub {
            if state.header_shell_hovered {
                (" >_● 后台 ", pal().fg_on_accent(), pal().status_working)
            } else {
                (" >_● 后台 ", pal().status_working, pal().bg_selected)
            }
        } else if state.header_shell_hovered {
            (" >_ Shell ", pal().accent_cyan, pal().bg_selected)
        } else {
            (" >_ Shell ", pal().text_muted, hbg)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                sh_label,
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
        if state.use_kitty_wallpaper && state.split_session.is_none() {
            if matches!(state.modal, ModalState::None | ModalState::Settings(_))
                && state.subshell.is_none()
                && !state.search_active
                && pty_area.width >= 8
                && pty_area.height >= 4
            {
                areas.kitty_wallpaper_rect = Some(pty_area);
            }
        } else if let Some(wp) = state.wallpaper_grid {
            fill_rect_bg(frame, pty_area, pal().bg_panel);
            render_wallpaper_halfblock(frame, pty_area, wp);
        }
        let card = dormant_card_rect(pty_area);
        if card.width >= 20 && card.height >= 5 {
            fill_rect_bg(frame, card, pal().bg_surface);
            paint_left_stripe(frame, card, pal().status_idle, pal().bg_surface, "▌");

            let dir_short = format_short_path(&item.path);
            let rel = format_relative_time(item.meta.last_active_at);
            let inner_x = card.x + 2;
            let inner_w = card.width.saturating_sub(3) as usize;

            let (title_disp, _) = truncate_display_width(
                item.meta.display_title(),
                inner_w.saturating_sub(10).max(6),
            );
            let mut meta_str = format!("{dir_short}  ·  {}  ·  {rel}", item.meta.harness);
            if let Some(branch) = state.active_git_branch {
                meta_str.push_str(&format!("  ·  ⎇ {branch}"));
            }
            if let Some(ref sid) = item.meta.external_session_id {
                let short_sid: String = sid.chars().take(12).collect();
                meta_str.push_str(&format!("  ·  {short_sid}"));
            }
            let (meta_disp, _) = truncate_display_width(&meta_str, inner_w);

            let mut info_lines = vec![
                Line::from(vec![
                    Span::styled(
                        title_disp,
                        Style::default()
                            .fg(pal().text_main)
                            .bg(pal().bg_surface)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        " · 已休眠",
                        Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                    ),
                ]),
                Line::from(Span::styled(
                    meta_disp,
                    Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                )),
            ];

            let max_info_h = card.height.saturating_sub(4) as usize;
            if max_info_h > info_lines.len() + 1 && !state.dormant_preview.is_empty() {
                info_lines.push(Line::from(""));
                let avail_turns = max_info_h.saturating_sub(info_lines.len());
                let turn_max_w = inner_w.saturating_sub(4).max(8);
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
                            format!("{}: ", turn.role),
                            Style::default()
                                .fg(role_color)
                                .bg(pal().bg_surface)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(
                            snippet,
                            Style::default().fg(pal().text_main).bg(pal().bg_surface),
                        ),
                    ]));
                }
            }

            let text_y = card.y + 1;
            let text_h = card.height.saturating_sub(3).max(1);
            frame.render_widget(
                Paragraph::new(info_lines),
                Rect::new(inner_x, text_y, inner_w as u16, text_h),
            );

            let btn = areas.dormant_wake_btn;
            if btn.width > 0 && btn.height > 0 {
                let btn_style = if state.dormant_wake_hovered {
                    Style::default()
                        .fg(pal().bg_panel)
                        .bg(pal().accent_cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(pal().bg_panel)
                        .bg(pal().status_working)
                        .add_modifier(Modifier::BOLD)
                };
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        " ▶ 唤醒继续 (Enter) ",
                        btn_style,
                    )))
                    .style(btn_style),
                    btn,
                );
            }
        } else {
            let msg = Paragraph::new("已休眠 · Enter 恢复")
                .style(Style::default().fg(pal().text_muted));
            frame.render_widget(msg, pty_area);
        }
        return None;
    };

    if let Ok(parser) = rt.parser.lock() {
        let show_cursor = pane_focused
            && state.focus == FocusPane::Main
            && matches!(state.modal, ModalState::None)
            && state.subshell.is_none()
            && !state.search_active;
        let sel = if pane_focused {
            state.pty_selection
        } else {
            None
        };
        return blit_vt_screen(
            frame,
            pty_area,
            parser.screen(),
            sel,
            show_cursor,
            state.scrollback_jump_hovered == 1,
        );
    }
    None
}

/// Blit a `vt100::Screen` region into the ratatui frame buffer while skipping
/// blank and wide-continuation cell heap allocations (`vt100::Cell::contents`).
fn blit_vt_screen(
    frame: &mut Frame,
    area: Rect,
    screen: &vt100::Screen,
    selection: Option<PtySelection>,
    show_cursor: bool,
    jump_hovered: bool,
) -> Option<(u16, u16)> {
    let buf = frame.buffer_mut();
    let (srows, scols) = screen.size();
    let max_rows = area.height.min(srows);
    let max_cols = area.width.min(scols);
    let (sel_fg, sel_bg) = pal().selection_colors();
    let sel_style = Style::default().fg(sel_fg).bg(sel_bg);
    for r in 0..max_rows {
        let y = area.y + r;
        for c in 0..max_cols {
            if let Some(cell) = screen.cell(r, c) {
                if let Some(dst) = buf.cell_mut((area.x + c, y)) {
                    if !cell.has_contents() || cell.is_wide_continuation() {
                        dst.set_symbol(" ");
                    } else {
                        let contents = cell.contents();
                        if contents.is_empty() {
                            dst.set_symbol(" ");
                        } else {
                            dst.set_symbol(&contents);
                        }
                    }
                    let selected = selection.map(|s| s.contains(r, c)).unwrap_or(false);
                    dst.set_style(if selected {
                        sel_style
                    } else {
                        vt_cell_style(cell)
                    });
                }
            }
        }
    }
    let sb = screen.scrollback();
    if sb > 0 {
        let pill = scrollback_jump_pill_rect(area, sb);
        if pill.width > 0 && pill.height > 0 {
            let label = scrollback_jump_label(sb);
            let bg = if jump_hovered {
                pal().accent_cyan
            } else {
                pal().accent_violet
            };
            frame.render_widget(Clear, pill);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    label,
                    Style::default()
                        .fg(pal().fg_on_accent())
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ))),
                pill,
            );
        }
        return None;
    }
    if show_cursor {
        if !screen.hide_cursor() {
            let (cr, cc) = screen.cursor_position();
            if cr < area.height && cc < area.width {
                frame.set_cursor_position((area.x + cc, area.y + cr));
            }
        } else {
            return locate_hidden_ime_cursor(screen, area);
        }
    }
    None
}

fn draw_secondary_split_session(
    frame: &mut Frame,
    areas: &LayoutAreas,
    idx: usize,
    state: &RenderState,
) -> Option<(u16, u16)> {
    let item = state.sessions.get(idx)?;
    let hdr = areas.split_header;
    let pty_area = areas.split_pty_area;
    let focused = state.split_focus_secondary;
    let (st_label, st_color) = match item.cached_status {
        SessionStatus::Working => ("RUN", pal().status_working),
        SessionStatus::Blocked => ("WAIT", pal().status_blocked),
        SessionStatus::Idle => ("OK", pal().status_idle),
        SessionStatus::Dormant => ("ZZZ", pal().status_dormant),
        SessionStatus::Exited => ("END", pal().accent_pink),
    };
    let hbg = if focused { pal().bg_header } else { pal().bg_panel };
    let mut spans = vec![
        Span::styled(
            format!(" {st_label} "),
            Style::default()
                .fg(pal().fg_on_accent())
                .bg(st_color)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(
                " {} ",
                truncate_display_width(
                    item.meta.display_title(),
                    hdr.width.saturating_sub(
                        areas.split_close_btn.width
                            + areas.split_relay_btn.width
                            + st_label.len() as u16
                            + 10,
                    ) as usize,
                )
                .0
            ),
            Style::default()
                .fg(if focused { pal().text_main } else { pal().text_muted })
                .bg(hbg)
                .add_modifier(if focused { Modifier::BOLD } else { Modifier::empty() }),
        ),
        Span::styled(
            format!("· {}", item.meta.harness),
            Style::default().fg(pal().text_muted).bg(hbg),
        ),
    ];
    if item.cached_status == SessionStatus::Working {
        if let Some(&secs) = state.session_elapsed.get(&item.meta.name) {
            if secs > 0 {
                spans.push(Span::styled(
                    format!("  ⏱{}", format_duration_short(secs)),
                    Style::default().fg(pal().text_muted).bg(hbg),
                ));
            }
        }
    }
    if let Some(&(cnt, paused)) = state.queue_badges.get(&item.meta.name) {
        if cnt > 0 {
            spans.push(Span::styled(
                if paused { format!("  ⏸{cnt}") } else { format!("  ⏳{cnt}") },
                Style::default()
                    .fg(if paused { pal().status_blocked } else { pal().accent_cyan })
                    .bg(hbg),
            ));
        }
    }
    let btns_w = areas
        .split_close_btn
        .width
        .saturating_add(areas.split_relay_btn.width);
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(hbg)),
        Rect::new(hdr.x, hdr.y, hdr.width.saturating_sub(btns_w), 1),
    );
    if areas.split_relay_btn.width >= 6 && areas.split_relay_btn.height > 0 {
        let rb_bg = if state.split_relay_hovered {
            pal().accent_cyan
        } else {
            hbg
        };
        let rb_fg = if state.split_relay_hovered {
            pal().bg_panel
        } else {
            pal().accent_cyan
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [⇄交接] ",
                Style::default().fg(rb_fg).bg(rb_bg).add_modifier(Modifier::BOLD),
            ))),
            areas.split_relay_btn,
        );
    }
    if areas.split_close_btn.width >= 3 {
        let cb_bg = if state.split_close_hovered {
            pal().accent_pink
        } else {
            hbg
        };
        let cb_fg = if state.split_close_hovered {
            pal().bg_panel
        } else {
            pal().text_muted
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [×] ",
                Style::default().fg(cb_fg).bg(cb_bg).add_modifier(Modifier::BOLD),
            ))),
            areas.split_close_btn,
        );
    }

    let Some(ref rt) = item.runtime else {
        if let Some(wp) = state.wallpaper_grid {
            fill_rect_bg(frame, pty_area, pal().bg_panel);
            render_wallpaper_halfblock(frame, pty_area, wp);
        }
        let card = dormant_card_rect(pty_area);
        if card.width >= 20 && card.height >= 5 {
            fill_rect_bg(frame, card, pal().bg_surface);
            paint_left_stripe(frame, card, pal().status_idle, pal().bg_surface, "▌");
            let inner_x = card.x + 2;
            let inner_w = card.width.saturating_sub(3) as usize;
            let (title_disp, _) = truncate_display_width(item.meta.display_title(), inner_w);
            let lines = vec![
                Line::from(Span::styled(
                    title_disp,
                    Style::default()
                        .fg(pal().text_main)
                        .bg(pal().bg_surface)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    "分屏会话已休眠 · 点击或按 Enter 唤醒",
                    Style::default().fg(pal().text_muted).bg(pal().bg_surface),
                )),
            ];
            frame.render_widget(
                Paragraph::new(lines),
                Rect::new(inner_x, card.y + 1, inner_w as u16, card.height.saturating_sub(3).max(1)),
            );
            let btn = areas.split_dormant_wake_btn;
            if btn.width > 0 && btn.height > 0 {
                let btn_style = if state.split_dormant_wake_hovered {
                    Style::default()
                        .fg(pal().bg_panel)
                        .bg(pal().accent_cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(pal().bg_panel)
                        .bg(pal().status_working)
                        .add_modifier(Modifier::BOLD)
                };
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(" ▶ 唤醒继续 (Enter) ", btn_style)))
                        .style(btn_style),
                    btn,
                );
            }
        } else {
            frame.render_widget(
                Paragraph::new("已休眠").style(Style::default().fg(pal().text_muted)),
                pty_area,
            );
        }
        return None;
    };

    if let Ok(parser) = rt.parser.lock() {
        let show_cursor = focused
            && state.focus == FocusPane::Main
            && matches!(state.modal, ModalState::None)
            && state.subshell.is_none()
            && !state.search_active;
        let sel = if focused { state.pty_selection } else { None };
        return blit_vt_screen(
            frame,
            pty_area,
            parser.screen(),
            sel,
            show_cursor,
            state.scrollback_jump_hovered == 2,
        );
    }
    None
}

fn draw_subshell_overlay(
    frame: &mut Frame,
    main_pane: Rect,
    sub: &SubshellRender,
    has_focus: bool,
    jump_hovered: bool,
) -> Option<(u16, u16)> {
    let sr = subshell_modal_rects(main_pane);
    let modal = sr.modal;
    frame.render_widget(Clear, modal);

    let title = format!(
        " >_ 临时终端 · {} ({}) · Alt+I 注入 · Alt+C 复制 · Alt+T 后台 · Alt+K 结束 ",
        sub.title, sub.dir_display
    );
    let block = modal_block(
        Span::styled(
            title,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
    frame.render_widget(block, modal);

    if sr.copy_btn.height > 0 && sr.copy_btn.width >= 10 {
        let hovered = sub.hover_btn == Some(3);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [⎘ 复制输出] ",
                Style::default()
                    .fg(if hovered { pal().fg_on_accent() } else { pal().text_main })
                    .bg(if hovered { pal().accent_cyan } else { pal().bg_button() })
                    .add_modifier(Modifier::BOLD),
            ))),
            sr.copy_btn,
        );
    }
    if sr.inject_btn.height > 0 && sr.inject_btn.width >= 10 {
        let hovered = sub.hover_btn == Some(2);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [⚡ 注入Agent] ",
                Style::default()
                    .fg(if hovered { pal().fg_on_accent() } else { pal().accent_violet })
                    .bg(if hovered { pal().accent_violet } else { pal().bg_button() })
                    .add_modifier(Modifier::BOLD),
            ))),
            sr.inject_btn,
        );
    }
    if sr.hide_btn.height > 0 && sr.hide_btn.width >= 8 {
        let hovered = sub.hover_btn == Some(4);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [▾ 后台] ",
                Style::default()
                    .fg(if hovered { pal().fg_on_accent() } else { pal().status_working })
                    .bg(if hovered { pal().status_working } else { pal().bg_button() })
                    .add_modifier(Modifier::BOLD),
            ))),
            sr.hide_btn,
        );
    }
    if sr.close_btn.height > 0 && sr.close_btn.width >= 6 {
        let hovered = sub.hover_btn == Some(1);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [✕ 结束] ",
                Style::default()
                    .fg(if hovered { pal().fg_on_accent() } else { pal().text_main })
                    .bg(if hovered { pal().accent_pink } else { pal().bg_button() })
                    .add_modifier(Modifier::BOLD),
            ))),
            sr.close_btn,
        );
    }

    if let Ok(parser) = sub.runtime.parser.lock() {
        return blit_vt_screen(frame, sr.inner, parser.screen(), None, has_focus, jump_hovered);
    }
    None
}

fn draw_settings_modal(
    frame: &mut Frame,
    sm: &SettingsModal,
    custom_themes: &BTreeMap<String, CustomThemeConfig>,
) {
    let sr = settings_modal_rects_for_modal(frame.area(), sm);
    let area = sr.modal;
    let field_rects = sr.fields;
    let save_btn = sr.save_btn;
    let cancel_btn = sr.cancel_btn;
    frame.render_widget(Clear, area);

    let block = modal_block(
        Span::styled(
            " ⚙ Qcin 设置 ",
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_violet,
    );
    frame.render_widget(block, area);

    // Top tab strip (with subtle • dot on tabs containing modified options)
    for (i, label) in SettingsModal::TAB_LABELS.iter().enumerate() {
        let tr = sr.tabs[i];
        if tr.width == 0 || tr.height == 0 {
            continue;
        }
        let active = sm.tab == i;
        let hovered = sm.hover_target == Some(30 + i as u8);
        let mod_dot = if sm.tab_has_modifications(i) {
            " •"
        } else {
            ""
        };
        let style = if active {
            Style::default()
                .fg(pal().fg_on_accent())
                .bg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD)
        } else if hovered {
            Style::default()
                .fg(pal().text_main)
                .bg(pal().bg_selected)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().text_muted).bg(pal().bg_modal())
        };
        let tab_text = format!(" {} {label}{mod_dot} ", i + 1);
        let (fit, _) = truncate_display_width(&tab_text, tr.width as usize);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(fit, style))),
            tr,
        );
    }
    if area.height >= 6 && area.width > 2 {
        let div_y = area.y + 2;
        frame.render_widget(
            Paragraph::new(Span::styled(
                "─".repeat(area.width.saturating_sub(2) as usize),
                Style::default().fg(pal().border_dim),
            )),
            Rect::new(area.x + 1, div_y, area.width.saturating_sub(2), 1),
        );
    }

    let mode_str = match sm.naming_mode {
        NamingMode::Inherit => "inherit · 复用当前引擎模型",
        NamingMode::Custom => "custom · 使用下方独立命名模型",
    };
    let theme_str = resolve_theme_display_name(&sm.theme, custom_themes);
    let banner_str = match sm.banner_image.trim() {
        "" => "none (极简文字)".to_string(),
        "preset:qcin" => "preset:qcin (极光棱镜徽标)".to_string(),
        "preset:portal" => "preset:portal (星门奇点)".to_string(),
        "preset:bolt" => "preset:bolt (棱镜闪电)".to_string(),
        "preset:crab" => "preset:crab (赛博 Ferris)".to_string(),
        "preset:cat" => "preset:cat (暗夜霓虹猫)".to_string(),
        other => other.to_string(),
    };
    let wallpaper_str = match sm.wallpaper_image.trim() {
        "" => "none (关闭)".to_string(),
        "preset:aurora" => "preset:aurora (极光冰湖)".to_string(),
        "preset:nebula" => "preset:nebula (深空星云)".to_string(),
        "preset:sunset" => "preset:sunset (赛博落日网格)".to_string(),
        "preset:sakura" => "preset:sakura (月下夜樱)".to_string(),
        "preset:topo" | "preset:wave" => "preset:topo (主题拓扑波浪)".to_string(),
        other => other.to_string(),
    };
    let filled = ((sm.wallpaper_opacity as usize + 5) / 10).min(10);
    let wp_blend_str = format!(
        "{}%  {}{}  [←/→ 调节]",
        sm.wallpaper_opacity,
        "█".repeat(filled),
        "░".repeat(10 - filled)
    );
    let notify_str = if sm.desktop_notifications {
        "● 已开启（后台完成 / 待确认推送桌面通知）"
    } else {
        "○ 已关闭"
    };

    let rows = [
        ("工作目录 Workspace", sm.workspace_dir.as_str()),
        ("默认引擎 Harness", sm.default_harness.as_str()),
        ("命名模式 Naming", mode_str),
        ("自定义地址 Base URL", sm.custom_base_url.as_str()),
        ("自定义模型 Model", sm.custom_model.as_str()),
        ("API Key 环境变量", sm.custom_api_key_env.as_str()),
        ("配色主题 Theme", theme_str.as_str()),
        ("启动图 Banner", banner_str.as_str()),
        ("背景壁纸 Wallpaper", wallpaper_str.as_str()),
        ("壁纸融合度 Blend", wp_blend_str.as_str()),
        ("桌面通知 Notify", notify_str),
    ];

    for &i in SettingsModal::tab_fields(sm.tab) {
        let r = field_rects[i];
        if r.height == 0 {
            continue;
        }
        let (label, val) = rows[i];
        let active = sm.field == i;
        let hovered = sm.hover_target == Some(i as u8);
        let prefix = if active {
            " ▸ "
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
        let vbg = if active || hovered {
            pal().bg_selected
        } else {
            pal().bg_input()
        };
        let vfg = if i == 10 && sm.desktop_notifications {
            pal().status_working
        } else {
            pal().text_main
        };
        let vstyle = Style::default().fg(vfg).bg(vbg);
        let browse_btn = match i {
            7 if sr.banner_browse_btn.width > 0 => Some((sr.banner_browse_btn, 22u8)),
            8 if sr.wallpaper_browse_btn.width > 0 => Some((sr.wallpaper_browse_btn, 23u8)),
            _ => None,
        };
        let reset_btn = sr.reset_btns[i];
        let right_bound = match (browse_btn, reset_btn.width > 0) {
            (Some((br, _)), true) => br.x.min(reset_btn.x),
            (Some((br, _)), false) => br.x,
            (None, true) => reset_btn.x,
            (None, false) => r.x.saturating_add(r.width),
        };
        let label_txt = format!("{prefix}{label}: ");
        let max_row_w = right_bound.saturating_sub(r.x + 1) as usize;
        let label_w = unicode_width::UnicodeWidthStr::width(label_txt.as_str());
        let val_budget = max_row_w.saturating_sub(label_w + 3);
        let (val_fit, _) = truncate_display_width(val, val_budget);
        let text_rect = Rect::new(r.x, r.y, max_row_w.min(r.width as usize) as u16, 1);
        let line = Line::from(vec![
            Span::styled(label_txt, lstyle),
            Span::styled(format!(" {val_fit} "), vstyle),
        ]);
        frame.render_widget(Paragraph::new(line), text_rect);
        if let Some((br, hover_id)) = browse_btn {
            let b_hover = sm.hover_target == Some(hover_id);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "[ ▸ 选择图片 ]",
                    Style::default()
                        .fg(if b_hover {
                            pal().fg_on_accent()
                        } else {
                            pal().accent_cyan
                        })
                        .bg(if b_hover {
                            pal().accent_cyan
                        } else {
                            pal().bg_button()
                        })
                        .add_modifier(Modifier::BOLD),
                ))),
                br,
            );
        }
        if reset_btn.width > 0 && reset_btn.height > 0 {
            let r_hover = sm.hover_target == Some(40 + i as u8);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "[ ↺ 默认 ]",
                    Style::default()
                        .fg(if r_hover {
                            pal().fg_on_accent()
                        } else {
                            pal().status_blocked
                        })
                        .bg(if r_hover {
                            pal().status_blocked
                        } else {
                            pal().bg_button()
                        })
                        .add_modifier(Modifier::BOLD),
                ))),
                reset_btn,
            );
        }
    }

    // Live theme swatch preview bar on Appearance tab
    if sr.preview_bar.width >= 20 && sr.preview_bar.height > 0 {
        let p = pal();
        let swatches = [
            (" 面板 ", p.bg_panel, p.text_main),
            (" 浮层 ", p.bg_modal(), p.text_main),
            (" 强调 ", p.accent_cyan, p.fg_on_accent()),
            (" 辅助 ", p.accent_violet, p.fg_on_accent()),
            (" 运行 ", p.status_working, p.fg_on_accent()),
            (" 等待 ", p.status_blocked, p.fg_on_accent()),
            (" 空闲 ", p.status_idle, p.fg_on_accent()),
            (" 警示 ", p.accent_pink, p.fg_on_accent()),
        ];
        let mut spans = vec![Span::styled(
            "实时色板: ",
            Style::default().fg(p.text_muted),
        )];
        let mut used = 10usize;
        for (lbl, bg, fg) in swatches {
            let w = unicode_width::UnicodeWidthStr::width(lbl) + 1;
            if used + w > sr.preview_bar.width as usize {
                break;
            }
            spans.push(Span::styled(
                lbl,
                Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::raw(" "));
            used += w;
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), sr.preview_bar);
    }

    let save_hover = sm.hover_target == Some(20);
    let cancel_hover = sm.hover_target == Some(21);
    if save_btn.width > 0 && save_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  [ 保存 (Enter) ] ",
                Style::default()
                    .fg(pal().fg_on_accent())
                    .bg(if save_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_working
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            save_btn,
        );
    }
    if cancel_btn.width > 0 && cancel_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  [ 取消 (Esc) ] ",
                Style::default()
                    .fg(if cancel_hover {
                        pal().fg_on_accent()
                    } else {
                        pal().text_main
                    })
                    .bg(if cancel_hover {
                        pal().accent_pink
                    } else {
                        pal().bg_button()
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            cancel_btn,
        );
    }
    let hint_x = cancel_btn.x + cancel_btn.width + 2;
    let max_x = area.x + area.width.saturating_sub(2);
    if max_x >= hint_x + 16 && cancel_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "Tab 切页 · ↑↓ 选行 · Space 切换 · Ctrl+O 选图 · Ctrl+R 重置",
                Style::default().fg(pal().text_muted),
            ))),
            Rect::new(hint_x, cancel_btn.y, max_x - hint_x, 1),
        );
    }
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
    let block = modal_block(
        Span::styled(
            format!(" {short_title} "),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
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
                pal().text_secondary()
            };
            let bg = if is_sel {
                pal().bg_selected
            } else {
                pal().bg_modal()
            };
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
    let (border_fg, modal_title, desc, btn_label) = if is_external {
        (
            pal().status_blocked,
            " 从列表移除外部项目 ",
            "  仅从 Qcin 侧栏移除，不会删除外部项目目录内任何文件。",
            "  [ 确认移除 (Y) ] ",
        )
    } else {
        (
            pal().accent_pink,
            " 删除对话及全部内容 ",
            "  将同时删除工作目录内全部文件与会话记录。",
            "  [ 确认删除 (Y) ] ",
        )
    };
    let block = modal_block(modal_title, border_fg);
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
                .fg(pal().fg_on_accent())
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
                .bg(pal().bg_button())
                .add_modifier(Modifier::BOLD),
        ))),
        cancel_btn,
    );
}

fn draw_rename_modal(frame: &mut Frame, input: &str) {
    let (area, save_btn, cancel_btn) = rename_modal_rects(frame.area());
    frame.render_widget(Clear, area);
    let block = modal_block(" 修改会话标题 ", pal().accent_cyan);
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
                .fg(pal().fg_on_accent())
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
                .bg(pal().bg_button())
                .add_modifier(Modifier::BOLD),
        ))),
        cancel_btn,
    );
}

fn draw_help_modal(frame: &mut Frame) {
    let (area, changelog_btn, close_btn) = help_modal_rects(frame.area());
    frame.render_widget(Clear, area);
    let block = modal_block(
        Span::styled(
            format!(" ⚡ Qcin 快捷键与鼠标速查 (v{}) ", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows: &[(&str, &str)] = &[
        ("Alt+P", "打开全局命令面板（模糊搜全部操作与会话）"),
        ("Alt+W", "打开多 Agent Swarm 并发控制面（一键接管/休眠）"),
        ("Alt+U", "一键跳到下一个待确认 / 未读后台 Agent (Urgent)"),
        ("Alt+V", "打开 Kitty Graphics 终端内联图片预览与桌面截屏"),
        ("Alt+D", "打开当前会话 Git 变更列表与彩色 Diff 审查面板"),
        ("Alt+A", "模糊搜索当前项目文件并一键 @path 注入到 Agent 对话"),
        ("Alt+S", "打开快捷 Prompt 模板库（支持注入、Alt+Q 入队、Alt+B 广播及 config.toml [[snippets]]）"),
        ("Alt+X", "多 Agent 并行群发指令（批量派发/注入到多个并发会话）"),
        ("Alt+Y", "同目录/Worktree/上下文接力/右侧分屏分叉新 Agent"),
        ("Alt+\\ / Alt+[ ]", "开启/关闭双栏分屏对比 · 调整分屏比例"),
        ("Alt+;", "打开会话自动排队队列（空闲 1.2s 自动派发）"),
        ("Alt+R", "提取当前终端输出中的代码块/命令（一键复制或发送到临时终端）"),
        ("Alt+O", "挂载本机已有项目目录到侧栏（仅移除引用，绝不删除原目录）"),
        ("Alt+E", "一键导出当前会话实录为 Markdown 并复制路径（不污染外部仓库）"),
        ("Alt+Z", "一键休眠当前会话释放内存（保留侧栏与上下文）"),
        ("Alt+I / [↓ 导入]", "导入已有 Pi / Codex / Claude 对话或粘贴路径/会话 ID"),
        ("Alt+T", "弹出 / 后台挂起当前目录临时终端（进程保活；终端内 Alt+K 结束）"),
        ("Alt+PgUp/PgDn/End", "终端历史回看翻页 / 一键回到底部（输入时自动回底）"),
        ("Alt+F", "搜索回滚输出与 OSC 8 / file:line 锚点（Alt+L 筛选 · Alt+G Diff · Alt+A 注入 · Alt+O 打开）"),
        ("Alt+左/右键 (终端区)", "实时点击报错 file:line 跳 Diff/打开链接 · Alt+右键直接注入 @path:line"),
        ("/", "草稿态调用当前 Harness 斜杠命令（内置 / Skills / 扩展）"),
        ("Ctrl+V (草稿态)", "粘贴剪贴板截图/文件为附件（或拖入文件路径）"),
        ("qcin up / theme / banner / wp", "短命令更新 / DIY 主题 / 启动图 / 壁纸"),
        ("Enter / Shift+Enter", "0ms 秒启或执行命令 / 休眠态唤醒 / 换行"),
        ("Alt+N", "新建草稿会话（旧会话在后台继续运行）"),
        ("Alt+1 ~ Alt+9", "数字键一键直达左侧第 1~9 个会话"),
        ("Alt+0", "工作区多 Agent 阵型快照（保存/一键还原会话组、目录与分屏布局）"),
        ("Alt+Tab / Alt+`", "在最近两个活跃会话之间极速闪切 (MRU)"),
        ("Alt+J / Alt+K", "上下切换会话（休眠会话仅预览不启动进程）"),
        ("Alt+G / Alt+/", "切换会话筛选（全部/活跃/置顶）/ 实时搜索"),
        ("Alt+M", "草稿态切换 Harness (pi/codex/claude/opencode)"),
        ("Alt+C", "OSC 52 一键复制当前会话目录路径（支持 SSH）"),
        ("Alt+B / 拖拽边框", "折叠侧栏 / 鼠标拖拽侧栏右边框实时调宽"),
        ("Alt+, / Alt+?", "打开可视化设置浮层 / 打开本快捷键帮助页"),
        ("qcin log / 右下角版本号", "查看各版本更新日志（支持搜索与复制）"),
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

    if changelog_btn.width > 0 && changelog_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ✨ 更新日志 (L) ] ",
                Style::default()
                    .fg(pal().fg_on_accent())
                    .bg(pal().status_idle)
                    .add_modifier(Modifier::BOLD),
            ))),
            changelog_btn,
        );
    }
    if close_btn.width > 0 && close_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ 关闭 (Esc) ] ",
                Style::default()
                    .fg(pal().fg_on_accent())
                    .bg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            ))),
            close_btn,
        );
    }
}

fn wrap_text_display_width(text: &str, max_w: usize) -> Vec<String> {
    if max_w == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0usize;
    for ch in text.chars() {
        let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if cur_w > 0 && cur_w + cw > max_w {
            lines.push(cur);
            cur = String::new();
            cur_w = 0;
        }
        cur.push(ch);
        cur_w += cw;
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

fn draw_changelog_modal(
    frame: &mut Frame,
    query: &str,
    selected: usize,
    list_scroll: usize,
    detail_scroll: usize,
    hover_target: Option<u8>,
) {
    let r = changelog_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);

    let all = changelog::releases();
    let filtered = changelog::filter_releases(all, query);
    let current_tag = format!("v{}", env!("CARGO_PKG_VERSION"));
    let block = modal_block(
        Span::styled(
            format!(" ✨ Qcin 更新日志 ({}/{}) ", filtered.len(), all.len()),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
    frame.render_widget(block, r.modal);

    // Search input row
    if r.search.height > 0 && r.search.width > 0 {
        let search_bg = pal().bg_input();
        let content = if query.is_empty() {
            vec![
                Span::styled(" 🔍 ", Style::default().fg(pal().accent_cyan).bg(search_bg)),
                Span::styled(
                    "筛选版本或特性（如: 分屏 / Alt+; / 壁纸 / Worktree）...",
                    Style::default().fg(pal().text_muted).bg(search_bg),
                ),
            ]
        } else {
            vec![
                Span::styled(" 🔍 ", Style::default().fg(pal().accent_cyan).bg(search_bg)),
                Span::styled(query, Style::default().fg(pal().text_main).bg(search_bg)),
            ]
        };
        frame.render_widget(
            Paragraph::new(Line::from(content)).style(Style::default().bg(search_bg)),
            r.search,
        );
        let q_w = unicode_width::UnicodeWidthStr::width(query) as u16;
        let cx = r.search.x.saturating_add(4 + q_w).min(
            r.search
                .x
                .saturating_add(r.search.width.saturating_sub(1)),
        );
        frame.set_cursor_position((cx, r.search.y));
    }

    // Divider line between list and detail when laid out side-by-side
    if r.detail.x > r.list.x + r.list.width && r.list.height > 0 {
        let div_x = r.list.x + r.list.width;
        let buf = frame.buffer_mut();
        for y in r.list.y..r.list.y.saturating_add(r.list.height) {
            if let Some(cell) = buf.cell_mut((div_x, y)) {
                cell.set_symbol("│");
                cell.set_style(Style::default().fg(pal().border_dim));
            }
        }
    }

    // Left pane: version timeline
    let safe_sel = selected.min(filtered.len().saturating_sub(1));
    if r.list.width > 0 && r.list.height > 0 {
        let max_rows = r.list.height as usize;
        let start = list_scroll.min(filtered.len().saturating_sub(max_rows));
        let mut list_lines = Vec::with_capacity(max_rows);
        if filtered.is_empty() {
            list_lines.push(Line::from(Span::styled(
                " 无匹配版本",
                Style::default().fg(pal().text_muted),
            )));
        } else {
            for (idx, rel) in filtered.iter().enumerate().skip(start).take(max_rows) {
                let is_sel = idx == safe_sel;
                let is_cur = rel.version == current_tag;
                let prefix = if is_sel { "▸ " } else { "  " };
                let badge = if is_cur { " [当前]" } else { "" };
                let label = format!("{prefix}{}{badge}", rel.version);
                let (fit, _) = truncate_display_width(&label, r.list.width as usize);
                let bg = if is_sel {
                    pal().bg_selected
                } else {
                    pal().bg_modal()
                };
                let fg = if is_sel {
                    pal().accent_cyan
                } else if is_cur {
                    pal().status_idle
                } else {
                    pal().text_main
                };
                list_lines.push(Line::from(Span::styled(
                    format!("{fit:<w$}", w = r.list.width as usize),
                    Style::default()
                        .fg(fg)
                        .bg(bg)
                        .add_modifier(if is_sel || is_cur {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                )));
            }
        }
        frame.render_widget(Paragraph::new(list_lines), r.list);
    }

    // Right pane: categorized release notes with soft wrap & scroll
    if r.detail.width > 0 && r.detail.height > 0 {
        let mut detail_lines: Vec<Line> = Vec::new();
        if let Some(rel) = filtered.get(safe_sel) {
            let is_cur = rel.version == current_tag;
            let mut header_spans = vec![Span::styled(
                format!(" {} ", rel.version),
                Style::default()
                    .fg(pal().fg_on_accent())
                    .bg(if is_cur {
                        pal().status_idle
                    } else {
                        pal().accent_cyan
                    })
                    .add_modifier(Modifier::BOLD),
            )];
            if !rel.date.is_empty() {
                header_spans.push(Span::styled(
                    format!("  {}", rel.date),
                    Style::default().fg(pal().text_muted),
                ));
            }
            if is_cur {
                header_spans.push(Span::styled(
                    "  [当前版本]",
                    Style::default()
                        .fg(pal().status_idle)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            detail_lines.push(Line::from(header_spans));
            if !rel.summary.is_empty() {
                detail_lines.push(Line::from(Span::styled(
                    format!(" {}", rel.summary),
                    Style::default()
                        .fg(pal().text_main)
                        .add_modifier(Modifier::BOLD),
                )));
            }
            detail_lines.push(Line::from(""));

            let wrap_w = r.detail.width.saturating_sub(5).max(8) as usize;
            for sec in &rel.sections {
                let sec_color = match sec.kind {
                    ChangeKind::Added => pal().status_idle,
                    ChangeKind::Improved => pal().accent_cyan,
                    ChangeKind::Fixed => pal().status_blocked,
                    ChangeKind::Changed => pal().accent_pink,
                };
                detail_lines.push(Line::from(Span::styled(
                    format!(" {}", sec.heading),
                    Style::default()
                        .fg(sec_color)
                        .add_modifier(Modifier::BOLD),
                )));
                for item in &sec.items {
                    let wrapped = wrap_text_display_width(item, wrap_w);
                    for (li, chunk) in wrapped.into_iter().enumerate() {
                        if li == 0 {
                            detail_lines.push(Line::from(vec![
                                Span::styled("  • ", Style::default().fg(sec_color)),
                                Span::styled(chunk, Style::default().fg(pal().text_main)),
                            ]));
                        } else {
                            detail_lines.push(Line::from(Span::styled(
                                format!("    {chunk}"),
                                Style::default().fg(pal().text_main),
                            )));
                        }
                    }
                }
                detail_lines.push(Line::from(""));
            }
        } else {
            detail_lines.push(Line::from(Span::styled(
                " 未找到匹配的版本更新日志，请清空或修改筛选关键词。",
                Style::default().fg(pal().text_muted),
            )));
        }

        let total_lines = detail_lines.len();
        let view_h = r.detail.height as usize;
        let max_scroll = total_lines.saturating_sub(view_h);
        let eff_scroll = detail_scroll.min(max_scroll);
        let visible: Vec<Line> = detail_lines
            .into_iter()
            .skip(eff_scroll)
            .take(view_h)
            .collect();
        frame.render_widget(Paragraph::new(visible), r.detail);

        if max_scroll > 0 && r.detail.width > 12 {
            let ind = format!(" {}/{}行 ", eff_scroll + view_h.min(total_lines), total_lines);
            let ind_w = unicode_width::UnicodeWidthStr::width(ind.as_str()) as u16;
            if ind_w < r.detail.width {
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        ind,
                        Style::default().fg(pal().text_muted),
                    ))),
                    Rect::new(
                        r.detail.x + r.detail.width.saturating_sub(ind_w),
                        r.detail.y,
                        ind_w,
                        1,
                    ),
                );
            }
        }
    }

    // Bottom action bar
    if r.copy_btn.width > 0 && r.copy_btn.height > 0 {
        let hovered = hover_target == Some(11);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ 复制本版日志 (Ctrl+C) ] ",
                Style::default()
                    .fg(if hovered {
                        pal().fg_on_accent()
                    } else {
                        pal().text_main
                    })
                    .bg(if hovered {
                        pal().status_idle
                    } else {
                        pal().bg_button()
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.copy_btn,
        );
    }
    if r.close_btn.width > 0 && r.close_btn.height > 0 {
        let hovered = hover_target == Some(10);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ 关闭 (Esc) ] ",
                Style::default()
                    .fg(pal().fg_on_accent())
                    .bg(if hovered {
                        pal().accent_pink
                    } else {
                        pal().accent_cyan
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.close_btn,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_command_palette(
    frame: &mut Frame,
    sessions: &[SessionItem],
    active_session: Option<usize>,
    recent_actions: &[PaletteAction],
    query: &str,
    selected: usize,
    scroll: usize,
) {
    let (modal, input_rect, list_rect) = palette_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let entries = filter_palette_entries_with_mru(sessions, active_session, query, recent_actions);
    let total = entries.len();
    let block = modal_block(
        Span::styled(
            format!(" 命令面板 ({total}) "),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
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
            Span::styled("输入命令或会话关键词（Ctrl+U 清空 · Alt+P 关闭）...", Style::default().fg(pal().text_muted))
        } else {
            Span::styled(query, Style::default().fg(pal().text_main))
        },
        Span::styled("▏", Style::default().fg(pal().accent_cyan)),
    ]);
    frame.render_widget(
        Paragraph::new(input_line).style(Style::default().bg(pal().bg_input())),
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
        let row_bg = if is_sel {
            pal().bg_selected
        } else {
            pal().bg_modal()
        };
        let cat_fg = match entry.category {
            "最近" => pal().status_working,
            "当前" => pal().accent_cyan,
            "会话" => pal().accent_violet,
            _ => pal().accent_cyan,
        };
        let hint_max = 22usize.min(inner_w / 3);
        let (hint_txt, hint_w) = truncate_display_width(&entry.hint, hint_max);
        let label_max = inner_w.saturating_sub(10 + hint_w);
        let (label_txt, label_w) = truncate_display_width(&entry.label, label_max);
        let pad = inner_w.saturating_sub(9 + label_w + hint_w);
        let prefix = if is_sel { " ▶ " } else { "   " };
        let label_base = Style::default()
            .fg(if is_sel {
                pal().text_main
            } else {
                pal().text_secondary()
            })
            .bg(row_bg)
            .add_modifier(if is_sel {
                Modifier::BOLD
            } else {
                Modifier::empty()
            });
        let hl_style = Style::default()
            .fg(pal().bg_panel)
            .bg(pal().status_working)
            .add_modifier(Modifier::BOLD);

        let mut row_spans = vec![
            Span::styled(prefix, Style::default().fg(pal().accent_cyan).bg(row_bg)),
            Span::styled(
                format!("[{}] ", entry.category),
                Style::default()
                    .fg(cat_fg)
                    .bg(row_bg)
                    .add_modifier(if entry.category == "最近" {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ];
        for (seg, is_match) in split_ascii_ci_highlights(&label_txt, query) {
            row_spans.push(Span::styled(
                seg.to_string(),
                if is_match { hl_style } else { label_base },
            ));
        }
        row_spans.push(Span::styled(" ".repeat(pad.max(1)), Style::default().bg(row_bg)));
        row_spans.push(Span::styled(hint_txt, Style::default().fg(pal().text_muted).bg(row_bg)));
        lines.push(Line::from(row_spans));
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
    only_anchors: bool,
    selected: usize,
    scroll: usize,
    hover_target: Option<u8>,
) {
    let r = scrollback_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);

    let matches = filter_scrollback_lines(all_lines, query, only_anchors, None);
    let selected = selected.min(matches.len().saturating_sub(1));
    let selected_anchor = matches
        .get(selected)
        .and_then(|line| extract_first_anchor_from_line(line, None));
    let mode_tag = if only_anchors { "仅锚点" } else { "全部" };
    let count_badge = if query.trim().is_empty() {
        format!("{mode_tag} · 共 {} 行", matches.len())
    } else {
        format!("{mode_tag} · {} / {} 命中", matches.len(), all_lines.len())
    };

    let block = modal_block(
        Span::styled(
            format!(" 回滚搜索 & 锚点跳转 ({count_badge}) "),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
    frame.render_widget(block, r.modal);

    // Search input line
    let input_line = Line::from(vec![
        Span::styled(" ⌕ ", Style::default().fg(pal().accent_violet).add_modifier(Modifier::BOLD)),
        if query.is_empty() {
            Span::styled(
                if only_anchors {
                    "筛选 file:line / OSC 8 锚点（Alt+L 切回全部）..."
                } else {
                    "搜索 2000 行输出或 OSC 8 链接（Alt+L 仅看锚点）..."
                },
                Style::default().fg(pal().text_muted),
            )
        } else {
            Span::styled(query, Style::default().fg(pal().text_main).add_modifier(Modifier::BOLD))
        },
    ]);
    if r.input.width > 0 && r.input.height > 0 {
        frame.render_widget(
            Paragraph::new(input_line).style(Style::default().bg(pal().bg_input())),
            r.input,
        );
    }

    // Anchors-only toggle pill on search bar right
    if r.anchor_filter_btn.width > 0 && r.anchor_filter_btn.height > 0 {
        let hover_f = hover_target == Some(14);
        let (fg, bg) = if only_anchors {
            (
                pal().bg_panel,
                if hover_f {
                    pal().status_working
                } else {
                    pal().accent_cyan
                },
            )
        } else if hover_f {
            (pal().fg_on_accent(), pal().accent_violet)
        } else {
            (pal().accent_cyan, pal().bg_button())
        };
        let label = if only_anchors {
            " [🔗 仅锚点] "
        } else {
            " [🔗 锚点]  "
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                label,
                Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
            ))),
            r.anchor_filter_btn,
        );
    }

    // Cursor in search box
    if r.input.width > 4 {
        let q_w = unicode_width::UnicodeWidthStr::width(query) as u16;
        let cx = (r.input.x + 3 + q_w).min(r.input.x + r.input.width.saturating_sub(1));
        frame.set_cursor_position((cx, r.input.y));
    }

    // Divider (shows selected anchor preview if present)
    if r.modal.height > 4 {
        let div = Rect::new(r.modal.x + 1, r.modal.y + 2, r.modal.width.saturating_sub(2), 1);
        if let Some(ref anchor) = selected_anchor {
            let icon = if anchor.is_url() { "🔗" } else { "⌖" };
            let src = if anchor.from_osc8 { " OSC8" } else { "" };
            let preview_str = format!(" {icon}{src} {} ", anchor.label);
            let (trimmed, _) = truncate_display_width(&preview_str, div.width as usize);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    trimmed,
                    Style::default()
                        .fg(pal().status_blocked)
                        .add_modifier(Modifier::BOLD),
                ))),
                div,
            );
        } else {
            frame.render_widget(
                Paragraph::new("─".repeat(div.width as usize)).style(Style::default().fg(pal().border_dim)),
                div,
            );
        }
    }

    // Matched lines with inline query highlighting & anchor markers
    let list_h = r.list.height as usize;
    let inner_w = r.list.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    for (rel_idx, item) in matches.iter().skip(scroll).take(list_h).enumerate() {
        let abs_idx = scroll + rel_idx;
        let is_sel = abs_idx == selected;
        let row_bg = if is_sel {
            pal().bg_selected
        } else {
            pal().bg_modal()
        };
        let row_anchor = extract_first_anchor_from_line(item, None);
        let prefix = if is_sel { " ▶ " } else { "   " };
        let ln_tag = format!("L{:>4} ", item.line_no);
        let badge = match row_anchor.as_ref() {
            Some(a) if a.is_url() => "🔗 ",
            Some(_) => "⌖ ",
            None => "  ",
        };
        let text_max = inner_w.saturating_sub(12);
        let (preview, _) = truncate_display_width(&item.text, text_max);
        let base_style = Style::default()
            .fg(if is_sel {
                pal().text_main
            } else {
                pal().text_secondary()
            })
            .bg(row_bg)
            .add_modifier(if is_sel {
                Modifier::BOLD
            } else {
                Modifier::empty()
            });
        let hit_style = Style::default()
            .fg(pal().bg_panel)
            .bg(pal().status_blocked)
            .add_modifier(Modifier::BOLD);
        let mut row_spans = vec![
            Span::styled(prefix, Style::default().fg(pal().accent_cyan).bg(row_bg)),
            Span::styled(ln_tag, Style::default().fg(pal().accent_violet).bg(row_bg)),
            Span::styled(
                badge,
                Style::default()
                    .fg(if row_anchor.is_some() {
                        pal().status_blocked
                    } else {
                        pal().text_muted
                    })
                    .bg(row_bg),
            ),
        ];
        for (seg, is_hit) in split_ascii_ci_highlights(&preview, query) {
            row_spans.push(Span::styled(
                seg.to_string(),
                if is_hit { hit_style } else { base_style },
            ));
        }
        lines.push(Line::from(row_spans));
    }
    if matches.is_empty() {
        lines.push(Line::from(Span::styled(
            if only_anchors {
                "   (当前回滚输出中未检测到 file:line 或 OSC 8 链接锚点)"
            } else {
                "   (未找到匹配的终端输出行)"
            },
            Style::default().fg(pal().text_muted),
        )));
    }
    frame.render_widget(Paragraph::new(lines), r.list);

    // Bottom hint + clickable Diff / @Anchor / Inject / Copy buttons
    if r.modal.height > 5 {
        let right_btns_start = if r.diff_btn.width > 0 {
            r.diff_btn.x
        } else if r.anchor_inject_btn.width > 0 {
            r.anchor_inject_btn.x
        } else if r.inject_btn.width > 0 {
            r.inject_btn.x
        } else {
            r.copy_btn.x
        };
        let foot_w = right_btns_start.saturating_sub(r.modal.x.saturating_add(2));
        if foot_w > 0 {
            let foot = Rect::new(
                r.modal.x + 1,
                r.modal.y + r.modal.height - 2,
                foot_w,
                1,
            );
            let hint_text = "  Enter 定位 · Alt+G Diff · Alt+A @锚点 · Alt+L 筛选";
            let (hint_trim, _) = truncate_display_width(hint_text, foot_w as usize);
            frame.render_widget(
                Paragraph::new(Span::styled(
                    hint_trim,
                    Style::default().fg(pal().text_muted),
                )),
                foot,
            );
        }
        let has_file_anchor = selected_anchor
            .as_ref()
            .is_some_and(|a| a.file_location().is_some());
        if r.diff_btn.width > 0 && r.diff_btn.height > 0 {
            let diff_hover = hover_target == Some(13);
            let (fg, bg) = if !has_file_anchor {
                (pal().text_muted, pal().bg_input())
            } else if diff_hover {
                (pal().bg_panel, pal().accent_cyan)
            } else {
                (pal().bg_panel, pal().accent_violet)
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [⎇ Diff] ",
                    Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
                ))),
                r.diff_btn,
            );
        }
        if r.anchor_inject_btn.width > 0 && r.anchor_inject_btn.height > 0 {
            let anc_hover = hover_target == Some(12);
            let (fg, bg) = if selected_anchor.is_none() {
                (pal().text_muted, pal().bg_input())
            } else if anc_hover {
                (pal().bg_panel, pal().accent_cyan)
            } else {
                (pal().bg_panel, pal().status_blocked)
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [@ 锚点] ",
                    Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
                ))),
                r.anchor_inject_btn,
            );
        }
        if r.inject_btn.width > 0 && r.inject_btn.height > 0 {
            let inj_hover = hover_target == Some(11);
            let inj_bg = if matches.is_empty() {
                pal().bg_input()
            } else if inj_hover {
                pal().accent_cyan
            } else {
                pal().status_working
            };
            let inj_fg = if matches.is_empty() {
                pal().text_muted
            } else {
                pal().bg_panel
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [↵ 注入] ",
                    Style::default()
                        .fg(inj_fg)
                        .bg(inj_bg)
                        .add_modifier(Modifier::BOLD),
                ))),
                r.inject_btn,
            );
        }
        if r.copy_btn.width > 0 && r.copy_btn.height > 0 {
            let hover_copy = hover_target == Some(10);
            let copy_bg = if matches.is_empty() {
                pal().bg_input()
            } else if hover_copy {
                pal().status_working
            } else {
                pal().bg_button()
            };
            let copy_fg = if matches.is_empty() {
                pal().text_muted
            } else if hover_copy {
                pal().fg_on_accent()
            } else {
                pal().accent_cyan
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [⎘ 复制] ",
                    Style::default()
                        .fg(copy_fg)
                        .bg(copy_bg)
                        .add_modifier(Modifier::BOLD),
                ))),
                r.copy_btn,
            );
        }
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

    let block = modal_block(
        Span::styled(
            format!(" 导入对话 ({}) ", matches.len()),
            Style::default()
                .fg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        ),
        pal().status_working,
    );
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
        Paragraph::new(input_line).style(Style::default().bg(pal().bg_input())),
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
            (pal().fg_on_accent(), pal().status_working)
        } else if hovered {
            (pal().text_main, pal().bg_selected)
        } else {
            (pal().text_muted, pal().bg_input())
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
        let row_bg = if is_sel {
            pal().bg_selected
        } else {
            pal().bg_modal()
        };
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
                        pal().text_secondary()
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
            (pal().text_muted, pal().bg_input())
        } else if imp_hover {
            (pal().fg_on_accent(), pal().accent_cyan)
        } else {
            (pal().fg_on_accent(), pal().status_working)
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
                        pal().border_dim
                    } else {
                        pal().bg_button()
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
    let SwarmModalRects {
        modal,
        pills,
        list: list_rect,
        takeover_btn,
        split_btn,
        handoff_btn,
        refresh_btn,
        close_btn,
    } = swarm_modal_rects(frame.area());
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
    let title = format!(" Swarm · 运行 {working_n} · 待确认 {blocked_n} · 外部 {ext_n} ");
    let block = modal_block(
        Span::styled(
            title,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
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
    if takeover_btn.width > 0 && takeover_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ↵ 接管 ] ",
                Style::default()
                    .fg(pal().bg_panel)
                    .bg(if tk_hover { pal().accent_cyan } else { pal().status_working })
                    .add_modifier(Modifier::BOLD),
            ))),
            takeover_btn,
        );
    }
    let sp_hover = hover_target == Some(13);
    if split_btn.width > 0 && split_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ v 分屏 ] ",
                Style::default()
                    .fg(if sp_hover { pal().bg_panel } else { pal().accent_cyan })
                    .bg(if sp_hover { pal().accent_cyan } else { pal().bg_selected })
                    .add_modifier(Modifier::BOLD),
            ))),
            split_btn,
        );
    }
    let ho_hover = hover_target == Some(14);
    if handoff_btn.width > 0 && handoff_btn.height > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ i 注入 ] ",
                Style::default()
                    .fg(if ho_hover { pal().bg_panel } else { pal().accent_violet })
                    .bg(if ho_hover { pal().accent_violet } else { pal().bg_selected })
                    .add_modifier(Modifier::BOLD),
            ))),
            handoff_btn,
        );
    }
    let rf_hover = hover_target == Some(11);
    if refresh_btn.width > 0 && refresh_btn.height > 0 {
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
    }
    let cl_hover = hover_target == Some(12);
    if close_btn.width > 0 && close_btn.height > 0 {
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
}

fn draw_media_modal(
    frame: &mut Frame,
    candidates: &[MediaCandidate],
    media_halfblock: Option<&HalfBlockGrid>,
    selected: usize,
    scroll: usize,
    hover_target: Option<u8>,
    kitty_supported: bool,
) -> Option<Rect> {
    let mr = media_modal_rects(frame.area());
    let (modal, list_rect, preview_rect, shot_btn, wallpaper_btn, banner_btn, refresh_btn, close_btn) = (
        mr.modal,
        mr.list,
        mr.preview,
        mr.shot_btn,
        mr.wallpaper_btn,
        mr.banner_btn,
        mr.refresh_btn,
        mr.close_btn,
    );
    frame.render_widget(Clear, modal);

    let proto_tag = if kitty_supported {
        "Kitty Graphics"
    } else {
        "TrueColor 半块渲染"
    };
    let block = modal_block(
        Span::styled(
            format!(" 图片预览 · {proto_tag} (↑/↓ 切换 · w 设壁纸 · b 设顶图 · s 截屏 · r 刷新) "),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_violet,
    );
    frame.render_widget(block, modal);

    // Left list of discovered image candidates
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
            "  (暂无 PNG/JPG/BMP 图片)",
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
            } else if let Some(grid) = media_halfblock {
                render_halfblock_grid(frame, preview_rect, grid);
            } else {
                frame.render_widget(
                    Paragraph::new(vec![
                        Line::from(""),
                        Line::from(Span::styled(
                            "  正在解码图片预览…",
                            Style::default().fg(pal().text_muted),
                        )),
                    ]),
                    preview_rect,
                );
            }
        }
    }

    if shot_btn.width >= 10 {
        let sh_hover = hover_target == Some(10);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "[ 截取桌面 ]",
                Style::default()
                    .fg(pal().bg_panel)
                    .bg(if sh_hover { pal().accent_cyan } else { pal().status_working })
                    .add_modifier(Modifier::BOLD),
            ))),
            shot_btn,
        );
    }
    if wallpaper_btn.width >= 10 {
        let wp_hover = hover_target == Some(14);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "[ ✦ 设壁纸 ]",
                Style::default()
                    .fg(if wp_hover { pal().bg_panel } else { pal().accent_cyan })
                    .bg(if wp_hover { pal().accent_cyan } else { pal().bg_selected })
                    .add_modifier(Modifier::BOLD),
            ))),
            wallpaper_btn,
        );
    }
    if banner_btn.width >= 10 {
        let bn_hover = hover_target == Some(13);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "[ ★ 设顶图 ]",
                Style::default()
                    .fg(if bn_hover { pal().bg_panel } else { pal().status_blocked })
                    .bg(if bn_hover { pal().status_blocked } else { pal().bg_selected })
                    .add_modifier(Modifier::BOLD),
            ))),
            banner_btn,
        );
    }
    if refresh_btn.width >= 8 {
        let rf_hover = hover_target == Some(11);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "[ ↻ 刷新 ]",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if rf_hover { pal().accent_violet } else { pal().bg_selected })
                    .add_modifier(Modifier::BOLD),
            ))),
            refresh_btn,
        );
    }
    if close_btn.width >= 8 {
        let cl_hover = hover_target == Some(12);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "[ ✕ 关闭 ]",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if cl_hover { pal().accent_pink } else { pal().bg_selected }),
            ))),
            close_btn,
        );
    }

    active_vp
}

fn draw_git_diff_modal(
    frame: &mut Frame,
    (snap, commits): (&GitDiffSnapshot, &[GitCommitEntry]),
    diff_lines: &[String],
    selected: usize,
    (file_scroll, diff_scroll, log_mode): (usize, usize, bool),
    (commit_input, discard_confirm): (Option<&str>, Option<&GitDiscardTarget>),
    hover_target: Option<u8>,
) {
    let r = git_diff_modal_rects(frame.area());
    let (modal, list_rect, diff_rect) = (r.modal, r.list, r.diff);
    frame.render_widget(Clear, modal);

    let staged_count = snap.files.iter().filter(|f| f.staged && !f.untracked).count();
    let title_str = if let Some(err) = &snap.error {
        format!(" ± Git 变更审查 · {err} (Esc 关闭) ")
    } else if log_mode {
        format!(
            " ⎇ Git 提交历史 · {} · 最近 {} 条 · Enter 引用 · c 复制SHA · l 返回变更 ",
            snap.branch,
            commits.len()
        )
    } else {
        format!(
            " ± Git 变更审查 · ⎇ {} · {} 文件 (已暂存 {}) (+{} -{}) · s 暂存 · m 提交 · l 历史 ",
            snap.branch,
            snap.files.len(),
            staged_count,
            snap.total_added,
            snap.total_deleted
        )
    };
    let (title_trunc, _) = truncate_display_width(&title_str, modal.width.saturating_sub(4) as usize);
    let block = modal_block(
        Span::styled(
            title_trunc,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
    frame.render_widget(block, modal);

    // Left/Top: Changed file list OR Recent commit history
    let list_h = list_rect.height as usize;
    let lw = list_rect.width as usize;
    let mut list_lines: Vec<Line> = Vec::new();
    if let Some(err) = &snap.error {
        list_lines.push(Line::from(Span::styled(
            format!("  {err}"),
            Style::default().fg(pal().status_blocked),
        )));
    } else if log_mode {
        if commits.is_empty() {
            list_lines.push(Line::from(Span::styled(
                "  (当前分支暂无提交历史)",
                Style::default().fg(pal().text_muted),
            )));
        } else {
            for (idx, c) in commits.iter().enumerate().skip(file_scroll).take(list_h) {
                let is_sel = idx == selected;
                let bg = if is_sel {
                    pal().bg_selected
                } else {
                    pal().bg_header
                };
                let sha_s = format!("{} ", c.short_sha);
                let sha_w = unicode_width::UnicodeWidthStr::width(sha_s.as_str());
                let subj_max = lw.saturating_sub(sha_w + 3);
                let (subj_s, _) = truncate_display_width(&c.subject, subj_max);
                list_lines.push(Line::from(vec![
                    Span::styled(
                        if is_sel { "▸ " } else { "  " },
                        Style::default()
                            .fg(pal().accent_cyan)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        sha_s,
                        Style::default()
                            .fg(pal().accent_violet)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        subj_s,
                        Style::default()
                            .fg(pal().text_main)
                            .bg(bg)
                            .add_modifier(if is_sel {
                                Modifier::BOLD
                            } else {
                                Modifier::empty()
                            }),
                    ),
                ]));
            }
        }
    } else if snap.files.is_empty() {
        list_lines.push(Line::from(Span::styled(
            "  ✓ 工作区干净，无未提交变更 (按 l 查看历史)",
            Style::default().fg(pal().status_working),
        )));
    } else {
        for (idx, f) in snap.files.iter().enumerate().skip(file_scroll).take(list_h) {
            let is_sel = idx == selected;
            let bg = if is_sel {
                pal().bg_selected
            } else {
                pal().bg_header
            };
            let st_color = if f.untracked {
                pal().accent_cyan
            } else if f.status.contains('D') {
                pal().accent_pink
            } else if f.staged {
                pal().status_working
            } else {
                pal().status_blocked
            };
            let stat_s = if f.added > 0 || f.deleted > 0 {
                format!(" +{}-{}", f.added, f.deleted)
            } else {
                String::new()
            };
            let avail_w = lw.saturating_sub(6 + stat_s.len());
            let (path_s, _) = truncate_display_width(&f.path, avail_w);
            list_lines.push(Line::from(vec![
                Span::styled(
                    if is_sel { "▶" } else { " " },
                    Style::default().fg(pal().accent_cyan).bg(bg),
                ),
                Span::styled(
                    format!("{} ", f.status),
                    Style::default()
                        .fg(st_color)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    path_s,
                    Style::default()
                        .fg(pal().text_main)
                        .bg(bg)
                        .add_modifier(if is_sel {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(stat_s, Style::default().fg(pal().text_muted).bg(bg)),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(list_lines), list_rect);

    // Right/Bottom header: Hunk counter + clickable [+ 暂存块] / [💬 评此块] / [▲ 上块] / [▼ 下块] navigation
    let hunks = crate::gitdiff::git_diff_hunk_offsets(diff_lines);
    if r.diff_header.height > 0 && r.diff_header.width > 0 {
        let hunk_info = match crate::gitdiff::active_hunk_index(&hunks, diff_scroll) {
            Some((cur, total)) if !log_mode => format!(" Hunk {cur}/{total} · n/p · a 暂存块 · h 评此块"),
            Some((cur, total)) => format!(" Hunk {cur}/{total} · n/p 跳块 · h 评此块"),
            None if !log_mode => " n/p 跳块 · a 暂存块 · h 评此块".to_string(),
            None => " n/p 跳块 · h 评此块".to_string(),
        };
        let (hdr_trunc, _) = truncate_display_width(&hunk_info, r.diff_header.width as usize);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                hdr_trunc,
                Style::default()
                    .fg(pal().accent_cyan)
                    .bg(pal().bg_surface)
                    .add_modifier(Modifier::BOLD),
            )))
            .style(Style::default().bg(pal().bg_surface)),
            r.diff_header,
        );
    }
    if !log_mode && r.discard_hunk_btn.height > 0 && r.discard_hunk_btn.width > 0 {
        let dh_hover = hover_target == Some(23);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [✕ 弃块] ",
                Style::default()
                    .fg(if dh_hover {
                        pal().bg_panel
                    } else if hunks.is_empty() {
                        pal().text_muted
                    } else {
                        pal().accent_pink
                    })
                    .bg(if dh_hover {
                        pal().accent_pink
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.discard_hunk_btn,
        );
    }
    if !log_mode && r.stage_hunk_btn.height > 0 && r.stage_hunk_btn.width > 0 {
        let stage_hover = hover_target == Some(22);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [+ 暂存块] ",
                Style::default()
                    .fg(if stage_hover {
                        pal().bg_panel
                    } else if diff_lines.is_empty() {
                        pal().text_muted
                    } else {
                        pal().status_idle
                    })
                    .bg(if stage_hover {
                        pal().status_idle
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.stage_hunk_btn,
        );
    }
    if r.review_hunk_btn.height > 0 && r.review_hunk_btn.width > 0 {
        let rev_hover = hover_target == Some(21);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [💬 评此块] ",
                Style::default()
                    .fg(if rev_hover {
                        pal().bg_panel
                    } else if diff_lines.is_empty() {
                        pal().text_muted
                    } else {
                        pal().accent_violet
                    })
                    .bg(if rev_hover {
                        pal().accent_violet
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.review_hunk_btn,
        );
    }
    if r.prev_hunk_btn.height > 0 && r.prev_hunk_btn.width > 0 {
        let prev_hover = hover_target == Some(19);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [▲ 上块] ",
                Style::default()
                    .fg(if prev_hover {
                        pal().bg_panel
                    } else if hunks.is_empty() {
                        pal().text_muted
                    } else {
                        pal().text_main
                    })
                    .bg(if prev_hover {
                        pal().accent_cyan
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.prev_hunk_btn,
        );
    }
    if r.next_hunk_btn.height > 0 && r.next_hunk_btn.width > 0 {
        let next_hover = hover_target == Some(20);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [▼ 下块] ",
                Style::default()
                    .fg(if next_hover {
                        pal().bg_panel
                    } else if hunks.is_empty() {
                        pal().text_muted
                    } else {
                        pal().text_main
                    })
                    .bg(if next_hover {
                        pal().accent_cyan
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.next_hunk_btn,
        );
    }

    // Right/Bottom: Syntax-colored unified diff viewer
    let diff_h = diff_rect.height as usize;
    let dw = diff_rect.width as usize;
    let mut rendered_diff: Vec<Line> = Vec::new();
    if diff_lines.is_empty() {
        rendered_diff.push(Line::from(Span::styled(
            if snap.error.is_some() {
                "  请在 Git 仓库目录的会话中打开 Alt+D。"
            } else {
                "  (无差异内容可预览)"
            },
            Style::default().fg(pal().text_muted),
        )));
    } else {
        for raw in diff_lines.iter().skip(diff_scroll).take(diff_h) {
            let (clipped, _) = truncate_display_width(raw, dw);
            let style = if raw.starts_with("commit ")
                || raw.starts_with("diff --git")
                || raw.starts_with("index ")
            {
                Style::default()
                    .fg(pal().accent_violet)
                    .add_modifier(Modifier::BOLD)
            } else if raw.starts_with("Author:") || raw.starts_with("Date:") {
                Style::default().fg(pal().accent_cyan)
            } else if raw.starts_with("+++") || raw.starts_with("---") {
                Style::default()
                    .fg(pal().text_main)
                    .add_modifier(Modifier::BOLD)
            } else if raw.starts_with("@@") {
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD)
            } else if raw.starts_with('+') {
                Style::default().fg(pal().status_working)
            } else if raw.starts_with('-') {
                Style::default().fg(pal().accent_pink)
            } else {
                Style::default().fg(pal().text_muted)
            };
            rendered_diff.push(Line::from(Span::styled(clipped, style)));
        }
    }
    frame.render_widget(
        Paragraph::new(rendered_diff).style(Style::default().bg(pal().bg_surface)),
        diff_rect,
    );

    if let Some(draft) = commit_input {
        let prefix = format!("✓ 提交({staged_count}文件): ");
        let bar_w = r.commit_input_bar.width as usize;
        let prefix_w = unicode_width::UnicodeWidthStr::width(prefix.as_str());
        let avail_w = bar_w.saturating_sub(prefix_w + 2);
        let shown_draft = if avail_w == 0 {
            ""
        } else if unicode_width::UnicodeWidthStr::width(draft) > avail_w {
            let mut acc = 0usize;
            let mut start_byte = draft.len();
            for (bi, ch) in draft.char_indices().rev() {
                let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
                if acc + cw > avail_w {
                    break;
                }
                acc += cw;
                start_byte = bi;
            }
            &draft[start_byte..]
        } else {
            draft
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    prefix,
                    Style::default()
                        .fg(pal().accent_cyan)
                        .bg(pal().bg_selected)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    shown_draft,
                    Style::default().fg(pal().text_main).bg(pal().bg_selected),
                ),
                Span::styled(
                    "▌",
                    Style::default()
                        .fg(pal().accent_cyan)
                        .bg(pal().bg_selected)
                        .add_modifier(Modifier::BOLD),
                ),
            ]))
            .style(Style::default().bg(pal().bg_selected)),
            r.commit_input_bar,
        );
        let cf_hover = hover_target == Some(15);
        let can_commit = !draft.trim().is_empty() && staged_count > 0;
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ↵ 确认提交 ] ",
                Style::default()
                    .fg(if can_commit {
                        pal().bg_panel
                    } else {
                        pal().text_muted
                    })
                    .bg(if !can_commit {
                        pal().bg_panel
                    } else if cf_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_working
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.commit_confirm_btn,
        );
        let cc_hover = hover_target == Some(16);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ Esc 取消 ] ",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if cc_hover {
                        pal().accent_pink
                    } else {
                        pal().bg_selected
                    }),
            ))),
            r.commit_cancel_btn,
        );
    } else if let Some(target) = discard_confirm {
        let prompt_text = match target {
            GitDiscardTarget::File(target_path) => {
                format!(" ⚠ 确认丢弃整文件改动? {target_path} (y/↵ 确认 · Esc 取消)")
            }
            GitDiscardTarget::Hunk { path, .. } => {
                format!(" ⚠ 确认丢弃当前差异块? {path} (y/↵ 确认 · Esc 取消)")
            }
        };
        let (clipped_prompt, _) =
            truncate_display_width(&prompt_text, r.commit_input_bar.width as usize);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                clipped_prompt,
                Style::default()
                    .fg(pal().accent_pink)
                    .bg(pal().bg_selected)
                    .add_modifier(Modifier::BOLD),
            )))
            .style(Style::default().bg(pal().bg_selected)),
            r.commit_input_bar,
        );
        let cf_hover = hover_target == Some(18);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ↵ 确认丢弃 ] ",
                Style::default()
                    .fg(pal().bg_panel)
                    .bg(if cf_hover {
                        pal().accent_cyan
                    } else {
                        pal().accent_pink
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.commit_confirm_btn,
        );
        let cc_hover = hover_target == Some(16);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ Esc 取消 ] ",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if cc_hover {
                        pal().accent_violet
                    } else {
                        pal().bg_selected
                    }),
            ))),
            r.commit_cancel_btn,
        );
    } else {
        let lt_hover = hover_target == Some(17);
        let lt_label = if log_mode {
            " [ ± 变更(l) ] "
        } else {
            " [ ⎇ 历史(l) ] "
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                lt_label,
                Style::default()
                    .fg(pal().bg_panel)
                    .bg(if lt_hover {
                        pal().accent_cyan
                    } else if log_mode {
                        pal().accent_violet
                    } else {
                        pal().text_main
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.log_toggle_btn,
        );

        if !log_mode {
            let sel_file = snap.files.get(selected);
            let is_staged = sel_file.map(|f| f.staged && !f.untracked).unwrap_or(false);
            let stage_label = if is_staged {
                " [ - 撤暂存(s) ] "
            } else {
                " [ + 暂存(s) ] "
            };
            let st_hover = hover_target == Some(14);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    stage_label,
                    Style::default()
                        .fg(if sel_file.is_some() {
                            pal().bg_panel
                        } else {
                            pal().text_muted
                        })
                        .bg(if sel_file.is_none() {
                            pal().bg_panel
                        } else if st_hover {
                            pal().accent_cyan
                        } else if is_staged {
                            pal().status_blocked
                        } else {
                            pal().status_working
                        })
                        .add_modifier(Modifier::BOLD),
                ))),
                r.stage_btn,
            );

            let cm_hover = hover_target == Some(15);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [ ✓ 提交(m) ] ",
                    Style::default()
                        .fg(if staged_count > 0 {
                            pal().bg_panel
                        } else {
                            pal().text_muted
                        })
                        .bg(if staged_count == 0 {
                            pal().bg_panel
                        } else if cm_hover {
                            pal().accent_cyan
                        } else {
                            pal().accent_violet
                        })
                        .add_modifier(Modifier::BOLD),
                ))),
                r.commit_btn,
            );

            if r.draft_pr_btn.width >= 8 && r.draft_pr_btn.height > 0 {
                let dp_hover = hover_target == Some(24);
                frame.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        " [✍ 起草(g)] ",
                        Style::default()
                            .fg(if staged_count > 0 {
                                pal().bg_panel
                            } else {
                                pal().text_muted
                            })
                            .bg(if staged_count == 0 {
                                pal().bg_panel
                            } else if dp_hover {
                                pal().accent_cyan
                            } else {
                                pal().status_working
                            })
                            .add_modifier(Modifier::BOLD),
                    ))),
                    r.draft_pr_btn,
                );
            }

            let dc_hover = hover_target == Some(18);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [ ⌫ 丢弃(d) ] ",
                    Style::default()
                        .fg(if sel_file.is_some() {
                            pal().bg_panel
                        } else {
                            pal().text_muted
                        })
                        .bg(if sel_file.is_none() {
                            pal().bg_panel
                        } else if dc_hover {
                            pal().accent_cyan
                        } else {
                            pal().accent_pink
                        })
                        .add_modifier(Modifier::BOLD),
                ))),
                r.discard_btn,
            );
        }

        let inj_hover = hover_target == Some(13);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ↵ 引用 ] ",
                Style::default()
                    .fg(pal().bg_panel)
                    .bg(if inj_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_working
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.inject_btn,
        );
        let rf_hover = hover_target == Some(10);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ↻ 刷新 ] ",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if rf_hover {
                        pal().accent_violet
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.refresh_btn,
        );
        let cp_hover = hover_target == Some(11);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                if log_mode { " [ ⎘ SHA ] " } else { " [ ⎘ 复制 ] " },
                Style::default()
                    .fg(pal().text_main)
                    .bg(if cp_hover {
                        pal().accent_cyan
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.copy_btn,
        );
        let cl_hover = hover_target == Some(12);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [ ✕ 关闭 ] ",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if cl_hover {
                        pal().accent_pink
                    } else {
                        pal().bg_selected
                    }),
            ))),
            r.close_btn,
        );
    }
}

fn draw_attach_folder_modal(
    frame: &mut Frame,
    input: &str,
    candidates: &[DirCandidate],
    selected: usize,
    scroll: usize,
    hover_target: Option<u8>,
) {
    let (modal, input_rect, list_rect, attach_btn, cancel_btn) =
        attach_folder_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let block = modal_block(
        Span::styled(
            " 📂 挂载本地项目目录 (Tab/点击 进入子目录 · Enter 挂载 · Esc 取消) ",
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ),
        pal().accent_cyan,
    );
    frame.render_widget(block, modal);

    let resolved = expand_tilde_path(input);
    let is_valid = resolved.is_dir();
    let status_badge = if is_valid {
        Span::styled(
            " ✓ 有效目录",
            Style::default()
                .fg(pal().status_working)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(" ✗ 目录不存在", Style::default().fg(pal().status_blocked))
    };
    let iw = input_rect.width as usize;
    let (clipped_in, _) = truncate_display_width(input, iw.saturating_sub(18));
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" 路径: ", Style::default().fg(pal().text_muted)),
            Span::styled(
                clipped_in,
                Style::default()
                    .fg(pal().text_main)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("▏", Style::default().fg(pal().accent_cyan)),
            status_badge,
        ]))
        .style(Style::default().bg(pal().bg_surface)),
        input_rect,
    );

    let list_h = list_rect.height as usize;
    let lw = list_rect.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    if candidates.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (无匹配子目录，可直接输入/粘贴路径并按 Enter 挂载)",
            Style::default().fg(pal().text_muted),
        )));
    } else {
        for (idx, c) in candidates.iter().enumerate().skip(scroll).take(list_h) {
            let is_sel = idx == selected;
            let bg = if is_sel {
                pal().bg_selected
            } else {
                pal().bg_header
            };
            let (icon, icon_fg, suffix) = if c.is_parent {
                ("↩ ", pal().text_muted, " (返回上级目录)")
            } else if c.is_git_repo {
                ("⎇ ", pal().status_working, "/  [Git]")
            } else {
                ("📁 ", pal().accent_cyan, "/")
            };
            let (name_s, _) = truncate_display_width(&c.name, lw.saturating_sub(18));
            lines.push(Line::from(vec![
                Span::styled(
                    if is_sel { " ▶ " } else { "   " },
                    Style::default().fg(pal().accent_cyan).bg(bg),
                ),
                Span::styled(icon, Style::default().fg(icon_fg).bg(bg)),
                Span::styled(
                    name_s,
                    Style::default()
                        .fg(pal().text_main)
                        .bg(bg)
                        .add_modifier(if is_sel {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(
                    suffix,
                    Style::default()
                        .fg(if c.is_git_repo {
                            pal().status_working
                        } else {
                            pal().text_muted
                        })
                        .bg(bg),
                ),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(lines), list_rect);

    let at_hover = hover_target == Some(10);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ＋ 挂载此目录 (Enter) ] ",
            Style::default()
                .fg(pal().bg_panel)
                .bg(if at_hover {
                    pal().accent_cyan
                } else {
                    pal().status_working
                })
                .add_modifier(Modifier::BOLD),
        ))),
        attach_btn,
    );
    let cl_hover = hover_target == Some(11);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ✕ 取消 (Esc) ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if cl_hover {
                    pal().accent_pink
                } else {
                    pal().bg_selected
                }),
        ))),
        cancel_btn,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_file_picker_modal(
    frame: &mut Frame,
    query: &str,
    all_files: &[String],
    selected: usize,
    scroll: usize,
    picked: &[String],
    hover_target: Option<u8>,
) {
    let (modal, input_rect, list_rect, inject_btn, copy_btn, close_btn) =
        file_picker_modal_rects(frame.area());
    frame.render_widget(Clear, modal);

    let filtered = filter_project_files(all_files, query);
    let picked_badge = if picked.is_empty() {
        String::new()
    } else {
        format!(" · ★已选 {} 个 (Alt+X 清空)", picked.len())
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(pal().bg_modal()))
        .title(Span::styled(
            format!(
                " @ 项目文件模糊定位 ({}/{}){} · Tab/右击多选 · Enter @引用 · Alt+C 复制 · Esc 关闭 ",
                filtered.len(),
                all_files.len(),
                picked_badge
            ),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, modal);

    let iw = input_rect.width as usize;
    let (clipped_q, _) = truncate_display_width(query, iw.saturating_sub(12));
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" 搜索: ", Style::default().fg(pal().text_muted)),
            Span::styled(
                clipped_q,
                Style::default()
                    .fg(pal().text_main)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("▏", Style::default().fg(pal().accent_cyan)),
        ]))
        .style(Style::default().bg(pal().bg_surface)),
        input_rect,
    );

    let list_h = list_rect.height as usize;
    let lw = list_rect.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    if filtered.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (无匹配文件)",
            Style::default().fg(pal().text_muted),
        )));
    } else {
        for (idx, rel) in filtered.iter().enumerate().skip(scroll).take(list_h) {
            let is_sel = idx == selected;
            let is_picked = picked.iter().any(|p| p == rel);
            let bg = if is_sel {
                pal().bg_selected
            } else {
                pal().bg_header
            };
            let (clipped_p, _) = truncate_display_width(rel, lw.saturating_sub(10));
            let base_style = Style::default()
                .fg(if is_picked {
                    pal().accent_cyan
                } else {
                    pal().text_main
                })
                .bg(bg)
                .add_modifier(if is_sel || is_picked {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                });
            let hl_style = Style::default()
                .fg(pal().bg_panel)
                .bg(pal().status_working)
                .add_modifier(Modifier::BOLD);
            let mut spans = vec![
                Span::styled(
                    if is_sel { " ▶" } else { "  " },
                    Style::default().fg(pal().accent_cyan).bg(bg),
                ),
                Span::styled(
                    if is_picked { "[✓] " } else { "[ ] " },
                    Style::default()
                        .fg(if is_picked {
                            pal().accent_cyan
                        } else {
                            pal().text_muted
                        })
                        .bg(bg)
                        .add_modifier(if is_picked {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled("@", Style::default().fg(pal().status_working).bg(bg)),
            ];
            for (seg, is_match) in split_ascii_ci_highlights(&clipped_p, query) {
                spans.push(Span::styled(
                    seg.to_string(),
                    if is_match { hl_style } else { base_style },
                ));
            }
            lines.push(Line::from(spans));
        }
    }
    frame.render_widget(Paragraph::new(lines), list_rect);

    let inj_hover = hover_target == Some(10);
    let inj_label = if picked.is_empty() {
        " [ ↵ @引用到对话 ] ".to_string()
    } else {
        format!(" [ ↵ 批量@引用({}) ] ", picked.len())
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            inj_label,
            Style::default()
                .fg(pal().bg_panel)
                .bg(if inj_hover {
                    pal().accent_cyan
                } else {
                    pal().status_working
                })
                .add_modifier(Modifier::BOLD),
        ))),
        inject_btn,
    );
    let cp_hover = hover_target == Some(11);
    let cp_label = if picked.is_empty() {
        " [ ⎘ 复制路径 ] ".to_string()
    } else {
        format!(" [ ⎘ 复制{}路径 ] ", picked.len())
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            cp_label,
            Style::default()
                .fg(pal().text_main)
                .bg(if cp_hover {
                    pal().accent_violet
                } else {
                    pal().bg_selected
                })
                .add_modifier(Modifier::BOLD),
        ))),
        copy_btn,
    );
    let cl_hover = hover_target == Some(12);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ✕ 关闭 ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if cl_hover {
                    pal().accent_pink
                } else {
                    pal().bg_selected
                }),
        ))),
        close_btn,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_workspace_profiles_modal(
    frame: &mut Frame,
    query: &str,
    profiles: &[WorkspaceProfile],
    active_profile: Option<&str>,
    selected: usize,
    scroll: usize,
    saving: bool,
    draft_name: &str,
    hover_target: Option<u8>,
) {
    let r = profile_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);

    let filtered = filter_workspace_profiles(profiles, query);
    let title_str = if saving {
        " ◈ 保存当前工作区阵型快照 · Enter 确认保存 · Esc 取消 ".to_string()
    } else {
        format!(
            " ◈ 工作区多 Agent 阵型快照 ({}/{}) · Enter/再点还原 · Alt+S 保存 · Alt+U 覆盖 · Del 删除 · Esc 关闭 ",
            filtered.len(),
            profiles.len()
        )
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(pal().bg_modal()))
        .title(Span::styled(
            title_str,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, r.modal);

    let iw = r.input.width as usize;
    if saving {
        let (clipped, _) = truncate_display_width(draft_name, iw.saturating_sub(18));
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    " 阵型名称: ",
                    Style::default()
                        .fg(pal().status_working)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    clipped,
                    Style::default()
                        .fg(pal().text_main)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("▏", Style::default().fg(pal().accent_cyan)),
            ]))
            .style(Style::default().bg(pal().bg_selected)),
            r.input,
        );
    } else {
        let (clipped_q, _) = truncate_display_width(query, iw.saturating_sub(14));
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" 筛选快照: ", Style::default().fg(pal().text_muted)),
                Span::styled(
                    clipped_q,
                    Style::default()
                        .fg(pal().text_main)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("▏", Style::default().fg(pal().accent_cyan)),
            ]))
            .style(Style::default().bg(pal().bg_surface)),
            r.input,
        );
    }

    let list_h = r.list.height as usize;
    let lw = r.list.width as usize;
    let mut list_lines: Vec<Line> = Vec::new();
    if filtered.is_empty() {
        list_lines.push(Line::from(Span::styled(
            if profiles.is_empty() {
                "  (尚无快照，按 Alt+S 或点击 [+ 保存当前])"
            } else {
                "  (无匹配阵型快照)"
            },
            Style::default().fg(pal().text_muted),
        )));
    } else {
        for (row_idx, (_, p)) in filtered.iter().enumerate().skip(scroll).take(list_h) {
            let is_sel = row_idx == selected;
            let is_active = active_profile
                .is_some_and(|a| a.eq_ignore_ascii_case(&p.name));
            let bg = if is_sel {
                pal().bg_selected
            } else {
                pal().bg_header
            };
            let split_tag = if p.split_session.is_some() { " ⇄" } else { "" };
            let count_tag = format!(" {}会话{}", p.sessions.len(), split_tag);
            let count_w = truncate_display_width(&count_tag, usize::MAX).1;
            let (name_s, _) = truncate_display_width(&p.name, lw.saturating_sub(count_w + 5));
            list_lines.push(Line::from(vec![
                Span::styled(
                    if is_sel {
                        " ▶ "
                    } else if is_active {
                        " ● "
                    } else {
                        "   "
                    },
                    Style::default()
                        .fg(if is_active {
                            pal().status_working
                        } else {
                            pal().accent_cyan
                        })
                        .bg(bg),
                ),
                Span::styled(
                    name_s,
                    Style::default()
                        .fg(pal().text_main)
                        .bg(bg)
                        .add_modifier(if is_sel {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(
                    count_tag,
                    Style::default().fg(pal().accent_violet).bg(bg),
                ),
            ]));
        }
    }
    frame.render_widget(
        Paragraph::new(list_lines).style(Style::default().bg(pal().bg_header)),
        r.list,
    );

    let pw = r.preview.width as usize;
    let mut preview_lines: Vec<Line> = Vec::new();
    if let Some((_, p)) = filtered.get(selected) {
        let time_str = if p.saved_at > 0 {
            format_relative_time(p.saved_at)
        } else {
            "刚刚".to_string()
        };
        preview_lines.push(Line::from(vec![
            Span::styled(
                format!(" ◈ {} ", p.name),
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("· {} · 侧栏{}({}列)", time_str, if p.sidebar_visible { "展开" } else { "折叠" }, p.sidebar_width),
                Style::default().fg(pal().text_muted),
            ),
        ]));
        let active_str = p.active_session.as_deref().unwrap_or("(草稿页)");
        let split_str = match p.split_session.as_deref() {
            Some(s) => format!(" · ⇄ 分屏: {s} ({}%/{}%)", p.split_ratio_pct, 100u8.saturating_sub(p.split_ratio_pct)),
            None => " · 单栏视图".to_string(),
        };
        preview_lines.push(Line::from(vec![
            Span::styled(" ● 主窗: ", Style::default().fg(pal().status_working)),
            Span::styled(active_str.to_string(), Style::default().fg(pal().text_main).add_modifier(Modifier::BOLD)),
            Span::styled(split_str, Style::default().fg(pal().accent_violet)),
        ]));
        preview_lines.push(Line::from(Span::styled(
            " ────────────────────────────────────",
            Style::default().fg(pal().border_dim),
        )));
        for s in &p.sessions {
            let exists = std::path::Path::new(&s.path).is_dir();
            let pin_s = if s.pinned { "★ " } else { "  " };
            let title = if s.title.trim().is_empty() {
                &s.name
            } else {
                &s.title
            };
            let short_p = format_short_path(std::path::Path::new(&s.path));
            let prefix = format!(" {pin_s}[{}] {title} ", s.harness);
            let avail_p = pw.saturating_sub(truncate_display_width(&prefix, usize::MAX).1 + 4);
            let (clip_p, _) = truncate_display_width(&short_p, avail_p);
            preview_lines.push(Line::from(vec![
                Span::styled(
                    format!(" {pin_s}"),
                    Style::default().fg(pal().status_blocked),
                ),
                Span::styled(
                    format!("[{}] ", s.harness),
                    Style::default().fg(pal().accent_violet),
                ),
                Span::styled(
                    format!("{title} "),
                    Style::default()
                        .fg(pal().text_main)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    if exists { "✓ " } else { "✕ " },
                    Style::default().fg(if exists {
                        pal().status_working
                    } else {
                        pal().accent_pink
                    }),
                ),
                Span::styled(clip_p, Style::default().fg(pal().text_muted)),
            ]));
        }
    } else {
        preview_lines.push(Line::from(Span::styled(
            "  保存当前所有会话、目录挂载、置顶状态与双栏分屏配对为命名阵型。",
            Style::default().fg(pal().text_muted),
        )));
        preview_lines.push(Line::from(Span::styled(
            "  还原时自动复用已有会话，安全挂载外部目录，绝不删除任何文件。",
            Style::default().fg(pal().text_muted),
        )));
    }
    frame.render_widget(
        Paragraph::new(preview_lines)
            .style(Style::default().bg(pal().bg_surface))
            .wrap(Wrap { trim: false }),
        r.preview,
    );

    let has_sel = filtered.get(selected).is_some();
    let render_btn = |frame: &mut Frame, rect: Rect, label: &str, active: bool, hovered: bool, accent: Color| {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        let (fg, bg) = if !active {
            (pal().text_muted, pal().bg_panel)
        } else if hovered {
            (pal().fg_on_accent(), pal().accent_cyan)
        } else {
            (pal().fg_on_accent(), accent)
        };
        let (clipped, _) = truncate_display_width(label, rect.width as usize);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                clipped,
                Style::default()
                    .fg(fg)
                    .bg(bg)
                    .add_modifier(if active { Modifier::BOLD } else { Modifier::empty() }),
            ))),
            rect,
        );
    };

    if saving {
        render_btn(frame, r.restore_btn, " [↵ 确认保存] ", true, hover_target == Some(10), pal().status_working);
        render_btn(frame, r.close_btn, " [Esc 取消] ", true, hover_target == Some(14), pal().bg_selected);
    } else {
        render_btn(frame, r.restore_btn, " [↵ 还原阵型] ", has_sel, hover_target == Some(10), pal().status_working);
        render_btn(frame, r.save_btn, " [+ 保存当前] ", true, hover_target == Some(11), pal().accent_violet);
        render_btn(frame, r.update_btn, " [↻ 覆盖更新] ", has_sel, hover_target == Some(12), pal().status_idle);
        render_btn(frame, r.delete_btn, " [✕ 删除] ", has_sel, hover_target == Some(13), pal().accent_pink);
        render_btn(frame, r.close_btn, " [Esc 关闭] ", true, hover_target == Some(14), pal().bg_selected);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_snippet_modal(
    frame: &mut Frame,
    query: &str,
    snippets: &[PromptSnippet],
    custom_snippets: &[PromptSnippet],
    selected: usize,
    scroll: usize,
    creating: bool,
    draft_title: &str,
    draft_body: &str,
    draft_focus: u8,
    hover_target: Option<u8>,
) {
    let r = snippet_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);

    let filtered = filter_snippets(snippets, query);
    let title_str = if creating {
        " ✦ 新建自定义 Prompt 模板 · Tab 切栏 · Alt+Enter/Ctrl+S 保存 · Esc 取消 ".to_string()
    } else {
        format!(
            " ✦ 快捷 Prompt 模板库 ({}/{}) · Enter 注入 · Alt+Q 入队 · Alt+B 广播 · Alt+N 新建 · Esc 关闭 ",
            filtered.len(),
            snippets.len()
        )
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal().accent_violet))
        .style(Style::default().bg(pal().bg_modal()))
        .title(Span::styled(
            title_str,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, r.modal);

    let iw = r.input.width as usize;
    let (clipped_q, _) = truncate_display_width(query, iw.saturating_sub(12));
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" 筛选: ", Style::default().fg(pal().text_muted)),
            Span::styled(
                clipped_q,
                Style::default()
                    .fg(pal().text_main)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if creating { "" } else { "▏" },
                Style::default().fg(pal().accent_cyan),
            ),
        ]))
        .style(Style::default().bg(pal().bg_surface)),
        r.input,
    );

    let sel_is_custom = filtered
        .get(selected)
        .is_some_and(|s| custom_snippets.iter().any(|c| c.title == s.title && c.body == s.body));

    if !creating && r.new_btn.width > 0 && r.new_btn.height > 0 {
        let nh = hover_target == Some(15);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [+ 新建] ",
                Style::default()
                    .fg(pal().bg_panel)
                    .bg(if nh {
                        pal().accent_cyan
                    } else {
                        pal().status_working
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.new_btn,
        );
    }
    if !creating && r.delete_btn.width > 0 && r.delete_btn.height > 0 {
        let dh = hover_target == Some(16);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [✕ 删] ",
                Style::default()
                    .fg(if sel_is_custom {
                        pal().text_main
                    } else {
                        pal().text_muted
                    })
                    .bg(if !sel_is_custom {
                        pal().bg_panel
                    } else if dh {
                        pal().accent_pink
                    } else {
                        pal().bg_selected
                    }),
            ))),
            r.delete_btn,
        );
    }

    let list_h = r.list.height as usize;
    let lw = r.list.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    if filtered.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (无匹配模板，按 Alt+N 新建)",
            Style::default().fg(pal().text_muted),
        )));
    } else {
        for (idx, s) in filtered.iter().enumerate().skip(scroll).take(list_h) {
            let is_sel = idx == selected;
            let is_custom = custom_snippets
                .iter()
                .any(|c| c.title == s.title && c.body == s.body);
            let bg = if is_sel {
                pal().bg_selected
            } else {
                pal().bg_header
            };
            let prefix_w = if is_custom { 7 } else { 5 };
            let (t_s, _) = truncate_display_width(&s.title, lw.saturating_sub(prefix_w));
            let mut spans = vec![Span::styled(
                if is_sel { " ▶ " } else { "   " },
                Style::default().fg(pal().accent_cyan).bg(bg),
            )];
            if is_custom {
                spans.push(Span::styled(
                    "★ ",
                    Style::default().fg(pal().status_blocked).bg(bg),
                ));
            }
            spans.push(Span::styled(
                t_s,
                Style::default()
                    .fg(pal().text_main)
                    .bg(bg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ));
            lines.push(Line::from(spans));
        }
    }
    frame.render_widget(Paragraph::new(lines), r.list);

    // Right/Bottom preview or inline custom snippet editor
    let preview_lines = if creating {
        let mut out = vec![
            Line::from(Span::styled(
                " ★ 新建自定义模板（保存后写入 config.toml） ",
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled(
                    if draft_focus == 0 { " ▶ 标题: " } else { "   标题: " },
                    Style::default()
                        .fg(if draft_focus == 0 {
                            pal().accent_cyan
                        } else {
                            pal().text_muted
                        })
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    draft_title,
                    Style::default()
                        .fg(pal().text_main)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    if draft_focus == 0 { "▏" } else { "" },
                    Style::default().fg(pal().accent_cyan),
                ),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                if draft_focus == 1 {
                    " ▶ 内容（支持多行粘贴 / Enter 换行）:"
                } else {
                    "   内容（Tab 或点击切入编辑）:"
                },
                Style::default()
                    .fg(if draft_focus == 1 {
                        pal().accent_cyan
                    } else {
                        pal().text_muted
                    })
                    .add_modifier(Modifier::BOLD),
            )),
        ];
        if draft_body.is_empty() {
            out.push(Line::from(vec![
                Span::styled("   ", Style::default()),
                Span::styled(
                    if draft_focus == 1 {
                        "▏"
                    } else {
                        "(在此输入或粘贴 Prompt 内容)"
                    },
                    Style::default().fg(if draft_focus == 1 {
                        pal().accent_cyan
                    } else {
                        pal().text_muted
                    }),
                ),
            ]));
        } else {
            let body_lines: Vec<&str> = draft_body.split('\n').collect();
            let last_idx = body_lines.len().saturating_sub(1);
            for (bi, bl) in body_lines.into_iter().enumerate() {
                let mut sp = vec![Span::styled(
                    format!("   {bl}"),
                    Style::default().fg(pal().text_main),
                )];
                if draft_focus == 1 && bi == last_idx {
                    sp.push(Span::styled("▏", Style::default().fg(pal().accent_cyan)));
                }
                out.push(Line::from(sp));
            }
        }
        out.push(Line::from(""));
        out.push(Line::from(Span::styled(
            " 提示：Tab 切换标题/内容 · Alt+Enter 或 Ctrl+S 保存 · 同名标题自动覆盖更新",
            Style::default().fg(pal().text_muted),
        )));
        out
    } else if let Some(s) = filtered.get(selected) {
        let badge = if sel_is_custom { " ★ 自定义" } else { "" };
        vec![
            Line::from(Span::styled(
                format!(" {}{} ", s.title, badge),
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(Span::styled(
                s.body.as_str(),
                Style::default().fg(pal().text_main),
            )),
            Line::from(""),
            Line::from(Span::styled(
                "提示：Enter 注入 · Alt+Q 入队 · Alt+B 广播 · Alt+N 新建 · Alt+D 删自定义模板。",
                Style::default().fg(pal().text_muted),
            )),
        ]
    } else {
        vec![Line::from(Span::styled(
            "  请选择左侧模板预览，或按 Alt+N 新建自定义模板。",
            Style::default().fg(pal().text_muted),
        ))]
    };
    frame.render_widget(
        Paragraph::new(preview_lines)
            .wrap(Wrap { trim: false })
            .style(Style::default().bg(pal().bg_surface)),
        r.preview,
    );

    if creating {
        let can_save = !draft_title.trim().is_empty() && !draft_body.trim().is_empty();
        if r.inject_btn.width > 0 && r.inject_btn.height > 0 {
            let sh = hover_target == Some(10);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [✓ 保存] ",
                    Style::default()
                        .fg(if can_save { pal().bg_panel } else { pal().text_muted })
                        .bg(if !can_save {
                            pal().bg_panel
                        } else if sh {
                            pal().accent_cyan
                        } else {
                            pal().status_working
                        })
                        .add_modifier(Modifier::BOLD),
                ))),
                r.inject_btn,
            );
        }
        if r.close_btn.width > 0 && r.close_btn.height > 0 {
            let cl_hover = hover_target == Some(12);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [✕ 取消] ",
                    Style::default()
                        .fg(pal().text_main)
                        .bg(if cl_hover {
                            pal().accent_pink
                        } else {
                            pal().bg_selected
                        }),
                ))),
                r.close_btn,
            );
        }
        return;
    }

    let has_sel = filtered.get(selected).is_some();
    if r.inject_btn.width > 0 && r.inject_btn.height > 0 {
        let inj_hover = hover_target == Some(10);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [↵ 注入] ",
                Style::default()
                    .fg(if has_sel { pal().bg_panel } else { pal().text_muted })
                    .bg(if !has_sel {
                        pal().bg_panel
                    } else if inj_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_working
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.inject_btn,
        );
    }
    if r.queue_btn.width > 0 && r.queue_btn.height > 0 {
        let q_hover = hover_target == Some(13);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [+ 入队] ",
                Style::default()
                    .fg(if has_sel { pal().bg_panel } else { pal().text_muted })
                    .bg(if !has_sel {
                        pal().bg_panel
                    } else if q_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_blocked
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.queue_btn,
        );
    }
    if r.broadcast_btn.width > 0 && r.broadcast_btn.height > 0 {
        let bc_hover = hover_target == Some(14);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [» 广播] ",
                Style::default()
                    .fg(if has_sel { pal().text_main } else { pal().text_muted })
                    .bg(if !has_sel {
                        pal().bg_panel
                    } else if bc_hover {
                        pal().accent_cyan
                    } else {
                        pal().accent_violet
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.broadcast_btn,
        );
    }
    if r.copy_btn.width > 0 && r.copy_btn.height > 0 {
        let cp_hover = hover_target == Some(11);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [⎘ 复制] ",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if cp_hover {
                        pal().accent_violet
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.copy_btn,
        );
    }
    if r.close_btn.width > 0 && r.close_btn.height > 0 {
        let cl_hover = hover_target == Some(12);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [✕ 关闭] ",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if cl_hover {
                        pal().accent_pink
                    } else {
                        pal().bg_selected
                    }),
            ))),
            r.close_btn,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_broadcast_modal(
    frame: &mut Frame,
    prompt: &str,
    targets: &[String],
    auto_submit: bool,
    queue_if_busy: bool,
    sessions: &[SessionItem],
    selected: usize,
    scroll: usize,
    hover_target: Option<u8>,
) {
    let r = broadcast_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);

    let selected_count = sessions
        .iter()
        .filter(|s| targets.iter().any(|id| id == &s.meta.name))
        .count();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(pal().bg_modal()))
        .title(Span::styled(
            format!(
                " ⚡ 多 Agent 并行群发 ({}/{}) · Alt+Space/F2/点击 勾选 · Enter 派发 · Esc 关闭 ",
                selected_count,
                sessions.len()
            ),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, r.modal);

    let iw = r.input.width as usize;
    let prompt_line = if prompt.is_empty() {
        Line::from(vec![
            Span::styled(
                " 指令: ",
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "输入要同时派发给多个 Agent 的指令或 /命令...",
                Style::default().fg(pal().text_muted),
            ),
            Span::styled("▏", Style::default().fg(pal().accent_cyan)),
        ])
    } else {
        let preview = format_broadcast_input_preview(prompt);
        let (clipped, _) = truncate_display_width(&preview, iw.saturating_sub(10));
        Line::from(vec![
            Span::styled(
                " 指令: ",
                Style::default()
                    .fg(pal().accent_cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                clipped,
                Style::default()
                    .fg(pal().text_main)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("▏", Style::default().fg(pal().accent_cyan)),
        ])
    };
    frame.render_widget(
        Paragraph::new(prompt_line).style(Style::default().bg(pal().bg_surface)),
        r.input,
    );

    let pill_labels = [" 全选活跃 ", " 全选全部 ", " 清空 "];
    for (i, label) in pill_labels.iter().enumerate() {
        if r.pills[i].width == 0 || r.pills[i].height == 0 {
            continue;
        }
        let is_hover = hover_target == Some(i as u8);
        let style = if is_hover {
            Style::default()
                .fg(pal().bg_panel)
                .bg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().text_main).bg(pal().bg_panel)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(*label, style))),
            r.pills[i],
        );
    }
    if r.queue_toggle.width > 0 && r.queue_toggle.height > 0 {
        let is_hover = hover_target == Some(4);
        let label = if queue_if_busy {
            " [✓] 忙时入队 Alt+E "
        } else {
            " [ ] 强行直发 Alt+E "
        };
        let style = if is_hover {
            Style::default()
                .fg(pal().bg_panel)
                .bg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD)
        } else if queue_if_busy {
            Style::default()
                .fg(pal().accent_cyan)
                .bg(pal().bg_panel)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().status_blocked).bg(pal().bg_panel)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(label, style))),
            r.queue_toggle,
        );
    }
    if r.submit_toggle.width > 0 && r.submit_toggle.height > 0 {
        let is_hover = hover_target == Some(3);
        let label = if auto_submit {
            " [✓] 自动回车 Alt+R "
        } else {
            " [ ] 仅注入 Alt+R   "
        };
        let style = if is_hover {
            Style::default()
                .fg(pal().bg_panel)
                .bg(pal().accent_violet)
                .add_modifier(Modifier::BOLD)
        } else if auto_submit {
            Style::default()
                .fg(pal().status_working)
                .bg(pal().bg_panel)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal().text_muted).bg(pal().bg_panel)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(label, style))),
            r.submit_toggle,
        );
    }

    let list_h = r.list.height as usize;
    let lw = r.list.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    if sessions.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (当前暂无会话；请先按 Alt+N 创建或 Alt+O 挂载项目)",
            Style::default().fg(pal().text_muted),
        )));
    } else {
        for (idx, item) in sessions.iter().enumerate().skip(scroll).take(list_h) {
            let is_sel = idx == selected;
            let is_checked = targets.iter().any(|id| id == &item.meta.name);
            let is_live = item.runtime.is_some() && item.cached_status != SessionStatus::Exited;
            let bg = if is_sel {
                pal().bg_selected
            } else {
                pal().bg_header
            };
            let (dot, dot_fg) = match item.cached_status {
                SessionStatus::Working => ("●", pal().status_working),
                SessionStatus::Blocked => ("◐", pal().status_blocked),
                SessionStatus::Idle => ("○", pal().status_idle),
                SessionStatus::Dormant => ("·", pal().status_dormant),
                SessionStatus::Exited => ("×", pal().accent_pink),
            };
            let (chk, chk_fg) = if is_checked {
                ("[✓] ", pal().status_working)
            } else if is_live {
                ("[ ] ", pal().text_muted)
            } else {
                ("[☾] ", pal().status_dormant)
            };
            let tag = short_harness_tag(&item.meta.harness);
            let short_dir = format_short_path(&item.path);
            let right_meta = if is_live {
                format!(" {short_dir} · 活跃")
            } else {
                format!(" {short_dir} · 休眠")
            };
            let right_max = (lw / 3).max(12);
            let (right_txt, right_w) = truncate_display_width(&right_meta, right_max);
            let prefix_w = 3 + 4 + 2 + tag.len() + 3;
            let title_max = lw.saturating_sub(prefix_w + right_w + 1);
            let (title_txt, title_w) = truncate_display_width(&item.meta.title, title_max);
            let pad = lw.saturating_sub(prefix_w + title_w + right_w);
            lines.push(Line::from(vec![
                Span::styled(
                    if is_sel { " ▶ " } else { "   " },
                    Style::default().fg(pal().accent_cyan).bg(bg),
                ),
                Span::styled(
                    chk,
                    Style::default()
                        .fg(chk_fg)
                        .bg(bg)
                        .add_modifier(if is_checked {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(format!("{dot} "), Style::default().fg(dot_fg).bg(bg)),
                Span::styled(
                    format!("[{tag}] "),
                    Style::default()
                        .fg(pal().accent_violet)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    title_txt,
                    Style::default()
                        .fg(if is_checked || is_sel {
                            pal().text_main
                        } else {
                            pal().text_muted
                        })
                        .bg(bg)
                        .add_modifier(if is_sel {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(" ".repeat(pad.max(1)), Style::default().bg(bg)),
                Span::styled(right_txt, Style::default().fg(pal().text_muted).bg(bg)),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(lines), r.list);

    let can_send = !prompt.trim().is_empty() && selected_count > 0;
    let send_hover = hover_target == Some(10);
    let send_label = format!(" [ ↵ 群发 ({selected_count}) ] ");
    let (sfg, sbg) = if !can_send {
        (pal().text_muted, pal().bg_panel)
    } else if send_hover {
        (pal().bg_panel, pal().accent_cyan)
    } else {
        (pal().bg_panel, pal().status_working)
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            send_label,
            Style::default()
                .fg(sfg)
                .bg(sbg)
                .add_modifier(Modifier::BOLD),
        ))),
        r.send_btn,
    );

    if r.fill_output_btn.width >= 8 && r.fill_output_btn.height > 0 {
        let fill_hover = hover_target == Some(12);
        let (ffg, fbg) = if fill_hover {
            (pal().bg_panel, pal().accent_violet)
        } else {
            (pal().accent_violet, pal().bg_selected)
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [⚡ 当前输出 Alt+O] ",
                Style::default()
                    .fg(ffg)
                    .bg(fbg)
                    .add_modifier(Modifier::BOLD),
            ))),
            r.fill_output_btn,
        );
    }

    let close_hover = hover_target == Some(11);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ✕ 关闭 ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if close_hover {
                    pal().accent_pink
                } else {
                    pal().bg_selected
                }),
        ))),
        r.close_btn,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_fork_modal(
    frame: &mut Frame,
    src: Option<&SessionItem>,
    harnesses: &[String],
    selected: usize,
    use_worktree: bool,
    carry_context: bool,
    open_in_split: bool,
    is_git_repo: bool,
    hover_target: Option<u8>,
) {
    let r = fork_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);
    let title = if use_worktree {
        " 🌿 独立 Git Worktree 分叉 · [w] 切换模式 · Enter 启动 "
    } else {
        " ⑂ 同仓分叉新 Agent · [w] 切换 Worktree · Enter 启动 "
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if use_worktree {
            pal().status_working
        } else {
            pal().accent_violet
        }))
        .style(Style::default().bg(pal().bg_modal()))
        .title(Span::styled(
            title,
            Style::default()
                .fg(if use_worktree {
                    pal().status_working
                } else {
                    pal().accent_cyan
                })
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, r.modal);

    let inner_x = r.modal.x.saturating_add(1);
    let inner_w = r.modal.width.saturating_sub(2);
    if r.modal.height > 4 && inner_w > 2 {
        let dir_text = src
            .map(|s| format!(" 目录: {} (来自 {})", format_short_path(&s.path), s.meta.display_title()))
            .unwrap_or_else(|| " 目录: (无源会话)".to_string());
        let (clipped, _) = truncate_display_width(&dir_text, inner_w as usize);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                clipped,
                Style::default().fg(pal().text_main).add_modifier(Modifier::BOLD),
            ))),
            Rect::new(inner_x, r.modal.y + 1, inner_w, 1),
        );
        let hint = if use_worktree {
            " 自动 git worktree add 物理隔离分支，并行改代码互不踩脏 · Alt+D 审阅合并"
        } else {
            " 共享同目录并行开发 · 删除分叉会话仅移除侧栏，绝不删除目录文件"
        };
        let (note, _) = truncate_display_width(hint, inner_w as usize);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                note,
                Style::default().fg(pal().text_muted),
            ))),
            Rect::new(inner_x, r.modal.y + 2, inner_w, 1),
        );
    }

    if r.worktree_toggle_btn.height > 0 && r.worktree_toggle_btn.width > 2 {
        let wt_hover = hover_target == Some(12);
        let toggle_label = if !is_git_repo {
            " [w] 模式: ○ 共享同目录 (当前非 Git 仓库，Worktree 不可用)"
        } else if use_worktree {
            " [w] 模式: 🌿 独立 Git Worktree (物理隔离 · 点击或按 w 切回共享)"
        } else {
            " [w] 模式: ○ 共享同目录 (点击或按 w 开启 Git Worktree 隔离)"
        };
        let (clipped_toggle, _) =
            truncate_display_width(toggle_label, r.worktree_toggle_btn.width as usize);
        let toggle_bg = if !is_git_repo {
            pal().bg_header
        } else if wt_hover {
            pal().accent_cyan
        } else if use_worktree {
            pal().bg_selected
        } else {
            pal().bg_panel
        };
        let toggle_fg = if !is_git_repo {
            pal().text_muted
        } else if wt_hover {
            pal().bg_panel
        } else if use_worktree {
            pal().status_working
        } else {
            pal().accent_cyan
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                clipped_toggle,
                Style::default()
                    .fg(toggle_fg)
                    .bg(toggle_bg)
                    .add_modifier(if use_worktree || wt_hover {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            )))
            .style(Style::default().bg(toggle_bg)),
            r.worktree_toggle_btn,
        );
    }

    if r.handoff_toggle_btn.height > 0 && r.handoff_toggle_btn.width > 2 {
        let ho_hover = hover_target == Some(13);
        let ho_label = if carry_context {
            " [c] 接力: ✦ 携带上下文"
        } else {
            " [c] 接力: ○ 空白新会话"
        };
        let (ho_fit, _) = truncate_display_width(ho_label, r.handoff_toggle_btn.width as usize);
        let ho_bg = if ho_hover {
            pal().accent_cyan
        } else if carry_context {
            pal().bg_selected
        } else {
            pal().bg_panel
        };
        let ho_fg = if ho_hover {
            pal().bg_panel
        } else if carry_context {
            pal().accent_cyan
        } else {
            pal().text_muted
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                ho_fit,
                Style::default()
                    .fg(ho_fg)
                    .bg(ho_bg)
                    .add_modifier(if carry_context || ho_hover {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            )))
            .style(Style::default().bg(ho_bg)),
            r.handoff_toggle_btn,
        );
    }

    if r.split_toggle_btn.height > 0 && r.split_toggle_btn.width > 2 {
        let sp_hover = hover_target == Some(14);
        let sp_label = if open_in_split {
            " [s] 打开: ◫ 右侧分屏"
        } else {
            " [s] 打开: ○ 切换视图"
        };
        let (sp_fit, _) = truncate_display_width(sp_label, r.split_toggle_btn.width as usize);
        let sp_bg = if sp_hover {
            pal().accent_violet
        } else if open_in_split {
            pal().bg_selected
        } else {
            pal().bg_panel
        };
        let sp_fg = if sp_hover {
            pal().bg_panel
        } else if open_in_split {
            pal().accent_violet
        } else {
            pal().text_muted
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                sp_fit,
                Style::default()
                    .fg(sp_fg)
                    .bg(sp_bg)
                    .add_modifier(if open_in_split || sp_hover {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            )))
            .style(Style::default().bg(sp_bg)),
            r.split_toggle_btn,
        );
    }

    let cur_harness = src.map(|s| s.meta.harness.as_str()).unwrap_or("");
    let mut lines: Vec<Line> = Vec::new();
    for (i, h) in harnesses.iter().enumerate().take(r.list.height as usize) {
        let is_sel = i == selected;
        let bg = if is_sel { pal().bg_selected } else { pal().bg_header };
        let tag = short_harness_tag(h);
        let same_note = if h == cur_harness { "  (当前同源)" } else { "" };
        lines.push(Line::from(vec![
            Span::styled(
                if is_sel { " ▶ " } else { "   " },
                Style::default().fg(pal().accent_cyan).bg(bg),
            ),
            Span::styled(
                format!("{}. ", i + 1),
                Style::default().fg(pal().text_muted).bg(bg),
            ),
            Span::styled(
                format!("[{tag}] "),
                Style::default()
                    .fg(pal().accent_violet)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                h.as_str(),
                Style::default()
                    .fg(pal().text_main)
                    .bg(bg)
                    .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
            ),
            Span::styled(same_note, Style::default().fg(pal().text_muted).bg(bg)),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), r.list);

    let fork_hover = hover_target == Some(10);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ↵ 分叉启动 ] ",
            Style::default()
                .fg(pal().bg_panel)
                .bg(if fork_hover {
                    pal().accent_cyan
                } else {
                    pal().status_working
                })
                .add_modifier(Modifier::BOLD),
        ))),
        r.fork_btn,
    );

    if is_git_repo && r.prune_wt_btn.width > 0 && r.prune_wt_btn.height > 0 {
        let prune_hover = hover_target == Some(15);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [p] 清理孤立WT ",
                Style::default()
                    .fg(if prune_hover {
                        pal().bg_panel
                    } else {
                        pal().status_blocked
                    })
                    .bg(if prune_hover {
                        pal().status_blocked
                    } else {
                        pal().bg_selected
                    }),
            ))),
            r.prune_wt_btn,
        );
    }

    let cancel_hover = hover_target == Some(11);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [ ✕ 取消 ] ",
            Style::default()
                .fg(pal().text_main)
                .bg(if cancel_hover {
                    pal().accent_pink
                } else {
                    pal().bg_selected
                }),
        ))),
        r.cancel_btn,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_prompt_queue_modal(
    frame: &mut Frame,
    session_title: &str,
    input: &str,
    items: &[QueuedPrompt],
    paused: bool,
    pause_reason: Option<&str>,
    selected: usize,
    scroll: usize,
    editing_id: Option<u64>,
    hover_target: Option<u8>,
) {
    let r = prompt_queue_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(pal().bg_modal()))
        .title(Span::styled(
            format!(" ⏳ 自动排队队列 · {session_title} ({}) · Ctrl+E 编辑 · Alt+↑/↓ 调序 · Esc 关闭 ", items.len()),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, r.modal);

    if r.input.height > 0 && r.input.width > 2 {
        let iw = r.input.width as usize;
        let is_editing = editing_id.is_some();
        let (clipped, _) = truncate_display_width(input, iw.saturating_sub(14));
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    if is_editing { " ✎ 编辑中: " } else { " 入队指令: " },
                    Style::default()
                        .fg(if is_editing { pal().status_blocked } else { pal().text_muted })
                        .add_modifier(if is_editing { Modifier::BOLD } else { Modifier::empty() }),
                ),
                Span::styled(
                    clipped,
                    Style::default()
                        .fg(pal().text_main)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    "▏",
                    Style::default().fg(if is_editing { pal().status_blocked } else { pal().accent_cyan }),
                ),
            ]))
            .style(Style::default().bg(pal().bg_surface)),
            r.input,
        );
    }

    if r.status_bar.height > 0 && r.status_bar.width > 2 {
        let status_line = if paused {
            let reason = pause_reason.unwrap_or("已暂停");
            Line::from(vec![
                Span::styled(
                    " ⏸ 已暂停 ",
                    Style::default()
                        .fg(pal().bg_panel)
                        .bg(pal().status_blocked)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("  {reason}  (点击「恢复」继续自动派发)"),
                    Style::default().fg(pal().status_blocked),
                ),
            ])
        } else {
            Line::from(vec![
                Span::styled(
                    " ● 自动派发 ",
                    Style::default()
                        .fg(pal().bg_panel)
                        .bg(pal().status_working)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    "  目标会话空闲满 1.2s 后按序发送；遇到待确认/异常退出自动暂停",
                    Style::default().fg(pal().text_muted),
                ),
            ])
        };
        frame.render_widget(Paragraph::new(status_line), r.status_bar);
    }

    let list_h = r.list.height as usize;
    let lw = r.list.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    if items.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (队列为空；在上方输入指令并按 Enter 即可排队执行)",
            Style::default().fg(pal().text_muted),
        )));
    } else {
        let sel = selected.min(items.len().saturating_sub(1));
        for (idx, q) in items.iter().enumerate().skip(scroll).take(list_h) {
            let is_sel = idx == sel;
            let bg = if is_sel { pal().bg_selected } else { pal().bg_header };
            let is_editing_row = editing_id == Some(q.id);
            let marker = if is_editing_row {
                " ✎"
            } else if is_sel {
                " ▶"
            } else {
                "  "
            };
            let prefix = format!("{marker} {}. ", idx + 1);
            let pw = unicode_width::UnicodeWidthStr::width(prefix.as_str());
            let (body, _) = truncate_display_width(&q.text, lw.saturating_sub(pw + 2));
            lines.push(Line::from(vec![
                Span::styled(
                    prefix,
                    Style::default()
                        .fg(if is_sel { pal().accent_cyan } else { pal().text_muted })
                        .bg(bg),
                ),
                Span::styled(
                    body,
                    Style::default()
                        .fg(pal().text_main)
                        .bg(bg)
                        .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
                ),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(lines), r.list);

    let draw_btn = |frame: &mut Frame, rect: Rect, text: &str, hover: bool, fg: Color, bg: Color| {
        if rect.width >= 8 && rect.height > 0 {
            let (fit, _) = truncate_display_width(text, rect.width as usize);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    fit,
                    Style::default()
                        .fg(if hover { pal().bg_panel } else { fg })
                        .bg(if hover { pal().accent_cyan } else { bg })
                        .add_modifier(Modifier::BOLD),
                ))),
                rect,
            );
        }
    };
    draw_btn(
        frame,
        r.enqueue_btn,
        if editing_id.is_some() { "[ ✓ 保存 ]" } else { "[ ↵ 入队 ]" },
        hover_target == Some(10),
        pal().bg_panel,
        if editing_id.is_some() { pal().status_blocked } else { pal().status_working },
    );
    draw_btn(
        frame,
        r.send_now_btn,
        "[ ▶ 立即发 ]",
        hover_target == Some(11),
        pal().text_main,
        pal().bg_selected,
    );
    draw_btn(
        frame,
        r.pause_btn,
        if paused { "[ ▶ 恢复 ]" } else { "[ ⏸ 暂停 ]" },
        hover_target == Some(12),
        if paused { pal().status_working } else { pal().status_blocked },
        pal().bg_selected,
    );
    draw_btn(
        frame,
        r.edit_btn,
        if editing_id.is_some() { "[ ✕ 取消 ]" } else { "[ ✎ 编辑 ]" },
        hover_target == Some(15),
        if editing_id.is_some() { pal().status_blocked } else { pal().accent_cyan },
        pal().bg_selected,
    );
    draw_btn(
        frame,
        r.delete_btn,
        "[ ⌫ 删除 ]",
        hover_target == Some(13),
        pal().accent_pink,
        pal().bg_selected,
    );
    draw_btn(
        frame,
        r.close_btn,
        "[ ✕ 关闭 ]",
        hover_target == Some(14),
        pal().text_main,
        pal().bg_selected,
    );
}

fn draw_code_blocks_modal(
    frame: &mut Frame,
    blocks: &[ExtractedCodeBlock],
    selected: usize,
    scroll: usize,
    preview_scroll: usize,
    hover_target: Option<u8>,
) {
    let r = code_blocks_modal_rects(frame.area());
    frame.render_widget(Clear, r.modal);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(pal().accent_cyan))
        .style(Style::default().bg(pal().bg_modal()))
        .title(Span::styled(
            format!(
                " </> 终端代码块提取 ({}) · Enter 复制 · T 终端 · I 注入 · S 存模板 · Esc 关闭 ",
                blocks.len()
            ),
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(block, r.modal);

    let list_h = r.list.height as usize;
    let lw = r.list.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    if blocks.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (未检测到 Markdown 代码块或 $ 命令；按 Alt+F 可全文搜索回滚)",
            Style::default().fg(pal().text_muted),
        )));
    } else {
        for (idx, b) in blocks.iter().enumerate().skip(scroll).take(list_h) {
            let is_sel = idx == selected;
            let bg = if is_sel { pal().bg_selected } else { pal().bg_header };
            let first_line = b.body.lines().next().unwrap_or("").trim();
            let header = format!("#{} [{}·{}行] ", idx + 1, b.lang, b.line_count);
            let avail = lw.saturating_sub(header.len() + 4);
            let (snippet, _) = truncate_display_width(first_line, avail);
            lines.push(Line::from(vec![
                Span::styled(
                    if is_sel { " ▶ " } else { "   " },
                    Style::default().fg(pal().accent_cyan).bg(bg),
                ),
                Span::styled(
                    header,
                    Style::default()
                        .fg(pal().accent_violet)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    snippet,
                    Style::default()
                        .fg(if is_sel { pal().text_main } else { pal().text_muted })
                        .bg(bg),
                ),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(lines), r.list);

    let preview_lines: Vec<Line> = if let Some(b) = blocks.get(selected) {
        let block_anchor = extract_first_anchor_from_block(&b.body, None);
        let header_txt = if let Some(ref a) = block_anchor {
            format!(
                " [{}] · {} 行 · ⌖ {} (A 注入 / G Diff) ",
                b.lang, b.line_count, a.label
            )
        } else {
            format!(" [{}] · {} 行 · PgUp/PgDn 滚动预览 ", b.lang, b.line_count)
        };
        let mut out = vec![Line::from(Span::styled(
            header_txt,
            Style::default()
                .fg(pal().accent_cyan)
                .add_modifier(Modifier::BOLD),
        ))];
        for l in b.body.lines() {
            out.push(Line::from(Span::styled(
                format!(" {l}"),
                Style::default().fg(pal().text_main),
            )));
        }
        out
    } else {
        vec![Line::from(Span::styled(
            "  选中左侧代码块后在此预览完整内容。",
            Style::default().fg(pal().text_muted),
        ))]
    };
    frame.render_widget(
        Paragraph::new(preview_lines)
            .scroll((preview_scroll.min(u16::MAX as usize) as u16, 0))
            .style(Style::default().bg(pal().bg_surface)),
        r.preview,
    );

    let has_sel = blocks.get(selected).is_some();
    if r.copy_btn.width > 0 && r.copy_btn.height > 0 {
        let copy_hover = hover_target == Some(10);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [⎘ 复制] ",
                Style::default()
                    .fg(if has_sel { pal().bg_panel } else { pal().text_muted })
                    .bg(if !has_sel {
                        pal().bg_panel
                    } else if copy_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_working
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.copy_btn,
        );
    }

    if r.shell_btn.width > 0 && r.shell_btn.height > 0 {
        let shell_hover = hover_target == Some(11);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [>_ 终端] ",
                Style::default()
                    .fg(if has_sel { pal().bg_panel } else { pal().text_muted })
                    .bg(if !has_sel {
                        pal().bg_panel
                    } else if shell_hover {
                        pal().accent_cyan
                    } else {
                        pal().accent_violet
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.shell_btn,
        );
    }

    if r.inject_btn.width > 0 && r.inject_btn.height > 0 {
        let inj_hover = hover_target == Some(13);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [↵ 注入] ",
                Style::default()
                    .fg(if has_sel { pal().bg_panel } else { pal().text_muted })
                    .bg(if !has_sel {
                        pal().bg_panel
                    } else if inj_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_blocked
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.inject_btn,
        );
    }

    if r.save_btn.width > 0 && r.save_btn.height > 0 {
        let save_hover = hover_target == Some(14);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [★ 存模板] ",
                Style::default()
                    .fg(if has_sel { pal().text_main } else { pal().text_muted })
                    .bg(if !has_sel {
                        pal().bg_panel
                    } else if save_hover {
                        pal().accent_violet
                    } else {
                        pal().bg_selected
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.save_btn,
        );
    }

    let has_block_anchor = blocks
        .get(selected)
        .and_then(|b| extract_first_anchor_from_block(&b.body, None))
        .is_some();
    if r.anchor_btn.width > 0 && r.anchor_btn.height > 0 {
        let anc_hover = hover_target == Some(15);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [@ 锚点] ",
                Style::default()
                    .fg(if has_block_anchor { pal().bg_panel } else { pal().text_muted })
                    .bg(if !has_block_anchor {
                        pal().bg_panel
                    } else if anc_hover {
                        pal().accent_cyan
                    } else {
                        pal().status_blocked
                    })
                    .add_modifier(Modifier::BOLD),
            ))),
            r.anchor_btn,
        );
    }

    if r.close_btn.width > 0 && r.close_btn.height > 0 {
        let close_hover = hover_target == Some(12);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [✕ 关闭] ",
                Style::default()
                    .fg(pal().text_main)
                    .bg(if close_hover {
                        pal().accent_pink
                    } else {
                        pal().bg_selected
                    }),
            ))),
            r.close_btn,
        );
    }
}

/// Format an `OSC 9;4` progress state into a compact sidebar micro-progress indicator.
pub fn format_osc_progress_badge(prog: OscProgress, compact: bool) -> Option<String> {
    const BARS: [&str; 4] = ["▱▱▱", "▰▱▱", "▰▰▱", "▰▰▰"];
    match prog {
        OscProgress::Hidden => None,
        OscProgress::Normal(pct) => {
            let p = pct.min(100);
            if compact {
                Some(format!(" {p}%"))
            } else {
                let idx = ((usize::from(p) * 3) + 50) / 100;
                Some(format!(" {}{p}%", BARS[idx.min(3)]))
            }
        }
        OscProgress::Error(pct) => {
            let p = pct.min(100);
            if compact {
                Some(format!(" !{p}%"))
            } else {
                let idx = ((usize::from(p) * 3) + 50) / 100;
                Some(format!(" !{}{p}%", BARS[idx.min(3)]))
            }
        }
        OscProgress::Indeterminate => Some(if compact {
            " ◐·".to_string()
        } else {
            " ◐···".to_string()
        }),
        OscProgress::Paused(pct) => Some(format!(" ⏸{}%", pct.min(100))),
    }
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
        other => match other.char_indices().nth(3) {
            Some((byte_idx, _)) => &other[..byte_idx],
            None => other,
        },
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

        let files = vec![
            "docs/ui_guide.md".to_string(),
            "src/ui.rs".to_string(),
            "src/main.rs".to_string(),
        ];
        let ranked = filter_project_files(&files, "ui");
        assert_eq!(ranked.first().copied(), Some("src/ui.rs"));
        assert_eq!(ranked.len(), 2);

        let snips = crate::config::builtin_snippets();
        let hit = filter_snippets(&snips, "审查");
        assert!(!hit.is_empty());
        assert!(hit[0].title.contains("审查"));
    }

    #[test]
    fn subshell_modal_rects_fits_inside_main_pane() {
        let pane = Rect::new(28, 0, 100, 40);
        let sr = subshell_modal_rects(pane);
        assert!(sr.modal.x >= pane.x && sr.modal.x + sr.modal.width <= pane.x + pane.width);
        assert!(sr.modal.y >= pane.y && sr.modal.y + sr.modal.height <= pane.y + pane.height);
        assert!(sr.inner.width >= 20 && sr.inner.height >= 5);
        assert!(sr.copy_btn.height == 1 && sr.inject_btn.height == 1 && sr.hide_btn.height == 1 && sr.close_btn.height == 1);
        assert!(sr.copy_btn.x >= sr.modal.x && sr.copy_btn.x + sr.copy_btn.width < sr.inject_btn.x);
        assert!(sr.inject_btn.x + sr.inject_btn.width < sr.hide_btn.x);
        assert!(sr.hide_btn.x + sr.hide_btn.width < sr.close_btn.x);
        assert!(sr.close_btn.x + sr.close_btn.width <= sr.modal.x + sr.modal.width);

        // Narrow pane gracefully hides lower-priority buttons without overlapping
        let narrow = subshell_modal_rects(Rect::new(0, 0, 42, 14));
        assert!(narrow.close_btn.height == 1 && narrow.hide_btn.height == 1);
        assert!(narrow.hide_btn.x + narrow.hide_btn.width < narrow.close_btn.x);
        assert_eq!(narrow.copy_btn.height, 0);
    }

    #[test]
    fn subshell_modal_rects_sweep_zero_overlap_and_bg_badge_width() {
        assert_eq!(unicode_width::UnicodeWidthStr::width(" >_● 后台 "), 10);
        assert_eq!(unicode_width::UnicodeWidthStr::width(" >_ Shell "), 10);
        for w in [12u16, 24, 40, 48, 60, 80, 120, 200] {
            for h in [6u16, 12, 24, 48] {
                let pane = Rect::new(20, 2, w, h);
                let sr = subshell_modal_rects(pane);
                let btns = [sr.copy_btn, sr.inject_btn, sr.hide_btn, sr.close_btn];
                let mut prev_right: Option<u16> = None;
                for b in btns {
                    if b.height == 0 || b.width == 0 {
                        continue;
                    }
                    assert!(b.x >= sr.modal.x && b.x + b.width <= sr.modal.x + sr.modal.width);
                    if let Some(pr) = prev_right {
                        assert!(
                            pr < b.x,
                            "overlap at pane {w}x{h}: prev_right={pr} >= next.x={}",
                            b.x
                        );
                    }
                    prev_right = Some(b.x + b.width);
                }
            }
        }
    }

    #[test]
    fn scrollback_jump_pill_rect_bounds_and_label_width() {
        assert_eq!(scrollback_jump_pill_rect(Rect::new(0, 0, 80, 24), 0), Rect::default());
        assert_eq!(scrollback_jump_pill_rect(Rect::new(0, 0, 14, 10), 12), Rect::default());
        assert_eq!(scrollback_jump_pill_rect(Rect::new(0, 0, 80, 1), 12), Rect::default());

        for (w, h) in [(20u16, 4u16), (48, 12), (100, 36), (200, 50)] {
            for offset in [1usize, 42, 1999] {
                let area = Rect::new(28, 3, w, h);
                let pill = scrollback_jump_pill_rect(area, offset);
                assert_eq!(pill.height, 1);
                assert!(pill.x >= area.x);
                assert!(pill.x + pill.width <= area.x + area.width);
                assert_eq!(pill.y, area.y + area.height - 1);
                let lbl_w = unicode_width::UnicodeWidthStr::width(
                    scrollback_jump_label(offset).as_str(),
                ) as u16;
                assert_eq!(pill.width, lbl_w.min(area.width));
            }
        }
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
        let sr0 = settings_modal_rects_for_tab(frame, 0);
        assert_eq!(sr0.fields.len(), SettingsModal::field_count());
        for &fi in SettingsModal::tab_fields(0) {
            assert!(sr0.fields[fi].height == 1 && sr0.fields[fi].y < sr0.save_btn.y);
        }
        let sr1 = settings_modal_rects_for_tab(frame, 1);
        for &fi in SettingsModal::tab_fields(1) {
            assert!(sr1.fields[fi].height == 1 && sr1.fields[fi].y < sr1.save_btn.y);
        }
        assert!(sr1.preview_bar.height == 1 && sr1.preview_bar.y < sr1.save_btn.y);
        assert!(sr1.banner_browse_btn.width == 14 && sr1.banner_browse_btn.x + sr1.banner_browse_btn.width <= sr1.modal.x + sr1.modal.width);
        assert!(sr1.wallpaper_browse_btn.width == 14 && sr1.wallpaper_browse_btn.x + sr1.wallpaper_browse_btn.width <= sr1.modal.x + sr1.modal.width);
        let sr2 = settings_modal_rects_for_tab(frame, 2);
        for &fi in SettingsModal::tab_fields(2) {
            assert!(sr2.fields[fi].height == 1 && sr2.fields[fi].y < sr2.save_btn.y);
        }
        assert!(sr0.cancel_btn.x + sr0.cancel_btn.width <= sr0.modal.x + sr0.modal.width);

        let small = Rect::new(0, 0, 80, 24);
        let sm1 = settings_modal_rects_for_tab(small, 1);
        for &fi in SettingsModal::tab_fields(1) {
            assert!(sm1.fields[fi].height == 1 && sm1.fields[fi].y < sm1.save_btn.y);
        }
        assert!(sm1.banner_browse_btn.width == 14 && sm1.wallpaper_browse_btn.width == 14);

        let entries = filter_palette_entries(&[], None, "theme");
        assert!(entries.iter().any(|e| e.action == PaletteAction::CycleTheme));
        assert!(entries.iter().any(|e| e.action == PaletteAction::CreateDiyTheme));
        let wp_entries = filter_palette_entries(&[], None, "wallpaper");
        assert!(wp_entries.iter().any(|e| e.action == PaletteAction::CycleWallpaperPreset));
        assert!(wp_entries.iter().any(|e| e.action == PaletteAction::PickWallpaperFile));
        assert!(wp_entries.iter().any(|e| e.action == PaletteAction::CycleWallpaperOpacity));
        let reload_entries = filter_palette_entries(&[], None, "reload");
        assert!(reload_entries.iter().any(|e| e.action == PaletteAction::ReloadConfig));
        let upd_entries = filter_palette_entries(&[], None, "update");
        assert!(upd_entries.iter().any(|e| e.action == PaletteAction::SelfUpdate));

        for (w, h) in [(0u16, 0u16), (40, 16), (80, 24), (120, 40)] {
            let mr = media_modal_rects(Rect::new(0, 0, w, h));
            for r in [
                mr.modal,
                mr.list,
                mr.preview,
                mr.shot_btn,
                mr.wallpaper_btn,
                mr.banner_btn,
                mr.refresh_btn,
                mr.close_btn,
            ] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "media rect overflow at {w}x{h}: {r:?}");
            }
        }

        // Verify DIY custom theme overrides base palette fields cleanly
        let mut custom = BTreeMap::new();
        custom.insert(
            "my-neon".to_string(),
            CustomThemeConfig {
                name: Some("My Neon".to_string()),
                base: Some("matrix".to_string()),
                accent_pink: Some("#123456".to_string()),
                ..CustomThemeConfig::default()
            },
        );
        let p = resolve_theme_palette("my-neon", &custom);
        assert_eq!(p.accent_pink, Color::Rgb(0x12, 0x34, 0x56));
        assert_eq!(p.bg_panel, ThemePalette::matrix().bg_panel);
        assert_eq!(resolve_theme_display_name("my-neon", &custom), "my-neon (My Neon)");
    }

    #[test]
    fn draft_geometry_and_soft_wrap_stay_bounded_with_slash_popup() {
        for (w, h) in [(0, 0), (1, 1), (20, 6), (40, 12), (60, 18), (80, 24), (120, 40)] {
            let pane = Rect::new(0, 0, w, h);
            for slash in [None, Some(0), Some(3), Some(20)] {
                let g = compute_draft_geometry(pane, 4, true, slash);
                assert!(g.card.x + g.card.width <= w);
                assert!(g.card.y + g.card.height <= h);
                if let Some(pop) = g.slash_popup {
                    assert!(pop.x + pop.width <= w && pop.y + pop.height <= h);
                    assert!(pop.height >= 3);
                }
            }
        }
        let (wrapped, vr, vc) = wrap_draft_lines("你好世界Rust", 4, 6);
        assert!(wrapped.len() >= 2);
        assert_eq!(vr, 1);
        assert_eq!(vc, 2);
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
            if areas.header_diff_btn.width > 0 && areas.header_urgent_btn.width > 0 {
                assert!(
                    areas.header_diff_btn.x + areas.header_diff_btn.width
                        <= areas.header_urgent_btn.x
                );
            }
            let gd = git_diff_modal_rects(frame);
            assert!(gd.modal.x + gd.modal.width <= w && gd.modal.y + gd.modal.height <= h);
            let (af, _, _, _, _) = attach_folder_modal_rects(frame);
            assert!(af.x + af.width <= w && af.y + af.height <= h);
            let (fp, _, _, _, _, _) = file_picker_modal_rects(frame);
            assert!(fp.x + fp.width <= w && fp.y + fp.height <= h);
            let sp = snippet_modal_rects(frame).modal;
            assert!(sp.x + sp.width <= w && sp.y + sp.height <= h);
            let sr = settings_modal_rects(frame);
            let sm = sr.modal;
            assert!(sm.x + sm.width <= w && sm.y + sm.height <= h);
            assert!(sr.banner_browse_btn.x + sr.banner_browse_btn.width <= w);
            assert!(sr.wallpaper_browse_btn.x + sr.wallpaper_browse_btn.width <= w);
            let (im, _, _, _, _, _) = import_modal_rects(frame);
            assert!(im.x + im.width <= w && im.y + im.height <= h);
            let (pm, _, _) = palette_modal_rects(frame);
            assert!(pm.x + pm.width <= w && pm.y + pm.height <= h);
            let sb = scrollback_modal_rects(frame).modal;
            assert!(sb.x + sb.width <= w && sb.y + sb.height <= h);
            let sub = subshell_modal_rects(areas.main_pane).modal;
            assert!(sub.x + sub.width <= w && sub.y + sub.height <= h);
            let (cd, _, _) = confirm_delete_rects(frame);
            assert!(cd.x + cd.width <= w && cd.y + cd.height <= h);
            let (rn, _, _) = rename_modal_rects(frame);
            assert!(rn.x + rn.width <= w && rn.y + rn.height <= h);
            let (hp, _, _) = help_modal_rects(frame);
            assert!(hp.x + hp.width <= w && hp.y + hp.height <= h);
            let sw = swarm_modal_rects(frame);
            assert!(sw.modal.x + sw.modal.width <= w && sw.modal.y + sw.modal.height <= h);
            let md = media_modal_rects(frame);
            assert!(md.modal.x + md.modal.width <= w && md.modal.y + md.modal.height <= h);
            let br = broadcast_modal_rects(frame);
            assert!(br.modal.x + br.modal.width <= w && br.modal.y + br.modal.height <= h);
            assert!(br.list.x + br.list.width <= w && br.list.y + br.list.height <= h);
            assert!(
                br.send_btn.x + br.send_btn.width <= w
                    && br.close_btn.x + br.close_btn.width <= w
            );
            let dc = dormant_card_rect(areas.pty_area);
            assert!(dc.x + dc.width <= w && dc.y + dc.height <= h);
            let wb = dormant_wake_btn_rect(areas.pty_area);
            assert!(wb.x + wb.width <= w && wb.y + wb.height <= h);
        }

        let swarm_p = filter_palette_entries(&[], None, "swarm");
        assert!(swarm_p.iter().any(|e| e.action == PaletteAction::OpenSwarm));
        let broadcast_p = filter_palette_entries(&[], None, "broadcast");
        assert!(broadcast_p
            .iter()
            .any(|e| e.action == PaletteAction::OpenBroadcast));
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

    #[test]
    fn redteam_file_picker_snippets_and_broadcast_cjk_stress() {
        let frames = [(0u16, 0u16), (1, 1), (10, 4), (30, 8), (80, 24), (240, 60)];
        for (w, h) in frames {
            let f = Rect::new(0, 0, w, h);
            let (af, _, _, _, _) = attach_folder_modal_rects(f);
            assert!(af.x + af.width <= w && af.y + af.height <= h);
            let (fp, _, _, _, _, _) = file_picker_modal_rects(f);
            assert!(fp.x + fp.width <= w && fp.y + fp.height <= h);
            let sp = snippet_modal_rects(f).modal;
            assert!(sp.x + sp.width <= w && sp.y + sp.height <= h);
            let gd = git_diff_modal_rects(f);
            assert!(gd.modal.x + gd.modal.width <= w && gd.modal.y + gd.modal.height <= h);
            for r in [
                gd.log_toggle_btn,
                gd.stage_btn,
                gd.commit_btn,
                gd.inject_btn,
                gd.refresh_btn,
                gd.copy_btn,
                gd.close_btn,
                gd.commit_input_bar,
                gd.commit_confirm_btn,
                gd.commit_cancel_btn,
            ] {
                assert!(r.x + r.width <= w && r.y + r.height <= h);
            }
            let br = broadcast_modal_rects(f);
            assert!(br.modal.x + br.modal.width <= w && br.modal.y + br.modal.height <= h);
            assert!(br.input.x + br.input.width <= w && br.input.y + br.input.height <= h);
            assert!(br.list.x + br.list.width <= w && br.list.y + br.list.height <= h);
            let fk = fork_modal_rects(f);
            assert!(fk.modal.x + fk.modal.width <= w && fk.modal.y + fk.modal.height <= h);
            assert!(fk.list.x + fk.list.width <= w && fk.list.y + fk.list.height <= h);
            let cb = code_blocks_modal_rects(f);
            assert!(cb.modal.x + cb.modal.width <= w && cb.modal.y + cb.modal.height <= h);
            assert!(cb.list.x + cb.list.width <= w && cb.list.y + cb.list.height <= h);
            assert!(cb.preview.x + cb.preview.width <= w && cb.preview.y + cb.preview.height <= h);
        }
        let fork_p = filter_palette_entries(&[], None, "fork");
        assert!(fork_p.iter().any(|e| e.action == PaletteAction::ForkActive));
        let cb_p = filter_palette_entries(&[], None, "code");
        assert!(cb_p.iter().any(|e| e.action == PaletteAction::OpenCodeBlocks));

        let files: Vec<String> = (0..1500)
            .map(|i| format!("src/模块_{i}/文件_🚀_{i}.rs"))
            .collect();
        let hits = filter_project_files(&files, "🚀_999");
        assert!(!hits.is_empty());
        assert_eq!(hits[0], "src/模块_999/文件_🚀_999.rs");
        assert_eq!(filter_project_files(&files, "").len(), 1500);

        let snippets: Vec<PromptSnippet> = (0..200)
            .map(|i| PromptSnippet {
                title: format!("模板#{i} 性能审计🔥"),
                body: format!("请审计模块 {i} 的内存与延迟"),
            })
            .collect();
        let s_hits = filter_snippets(&snippets, "性能审计🔥");
        assert_eq!(s_hits.len(), 200);
        let exact = filter_snippets(&snippets, "#199");
        assert_eq!(exact.len(), 1);
    }

    #[test]
    fn short_harness_tag_handles_cjk_emoji_and_short_names() {
        assert_eq!(short_harness_tag("pi"), "pi");
        assert_eq!(short_harness_tag("codex"), "cdx");
        assert_eq!(short_harness_tag("custom-agent"), "cus");
        assert_eq!(short_harness_tag("🚀ai"), "🚀ai");
        assert_eq!(short_harness_tag("a中"), "a中");
        assert_eq!(short_harness_tag("自研引擎🚀"), "自研引");
        assert_eq!(short_harness_tag(""), "");
    }

    #[test]
    fn legacy_modal_rects_stay_within_zero_and_tiny_frames() {
        for (w, h) in [(0u16, 0u16), (1, 1), (6, 3), (20, 6), (120, 40)] {
            let f = Rect::new(0, 0, w, h);
            let sr = scrollback_modal_rects(f);
            for r in [sr.modal, sr.input, sr.list, sr.inject_btn, sr.copy_btn] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "scrollback overflow at {w}x{h}: {r:?}");
            }
            if sr.inject_btn.width > 0 && sr.copy_btn.width > 0 {
                assert!(
                    sr.inject_btn.x + sr.inject_btn.width <= sr.copy_btn.x,
                    "scrollback inject/copy overlap at {w}x{h}"
                );
            }
            let (pm, pi, pl) = palette_modal_rects(f);
            for r in [pm, pi, pl] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "palette overflow at {w}x{h}: {r:?}");
            }
            let (rm, rs, rc) = rename_modal_rects(f);
            for r in [rm, rs, rc] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "rename overflow at {w}x{h}: {r:?}");
            }
            let (hm, hl, hc) = help_modal_rects(f);
            for r in [hm, hl, hc] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "help overflow at {w}x{h}: {r:?}");
            }
            let cl = changelog_modal_rects(f);
            for r in [cl.modal, cl.search, cl.list, cl.detail, cl.copy_btn, cl.close_btn] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "changelog overflow at {w}x{h}: {r:?}");
            }
        }
    }

    #[test]
    fn redteam_git_diff_commit_bar_and_log_mode_rects_zero_to_wide() {
        for (w, h) in [(0u16, 0u16), (1, 1), (6, 3), (20, 6), (40, 12), (80, 24), (120, 40)] {
            let f = Rect::new(0, 0, w, h);
            let g = git_diff_modal_rects(f);
            for r in [
                g.modal,
                g.list,
                g.diff,
                g.log_toggle_btn,
                g.stage_btn,
                g.commit_btn,
                g.discard_btn,
                g.inject_btn,
                g.refresh_btn,
                g.copy_btn,
                g.close_btn,
                g.commit_input_bar,
                g.commit_confirm_btn,
                g.commit_cancel_btn,
            ] {
                assert!(
                    r.x + r.width <= w && r.y + r.height <= h,
                    "git_diff overflow at {w}x{h}: {r:?}"
                );
            }
            if g.commit_input_bar.width > 0 && g.commit_confirm_btn.width > 0 {
                assert!(g.commit_input_bar.x + g.commit_input_bar.width <= g.commit_confirm_btn.x);
            }
            if g.commit_confirm_btn.width > 0 && g.commit_cancel_btn.width > 0 {
                assert!(g.commit_confirm_btn.x + g.commit_confirm_btn.width <= g.commit_cancel_btn.x);
            }
            let fk = fork_modal_rects(f);
            for r in [
                fk.modal,
                fk.worktree_toggle_btn,
                fk.handoff_toggle_btn,
                fk.split_toggle_btn,
                fk.list,
                fk.fork_btn,
                fk.prune_wt_btn,
                fk.cancel_btn,
            ] {
                assert!(
                    r.x + r.width <= w && r.y + r.height <= h,
                    "fork_modal overflow at {w}x{h}: {r:?}"
                );
            }
            if fk.fork_btn.width > 0 && fk.prune_wt_btn.width > 0 {
                assert!(fk.fork_btn.x + fk.fork_btn.width <= fk.prune_wt_btn.x);
            }
            if fk.prune_wt_btn.width > 0 && fk.cancel_btn.width > 0 {
                assert!(fk.prune_wt_btn.x + fk.prune_wt_btn.width <= fk.cancel_btn.x);
            }
            let pq = prompt_queue_modal_rects(f);
            for r in [
                pq.modal,
                pq.input,
                pq.status_bar,
                pq.list,
                pq.enqueue_btn,
                pq.send_now_btn,
                pq.pause_btn,
                pq.edit_btn,
                pq.delete_btn,
                pq.close_btn,
            ] {
                assert!(
                    r.x + r.width <= w && r.y + r.height <= h,
                    "prompt_queue overflow at {w}x{h}: {r:?}"
                );
            }
            if let Some((left, div_x, right)) = compute_split_areas(f, 50) {
                assert_eq!(left.x + left.width, div_x);
                assert_eq!(div_x + 1, right.x);
                assert_eq!(right.x + right.width, f.x + f.width);
            } else {
                assert!(w < 60 || h < 4);
            }
        }
        assert!(filter_palette_entries(&[], None, "split")
            .iter()
            .any(|e| e.action == PaletteAction::ToggleSplitView));
        assert!(filter_palette_entries(&[], None, "queue")
            .iter()
            .any(|e| e.action == PaletteAction::OpenPromptQueue));
        assert!(filter_palette_entries(&[], None, "handoff")
            .iter()
            .any(|e| e.action == PaletteAction::HandoffActive));
        assert!(filter_palette_entries(&[], None, "notify")
            .iter()
            .any(|e| e.action == PaletteAction::ToggleNotifications));
        assert!(filter_palette_entries(&[], None, "changelog")
            .iter()
            .any(|e| e.action == PaletteAction::OpenChangelog));
        let wrapped = wrap_text_display_width("中文ABC测试12345", 6);
        assert!(wrapped.len() >= 3);
        for line in wrapped {
            assert!(unicode_width::UnicodeWidthStr::width(line.as_str()) <= 6);
        }
    }

    #[test]
    fn ui_v2_theme_semantics_and_zero_modal_bounds_overflow() {
        assert!(ThemePalette::solarized().is_light());
        assert!(!ThemePalette::vivid().is_light());
        assert_eq!(ThemePalette::solarized().fg_on_accent(), Color::Rgb(255, 255, 255));
        assert_eq!(ThemePalette::vivid().fg_on_accent(), ThemePalette::vivid().bg_panel);
        for (w, h) in [(0u16, 0u16), (1, 1), (40, 12), (80, 24), (120, 40)] {
            let f = Rect::new(0, 0, w, h);
            for tab in 0..3 {
                let sr = settings_modal_rects_for_tab(f, tab);
                for r in [
                    sr.modal,
                    sr.preview_bar,
                    sr.banner_browse_btn,
                    sr.wallpaper_browse_btn,
                    sr.save_btn,
                    sr.cancel_btn,
                ] {
                    assert!(r.x + r.width <= w && r.y + r.height <= h, "settings tab {tab} overflow at {w}x{h}: {r:?}");
                }
                for r in sr.tabs.into_iter().chain(sr.fields) {
                    assert!(r.x + r.width <= w && r.y + r.height <= h, "settings tab {tab} child overflow at {w}x{h}: {r:?}");
                }
            }
        }
    }

    #[test]
    fn redteam_ui_v2_queue_changelog_split_and_help_rects_zero_to_wide() {
        for (w, h) in [(0u16, 0u16), (1, 1), (6, 3), (20, 5), (40, 12), (60, 10), (80, 24), (120, 40)] {
            let f = Rect::new(0, 0, w, h);

            let pq = prompt_queue_modal_rects(f);
            for r in [
                pq.modal,
                pq.input,
                pq.status_bar,
                pq.list,
                pq.enqueue_btn,
                pq.send_now_btn,
                pq.pause_btn,
                pq.edit_btn,
                pq.delete_btn,
                pq.close_btn,
            ] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "queue overflow at {w}x{h}: {r:?}");
            }
            if pq.status_bar.height > 0 && pq.enqueue_btn.height > 0 {
                assert!(pq.status_bar.y < pq.enqueue_btn.y, "queue status overlaps footer at {w}x{h}");
            }

            let cl = changelog_modal_rects(f);
            for r in [cl.modal, cl.search, cl.list, cl.detail, cl.copy_btn, cl.close_btn] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "changelog overflow at {w}x{h}: {r:?}");
            }

            let (hm, hlog, hclose) = help_modal_rects(f);
            for r in [hm, hlog, hclose] {
                assert!(r.x + r.width <= w && r.y + r.height <= h, "help overflow at {w}x{h}: {r:?}");
            }

            for ratio in [0u8, 25, 50, 75, 100] {
                if let Some((left, div_x, right)) = compute_split_areas(f, ratio) {
                    assert!(left.x + left.width <= div_x);
                    assert!(div_x < right.x);
                    assert!(right.x + right.width <= w && right.y + right.height <= h);
                }
            }
        }
    }

    #[test]
    fn settings_per_field_modified_and_reset_buttons_fit_without_overlap() {
        let mut sm = SettingsModal::from_config(&QcinConfig::default());
        for i in 0..11 {
            assert!(!sm.is_field_modified(i), "default field {i} should not be modified");
        }
        assert!(!sm.tab_has_modifications(0));
        assert!(!sm.tab_has_modifications(1));
        assert!(!sm.tab_has_modifications(2));

        sm.workspace_dir = "/tmp/custom-ws".to_string();
        sm.default_harness = "codex".to_string();
        sm.naming_mode = NamingMode::Custom;
        sm.custom_base_url = "https://example.com/v1".to_string();
        sm.custom_model = "gpt-test".to_string();
        sm.custom_api_key_env = "MY_KEY".to_string();
        sm.theme = "cyberpunk".to_string();
        sm.banner_image = "preset:qcin".to_string();
        sm.wallpaper_image = "preset:aurora".to_string();
        sm.wallpaper_opacity = 85;
        sm.desktop_notifications = false;

        for i in 0..11 {
            assert!(sm.is_field_modified(i), "field {i} should be flagged modified");
        }
        assert!(sm.tab_has_modifications(0));
        assert!(sm.tab_has_modifications(1));
        assert!(sm.tab_has_modifications(2));

        for (w, h) in [(40u16, 12u16), (80, 24), (100, 32), (120, 40)] {
            let f = Rect::new(0, 0, w, h);
            for tab in 0..3 {
                sm.tab = tab;
                let sr = settings_modal_rects_for_modal(f, &sm);
                for &fi in SettingsModal::tab_fields(tab) {
                    let rb = sr.reset_btns[fi];
                    assert!(
                        rb.x + rb.width <= w && rb.y + rb.height <= h,
                        "reset btn overflow tab {tab} field {fi} at {w}x{h}: {rb:?}"
                    );
                    if w >= 80 {
                        assert_eq!(rb.width, 10, "expected reset btn on modified field {fi} at {w}x{h}");
                    }
                }
                if sr.banner_browse_btn.width > 0 && sr.reset_btns[7].width > 0 {
                    assert!(
                        sr.banner_browse_btn.x + sr.banner_browse_btn.width < sr.reset_btns[7].x,
                        "banner browse overlaps reset btn at {w}x{h}"
                    );
                }
                if sr.wallpaper_browse_btn.width > 0 && sr.reset_btns[8].width > 0 {
                    assert!(
                        sr.wallpaper_browse_btn.x + sr.wallpaper_browse_btn.width
                            < sr.reset_btns[8].x,
                        "wallpaper browse overlaps reset btn at {w}x{h}"
                    );
                }
            }
        }

        for i in 0..11 {
            let _ = sm.reset_field_to_default(i);
            assert!(!sm.is_field_modified(i), "field {i} should clear after reset");
        }
    }

    #[test]
    fn redteam_settings_modal_all_modified_reset_and_browse_no_overlap() {
        let modified = [true; 11];
        for &(w, h) in &[
            (0u16, 0u16),
            (1, 1),
            (10, 5),
            (30, 10),
            (45, 14),
            (60, 18),
            (80, 24),
            (160, 50),
            (240, 80),
        ] {
            let frame = Rect::new(0, 0, w, h);
            for tab in 0..3 {
                let s = settings_modal_rects_ex(frame, tab, modified);
                let inside_frame = |r: Rect| {
                    r.x.saturating_add(r.width) <= w && r.y.saturating_add(r.height) <= h
                };
                assert!(inside_frame(s.modal), "modal overflow at {w}x{h} tab {tab}");
                for r in s
                    .tabs
                    .into_iter()
                    .chain(s.fields)
                    .chain(s.reset_btns)
                    .chain([
                        s.preview_bar,
                        s.banner_browse_btn,
                        s.wallpaper_browse_btn,
                        s.save_btn,
                        s.cancel_btn,
                    ])
                {
                    assert!(inside_frame(r), "settings rect overflow at {w}x{h} tab {tab}: {r:?}");
                }
                // Browse buttons must never overlap per-field reset buttons on tab 1
                if s.banner_browse_btn.width > 0 && s.reset_btns[7].width > 0 {
                    assert!(
                        s.banner_browse_btn.x + s.banner_browse_btn.width <= s.reset_btns[7].x,
                        "banner browse overlaps reset at {w}x{h}"
                    );
                }
                if s.wallpaper_browse_btn.width > 0 && s.reset_btns[8].width > 0 {
                    assert!(
                        s.wallpaper_browse_btn.x + s.wallpaper_browse_btn.width <= s.reset_btns[8].x,
                        "wallpaper browse overlaps reset at {w}x{h}"
                    );
                }
            }
        }
    }

    #[test]
    fn snippet_modal_rects_zero_overlap_and_bounds() {
        for (w, h) in [
            (0u16, 0u16),
            (1, 1),
            (10, 4),
            (30, 10),
            (55, 16),
            (80, 24),
            (160, 50),
            (240, 80),
        ] {
            let f = Rect::new(0, 0, w, h);
            let r = snippet_modal_rects(f);
            let inside = |x: Rect| x.x.saturating_add(x.width) <= w && x.y.saturating_add(x.height) <= h;
            let btns = [
                r.inject_btn,
                r.queue_btn,
                r.broadcast_btn,
                r.copy_btn,
                r.close_btn,
            ];
            let top_row = [r.input, r.new_btn, r.delete_btn];
            for rect in [r.modal, r.list, r.preview]
                .into_iter()
                .chain(top_row)
                .chain(btns)
            {
                assert!(inside(rect), "snippet rect overflow at {w}x{h}: {rect:?}");
            }
            for i in 0..top_row.len() {
                for j in (i + 1)..top_row.len() {
                    let a = top_row[i];
                    let b = top_row[j];
                    if a.width > 0 && a.height > 0 && b.width > 0 && b.height > 0 && a.y == b.y {
                        assert!(
                            a.x + a.width <= b.x || b.x + b.width <= a.x,
                            "snippet top bar {i} and {j} overlap at {w}x{h}: {a:?} vs {b:?}"
                        );
                    }
                }
            }
            for i in 0..btns.len() {
                for j in (i + 1)..btns.len() {
                    let a = btns[i];
                    let b = btns[j];
                    if a.width > 0 && a.height > 0 && b.width > 0 && b.height > 0 && a.y == b.y {
                        assert!(
                            a.x + a.width <= b.x || b.x + b.width <= a.x,
                            "snippet buttons {i} and {j} overlap at {w}x{h}: {a:?} vs {b:?}"
                        );
                    }
                }
            }
            if w >= 80 && h >= 24 {
                for b in btns {
                    assert!(b.width >= 10 && b.height == 1, "expected full button at {w}x{h}: {b:?}");
                }
            }
        }
    }

    #[test]
    fn redteam_all_legacy_modals_zero_overlap_and_bounds() {
        let assert_row_no_overlap = |name: &str, w: u16, h: u16, rects: &[Rect]| {
            for r in rects {
                assert!(
                    r.x.saturating_add(r.width) <= w && r.y.saturating_add(r.height) <= h,
                    "{name} rect overflow at {w}x{h}: {r:?}"
                );
            }
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    let a = rects[i];
                    let b = rects[j];
                    if a.width > 0 && a.height > 0 && b.width > 0 && b.height > 0 && a.y == b.y {
                        assert!(
                            a.x + a.width <= b.x || b.x + b.width <= a.x,
                            "{name} overlap at {w}x{h}: {a:?} vs {b:?}"
                        );
                    }
                }
            }
        };

        for (w, h) in [
            (0u16, 0u16),
            (1, 1),
            (10, 4),
            (30, 8),
            (45, 12),
            (60, 18),
            (80, 24),
            (240, 80),
        ] {
            let f = Rect::new(0, 0, w, h);
            let (im, ii, itabs, il, ib, ic) = import_modal_rects(f);
            assert_row_no_overlap("import_modal", w, h, &[im]);
            assert_row_no_overlap("import_input", w, h, &[ii]);
            assert_row_no_overlap("import_tabs", w, h, &itabs);
            assert_row_no_overlap("import_list", w, h, &[il]);
            assert_row_no_overlap("import_btns", w, h, &[ib, ic]);

            let sm = swarm_modal_rects(f);
            assert_row_no_overlap("swarm_modal", w, h, &[sm.modal]);
            assert_row_no_overlap("swarm_pills", w, h, &sm.pills);
            assert_row_no_overlap("swarm_list", w, h, &[sm.list]);
            assert_row_no_overlap(
                "swarm_btns",
                w,
                h,
                &[
                    sm.takeover_btn,
                    sm.split_btn,
                    sm.handoff_btn,
                    sm.refresh_btn,
                    sm.close_btn,
                ],
            );

            let (am, ai, al, aa, ac) = attach_folder_modal_rects(f);
            assert_row_no_overlap("attach_modal", w, h, &[am]);
            assert_row_no_overlap("attach_input", w, h, &[ai]);
            assert_row_no_overlap("attach_list", w, h, &[al]);
            assert_row_no_overlap("attach_btns", w, h, &[aa, ac]);

            let (fm, fi, fl, finj, fcp, fcl) = file_picker_modal_rects(f);
            assert_row_no_overlap("file_picker_modal", w, h, &[fm]);
            assert_row_no_overlap("file_picker_input", w, h, &[fi]);
            assert_row_no_overlap("file_picker_list", w, h, &[fl]);
            assert_row_no_overlap("file_picker_btns", w, h, &[finj, fcp, fcl]);

            let cb = code_blocks_modal_rects(f);
            assert_row_no_overlap("code_blocks_modal", w, h, &[cb.modal]);
            assert_row_no_overlap("code_blocks_body", w, h, &[cb.list, cb.preview]);
            assert_row_no_overlap(
                "code_blocks_btns",
                w,
                h,
                &[cb.copy_btn, cb.shell_btn, cb.inject_btn, cb.save_btn, cb.anchor_btn, cb.close_btn],
            );
        }
    }

    #[test]
    fn split_ascii_ci_highlights_handles_cjk_emoji_and_multi_match() {
        let segs = split_ascii_ci_highlights("🔥 Error: 编译 error 失败 ERR", "ERROR");
        assert_eq!(
            segs,
            vec![
                ("🔥 ", false),
                ("Error", true),
                (": 编译 ", false),
                ("error", true),
                (" 失败 ERR", false),
            ]
        );
        assert_eq!(split_ascii_ci_highlights("中文测试", "   "), vec![("中文测试", false)]);
        assert_eq!(split_ascii_ci_highlights("中文测试", "不存在"), vec![("中文测试", false)]);
        assert_eq!(split_ascii_ci_highlights("修复中文Bug", "中文"), vec![("修复", false), ("中文", true), ("Bug", false)]);
    }

    #[test]
    fn redteam_all_remaining_modals_zero_overlap_and_bounds() {
        let frames = [
            (0u16, 0u16),
            (1, 1),
            (5, 3),
            (12, 6),
            (24, 10),
            (40, 14),
            (60, 20),
            (80, 24),
            (100, 30),
            (160, 48),
        ];
        for (w, h) in frames {
            let f = Rect::new(0, 0, w, h);

            let check_row = |name: &str, modal: Rect, rects: &[Rect]| {
                assert!(
                    modal.x.saturating_add(modal.width) <= w
                        && modal.y.saturating_add(modal.height) <= h,
                    "{name} modal out of frame ({w}x{h}): {modal:?}"
                );
                let mx2 = modal.x.saturating_add(modal.width);
                let my2 = modal.y.saturating_add(modal.height);
                for (i, r) in rects.iter().enumerate() {
                    if r.width == 0 || r.height == 0 {
                        continue;
                    }
                    assert!(
                        r.x >= modal.x
                            && r.y >= modal.y
                            && r.x.saturating_add(r.width) <= mx2
                            && r.y.saturating_add(r.height) <= my2,
                        "{name}[{i}] out of modal ({w}x{h}): {r:?} vs {modal:?}"
                    );
                    for (j, o) in rects.iter().enumerate().skip(i + 1) {
                        if o.width == 0 || o.height == 0 {
                            continue;
                        }
                        let x_ov = r.x < o.x.saturating_add(o.width)
                            && o.x < r.x.saturating_add(r.width);
                        let y_ov = r.y < o.y.saturating_add(o.height)
                            && o.y < r.y.saturating_add(r.height);
                        assert!(
                            !(x_ov && y_ov),
                            "{name} overlap [{i}]={r:?} vs [{j}]={o:?} at ({w}x{h})"
                        );
                    }
                }
            };

            let gd = git_diff_modal_rects(f);
            let sub = subshell_modal_rects(f);
            check_row(
                "subshell_btns",
                sub.modal,
                &[sub.copy_btn, sub.inject_btn, sub.hide_btn, sub.close_btn],
            );
            check_row(
                "git_diff_hunk_bar",
                gd.modal,
                &[
                    gd.diff_header,
                    gd.discard_hunk_btn,
                    gd.stage_hunk_btn,
                    gd.review_hunk_btn,
                    gd.prev_hunk_btn,
                    gd.next_hunk_btn,
                    gd.diff,
                ],
            );
            check_row(
                "git_diff_btns",
                gd.modal,
                &[
                    gd.log_toggle_btn,
                    gd.stage_btn,
                    gd.commit_btn,
                    gd.draft_pr_btn,
                    gd.discard_btn,
                    gd.inject_btn,
                    gd.refresh_btn,
                    gd.copy_btn,
                    gd.close_btn,
                ],
            );
            check_row(
                "git_diff_commit_bar",
                gd.modal,
                &[gd.commit_input_bar, gd.commit_confirm_btn, gd.commit_cancel_btn],
            );

            let bc = broadcast_modal_rects(f);
            check_row(
                "broadcast_top",
                bc.modal,
                &[bc.pills[0], bc.pills[1], bc.pills[2], bc.queue_toggle, bc.submit_toggle],
            );
            check_row(
                "broadcast_btns",
                bc.modal,
                &[bc.send_btn, bc.fill_output_btn, bc.close_btn],
            );

            let md = media_modal_rects(f);
            check_row(
                "media_btns",
                md.modal,
                &[md.shot_btn, md.wallpaper_btn, md.banner_btn, md.refresh_btn, md.close_btn],
            );

            let cl = changelog_modal_rects(f);
            check_row("changelog_btns", cl.modal, &[cl.copy_btn, cl.close_btn]);

            let sb = scrollback_modal_rects(f);
            check_row("scrollback_top", sb.modal, &[sb.input, sb.anchor_filter_btn]);
            check_row(
                "scrollback_btns",
                sb.modal,
                &[sb.diff_btn, sb.anchor_inject_btn, sb.inject_btn, sb.copy_btn],
            );

            let fk = fork_modal_rects(f);
            check_row("fork_toggles", fk.modal, &[fk.handoff_toggle_btn, fk.split_toggle_btn]);
            check_row("fork_btns", fk.modal, &[fk.fork_btn, fk.prune_wt_btn, fk.cancel_btn]);

            let pq = prompt_queue_modal_rects(f);
            check_row(
                "prompt_queue_btns",
                pq.modal,
                &[
                    pq.enqueue_btn,
                    pq.send_now_btn,
                    pq.pause_btn,
                    pq.edit_btn,
                    pq.delete_btn,
                    pq.close_btn,
                ],
            );

            let (hm, hlog, hclose) = help_modal_rects(f);
            check_row("help_btns", hm, &[hlog, hclose]);

            let (rm, rsave, rcancel) = rename_modal_rects(f);
            check_row("rename_btns", rm, &[rsave, rcancel]);

            let sb = scrollback_modal_rects(f);
            check_row("scrollback_btns", sb.modal, &[sb.inject_btn, sb.copy_btn]);
        }
    }

    #[test]
    fn redteam_zero_alloc_ascii_ci_search_highlight_and_fuzzy_2000_lines() {
        use crate::session::{ScrollbackLine, find_ascii_ci, search_scrollback_lines};

        let mut lines = Vec::with_capacity(2000);
        for i in 0..2000usize {
            let text = if i % 4 == 0 {
                format!("🔥 [{i:04}] Warning: 编译超时 Warning -> 重试")
            } else {
                format!("✅ [{i:04}] 正常输出 ok status=200 🚀")
            };
            lines.push(ScrollbackLine {
                line_no: i + 1,
                scrollback_offset: 2000 - i,
                text,
                osc8_uris: Vec::new(),
            });
        }

        let hits = search_scrollback_lines(&lines, "WARNING");
        assert_eq!(hits.len(), 500);
        assert_eq!(hits[0].line_no, 1997);
        assert_eq!(hits[499].line_no, 1);

        // Every hit must reconstruct losslessly via split_ascii_ci_highlights with >= 2 highlighted segments
        for hit in &hits {
            let segs = split_ascii_ci_highlights(&hit.text, "warning");
            let rebuilt: String = segs.iter().map(|(s, _)| *s).collect();
            assert_eq!(rebuilt, hit.text);
            let match_count = segs.iter().filter(|(_, m)| *m).count();
            assert_eq!(match_count, 2);
        }

        // Edge cases: overlapping pattern, needle longer than haystack, empty needle, CJK + ASCII mix
        assert_eq!(find_ascii_ci("aaaaa", "aaa"), Some(0));
        assert_eq!(
            split_ascii_ci_highlights("aaaaa", "aa"),
            vec![("aa", true), ("aa", true), ("a", false)]
        );
        assert_eq!(find_ascii_ci("ab", "abcd"), None);
        assert_eq!(find_ascii_ci("中文AbC🚀", "abc"), Some("中文".len()));
        assert_eq!(fuzzy_score("Scrollback Search (回溯搜索)", "scrl"), Some(50));
        assert_eq!(fuzzy_score("Scrollback Search (回溯搜索)", "SCROLL"), Some(100));
        assert_eq!(fuzzy_score("Scrollback Search (回溯搜索)", "SEARCH"), Some(80));
        assert_eq!(fuzzy_score("Scrollback Search (回溯搜索)", "zzz"), None);
    }

    #[test]
    fn file_picker_toggle_and_batch_format_preserves_order_and_quotes_spaces() {
        let mut picked = Vec::new();
        assert!(toggle_picked_file(&mut picked, "src/session.rs"));
        assert!(toggle_picked_file(&mut picked, "docs/设计 规范.md"));
        assert!(toggle_picked_file(&mut picked, "src/ui.rs"));
        assert_eq!(
            picked,
            vec!["src/session.rs", "docs/设计 规范.md", "src/ui.rs"]
        );
        // Toggle existing removes it while preserving order of others
        assert!(!toggle_picked_file(&mut picked, "src/session.rs"));
        assert_eq!(picked, vec!["docs/设计 规范.md", "src/ui.rs"]);

        assert_eq!(
            format_file_refs_for_inject(&picked),
            "@\"docs/设计 规范.md\" @src/ui.rs "
        );
        assert_eq!(format_file_refs_for_inject(&[]), "");
        assert_eq!(
            format_file_refs_for_inject(&["Cargo.toml".to_string()]),
            "@Cargo.toml "
        );
    }

    #[test]
    fn palette_mru_boosts_recent_commands_deduplicates_and_skips_session_indices() {
        let mut mru = Vec::new();
        record_palette_mru(&mut mru, PaletteAction::OpenGitDiff);
        record_palette_mru(&mut mru, PaletteAction::CycleTheme);
        record_palette_mru(&mut mru, PaletteAction::JumpSession(0));
        record_palette_mru(&mut mru, PaletteAction::Quit);
        record_palette_mru(&mut mru, PaletteAction::OpenGitDiff); // re-promote to front
        assert_eq!(mru, vec![PaletteAction::OpenGitDiff, PaletteAction::CycleTheme]);

        // Cap at 8
        for act in [
            PaletteAction::NewDraft,
            PaletteAction::AttachFolder,
            PaletteAction::ImportConversation,
            PaletteAction::OpenSwarm,
            PaletteAction::OpenFilePicker,
            PaletteAction::OpenSnippets,
            PaletteAction::OpenBroadcast,
            PaletteAction::OpenCodeBlocks,
        ] {
            record_palette_mru(&mut mru, act);
        }
        assert_eq!(mru.len(), 8);
        assert_eq!(mru[0], PaletteAction::OpenCodeBlocks);

        // Empty query promotes MRU to top with "最近" badge without duplicating entries
        let short_mru = vec![PaletteAction::OpenGitDiff, PaletteAction::CycleTheme];
        let entries = filter_palette_entries_with_mru(&[], None, "", &short_mru);
        assert_eq!(entries[0].action, PaletteAction::OpenGitDiff);
        assert_eq!(entries[0].category, "最近");
        assert_eq!(entries[1].action, PaletteAction::CycleTheme);
        assert_eq!(entries[1].category, "最近");
        assert_eq!(
            entries
                .iter()
                .filter(|e| e.action == PaletteAction::OpenGitDiff)
                .count(),
            1
        );

        // Non-empty query keeps MRU badge and still matches cleanly
        let filtered = filter_palette_entries_with_mru(&[], None, "git", &short_mru);
        assert_eq!(filtered[0].action, PaletteAction::OpenGitDiff);
        assert_eq!(filtered[0].category, "最近");
    }

    #[test]
    fn split_header_btn_rects_never_overlap_across_widths() {
        for w in 0u16..=160 {
            let pane = Rect::new(20, 2, w, 24);
            let (relay, close) = split_header_btn_rects(pane);
            assert!(relay.x + relay.width <= pane.x + pane.width);
            assert!(close.x + close.width <= pane.x + pane.width);
            if relay.width > 0 && close.width > 0 {
                assert!(
                    relay.x + relay.width <= close.x,
                    "overlap at width {w}: relay={relay:?} close={close:?}"
                );
            }
            if w < 23 {
                assert_eq!(relay.width, 0, "relay should hide on narrow split header w={w}");
            } else {
                assert_eq!(relay.width, 9);
                assert_eq!(close.width, 5);
            }
        }
    }

    #[test]
    fn resolve_split_relay_pair_routes_opposite_pane_into_focused_pane() {
        assert_eq!(resolve_split_relay_pair(0, 3, false), (3, 0));
        assert_eq!(resolve_split_relay_pair(0, 3, true), (0, 3));
    }

    #[test]
    fn redteam_truncate_display_width_cjk_emoji_and_tiny_bounds() {
        use unicode_width::UnicodeWidthChar;
        let samples = [
            "",
            "a",
            "中文标题测试会话",
            "🚀🔥 Qcin 双栏分屏 Agent 交接",
            "e\u{0301} combining + 👨‍👩‍👧‍👦 family",
        ];
        for s in samples {
            for max_w in 0usize..=16 {
                let (out, reported_w) = truncate_display_width(s, max_w);
                let actual_w: usize = out.chars().map(|c| c.width().unwrap_or(0)).sum();
                assert_eq!(actual_w, reported_w, "width mismatch for {s:?} @ {max_w}");
                assert!(
                    actual_w <= max_w,
                    "overflow for {s:?} @ max_w={max_w}: out={out:?} w={actual_w}"
                );
            }
        }
    }

    #[test]
    fn format_broadcast_input_preview_summarizes_multiline_and_keeps_single_line() {
        assert_eq!(format_broadcast_input_preview("cargo test"), "cargo test");
        let multi = "以下是 Agent「alpha」的最新输出：\n```text\nerror[E0308]\n```\n";
        let preview = format_broadcast_input_preview(multi);
        assert!(preview.starts_with("[多行 · 4行] 以下是 Agent「alpha」的最新输出："));
        assert!(!preview.contains('\n'));
    }

    #[test]
    fn broadcast_fill_output_btn_never_overlaps_across_widths() {
        for w in 20u16..=160 {
            let r = broadcast_modal_rects(Rect::new(0, 0, w, 30));
            if r.send_btn.width > 0 && r.fill_output_btn.width > 0 {
                assert!(r.send_btn.x + r.send_btn.width <= r.fill_output_btn.x);
            }
            if r.fill_output_btn.width > 0 && r.close_btn.width > 0 {
                assert!(r.fill_output_btn.x + r.fill_output_btn.width <= r.close_btn.x);
            }
        }
    }

    #[test]
    fn format_osc_progress_badge_renders_all_states_and_compact_mode() {
        assert!(format_osc_progress_badge(OscProgress::Hidden, false).is_none());
        assert_eq!(
            format_osc_progress_badge(OscProgress::Normal(67), false).as_deref(),
            Some(" ▰▰▱67%")
        );
        assert_eq!(
            format_osc_progress_badge(OscProgress::Normal(67), true).as_deref(),
            Some(" 67%")
        );
        assert_eq!(
            format_osc_progress_badge(OscProgress::Error(40), false).as_deref(),
            Some(" !▰▱▱40%")
        );
        assert_eq!(
            format_osc_progress_badge(OscProgress::Indeterminate, false).as_deref(),
            Some(" ◐···")
        );
        assert_eq!(
            format_osc_progress_badge(OscProgress::Paused(150), false).as_deref(),
            Some(" ⏸100%")
        );
    }

    #[test]
    fn profile_modal_rects_never_overlap_across_widths() {
        for w in 24u16..=180 {
            let r = profile_modal_rects(Rect::new(0, 0, w, 30));
            let btns = [r.restore_btn, r.save_btn, r.update_btn, r.delete_btn, r.close_btn];
            for pair in btns.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if a.width > 0 && b.width > 0 {
                    assert!(
                        a.x + a.width <= b.x,
                        "overlap at width {w}: {a:?} vs {b:?}"
                    );
                }
            }
        }
    }
}
