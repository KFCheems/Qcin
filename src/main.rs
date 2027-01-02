mod changelog;
mod config;
mod gitdiff;
mod harness;
mod input;
mod media;
mod naming;
mod notify;
mod queue;
mod session;
mod swarm;
mod ui;
mod updater;

use config::{
    delete_workspace_profile, filter_workspace_profiles, find_workspace_profile,
    load_workspace_profiles_from, save_workspace_profiles_to, upsert_workspace_profile,
    ProfileLookup, ProfileSessionEntry, UiLayoutState, WorkspaceProfile,
    create_diy_theme_template, cycle_theme_id, file_stamp, format_short_path, next_banner_preset,
    next_wallpaper_opacity, next_wallpaper_preset, normalize_theme_id, prev_banner_preset,
    prev_wallpaper_preset, themes_dir_stamp, CustomThemeConfig, FileStamp, NamingMode,
    PromptSnippet, QcinConfig, WALLPAPER_PRESETS,
};
use gitdiff::{
    build_staged_commit_pr_prompt, commit_staged_changes, git_diff_hunk_offsets, inspect_git_changes, load_commit_diff,
    load_file_diff, load_git_commit_log, next_hunk_scroll, prev_hunk_scroll, stage_all_changes,
    find_diff_scroll_for_line, toggle_stage_file, GitCommitEntry, GitDiffSnapshot,
};
use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
    MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use harness::{
    active_slash_query, detect_harness_kind, filter_slash_commands, inspect_harness_profile,
    HarnessProfile,
};
use input::{
    key_event_to_vt_bytes, supports_kitty_keyboard, DraftHistory, DraftInput, KITTY_KBD_POP,
    KITTY_KBD_PUSH_DISAMBIGUATE,
};
use media::{
    attachments_staging_dir, build_kitty_delete_sequence, capture_desktop_screenshot,
    compose_harness_launch_args_and_prompt, decode_image_to_halfblock, discover_media_candidates,
    extract_pasted_file_paths, load_banner, load_kitty_banner_sequence,
    load_kitty_image_sequence, load_kitty_preset_banner_sequence, load_kitty_wallpaper_sequence,
    load_wallpaper, make_draft_attachment,
    read_system_clipboard, spawn_system_image_picker, supports_kitty_graphics,
    supports_kitty_wallpaper, ClipboardContent, DraftAttachment, HalfBlockGrid, ImagePickerTarget,
    MediaCandidate, RenderedBanner, ThemeAccents, KITTY_BANNER_IMAGE_ID, KITTY_PREVIEW_IMAGE_ID,
    KITTY_WALLPAPER_IMAGE_ID,
};
use naming::{create_instant_workspace, request_llm_title, AsyncTitleResult};
use notify::{format_duration_short, send_desktop_notification, NotificationGate};
use queue::{PromptQueueManager, QueuePollOutcome};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::Terminal;
use session::{
    build_handoff_prompt, collect_project_files, contains_ascii_ci,
    discover_importable_conversations, expand_tilde_path,
    export_session_markdown, extract_code_blocks_from_lines, extract_screen_selection,
    filter_importable_conversations, inspect_conversation_file, list_dir_candidates,
    load_session_preview_messages, load_sessions, now_secs, read_git_branch, save_sessions,
    extract_first_anchor_from_block, extract_first_anchor_from_line, filter_scrollback_lines,
    sort_sessions, spawn_harness_pty, spawn_harness_pty_with_extra, OutputAnchor,
    OutputAnchorKind,
    spawn_shell_pty, DirCandidate, ExtractedCodeBlock, ImportableConversation, PreviewTurn,
    ScrollbackLine, SessionItem, SessionMeta, SessionRuntime, SessionStatus,
};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use swarm::{
    collect_swarm_entries, discover_external_agent_procs, filter_swarm_entries, SwarmEntry,
    SwarmTarget,
};
use ui::{
    attach_folder_modal_rects, broadcast_modal_rects, changelog_modal_rects,
    code_blocks_modal_rects, compute_layout,
    confirm_delete_rects, context_menu_rect, count_urgent_sessions, draw,
    file_picker_modal_rects, filter_palette_entries_with_mru, filter_project_files, filter_snippets,
    fork_modal_rects, format_file_refs_for_inject, git_diff_modal_rects, help_modal_rects,
    import_filter_harness, import_modal_rects, media_modal_rects, palette_modal_rects,
    profile_modal_rects, prompt_queue_modal_rects, record_palette_mru, rename_modal_rects,
    scrollback_jump_pill_rect,
    scrollback_modal_rects,
    settings_modal_rects_for_modal, snippet_modal_rects, subshell_modal_rects, swarm_modal_rects,
    toggle_picked_file, color_to_rgb, resolve_theme_display_name,
    resolve_theme_palette, ActiveView, FocusPane, GitDiscardTarget, LayoutAreas, ModalState,
    PaletteAction, PtySelection, RenderState, SessionFilter, SettingsModal, SubshellRender,
    CONTEXT_MENU_COUNT, IMPORT_FILTER_LABELS,
};

const DEC_SYNC_BEGIN: &[u8] = b"\x1b[?2026h";

/// Wrap `text` in Bracketed Paste (`\x1b[200~` ... `\x1b[201~`), sanitizing any embedded
/// paste-escape sequences so untrusted diff/code content cannot break out of paste mode.
fn wrap_bracketed_paste(text: &str, submit: bool) -> Vec<u8> {
    let extra = 12 + usize::from(submit);
    let mut payload = Vec::with_capacity(text.len() + extra);
    payload.extend_from_slice(b"\x1b[200~");
    if text.contains("\x1b[200~") || text.contains("\x1b[201~") {
        let safe = text.replace("\x1b[200~", "").replace("\x1b[201~", "");
        payload.extend_from_slice(safe.as_bytes());
    } else {
        payload.extend_from_slice(text.as_bytes());
    }
    payload.extend_from_slice(b"\x1b[201~");
    if submit {
        payload.push(b'\r');
    }
    payload
}
const DEC_SYNC_END: &[u8] = b"\x1b[?2026l";

static KITTY_KBD_SUPPORTED: AtomicBool = AtomicBool::new(false);
static KITTY_KBD_ACTIVE: AtomicBool = AtomicBool::new(false);

fn push_kitty_keyboard_if_supported(stdout: &mut impl Write) {
    if KITTY_KBD_SUPPORTED.load(Ordering::Relaxed)
        && !KITTY_KBD_ACTIVE.swap(true, Ordering::SeqCst)
    {
        let _ = stdout.write_all(KITTY_KBD_PUSH_DISAMBIGUATE);
        let _ = stdout.flush();
    }
}

fn pop_kitty_keyboard_if_active(stdout: &mut impl Write) {
    if KITTY_KBD_ACTIVE.swap(false, Ordering::SeqCst) {
        let _ = stdout.write_all(KITTY_KBD_POP);
        let _ = stdout.flush();
    }
}

/// RAII guard wrapping each TUI frame in DEC Mode 2026 Synchronized Output
/// (`\x1b[?2026h` .. `\x1b[?2026l`) to eliminate tearing and cursor flicker
/// during high-frequency Agent streaming. Safely ignored by legacy terminals.
struct SyncFrameGuard;

impl SyncFrameGuard {
    fn begin() -> Self {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(DEC_SYNC_BEGIN);
        Self
    }
}

impl Drop for SyncFrameGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(DEC_SYNC_END);
        let _ = stdout.flush();
    }
}

fn restore_terminal() {
    let _ = disable_raw_mode();
    let mut stdout = io::stdout();
    let _ = stdout.write_all(DEC_SYNC_END);
    let _ = stdout.write_all(b"\x1b]9;4;0;0\x1b\\");
    pop_kitty_keyboard_if_active(&mut stdout);
    let _ = execute!(
        stdout,
        crossterm::cursor::Show,
        DisableFocusChange,
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen
    );
}

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        prev(info);
    }));
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(
            stdout,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste,
            EnableFocusChange
        )?;
        KITTY_KBD_SUPPORTED.store(supports_kitty_keyboard(), Ordering::Relaxed);
        push_kitty_keyboard_if_supported(&mut stdout);
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

/// Tracks frame-level dirty state so Qcin skips redundant redraws when idle
/// while maintaining 60 FPS responsiveness during active PTY streaming.
struct RenderScheduler {
    dirty: bool,
    last_pty_gen: u64,
    last_frame: Rect,
    last_toast_visible: bool,
    last_minute_bucket: u64,
    last_naming_tick: Option<Instant>,
}

impl RenderScheduler {
    fn new(now_secs: u64) -> Self {
        Self {
            dirty: true,
            last_pty_gen: 0,
            last_frame: Rect::default(),
            last_toast_visible: false,
            last_minute_bucket: now_secs / 60,
            last_naming_tick: None,
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn should_draw(
        &mut self,
        frame: Rect,
        active_pty_gen: u64,
        toast_visible: bool,
        now_secs: u64,
        active_naming: bool,
        now: Instant,
    ) -> bool {
        let minute_bucket = now_secs / 60;
        let naming_tick_due = active_naming
            && self
                .last_naming_tick
                .map(|t| now.saturating_duration_since(t) >= Duration::from_millis(100))
                .unwrap_or(true);

        let need = self.dirty
            || frame != self.last_frame
            || active_pty_gen != self.last_pty_gen
            || toast_visible != self.last_toast_visible
            || minute_bucket != self.last_minute_bucket
            || naming_tick_due;

        if need {
            self.dirty = false;
            self.last_frame = frame;
            self.last_pty_gen = active_pty_gen;
            self.last_toast_visible = toast_visible;
            self.last_minute_bucket = minute_bucket;
            self.last_naming_tick = if active_naming { Some(now) } else { None };
        }
        need
    }

    fn poll_timeout(any_working: bool, any_pending_rename: bool, toast_visible: bool) -> Duration {
        if any_working {
            Duration::from_millis(16)
        } else if any_pending_rename {
            Duration::from_millis(50)
        } else if toast_visible {
            Duration::from_millis(100)
        } else {
            Duration::from_millis(120)
        }
    }
}

struct SubshellOverlay {
    title: String,
    dir_display: String,
    runtime: SessionRuntime,
    hover_btn: Option<u8>,
    visible: bool,
}

struct PendingTitleUpdate {
    slug: String,
    original_title: String,
    rx: Receiver<Option<AsyncTitleResult>>,
    started: Instant,
}

type WallpaperCacheKey = (String, Option<FileStamp>, u8, ThemeAccents, u16, u16);
type KittyWallpaperCacheKey = (String, Option<FileStamp>, u8, ThemeAccents, Rect);
type KittyBannerCacheKey = (String, Option<FileStamp>, ThemeAccents, Rect);
type BannerCacheKey = (String, Option<FileStamp>, u16, u16, bool, ThemeAccents);
type PendingImagePicker = (ImagePickerTarget, Receiver<Result<Option<PathBuf>, String>>);

struct App {
    config: QcinConfig,
    config_stamp: Option<FileStamp>,
    custom_themes: BTreeMap<String, CustomThemeConfig>,
    themes_stamp: Option<u64>,
    last_config_poll: Instant,
    sessions: Vec<SessionItem>,
    session_filter: SessionFilter,
    sidebar_filter_hover: Option<u8>,
    sidebar_footer_hover: Option<u8>,
    search_active: bool,
    search_query: String,
    active_view: ActiveView,
    last_active_session: Option<usize>,
    focus: FocusPane,
    sidebar_visible: bool,
    sidebar_width: u16,
    dragging_sidebar: bool,
    sidebar_scroll: usize,
    draft: DraftInput,
    draft_attachments: Vec<DraftAttachment>,
    draft_banner: RenderedBanner,
    draft_banner_key: BannerCacheKey,
    draft_history: DraftHistory,
    draft_hover_btn: Option<u8>,
    harness_profile: HarnessProfile,
    slash_selected: usize,
    slash_scroll: usize,
    slash_dismissed: bool,
    header_shell_hovered: bool,
    header_sleep_hovered: bool,
    header_urgent_hovered: bool,
    header_diff_hovered: bool,
    header_queue_hovered: bool,
    header_profile_hovered: bool,
    active_profile: Option<String>,
    dormant_wake_hovered: bool,
    split_session: Option<String>,
    split_focus_secondary: bool,
    split_ratio_pct: u8,
    dragging_split_divider: bool,
    split_close_hovered: bool,
    split_relay_hovered: bool,
    split_dormant_wake_hovered: bool,
    prompt_queues: PromptQueueManager,
    working_since: HashMap<String, Instant>,
    last_run_secs: HashMap<String, u64>,
    notify_gate: NotificationGate,
    active_git_branch: Option<String>,
    last_git_poll: Instant,
    subshell: Option<SubshellOverlay>,
    scrollback_jump_hovered: u8,
    pty_selection: Option<PtySelection>,
    scrollback_cache: Vec<ScrollbackLine>,
    import_candidates: Vec<ImportableConversation>,
    swarm_entries: Vec<SwarmEntry>,
    media_candidates: Vec<MediaCandidate>,
    git_diff: GitDiffSnapshot,
    git_commits: Vec<GitCommitEntry>,
    git_diff_lines: Vec<String>,
    dir_candidates: Vec<DirCandidate>,
    project_files: Vec<String>,
    project_files_root: PathBuf,
    recent_palette_actions: Vec<PaletteAction>,
    snippets: Vec<PromptSnippet>,
    profiles: Vec<WorkspaceProfile>,
    code_blocks: Vec<ExtractedCodeBlock>,
    dormant_preview: Vec<PreviewTurn>,
    active_kitty_image: Option<(PathBuf, Rect)>,
    active_kitty_banner: Option<KittyBannerCacheKey>,
    active_kitty_wallpaper: Option<KittyWallpaperCacheKey>,
    wallpaper_grid: Option<HalfBlockGrid>,
    wallpaper_key: WallpaperCacheKey,
    media_halfblock: Option<(PathBuf, u16, u16, HalfBlockGrid)>,
    pending_self_update: Option<Receiver<Result<String, String>>>,
    pending_image_picker: Option<PendingImagePicker>,
    draft_harness: String,
    pending_renames: Vec<PendingTitleUpdate>,
    modal: ModalState,
    has_unseen_changelog: bool,
    toast: Option<(String, Instant)>,
    last_areas: LayoutAreas,
    last_frame: Rect,
    should_quit: bool,
}

impl App {
    fn new(harness_override: Option<String>) -> Self {
        let config = QcinConfig::load_or_create();
        let config_stamp = file_stamp(&QcinConfig::config_path());
        let custom_themes = config.merged_custom_themes();
        let themes_stamp = themes_dir_stamp(&QcinConfig::themes_dir());
        let ws = config.resolved_workspace_dir();
        let sessions = load_sessions(&ws, &config.default_harness);
        let draft_history = DraftHistory::load(&QcinConfig::history_path());
        let layout = UiLayoutState::load_from_path(&QcinConfig::layout_path());
        let profiles = load_workspace_profiles_from(&QcinConfig::profiles_path());
        let mut prompt_queues = PromptQueueManager::load_from_path(&QcinConfig::prompt_queues_path());
        let valid_slugs: std::collections::HashSet<String> =
            sessions.iter().map(|s| s.meta.name.clone()).collect();
        if prompt_queues.prune_unknown_sessions(&valid_slugs) {
            let _ = prompt_queues.save_to_path(&QcinConfig::prompt_queues_path());
        }
        let draft_harness = harness_override
            .filter(|h| config.harnesses.contains_key(h))
            .unwrap_or_else(|| config.default_harness.clone());
        let has_unseen_changelog =
            updater::read_last_seen_version(&update_check_cache_path()).as_deref()
                != Some(env!("CARGO_PKG_VERSION"));
        let harness_profile = inspect_harness_profile(
            &draft_harness,
            config.get_harness(&draft_harness),
            &ws,
        );
        Self {
            config,
            config_stamp,
            custom_themes,
            themes_stamp,
            last_config_poll: Instant::now(),
            sessions,
            session_filter: SessionFilter::All,
            sidebar_filter_hover: None,
            sidebar_footer_hover: None,
            search_active: false,
            search_query: String::new(),
            active_view: ActiveView::Draft,
            last_active_session: None,
            focus: FocusPane::Main,
            sidebar_visible: layout.sidebar_visible,
            sidebar_width: layout.sidebar_width,
            dragging_sidebar: false,
            sidebar_scroll: 0,
            draft: DraftInput::default(),
            draft_attachments: Vec::new(),
            draft_banner: RenderedBanner::None,
            draft_banner_key: (String::new(), None, 0, 0, false, ThemeAccents::default()),
            draft_history,
            draft_hover_btn: None,
            harness_profile,
            slash_selected: 0,
            slash_scroll: 0,
            slash_dismissed: false,
            header_shell_hovered: false,
            header_sleep_hovered: false,
            header_urgent_hovered: false,
            header_diff_hovered: false,
            header_queue_hovered: false,
            header_profile_hovered: false,
            active_profile: None,
            dormant_wake_hovered: false,
            split_session: None,
            split_focus_secondary: false,
            split_ratio_pct: layout.split_ratio_pct,
            dragging_split_divider: false,
            split_close_hovered: false,
            split_relay_hovered: false,
            split_dormant_wake_hovered: false,
            prompt_queues,
            working_since: HashMap::new(),
            last_run_secs: HashMap::new(),
            notify_gate: NotificationGate::new(4),
            active_git_branch: None,
            last_git_poll: Instant::now(),
            subshell: None,
            scrollback_jump_hovered: 0,
            pty_selection: None,
            scrollback_cache: Vec::new(),
            import_candidates: Vec::new(),
            swarm_entries: Vec::new(),
            media_candidates: Vec::new(),
            git_diff: GitDiffSnapshot::default(),
            git_commits: Vec::new(),
            git_diff_lines: Vec::new(),
            dir_candidates: Vec::new(),
            project_files: Vec::new(),
            project_files_root: PathBuf::new(),
            recent_palette_actions: Vec::new(),
            snippets: Vec::new(),
            profiles,
            code_blocks: Vec::new(),
            dormant_preview: Vec::new(),
            active_kitty_image: None,
            active_kitty_banner: None,
            active_kitty_wallpaper: None,
            wallpaper_grid: None,
            wallpaper_key: (String::new(), None, 0, ThemeAccents::default(), 0, 0),
            media_halfblock: None,
            pending_self_update: None,
            pending_image_picker: None,
            draft_harness,
            pending_renames: Vec::new(),
            modal: ModalState::None,
            has_unseen_changelog,
            toast: None,
            last_areas: LayoutAreas::default(),
            last_frame: Rect::default(),
            should_quit: false,
        }
    }

    fn attach_external_dir(&mut self, dir: &Path) {
        let abs = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        if !abs.is_dir() {
            self.set_toast(format!("目录不存在: {}", dir.display()));
            return;
        }
        if let Some(existing) = self.sessions.iter().position(|s| s.path == abs) {
            self.select_session(existing);
            self.set_toast(format!("已切换到项目: {}", self.sessions[existing].meta.display_title()));
            return;
        }
        let base_name = abs
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("project")
            .to_string();
        let mut slug = naming::sanitize_slug(&base_name);
        if slug.is_empty() {
            slug = format!("ext-{}", now_secs() % 100_000);
        }
        let mut unique_slug = slug.clone();
        let mut n = 2usize;
        while self.sessions.iter().any(|s| s.meta.name == unique_slug) {
            unique_slug = format!("{slug}-{n}");
            n += 1;
        }
        let now = now_secs();
        let item = SessionItem {
            meta: SessionMeta {
                name: unique_slug.clone(),
                title: base_name.clone(),
                harness: self.draft_harness.clone(),
                created_at: now,
                last_active_at: now,
                pinned: false,
                custom_path: Some(abs.to_string_lossy().to_string()),
                external_session_id: None,
            },
            path: abs,
            runtime: None,
            cached_status: SessionStatus::Dormant,
            has_unread: false,
        };
        self.sessions.push(item);
        sort_sessions(&mut self.sessions);
        let idx = self
            .sessions
            .iter()
            .position(|s| s.meta.name == unique_slug)
            .unwrap_or(0);
        save_sessions(&self.sessions);
        self.select_session(idx);
        self.set_toast(format!("已挂载外部目录: {base_name}"));
    }

    fn open_profiles_modal(&mut self) {
        self.open_profiles_modal_with_query(String::new());
    }

    fn open_profiles_modal_with_query(&mut self, query: String) {
        self.profiles = load_workspace_profiles_from(&QcinConfig::profiles_path());
        self.modal = ModalState::WorkspaceProfiles {
            query,
            selected: 0,
            scroll: 0,
            saving: false,
            draft_name: String::new(),
            hover_target: None,
        };
    }

    fn default_profile_name(&self) -> String {
        if let Some(ref active) = self.active_profile {
            if !active.trim().is_empty() {
                return active.clone();
            }
        }
        if let Some(idx) = self.active_session_index() {
            if let Some(s) = self.sessions.get(idx) {
                let t = s.meta.display_title().trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
        format!("阵型-{}", self.profiles.len() + 1)
    }

    fn capture_current_profile(&self, name: &str) -> WorkspaceProfile {
        let sessions = self
            .sessions
            .iter()
            .map(|s| ProfileSessionEntry {
                name: s.meta.name.clone(),
                title: s.meta.title.clone(),
                harness: s.meta.harness.clone(),
                path: s.path.to_string_lossy().to_string(),
                pinned: s.meta.pinned,
                external: s.meta.custom_path.is_some(),
            })
            .collect();
        let active_session = self
            .active_session_index()
            .and_then(|i| self.sessions.get(i))
            .map(|s| s.meta.name.clone());
        let split_session = self
            .split_session_index()
            .and_then(|i| self.sessions.get(i))
            .map(|s| s.meta.name.clone());
        WorkspaceProfile {
            name: name.trim().to_string(),
            saved_at: now_secs(),
            sessions,
            active_session,
            split_session,
            split_ratio_pct: self.split_ratio_pct,
            sidebar_visible: self.sidebar_visible,
            sidebar_width: self.sidebar_width,
        }
        .sanitized()
    }

    fn save_current_profile(&mut self, name: &str) -> bool {
        if self.sessions.is_empty() {
            self.set_toast("当前没有任何会话可保存为阵型快照");
            return false;
        }
        let profile = self.capture_current_profile(name);
        let saved_name = profile.name.clone();
        let count = profile.sessions.len();
        let Some(replaced) = upsert_workspace_profile(&mut self.profiles, profile) else {
            self.set_toast("阵型名称不能为空");
            return false;
        };
        if let Err(e) = save_workspace_profiles_to(&QcinConfig::profiles_path(), &self.profiles) {
            self.set_toast(format!("保存阵型快照失败: {e}"));
            return false;
        }
        self.active_profile = Some(saved_name.clone());
        self.set_toast(if replaced {
            format!("◈ 已覆盖更新阵型「{saved_name}」（{count} 个会话）")
        } else {
            format!("◈ 已保存工作区阵型「{saved_name}」（{count} 个会话）")
        });
        true
    }

    fn apply_workspace_profile(&mut self, profile: &WorkspaceProfile) {
        let ws = self.config.resolved_workspace_dir();
        let mut slug_map: HashMap<String, String> = HashMap::new();
        let mut mounted = 0usize;
        let mut reused = 0usize;
        let mut skipped = 0usize;

        for entry in &profile.sessions {
            let raw_path = PathBuf::from(&entry.path);
            let canonical = fs::canonicalize(&raw_path).unwrap_or_else(|_| raw_path.clone());
            if let Some(pos) = self.sessions.iter().position(|s| {
                (s.path == canonical || s.path == raw_path) && s.meta.harness == entry.harness
            }) {
                self.sessions[pos].meta.pinned = entry.pinned;
                slug_map.insert(entry.name.clone(), self.sessions[pos].meta.name.clone());
                reused += 1;
                continue;
            }
            if !canonical.is_dir() {
                skipped += 1;
                continue;
            }
            let base_slug = if entry.name.trim().is_empty() {
                let bn = canonical
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("project");
                naming::sanitize_slug(bn)
            } else {
                entry.name.clone()
            };
            let mut unique_slug = base_slug.clone();
            let mut n = 2usize;
            while self.sessions.iter().any(|s| s.meta.name == unique_slug) {
                unique_slug = format!("{base_slug}-{n}");
                n += 1;
            }
            let is_external = entry.external || !canonical.starts_with(&ws);
            let now = now_secs();
            let harness = if self.config.harnesses.contains_key(&entry.harness) {
                entry.harness.clone()
            } else {
                self.config.default_harness.clone()
            };
            let title = if entry.title.trim().is_empty() {
                canonical
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&unique_slug)
                    .to_string()
            } else {
                entry.title.clone()
            };
            self.sessions.push(SessionItem {
                meta: SessionMeta {
                    name: unique_slug.clone(),
                    title,
                    harness,
                    created_at: now,
                    last_active_at: now,
                    pinned: entry.pinned,
                    custom_path: if is_external {
                        Some(canonical.to_string_lossy().to_string())
                    } else {
                        None
                    },
                    external_session_id: None,
                },
                path: canonical,
                runtime: None,
                cached_status: SessionStatus::Dormant,
                has_unread: false,
            });
            slug_map.insert(entry.name.clone(), unique_slug);
            mounted += 1;
        }

        sort_sessions(&mut self.sessions);
        save_sessions(&self.sessions);

        self.sidebar_visible = profile.sidebar_visible;
        self.sidebar_width = profile.sidebar_width.clamp(20, 52);
        self.split_ratio_pct = profile.split_ratio_pct.clamp(25, 75);
        self.persist_layout();

        let resolved_active = profile
            .active_session
            .as_ref()
            .and_then(|n| slug_map.get(n))
            .and_then(|slug| self.sessions.iter().position(|s| &s.meta.name == slug));
        if let Some(idx) = resolved_active {
            self.select_session(idx);
        } else if let Some(first_slug) = profile
            .sessions
            .first()
            .and_then(|e| slug_map.get(&e.name))
        {
            if let Some(idx) = self.sessions.iter().position(|s| &s.meta.name == first_slug) {
                self.select_session(idx);
            }
        }

        let resolved_split = profile
            .split_session
            .as_ref()
            .and_then(|n| slug_map.get(n))
            .and_then(|slug| self.sessions.iter().position(|s| &s.meta.name == slug))
            .filter(|&si| Some(si) != self.active_session_index());
        if let Some(sec_idx) = resolved_split {
            self.open_session_in_split(sec_idx);
            self.split_focus_secondary = false;
        } else {
            self.close_split_view();
        }

        let total = reused + mounted;
        let skip_note = if skipped > 0 {
            format!("（跳过 {skipped} 个已不存在目录）")
        } else {
            String::new()
        };
        let split_note = if resolved_split.is_some() {
            " · 已恢复双栏分屏"
        } else {
            ""
        };
        self.active_profile = Some(profile.name.clone());
        self.set_toast(format!(
            "◈ 已还原阵型「{}」：{total} 个会话就绪{split_note}{skip_note}",
            profile.name
        ));
    }

    fn delete_workspace_profile_by_name(&mut self, name: &str) {
        if delete_workspace_profile(&mut self.profiles, name) {
            if self
                .active_profile
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case(name))
            {
                self.active_profile = None;
            }
            let _ = save_workspace_profiles_to(&QcinConfig::profiles_path(), &self.profiles);
            self.set_toast(format!("已删除阵型快照「{name}」"));
        }
    }

    fn open_import_modal(&mut self) {
        self.import_candidates = discover_importable_conversations();
        self.modal = ModalState::ImportConversation {
            query: String::new(),
            harness_filter: 0,
            selected: 0,
            scroll: 0,
            hover_target: None,
        };
    }

    fn upsert_imported_session(&mut self, conv: ImportableConversation) -> (usize, bool) {
        let dir = if conv.cwd.is_dir() {
            fs::canonicalize(&conv.cwd).unwrap_or_else(|_| conv.cwd.clone())
        } else {
            self.config.resolved_workspace_dir()
        };
        if let Some(existing) = self.sessions.iter().position(|s| {
            s.meta.harness == conv.harness
                && s.meta.external_session_id.as_deref() == Some(conv.session_ref.as_str())
        }) {
            return (existing, true);
        }
        let base_title = if conv.title.trim().is_empty() {
            format!("{} {}", conv.harness, conv.short_id)
        } else {
            conv.title.trim().to_string()
        };
        let mut slug = naming::sanitize_slug(&format!("{}-{}", conv.harness, conv.short_id));
        if slug.is_empty() {
            slug = format!("imp-{}", now_secs() % 100_000);
        }
        let mut unique_slug = slug.clone();
        let mut n = 2usize;
        while self.sessions.iter().any(|s| s.meta.name == unique_slug) {
            unique_slug = format!("{slug}-{n}");
            n += 1;
        }
        let now = now_secs();
        let item = SessionItem {
            meta: SessionMeta {
                name: unique_slug.clone(),
                title: base_title,
                harness: conv.harness,
                created_at: conv.updated_at.min(now),
                last_active_at: now,
                pinned: false,
                custom_path: Some(dir.to_string_lossy().to_string()),
                external_session_id: Some(conv.session_ref),
            },
            path: dir,
            runtime: None,
            cached_status: SessionStatus::Dormant,
            has_unread: false,
        };
        self.sessions.push(item);
        sort_sessions(&mut self.sessions);
        let idx = self
            .sessions
            .iter()
            .position(|s| s.meta.name == unique_slug)
            .unwrap_or(0);
        (idx, false)
    }

    fn import_conversation(&mut self, conv: ImportableConversation) {
        self.modal = ModalState::None;
        let harness = conv.harness.clone();
        let title = conv.title.clone();
        let (idx, existed) = self.upsert_imported_session(conv);
        save_sessions(&self.sessions);
        self.search_active = false;
        self.search_query.clear();
        self.select_session(idx);
        self.focus = FocusPane::Main;
        let running = self
            .sessions
            .get(idx)
            .and_then(|s| s.runtime.as_ref())
            .is_some();
        if running {
            if existed {
                self.set_toast(format!("已切换到已导入对话: {title}"));
            } else {
                self.set_toast(format!("已导入 [{harness}] 对话: {title}"));
            }
        }
    }

    fn import_from_raw_target(
        &mut self,
        raw: &str,
        harness_override: Option<&str>,
        dir_override: Option<&Path>,
    ) {
        let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
        if trimmed.is_empty() {
            self.set_toast("请输入 .jsonl 会话路径或 Session ID");
            return;
        }
        let expanded = config::expand_tilde(trimmed);
        if expanded.is_file() {
            if let Some(mut conv) = inspect_conversation_file(&expanded) {
                if let Some(h) = harness_override {
                    if !h.is_empty() {
                        conv.harness = h.to_string();
                    }
                }
                if let Some(d) = dir_override {
                    if d.is_dir() {
                        conv.cwd = fs::canonicalize(d).unwrap_or_else(|_| d.to_path_buf());
                    }
                }
                self.import_conversation(conv);
                return;
            }
            self.set_toast(format!("无法解析会话文件: {}", expanded.display()));
            return;
        }
        if expanded.is_dir() {
            self.modal = ModalState::None;
            self.attach_external_dir(&expanded);
            return;
        }

        // Check if raw matches a discovered conversation by full/prefix session_ref or short_id
        if self.import_candidates.is_empty() {
            self.import_candidates = discover_importable_conversations();
        }
        let needle = trimmed.to_ascii_lowercase();
        if let Some(found) = self.import_candidates.iter().find(|c| {
            let harness_ok = harness_override
                .map(|h| h.is_empty() || c.harness == h)
                .unwrap_or(true);
            harness_ok
                && (c.session_ref.to_ascii_lowercase() == needle
                    || c.short_id.to_ascii_lowercase() == needle
                    || c.session_ref.to_ascii_lowercase().contains(&needle))
        }) {
            let mut conv = found.clone();
            if let Some(d) = dir_override {
                if d.is_dir() {
                    conv.cwd = fs::canonicalize(d).unwrap_or_else(|_| d.to_path_buf());
                }
            }
            self.import_conversation(conv);
            return;
        }

        // Otherwise import directly as an explicit external session ID
        let harness = harness_override
            .filter(|h| !h.is_empty())
            .map(std::string::ToString::to_string)
            .unwrap_or_else(|| self.draft_harness.clone());
        let cwd = dir_override
            .filter(|d| d.is_dir())
            .map(|d| fs::canonicalize(d).unwrap_or_else(|_| d.to_path_buf()))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| self.config.resolved_workspace_dir());
        let short_id: String = trimmed.chars().take(8).collect();
        let conv = ImportableConversation {
            harness,
            session_ref: trimmed.to_string(),
            short_id: short_id.clone(),
            cwd,
            title: format!("导入会话 {short_id}"),
            updated_at: now_secs(),
        };
        self.import_conversation(conv);
    }

    fn visible_session_indices(&self) -> Vec<usize> {
        let q = self.search_query.trim();
        let has_q = self.search_active && !q.is_empty();
        self.sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                if !self.session_filter.matches(s) {
                    return false;
                }
                if !has_q {
                    return true;
                }
                contains_ascii_ci(s.meta.display_title(), q)
                    || contains_ascii_ci(&s.meta.name, q)
                    || contains_ascii_ci(&s.meta.harness, q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn set_session_filter(&mut self, filter: SessionFilter) {
        self.session_filter = filter;
        self.sidebar_scroll = 0;
        self.set_toast(format!("会话筛选 -> {}", filter.label()));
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

    fn refresh_harness_profile(&mut self) {
        let ws = self.config.resolved_workspace_dir();
        self.harness_profile = inspect_harness_profile(
            &self.draft_harness,
            self.config.get_harness(&self.draft_harness),
            &ws,
        );
        self.slash_selected = 0;
        self.slash_scroll = 0;
    }

    fn reset_slash_nav(&mut self) {
        self.slash_dismissed = false;
        self.slash_selected = 0;
        self.slash_scroll = 0;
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
        self.refresh_harness_profile();
        self.slash_dismissed = false;
        self.set_toast(format!("Harness -> {}", self.draft_harness));
    }

    fn add_draft_attachment(&mut self, path: &Path, from_clipboard: bool) -> bool {
        let Some(att) = make_draft_attachment(path, from_clipboard) else {
            return false;
        };
        let canon = fs::canonicalize(&att.path).unwrap_or_else(|_| att.path.clone());
        if self
            .draft_attachments
            .iter()
            .any(|a| fs::canonicalize(&a.path).unwrap_or_else(|_| a.path.clone()) == canon)
        {
            return false;
        }
        self.draft_attachments.push(att);
        true
    }

    fn theme_accents_for(&self, theme_str: &str) -> ThemeAccents {
        let p = resolve_theme_palette(theme_str, &self.custom_themes);
        ThemeAccents {
            bg: color_to_rgb(p.bg_panel),
            cyan: color_to_rgb(p.accent_cyan),
            violet: color_to_rgb(p.accent_violet),
            pink: color_to_rgb(p.accent_pink),
            working: color_to_rgb(p.status_working),
        }
    }

    fn refresh_draft_banner(&mut self, main_pane: Rect) {
        let (spec, theme_str) = match &self.modal {
            ModalState::Settings(sm) => (sm.banner_image.trim().to_string(), sm.theme.as_str()),
            _ => (self.config.banner_image.trim().to_string(), self.config.theme.as_str()),
        };
        let accents = self.theme_accents_for(theme_str);
        let stamp = if spec.is_empty()
            || spec.eq_ignore_ascii_case("none")
            || spec.to_ascii_lowercase().starts_with("preset:")
        {
            None
        } else {
            file_stamp(&config::expand_tilde(&spec))
        };
        let max_cols = ((main_pane.width as u32 * 84) / 100)
            .clamp(4, 84)
            .min(main_pane.width.max(4) as u32) as u16;
        let max_rows = self.config.banner_height.clamp(4, 12);
        let kitty = supports_kitty_graphics();
        let key = (spec.clone(), stamp, max_cols, max_rows, kitty, accents);
        if self.draft_banner_key != key {
            self.draft_banner = load_banner(&spec, max_cols, max_rows, kitty, accents);
            self.draft_banner_key = key;
            self.active_kitty_banner = None;
        }
    }

    fn set_banner_spec(&mut self, spec: &str) {
        let trimmed = spec.trim().to_string();
        self.config.banner_image = trimmed.clone();
        self.draft_banner_key.0.clear();
        self.draft_banner_key.2 = 0;
        self.refresh_draft_banner(self.last_areas.main_pane);
        let label = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            "已清空（极简模式）".to_string()
        } else {
            trimmed
        };
        match self.config.save() {
            Ok(()) => {
                self.config_stamp = file_stamp(&QcinConfig::config_path());
                self.set_toast(format!("启动图 -> {label}"));
            }
            Err(e) => self.set_toast(format!("启动图已更新，保存失败: {e}")),
        }
    }

    fn invalidate_wallpaper(&mut self) {
        self.wallpaper_key.4 = 0;
        self.wallpaper_key.5 = 0;
    }

    fn active_wallpaper_params(&self) -> (String, Option<FileStamp>, u8, ThemeAccents) {
        let (spec, opacity, theme_str) = match &self.modal {
            ModalState::Settings(sm) => (
                sm.wallpaper_image.trim().to_string(),
                sm.wallpaper_opacity.clamp(15, 100),
                sm.theme.as_str(),
            ),
            _ => (
                self.config.wallpaper_image.trim().to_string(),
                self.config.wallpaper_opacity.clamp(15, 100),
                self.config.theme.as_str(),
            ),
        };
        let accents = self.theme_accents_for(theme_str);
        let stamp = if spec.is_empty()
            || spec.eq_ignore_ascii_case("none")
            || spec.to_ascii_lowercase().starts_with("preset:")
        {
            None
        } else {
            file_stamp(&config::expand_tilde(&spec))
        };
        (spec, stamp, opacity, accents)
    }

    fn refresh_wallpaper(&mut self, area: Rect) {
        let (spec, stamp, opacity, accents) = self.active_wallpaper_params();
        let key = (spec.clone(), stamp, opacity, accents, area.width, area.height);
        if self.wallpaper_key != key {
            self.wallpaper_grid = load_wallpaper(&spec, area.width, area.height, opacity, accents);
            self.wallpaper_key = key;
        }
    }

    fn set_wallpaper_spec(&mut self, spec: &str) {
        let trimmed = spec.trim().to_string();
        self.config.wallpaper_image = trimmed.clone();
        self.invalidate_wallpaper();
        let label = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            "已关闭壁纸".to_string()
        } else {
            trimmed
        };
        match self.config.save() {
            Ok(()) => {
                self.config_stamp = file_stamp(&QcinConfig::config_path());
                self.set_toast(format!("壁纸 -> {label}"));
            }
            Err(e) => self.set_toast(format!("壁纸已更新，保存失败: {e}")),
        }
    }

    fn set_wallpaper_opacity(&mut self, opacity: u8) {
        let clamped = opacity.clamp(15, 100);
        self.config.wallpaper_opacity = clamped;
        self.invalidate_wallpaper();
        match self.config.save() {
            Ok(()) => {
                self.config_stamp = file_stamp(&QcinConfig::config_path());
                self.set_toast(format!("壁纸融合度 -> {clamped}%"));
            }
            Err(e) => self.set_toast(format!("壁纸融合度已更新，保存失败: {e}")),
        }
    }

    fn open_system_image_picker(&mut self, target: ImagePickerTarget) {
        if self.pending_image_picker.is_some() {
            self.set_toast("文件选择器已打开，请先完成选择");
            return;
        }
        let current_spec = match (&self.modal, target) {
            (ModalState::Settings(sm), ImagePickerTarget::Wallpaper) => sm.wallpaper_image.as_str(),
            (ModalState::Settings(sm), ImagePickerTarget::Banner) => sm.banner_image.as_str(),
            (_, ImagePickerTarget::Wallpaper) => self.config.wallpaper_image.as_str(),
            (_, ImagePickerTarget::Banner) => self.config.banner_image.as_str(),
        };
        let trimmed = current_spec.trim();
        let initial_dir = if !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("none")
            && !trimmed.to_ascii_lowercase().starts_with("preset:")
        {
            let p = config::expand_tilde(trimmed);
            if p.is_file() {
                p.parent().map(Path::to_path_buf)
            } else if p.is_dir() {
                Some(p)
            } else {
                None
            }
        } else {
            None
        };
        let rx = spawn_system_image_picker(target, initial_dir);
        self.pending_image_picker = Some((target, rx));
        self.set_toast("正在打开系统文件管理器选图…");
    }

    fn ensure_media_halfblock(&mut self, path: &Path, cols: u16, rows: u16) {
        if cols < 4 || rows < 2 {
            self.media_halfblock = None;
            return;
        }
        let already = self
            .media_halfblock
            .as_ref()
            .map(|(p, c, r, _)| p == path && *c == cols && *r == rows)
            .unwrap_or(false);
        if already {
            return;
        }
        match decode_image_to_halfblock(path, cols, rows) {
            Ok(grid) => {
                self.media_halfblock = Some((path.to_path_buf(), cols, rows, grid));
            }
            Err(_) => {
                self.media_halfblock = None;
            }
        }
    }

    fn trigger_draft_launch(&mut self) {
        if self.draft.is_empty() && self.draft_attachments.is_empty() {
            return;
        }
        let raw_prompt = self.draft.text.trim().to_string();
        let is_standalone_slash = self.draft_attachments.is_empty()
            && raw_prompt.starts_with('/')
            && !raw_prompt.contains(char::is_whitespace);
        let ws_seed = if raw_prompt.is_empty() {
            self.draft_attachments
                .first()
                .map(|a| format!("分析附件 {}", a.name))
                .unwrap_or_else(|| "附件任务".to_string())
        } else {
            raw_prompt.clone()
        };
        let harness = self.draft_harness.clone();
        let Some(hcfg) = self.config.get_harness(&harness).cloned() else {
            self.set_toast(format!("Unknown harness: {harness}"));
            return;
        };

        let ws_dir = self.config.resolved_workspace_dir();
        let instant = match create_instant_workspace(&ws_dir, &ws_seed) {
            Ok(w) => w,
            Err(e) => {
                self.set_toast(format!("创建目录失败: {e}"));
                return;
            }
        };

        let kind = detect_harness_kind(&harness, Some(&hcfg));
        let (extra_args, launch_prompt) = compose_harness_launch_args_and_prompt(
            kind,
            &instant.path,
            &raw_prompt,
            &self.draft_attachments,
        );

        let cols = self.last_areas.pty_area.width.max(60);
        let rows = self.last_areas.pty_area.height.max(18);
        let rt = match spawn_harness_pty_with_extra(
            &instant.path,
            &hcfg,
            cols,
            rows,
            &extra_args,
            Some(&launch_prompt),
            false,
            None,
        ) {
            Ok(rt) => rt,
            Err(e) => {
                self.set_toast(format!("Spawn failed: {e}"));
                return;
            }
        };

        let now = now_secs();
        let slug = instant.slug.clone();
        let original_title = instant.title.clone();
        let item = SessionItem {
            meta: SessionMeta {
                name: slug.clone(),
                title: original_title.clone(),
                harness: harness.clone(),
                created_at: now,
                last_active_at: now,
                pinned: false,
                custom_path: None,
                external_session_id: None,
            },
            path: instant.path,
            runtime: Some(rt),
            cached_status: SessionStatus::Working,
            has_unread: false,
        };
        self.sessions.push(item);
        sort_sessions(&mut self.sessions);
        let new_idx = self
            .sessions
            .iter()
            .position(|s| s.meta.name == slug)
            .unwrap_or(0);
        save_sessions(&self.sessions);

        if !raw_prompt.is_empty() {
            self.draft_history.push(&raw_prompt);
            self.draft_history.save(&QcinConfig::history_path());
        }
        self.draft.clear();
        self.draft_attachments.clear();
        self.reset_slash_nav();
        self.search_active = false;
        self.search_query.clear();
        self.active_view = ActiveView::Session(new_idx);
        self.ensure_visible_in_sidebar(new_idx);
        self.focus = FocusPane::Main;

        // Skip LLM naming for standalone slash commands or attachment-only launches
        if is_standalone_slash {
            self.set_toast(format!("⚡ [{harness}] 执行 {raw_prompt}"));
        } else if raw_prompt.is_empty() {
            self.set_toast(format!("⚡ {original_title}"));
        } else if let Some(ep) = self.config.resolve_naming_endpoint(&harness) {
            let timeout_ms = self.config.naming.timeout_ms;
            let (tx, rx) = mpsc::channel();
            let prompt_bg = raw_prompt;
            thread::spawn(move || {
                let res = request_llm_title(&ep, &prompt_bg, timeout_ms);
                let _ = tx.send(res);
            });
            self.pending_renames.push(PendingTitleUpdate {
                slug,
                original_title: original_title.clone(),
                rx,
                started: Instant::now(),
            });
            self.set_toast(format!("⚡ {original_title}"));
        } else {
            self.set_toast(format!("⚡ {original_title}"));
        }
    }

    fn poll_pending_renames(&mut self) -> bool {
        if self.pending_renames.is_empty() {
            return false;
        }
        let mut dirty = false;
        let mut changed = false;
        let mut toast_msg: Option<String> = None;
        let mut i = 0;
        while i < self.pending_renames.len() {
            match self.pending_renames[i].rx.try_recv() {
                Ok(Some(res)) => {
                    let pending = self.pending_renames.remove(i);
                    changed = true;
                    if apply_async_title_update(
                        &mut self.sessions,
                        &pending.slug,
                        &pending.original_title,
                        &res.title,
                    ) {
                        dirty = true;
                        toast_msg = Some(format!(
                            "✦ AI 命名: {} ({}ms)",
                            res.title, res.elapsed_ms
                        ));
                    }
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending_renames.remove(i);
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    i += 1;
                }
            }
        }
        if dirty {
            save_sessions(&self.sessions);
        }
        if let Some(msg) = toast_msg {
            self.set_toast(msg);
        }
        changed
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
        if let ActiveView::Session(prev) = self.active_view {
            if prev != idx {
                self.last_active_session = Some(prev);
            }
        }
        self.active_view = ActiveView::Session(idx);
        self.pty_selection = None;
        self.dormant_wake_hovered = false;
        let is_running = if let Some(item) = self.sessions.get_mut(idx) {
            item.has_unread = false;
            item.runtime.is_some()
        } else {
            false
        };
        self.ensure_visible_in_sidebar(idx);
        self.refresh_active_git_branch(true);
        if is_running {
            self.dormant_preview.clear();
            self.resize_active_pty();
        } else if let Some(item) = self.sessions.get(idx) {
            self.dormant_preview = load_session_preview_messages(item, 8);
        }
    }

    fn refresh_active_git_branch(&mut self, force: bool) -> bool {
        if !force && self.last_git_poll.elapsed() < Duration::from_secs(3) {
            return false;
        }
        self.last_git_poll = Instant::now();
        let next = self
            .active_session_index()
            .and_then(|idx| self.sessions.get(idx))
            .and_then(|item| read_git_branch(&item.path));
        if next != self.active_git_branch {
            self.active_git_branch = next;
            true
        } else {
            false
        }
    }

    fn sleep_session(&mut self, idx: usize) -> bool {
        let Some(item) = self.sessions.get_mut(idx) else {
            return false;
        };
        let title = item.meta.display_title().to_string();
        if item.runtime.is_none() {
            self.set_toast(format!("{title} 已处于休眠状态"));
            return false;
        }
        if let Some(ref mut rt) = item.runtime {
            rt.kill();
        }
        item.runtime = None;
        item.cached_status = SessionStatus::Dormant;
        item.has_unread = false;
        let refresh_preview = self.active_view == ActiveView::Session(idx);
        if refresh_preview {
            self.pty_selection = None;
            if let Some(item_ref) = self.sessions.get(idx) {
                self.dormant_preview = load_session_preview_messages(item_ref, 8);
            }
        }
        self.set_toast(format!("已休眠 {title}，内存已释放（按 Enter 恢复）"));
        true
    }

    fn sleep_all_idle_sessions(&mut self) -> usize {
        let mut count = 0usize;
        for (idx, item) in self.sessions.iter_mut().enumerate() {
            if item.runtime.is_some()
                && matches!(
                    item.cached_status,
                    SessionStatus::Idle | SessionStatus::Exited
                )
            {
                if let Some(ref mut rt) = item.runtime {
                    rt.kill();
                }
                item.runtime = None;
                item.cached_status = SessionStatus::Dormant;
                item.has_unread = false;
                if self.active_view == ActiveView::Session(idx) {
                    self.pty_selection = None;
                }
                count += 1;
            }
        }
        if count > 0 {
            self.set_toast(format!("已休眠 {count} 个空闲会话并释放内存"));
        } else {
            self.set_toast("当前没有运行中的空闲会话可休眠");
        }
        count
    }

    fn jump_to_visible_slot(&mut self, slot: usize) {
        let vis = self.visible_session_indices();
        if let Some(&real_idx) = vis.get(slot) {
            self.select_session(real_idx);
            self.focus = FocusPane::Main;
        }
    }

    fn toggle_mru_session(&mut self) {
        if let Some(prev) = self.last_active_session {
            if prev < self.sessions.len() && self.active_view != ActiveView::Session(prev) {
                self.select_session(prev);
                self.focus = FocusPane::Main;
                return;
            }
        }
        // Fallback: switch to first visible session if currently in Draft, or second if in first
        let vis = self.visible_session_indices();
        if vis.is_empty() {
            return;
        }
        match self.active_view {
            ActiveView::Draft => {
                self.select_session(vis[0]);
                self.focus = FocusPane::Main;
            }
            ActiveView::Session(cur) => {
                if let Some(&other) = vis.iter().find(|&&i| i != cur) {
                    self.select_session(other);
                    self.focus = FocusPane::Main;
                }
            }
        }
    }

    fn jump_next_urgent_session(&mut self) {
        let cur = self.active_session_index();
        if let Some((idx, reason)) = next_urgent_session_index(&self.sessions, cur) {
            let title = self
                .sessions
                .get(idx)
                .map(|s| s.meta.display_title().to_string())
                .unwrap_or_default();
            self.select_session(idx);
            self.focus = FocusPane::Main;
            self.set_toast(format!("⚡ 跳转至{reason}: {title}"));
        } else {
            self.set_toast("当前无待确认或未读后台会话");
        }
    }

    fn ensure_session_running(&mut self, idx: usize, force_restart: bool) {
        let (need_spawn, harness_name, dir_path, external_sid) = {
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
            (
                need,
                item.meta.harness.clone(),
                item.path.clone(),
                item.meta.external_session_id.clone(),
            )
        };
        if !need_spawn {
            return;
        }
        let Some(hcfg) = self.config.get_harness(&harness_name).cloned() else {
            self.set_toast(format!("Harness '{}' missing", harness_name));
            return;
        };
        let target_area = if self.split_session_index() == Some(idx)
            && self.last_areas.split_pty_area.width > 0
        {
            self.last_areas.split_pty_area
        } else {
            self.last_areas.pty_area
        };
        let cols = target_area.width.max(40);
        let rows = target_area.height.max(12);
        match spawn_harness_pty(
            &dir_path,
            &hcfg,
            cols,
            rows,
            None,
            true,
            external_sid.as_deref(),
        ) {
            Ok(rt) => {
                if let Some(item) = self.sessions.get_mut(idx) {
                    let slug = item.meta.name.clone();
                    item.runtime = Some(rt);
                    item.meta.last_active_at = now_secs();
                    item.cached_status = SessionStatus::Working;
                    self.working_since.insert(slug, Instant::now());
                }
                save_sessions(&self.sessions);
            }
            Err(e) => {
                self.set_toast(format!("Resume failed: {e}"));
            }
        }
    }

    fn split_session_index(&self) -> Option<usize> {
        let slug = self.split_session.as_deref()?;
        let primary = self.active_session_index();
        self.sessions
            .iter()
            .position(|s| s.meta.name == slug)
            .filter(|&i| Some(i) != primary)
    }

    fn focused_session_index(&self) -> Option<usize> {
        if self.split_focus_secondary {
            if let Some(sec) = self.split_session_index() {
                if self.last_areas.split_pty_area.width > 0 {
                    return Some(sec);
                }
            }
        }
        self.active_session_index()
    }

    fn focused_pty_area(&self) -> Rect {
        if self.split_focus_secondary
            && self.split_session_index().is_some()
            && self.last_areas.split_pty_area.width > 0
        {
            self.last_areas.split_pty_area
        } else {
            self.last_areas.pty_area
        }
    }

    fn close_split_view(&mut self) {
        self.split_session = None;
        self.split_focus_secondary = false;
        self.dragging_split_divider = false;
        self.split_close_hovered = false;
        self.split_relay_hovered = false;
        self.split_dormant_wake_hovered = false;
        self.pty_selection = None;
    }

    fn open_session_in_split(&mut self, idx: usize) {
        let Some(target_slug) = self.sessions.get(idx).map(|s| s.meta.name.clone()) else {
            return;
        };
        if self.active_session_index().is_none() {
            self.select_session(idx);
            self.set_toast("已打开该会话（再右键另一个会话即可分屏对比）");
            return;
        }
        if self.active_session_index() == Some(idx) {
            self.set_toast("请选择与当前不同的会话进行分屏对比");
            return;
        }
        self.split_session = Some(target_slug);
        self.split_focus_secondary = true;
        self.pty_selection = None;
        self.focus = FocusPane::Main;
        if let Some(title) = self.sessions.get(idx).map(|s| s.meta.display_title().to_string()) {
            self.set_toast(format!("◫ 已分屏打开: {title} (Alt+\\ 关闭 · Alt+[ ] 调宽)"));
        }
    }

    fn toggle_split_view(&mut self) {
        if self.split_session_index().is_some() {
            self.close_split_view();
            self.set_toast("已关闭双栏分屏");
            return;
        }
        let Some(primary) = self.active_session_index() else {
            self.set_toast("请先选中一个会话后再开启分屏");
            return;
        };
        let candidate = self
            .last_active_session
            .filter(|&i| i != primary && i < self.sessions.len())
            .or_else(|| (0..self.sessions.len()).find(|&i| i != primary));
        let Some(sec_idx) = candidate else {
            self.set_toast("需要至少 2 个会话才能分屏对比（按 Alt+Y 分叉新会话）");
            return;
        };
        self.open_session_in_split(sec_idx);
    }

    fn swap_split_panes(&mut self) {
        let (Some(primary), Some(sec)) = (self.active_session_index(), self.split_session_index())
        else {
            self.set_toast("当前未处于双栏分屏模式");
            return;
        };
        let old_primary_slug = self.sessions[primary].meta.name.clone();
        self.select_session(sec);
        self.split_session = Some(old_primary_slug);
        self.split_focus_secondary = !self.split_focus_secondary;
        self.set_toast("已交换左右分屏会话");
    }

    fn relay_split_peer_output(&mut self) {
        let (Some(primary), Some(sec)) = (self.active_session_index(), self.split_session_index())
        else {
            self.set_toast(r"当前未处于双栏分屏模式（按 Alt+\ 开启分屏后再按 Alt+. 交接输出）");
            return;
        };
        let (src_idx, dst_idx) =
            ui::resolve_split_relay_pair(primary, sec, self.split_focus_secondary);
        let Some((src_title, formatted)) = self.build_session_handoff_prompt(src_idx) else {
            return;
        };
        let Some((prompt, count)) = formatted else {
            self.set_toast(format!("对侧分屏「{src_title}」当前暂无可交接的输出"));
            return;
        };
        let dst_title = self
            .sessions
            .get(dst_idx)
            .map(|s| s.meta.display_title().to_string())
            .unwrap_or_default();
        if let Some(rt) = self.sessions.get(dst_idx).and_then(|s| s.runtime.as_ref()) {
            let payload = wrap_bracketed_paste(&prompt, false);
            rt.write_bytes(&payload);
            self.focus = FocusPane::Main;
            self.set_toast(format!(
                "⇄ 已将「{src_title}」{count} 行输出交接至「{dst_title}」（未自动回车）"
            ));
        } else {
            copy_to_clipboard_osc52(&prompt);
            self.set_toast(format!(
                "目标分屏「{dst_title}」未唤醒，已复制「{src_title}」{count} 行输出"
            ));
        }
    }

    fn adjust_split_ratio(&mut self, delta: i8) {
        if self.split_session_index().is_none() {
            return;
        }
        let next = (self.split_ratio_pct as i16 + delta as i16).clamp(25, 75) as u8;
        if next != self.split_ratio_pct {
            self.split_ratio_pct = next;
            self.persist_layout();
            self.set_toast(format!("分屏比例 {next}% / {}%", 100 - next));
        }
    }

    fn open_prompt_queue_modal(&mut self, session_idx: Option<usize>) {
        let target = session_idx.or_else(|| self.focused_session_index());
        let Some(idx) = target else {
            self.set_toast("请先切换到一个会话再管理排队队列");
            return;
        };
        let Some(slug) = self.sessions.get(idx).map(|s| s.meta.name.clone()) else {
            return;
        };
        self.modal = ModalState::PromptQueue {
            session_name: slug,
            input: String::new(),
            selected: 0,
            scroll: 0,
            editing_id: None,
            hover_target: None,
        };
    }

    fn dispatch_queued_prompt_now(&mut self, session_name: &str) {
        let Some(idx) = self.sessions.iter().position(|s| s.meta.name == session_name) else {
            return;
        };
        let Some(item) = self.prompt_queues.pop_now(session_name) else {
            self.set_toast("队列为空");
            return;
        };
        self.ensure_session_running(idx, false);
        let title = self.sessions[idx].meta.display_title().to_string();
        if let Some(rt) = self.sessions[idx].runtime.as_ref() {
            let payload = wrap_bracketed_paste(&item.text, true);
            rt.write_bytes(&payload);
            self.sessions[idx].meta.last_active_at = now_secs();
            self.sessions[idx].cached_status = SessionStatus::Working;
            self.working_since.insert(session_name.to_string(), Instant::now());
            self.persist_prompt_queues();
            self.set_toast(format!("▶ 已立即派发至 {title}"));
        } else {
            self.prompt_queues.requeue_front(session_name, item);
            self.persist_prompt_queues();
            self.set_toast("会话未运行，已保留在队首");
        }
    }

    fn persist_prompt_queues(&self) {
        let _ = self
            .prompt_queues
            .save_to_path(&QcinConfig::prompt_queues_path());
    }

    fn persist_layout(&self) {
        let state = UiLayoutState {
            sidebar_visible: self.sidebar_visible,
            sidebar_width: self.sidebar_width,
            split_ratio_pct: self.split_ratio_pct,
        };
        let _ = state.save_to_path(&QcinConfig::layout_path());
    }

    fn resize_active_pty(&mut self) {
        if let ActiveView::Session(idx) = self.active_view {
            if let Some(item) = self.sessions.get_mut(idx) {
                if let Some(ref mut rt) = item.runtime {
                    rt.resize(self.last_areas.pty_area.width, self.last_areas.pty_area.height);
                }
            }
        }
        if let Some(sec_idx) = self.split_session_index() {
            if self.last_areas.split_pty_area.width > 0 && self.last_areas.split_pty_area.height > 0 {
                if let Some(item) = self.sessions.get_mut(sec_idx) {
                    if let Some(ref mut rt) = item.runtime {
                        rt.resize(
                            self.last_areas.split_pty_area.width,
                            self.last_areas.split_pty_area.height,
                        );
                    }
                }
            }
        }
        if let Some(ref mut sub) = self.subshell {
            let inner = subshell_modal_rects(self.last_areas.main_pane).inner;
            sub.runtime.resize(inner.width, inner.height);
        }
    }

    fn copy_subshell_output(&mut self) {
        let Some(ref sub) = self.subshell else {
            return;
        };
        let raw_lines = sub.runtime.capture_recent_output_tail(80);
        if let Some((tail, count)) = session::format_subshell_output_tail(&raw_lines, 60, 4096) {
            copy_to_clipboard_osc52(&tail);
            self.set_toast(format!("已复制临时终端最新输出 ({count} 行)"));
        } else {
            self.set_toast("临时终端暂无可复制的输出");
        }
    }

    fn inject_subshell_output_to_agent(&mut self) {
        let Some((dir_display, raw_lines)) = self
            .subshell
            .as_ref()
            .map(|s| (s.dir_display.clone(), s.runtime.capture_recent_output_tail(80)))
        else {
            return;
        };
        let Some((prompt, count)) = session::format_subshell_inject_prompt(&dir_display, &raw_lines) else {
            self.set_toast("临时终端暂无可注入的输出");
            return;
        };
        self.toggle_subshell();
        self.inject_text_to_active(&prompt, &format!("临时终端输出 {count} 行（未自动回车）"));
    }

    fn subshell_visible(&self) -> bool {
        self.subshell.as_ref().is_some_and(|s| s.visible)
    }

    fn subshell_background(&self) -> bool {
        self.subshell.as_ref().is_some_and(|s| !s.visible)
    }

    fn kill_subshell(&mut self) {
        if let Some(mut sub) = self.subshell.take() {
            sub.runtime.kill();
            self.set_toast("已结束临时终端进程");
        }
    }

    fn reset_scrollback_if_scrolled(rt: &SessionRuntime) {
        if let Ok(mut parser) = rt.parser.lock() {
            if parser.screen().scrollback() > 0 {
                parser.set_scrollback(0);
            }
        }
    }

    fn pty_scrollback_offset(rt: &SessionRuntime) -> usize {
        rt.parser
            .lock()
            .ok()
            .map(|p| {
                let sc = p.screen();
                if sc.alternate_screen() {
                    0
                } else {
                    sc.scrollback()
                }
            })
            .unwrap_or(0)
    }

    fn scroll_runtime_by(rt: &SessionRuntime, delta: isize, jump_bottom: bool) {
        if let Ok(mut parser) = rt.parser.lock() {
            if parser.screen().alternate_screen() {
                return;
            }
            if jump_bottom {
                parser.set_scrollback(0);
            } else {
                let cur = parser.screen().scrollback();
                let next = if delta > 0 {
                    cur.saturating_add(delta as usize)
                } else {
                    cur.saturating_sub(delta.unsigned_abs())
                };
                parser.set_scrollback(next);
            }
        }
    }

    fn scroll_focused_pty(&mut self, page_delta: isize, jump_bottom: bool) {
        if self.subshell_visible() {
            let h = subshell_modal_rects(self.last_areas.main_pane).inner.height;
            let step = (h / 2).max(5) as isize;
            if let Some(ref sub) = self.subshell {
                Self::scroll_runtime_by(&sub.runtime, page_delta * step, jump_bottom);
            }
            return;
        }
        let Some(target_idx) = self.focused_session_index() else {
            return;
        };
        let pane_h = if self.split_focus_secondary && self.split_session_index().is_some() {
            self.last_areas.split_pty_area.height
        } else {
            self.last_areas.pty_area.height
        };
        let step = (pane_h / 2).max(5) as isize;
        if let Some(item) = self.sessions.get(target_idx) {
            if let Some(ref rt) = item.runtime {
                Self::scroll_runtime_by(rt, page_delta * step, jump_bottom);
            }
        }
    }

    fn toggle_subshell(&mut self) {
        if let Some(ref mut sub) = self.subshell {
            if sub.visible {
                sub.visible = false;
                sub.hover_btn = None;
                self.set_toast("临时终端已转入后台运行 (Alt+T 随时唤回)");
            } else {
                sub.visible = true;
                sub.hover_btn = None;
                let inner = subshell_modal_rects(self.last_areas.main_pane).inner;
                sub.runtime.resize(inner.width.max(40), inner.height.max(10));
                let dir_display = sub.dir_display.clone();
                self.set_toast(format!(
                    ">_ 已唤回临时终端: {dir_display} (Alt+T 后台 · Alt+K 结束)"
                ));
            }
            return;
        }
        let (dir, title) = if let Some(idx) = self.active_session_index() {
            if let Some(item) = self.sessions.get(idx) {
                (item.path.clone(), item.meta.display_title().to_string())
            } else {
                (self.config.resolved_workspace_dir(), "QcinSpace".to_string())
            }
        } else {
            (self.config.resolved_workspace_dir(), "QcinSpace".to_string())
        };
        let _ = fs::create_dir_all(&dir);
        let inner = subshell_modal_rects(self.last_areas.main_pane).inner;
        let cols = inner.width.max(40);
        let rows = inner.height.max(10);
        match spawn_shell_pty(&dir, cols, rows) {
            Ok(rt) => {
                let dir_display = format_short_path(&dir);
                self.subshell = Some(SubshellOverlay {
                    title,
                    dir_display: dir_display.clone(),
                    runtime: rt,
                    hover_btn: None,
                    visible: true,
                });
                self.set_toast(format!(
                    ">_ 临时终端: {dir_display} (Alt+T 后台 · Alt+K 结束)"
                ));
            }
            Err(e) => {
                self.set_toast(format!("启动临时终端失败: {e}"));
            }
        }
    }

    fn active_session_root(&self) -> Option<PathBuf> {
        self.active_session_index()
            .and_then(|i| self.sessions.get(i))
            .map(|s| s.path.clone())
    }

    fn open_scrollback_search(&mut self) {
        self.open_scrollback_search_mode(false);
    }

    fn open_scrollback_search_mode(&mut self, only_anchors: bool) {
        let Some(idx) = self.active_session_index() else {
            self.set_toast("请先切换到一个运行中的会话");
            return;
        };
        let Some(rt) = self.sessions.get(idx).and_then(|s| s.runtime.as_ref()) else {
            self.set_toast("会话未运行，暂无终端回滚输出");
            return;
        };
        self.scrollback_cache = rt.capture_scrollback_lines();
        self.modal = ModalState::ScrollbackSearch {
            query: String::new(),
            only_anchors,
            selected: 0,
            scroll: 0,
            hover_target: None,
        };
    }

    fn inject_output_anchor(&mut self, anchor: &OutputAnchor) {
        let token = anchor.inject_token();
        self.modal = ModalState::None;
        let label = if anchor.is_url() {
            "终端链接".to_string()
        } else {
            format!("定位锚点 {}", anchor.label)
        };
        self.inject_text_to_active(&token, &label);
    }

    fn open_git_diff_modal_for_file(&mut self, target_path: &str, target_line: Option<usize>) -> bool {
        let norm_target = target_path.trim().replace('\\', "/");
        let norm_target = norm_target.strip_prefix("./").unwrap_or(&norm_target);
        let _ = self.refresh_git_diff(0);
        let matched_idx = self.git_diff.files.iter().position(|f| {
            let fp = f.path.replace('\\', "/");
            fp == norm_target
                || fp.ends_with(&format!("/{norm_target}"))
                || norm_target.ends_with(&format!("/{fp}"))
        });
        let Some(idx) = matched_idx else {
            let hint = match target_line {
                Some(l) => format!("@{norm_target}:{l}"),
                None => format!("@{norm_target}"),
            };
            self.set_toast(format!("{norm_target} 当前无未提交 Git 变更（按 Alt+A 可注入 {hint}）"));
            return false;
        };
        self.load_selected_git_diff_lines(idx);
        let diff_scroll = target_line
            .map(|ln| find_diff_scroll_for_line(&self.git_diff_lines, ln))
            .unwrap_or(0);
        self.git_commits.clear();
        self.modal = ModalState::GitDiff {
            selected: idx,
            file_scroll: idx.saturating_sub(2),
            diff_scroll,
            log_mode: false,
            commit_input: None,
            discard_confirm: None,
            hover_target: None,
        };
        let loc = match target_line {
            Some(l) => format!("{norm_target}:{l}"),
            None => norm_target.to_string(),
        };
        self.set_toast(format!("已跳转 Git Diff: {loc}"));
        true
    }

    fn open_anchor_url(&mut self, url: &str) {
        copy_to_clipboard_osc52(url);
        if open_external_url(url) {
            self.set_toast(format!("已在浏览器打开链接: {url}"));
        } else {
            self.set_toast(format!("已复制链接到剪贴板: {url}"));
        }
    }

    fn handle_pty_anchor_click(&mut self, session_idx: usize, row: u16, inject_mode: bool) {
        let anchor = self.sessions.get(session_idx).and_then(|sess| {
            let rt = sess.runtime.as_ref()?;
            rt.resolve_anchor_on_row(row, Some(sess.path.as_path()))
        });
        let Some(anchor) = anchor else {
            self.set_toast("当前终端行未检测到 file:line 或链接锚点");
            return;
        };
        if inject_mode {
            self.inject_output_anchor(&anchor);
            return;
        }
        match &anchor.kind {
            OutputAnchorKind::Url(u) => self.open_anchor_url(u),
            OutputAnchorKind::FileLocation { path, line, .. } => {
                if !self.open_git_diff_modal_for_file(path, *line) {
                    let token = anchor.inject_token();
                    copy_to_clipboard_osc52(&token);
                    self.set_toast(format!(
                        "{} 无未提交 Git 变更 · 已复制 {token}（Alt+右键可直接注入）",
                        anchor.label
                    ));
                }
            }
        }
    }

    fn jump_scrollback_match(&mut self, line: &ScrollbackLine) {
        self.modal = ModalState::None;
        if let Some(idx) = self.active_session_index() {
            if let Some(rt) = self.sessions.get(idx).and_then(|s| s.runtime.as_ref()) {
                rt.jump_to_scrollback(line.scrollback_offset);
                self.set_toast(format!(
                    "已定位至第 {} 行 (向下滚轮返回实时画面)",
                    line.line_no
                ));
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
                    if let Some(ref rt) = item.runtime {
                        let text = rt.dump_screen_text();
                        if text.is_empty() {
                            self.set_toast("当前终端画面为空");
                        } else {
                            copy_to_clipboard_osc52(&text);
                            self.set_toast(format!("已复制终端内容 ({} 字节)", text.len()));
                        }
                    } else {
                        self.set_toast("会话未运行，无终端输出");
                    }
                }
            }
            4 => {
                if let Some(item) = self.sessions.get(idx) {
                    open_in_file_manager(&item.path);
                    self.set_toast(format!("已打开目录: {}", item.meta.name));
                }
            }
            5 => {
                if idx < self.sessions.len() {
                    self.active_view = ActiveView::Session(idx);
                    self.ensure_session_running(idx, true);
                    self.resize_active_pty();
                    self.focus = FocusPane::Main;
                    self.set_toast("已重启会话");
                }
            }
            6 => {
                self.sleep_session(idx);
            }
            7 => {
                self.export_session_to_md(idx);
            }
            8 => {
                self.open_fork_modal(idx);
            }
            9 => {
                self.open_session_in_split(idx);
            }
            10 if idx < self.sessions.len() => {
                self.modal = ModalState::ConfirmDelete(idx);
            }
            _ => {}
        }
    }

    fn export_session_to_md(&mut self, idx: usize) {
        let Some(item) = self.sessions.get(idx) else {
            self.set_toast("当前无选中会话可导出");
            return;
        };
        let ws = self.config.resolved_workspace_dir();
        match export_session_markdown(item, &ws) {
            Ok(out_path) => {
                let s = out_path.display().to_string();
                copy_to_clipboard_osc52(&s);
                self.set_toast(format!("已导出 Markdown 并复制路径: {s}"));
            }
            Err(e) => self.set_toast(e),
        }
    }

    fn delete_session(&mut self, target_idx: usize) {
        if target_idx >= self.sessions.len() {
            return;
        }
        let mut item = self.sessions.remove(target_idx);
        let slug = item.meta.name.clone();
        self.prompt_queues.remove_session(&slug);
        self.persist_prompt_queues();
        self.working_since.remove(&slug);
        self.last_run_secs.remove(&slug);
        if self.split_session.as_deref() == Some(slug.as_str()) {
            self.close_split_view();
        }
        let is_ext = item.is_external();
        if let Some(ref mut rt) = item.runtime {
            rt.kill();
        }
        if !is_ext {
            cleanup_pi_session_history(&item.path);
            let _ = fs::remove_dir_all(&item.path);
        }
        save_sessions(&self.sessions);

        self.active_view = match self.active_view {
            ActiveView::Session(cur) if cur == target_idx => ActiveView::Draft,
            ActiveView::Session(cur) if cur > target_idx => ActiveView::Session(cur - 1),
            other => other,
        };
        if self.active_view == ActiveView::Draft {
            self.refresh_harness_profile();
        }
        self.last_active_session = match self.last_active_session {
            Some(prev) if prev == target_idx => None,
            Some(prev) if prev > target_idx => Some(prev - 1),
            other => other,
        };
        if self.sidebar_scroll > 0 && self.sidebar_scroll >= self.sessions.len() {
            self.sidebar_scroll = self.sessions.len().saturating_sub(1);
        }
        self.focus = FocusPane::Main;
        self.set_toast(if is_ext {
            format!("已移除外部项目 {} (保留原目录)", item.meta.display_title())
        } else {
            format!("已删除 {} ({})", item.meta.display_title(), item.meta.name)
        });
    }

    fn active_session_index(&self) -> Option<usize> {
        match self.active_view {
            ActiveView::Session(idx) => Some(idx),
            ActiveView::Draft => None,
        }
    }

    fn refresh_swarm_entries(&mut self) {
        let procs = discover_external_agent_procs();
        self.swarm_entries = collect_swarm_entries(&self.sessions, &procs);
    }

    fn open_swarm_modal(&mut self) {
        self.refresh_swarm_entries();
        self.modal = ModalState::SwarmMonitor {
            filter: 0,
            selected: 0,
            scroll: 0,
            hover_target: None,
        };
    }

    fn takeover_swarm_target(&mut self, target: SwarmTarget) {
        self.modal = ModalState::None;
        match target {
            SwarmTarget::Managed(idx) => {
                self.select_session(idx);
                self.ensure_session_running(idx, false);
                self.resize_active_pty();
                self.focus = FocusPane::Main;
            }
            SwarmTarget::External { pid, harness, cwd } => {
                if self.config.harnesses.contains_key(&harness) {
                    self.draft_harness = harness.clone();
                }
                self.attach_external_dir(&cwd);
                self.focus = FocusPane::Main;
                self.set_toast(format!("已接管外部 Agent [{harness} · PID {pid}] 所在目录"));
            }
        }
    }

    fn split_compare_swarm_target(&mut self, target: &SwarmTarget) {
        match *target {
            SwarmTarget::Managed(idx) => {
                self.modal = ModalState::None;
                self.open_session_in_split(idx);
                if self.split_session_index() == Some(idx) {
                    self.ensure_session_running(idx, false);
                    self.resize_active_pty();
                }
            }
            SwarmTarget::External { .. } => {
                self.set_toast("外部进程不受 Qcin 托管，请先按 Enter 接管后再分屏对比");
            }
        }
    }

    fn build_session_handoff_prompt(
        &self,
        idx: usize,
    ) -> Option<(String, Option<(String, usize)>)> {
        let item = self.sessions.get(idx)?;
        let title = item.meta.display_title().to_string();
        let lines = item
            .runtime
            .as_ref()
            .map(|rt| rt.capture_recent_output_tail(80))
            .unwrap_or_default();
        let formatted = session::format_agent_handoff_prompt(&title, &item.meta.harness, &lines);
        Some((title, formatted))
    }

    fn handoff_swarm_target_output(&mut self, target: &SwarmTarget) {
        match *target {
            SwarmTarget::Managed(idx) => {
                let Some((title, formatted)) = self.build_session_handoff_prompt(idx) else {
                    self.set_toast("目标 Agent 会话不存在");
                    return;
                };
                let Some((prompt, count)) = formatted else {
                    self.set_toast(format!("Agent「{title}」当前暂无可注入的输出"));
                    return;
                };
                self.modal = ModalState::None;
                self.focus = FocusPane::Main;
                self.inject_text_to_active(
                    &prompt,
                    &format!("Agent「{title}」输出 {count} 行（未自动回车）"),
                );
            }
            SwarmTarget::External { .. } => {
                self.set_toast("外部进程输出不可读取，请先按 Enter 接管目录");
            }
        }
    }

    fn refresh_media_candidates(&mut self) {
        let (session_dir, screen_text) = if let Some(idx) = self.active_session_index() {
            if let Some(item) = self.sessions.get(idx) {
                let text = item
                    .runtime
                    .as_ref()
                    .and_then(|rt| rt.parser.lock().ok().map(|p| p.screen().contents()))
                    .unwrap_or_default();
                (item.path.clone(), text)
            } else {
                (self.config.resolved_workspace_dir(), String::new())
            }
        } else {
            (self.config.resolved_workspace_dir(), String::new())
        };
        self.media_candidates = discover_media_candidates(&session_dir, &screen_text);
    }

    fn open_media_preview(&mut self) {
        self.refresh_media_candidates();
        self.active_kitty_image = None;
        self.media_halfblock = None;
        self.modal = ModalState::MediaPreview {
            selected: 0,
            scroll: 0,
            hover_target: None,
            kitty_supported: supports_kitty_graphics(),
        };
    }

    fn load_selected_git_diff_lines(&mut self, idx: usize) {
        if let Some(f) = self.git_diff.files.get(idx) {
            self.git_diff_lines = load_file_diff(Path::new(&self.git_diff.repo_root), f);
        } else {
            self.git_diff_lines.clear();
        }
    }

    fn refresh_git_diff(&mut self, keep_selected: usize) -> usize {
        let dir = self
            .active_session_index()
            .and_then(|i| self.sessions.get(i))
            .map(|s| s.path.clone())
            .unwrap_or_else(|| self.config.resolved_workspace_dir());
        self.git_diff = inspect_git_changes(&dir);
        let sel = if self.git_diff.files.is_empty() {
            0
        } else {
            keep_selected.min(self.git_diff.files.len() - 1)
        };
        self.load_selected_git_diff_lines(sel);
        sel
    }

    fn open_git_diff_modal(&mut self) {
        let sel = self.refresh_git_diff(0);
        self.git_commits.clear();
        self.modal = ModalState::GitDiff {
            selected: sel,
            file_scroll: 0,
            diff_scroll: 0,
            log_mode: false,
            commit_input: None,
            discard_confirm: None,
            hover_target: None,
        };
    }

    fn load_selected_git_commit_lines(&mut self, idx: usize) {
        if let Some(c) = self.git_commits.get(idx) {
            let root = PathBuf::from(&self.git_diff.repo_root);
            self.git_diff_lines = load_commit_diff(&root, &c.short_sha);
        } else {
            self.git_diff_lines.clear();
        }
    }

    fn refresh_git_commits(&mut self, keep_selected: usize) -> usize {
        if self.git_diff.repo_root.is_empty() {
            self.git_commits.clear();
            self.git_diff_lines.clear();
            return 0;
        }
        let root = PathBuf::from(&self.git_diff.repo_root);
        self.git_commits = load_git_commit_log(&root, 40);
        let sel = if self.git_commits.is_empty() {
            0
        } else {
            keep_selected.min(self.git_commits.len() - 1)
        };
        self.load_selected_git_commit_lines(sel);
        sel
    }

    fn toggle_git_diff_log_mode(&mut self) {
        let target_log = match self.modal {
            ModalState::GitDiff { log_mode, .. } => !log_mode,
            _ => return,
        };
        let next_sel = if target_log {
            self.refresh_git_commits(0)
        } else {
            self.refresh_git_diff(0)
        };
        if let ModalState::GitDiff {
            selected,
            file_scroll,
            diff_scroll,
            log_mode,
            commit_input,
            discard_confirm,
            hover_target,
        } = &mut self.modal
        {
            *log_mode = target_log;
            *selected = next_sel;
            *file_scroll = 0;
            *diff_scroll = 0;
            *commit_input = None;
            *discard_confirm = None;
            *hover_target = None;
        }
    }

    fn copy_selected_git_commit_sha(&mut self, idx: usize) {
        if let Some(c) = self.git_commits.get(idx) {
            let sha = c.short_sha.clone();
            copy_to_clipboard_osc52(&sha);
            self.set_toast(format!("已复制提交 SHA: {sha}"));
        }
    }

    fn inject_git_commit_ref(&mut self, idx: usize) {
        if let Some(c) = self.git_commits.get(idx) {
            let text = format!("commit {} ({}) ", c.short_sha, c.subject);
            let label = format!("提交 {}", c.short_sha);
            self.inject_text_to_active(&text, &label);
        }
    }

    fn refresh_dir_candidates(&mut self, input: &str) {
        let (_, items) = list_dir_candidates(input);
        self.dir_candidates = items;
    }

    fn open_attach_folder_modal(&mut self) {
        let base_dir = self
            .active_session_index()
            .and_then(|i| self.sessions.get(i))
            .and_then(|s| s.path.parent().map(std::path::Path::to_path_buf))
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| self.config.resolved_workspace_dir());
        let mut input = base_dir.to_string_lossy().into_owned();
        if !input.ends_with('/') && !input.ends_with('\\') {
            input.push(std::path::MAIN_SEPARATOR);
        }
        self.refresh_dir_candidates(&input);
        self.modal = ModalState::AttachFolder {
            input,
            selected: 0,
            scroll: 0,
            hover_target: None,
        };
    }

    fn copy_selected_git_diff_path(&mut self, selected: usize) {
        if let Some(f) = self.git_diff.files.get(selected) {
            let full = Path::new(&self.git_diff.repo_root).join(&f.path);
            let s = full.to_string_lossy().into_owned();
            copy_to_clipboard_osc52(&s);
            self.set_toast(format!("已复制文件路径: {}", f.path));
        }
    }

    fn toggle_stage_git_diff_file(&mut self, selected: usize) {
        let Some(file) = self.git_diff.files.get(selected).cloned() else {
            return;
        };
        let root = PathBuf::from(&self.git_diff.repo_root);
        match toggle_stage_file(&root, &file) {
            Ok(verb) => {
                let target_path = file.path.clone();
                let _ = self.refresh_git_diff(selected);
                let next_sel = self
                    .git_diff
                    .files
                    .iter()
                    .position(|f| f.path == target_path)
                    .unwrap_or_else(|| selected.min(self.git_diff.files.len().saturating_sub(1)));
                self.load_selected_git_diff_lines(next_sel);
                if let ModalState::GitDiff {
                    selected: s,
                    file_scroll,
                    diff_scroll,
                    ..
                } = &mut self.modal
                {
                    *s = next_sel;
                    *file_scroll = (*file_scroll).min(next_sel);
                    *diff_scroll = 0;
                }
                self.set_toast(format!("{verb}: {target_path}"));
            }
            Err(e) => self.set_toast(format!("暂存操作失败: {e}")),
        }
    }

    fn toggle_stage_active_git_hunk(&mut self, selected: usize, diff_scroll: usize) {
        let Some(file) = self.git_diff.files.get(selected).cloned() else {
            self.set_toast("当前无选中变更文件");
            return;
        };
        let root = PathBuf::from(&self.git_diff.repo_root);
        match gitdiff::toggle_stage_active_hunk(&root, &file, &self.git_diff_lines, diff_scroll) {
            Ok(verb) => {
                let target_path = file.path.clone();
                let _ = self.refresh_git_diff(selected);
                let next_sel = self
                    .git_diff
                    .files
                    .iter()
                    .position(|f| f.path == target_path)
                    .unwrap_or_else(|| selected.min(self.git_diff.files.len().saturating_sub(1)));
                self.load_selected_git_diff_lines(next_sel);
                let max_scroll = self.git_diff_lines.len().saturating_sub(1);
                if let ModalState::GitDiff {
                    selected: s,
                    file_scroll,
                    diff_scroll: ds,
                    ..
                } = &mut self.modal
                {
                    *s = next_sel;
                    *file_scroll = (*file_scroll).min(next_sel);
                    *ds = diff_scroll.min(max_scroll);
                }
                self.set_toast(format!("{verb}: {target_path}"));
            }
            Err(e) => self.set_toast(format!("块级暂存失败: {e}")),
        }
    }

    fn stage_all_git_diff_files(&mut self, selected: usize) {
        if self.git_diff.repo_root.is_empty() {
            return;
        }
        let root = PathBuf::from(&self.git_diff.repo_root);
        match stage_all_changes(&root) {
            Ok(()) => {
                let next_sel = self.refresh_git_diff(selected);
                if let ModalState::GitDiff {
                    selected: s,
                    file_scroll,
                    diff_scroll,
                    ..
                } = &mut self.modal
                {
                    *s = next_sel;
                    *file_scroll = (*file_scroll).min(next_sel);
                    *diff_scroll = 0;
                }
                self.set_toast(format!(
                    "已暂存全部变更 ({} 文件)",
                    self.git_diff.files.len()
                ));
            }
            Err(e) => self.set_toast(format!("全部暂存失败: {e}")),
        }
    }

    fn execute_git_diff_discard(&mut self, target: &GitDiscardTarget) {
        let target_path = match target {
            GitDiscardTarget::File(p) | GitDiscardTarget::Hunk { path: p, .. } => p.as_str(),
        };
        let Some(file) = self
            .git_diff
            .files
            .iter()
            .find(|f| f.path == target_path)
            .cloned()
        else {
            self.set_toast("目标文件已不在变更列表中");
            return;
        };
        let repo_root = PathBuf::from(&self.git_diff.repo_root);
        let result = match target {
            GitDiscardTarget::File(_) => gitdiff::discard_file_changes(&repo_root, &file),
            GitDiscardTarget::Hunk { scroll, .. } => {
                gitdiff::discard_active_hunk(&repo_root, &file, &self.git_diff_lines, *scroll)
            }
        };
        match result {
            Ok(()) => {
                let keep_sel = match self.modal {
                    ModalState::GitDiff { selected, .. } => selected,
                    _ => 0,
                };
                let next_sel = self.refresh_git_diff(keep_sel);
                let next_scroll = match target {
                    GitDiscardTarget::File(_) => 0,
                    GitDiscardTarget::Hunk { scroll, .. } => {
                        (*scroll).min(self.git_diff_lines.len().saturating_sub(1))
                    }
                };
                if let ModalState::GitDiff {
                    selected,
                    file_scroll,
                    diff_scroll,
                    discard_confirm,
                    hover_target,
                    ..
                } = &mut self.modal
                {
                    *selected = next_sel;
                    *file_scroll = (*file_scroll).min(next_sel);
                    *diff_scroll = next_scroll;
                    *discard_confirm = None;
                    *hover_target = None;
                }
                match target {
                    GitDiscardTarget::File(_) => {
                        self.set_toast(format!("⌫ 已丢弃改动: {target_path}"));
                    }
                    GitDiscardTarget::Hunk { .. } => {
                        self.set_toast(format!("⌫ 已丢弃当前块: {target_path}"));
                    }
                }
            }
            Err(err) => {
                if let ModalState::GitDiff {
                    discard_confirm, ..
                } = &mut self.modal
                {
                    *discard_confirm = None;
                }
                self.set_toast(format!("丢弃改动失败: {err}"));
            }
        }
    }

    fn inject_staged_commit_pr_prompt(&mut self) {
        if self.git_diff.repo_root.is_empty() {
            return;
        }
        let staged_count = self
            .git_diff
            .files
            .iter()
            .filter(|f| f.staged && !f.untracked)
            .count();
        if staged_count == 0 {
            self.set_toast("暂无已暂存改动，请先按 s/a/S 暂存后再按 g 起草 Commit/PR 描述");
            return;
        }
        let root = PathBuf::from(&self.git_diff.repo_root);
        match build_staged_commit_pr_prompt(&root, &self.git_diff.branch) {
            Ok(Some(prompt)) => {
                self.modal = ModalState::None;
                self.inject_text_to_active(&prompt, "暂存区 Commit/PR 起草摘要");
            }
            Ok(None) => {
                self.set_toast("暂存区无可汇总的文本差异");
            }
            Err(err) => {
                self.set_toast(format!("生成暂存区摘要失败: {err}"));
            }
        }
    }

    fn execute_git_diff_commit(&mut self, message: &str) {
        if self.git_diff.repo_root.is_empty() {
            return;
        }
        let staged_count = self
            .git_diff
            .files
            .iter()
            .filter(|f| f.staged && !f.untracked)
            .count();
        if staged_count == 0 {
            self.set_toast("暂无已暂存文件，请先按 s 暂存或 S 全暂存");
            return;
        }
        let root = PathBuf::from(&self.git_diff.repo_root);
        match commit_staged_changes(&root, message) {
            Ok(sha) => {
                let next_sel = self.refresh_git_diff(0);
                if let ModalState::GitDiff {
                    selected,
                    file_scroll,
                    diff_scroll,
                    commit_input,
                    hover_target,
                    ..
                } = &mut self.modal
                {
                    *selected = next_sel;
                    *file_scroll = 0;
                    *diff_scroll = 0;
                    *commit_input = None;
                    *hover_target = None;
                }
                let preview: String = message.trim().chars().take(36).collect();
                self.set_toast(format!("✓ 已提交 {sha}: {preview}"));
            }
            Err(e) => self.set_toast(format!("提交失败: {e}")),
        }
    }

    fn inject_text_to_active(&mut self, text: &str, label: &str) {
        if let ActiveView::Session(idx) = self.active_view {
            if let Some(rt) = self.sessions.get(idx).and_then(|s| s.runtime.as_ref()) {
                if text.contains('\n') {
                    let payload = wrap_bracketed_paste(text, false);
                    rt.write_bytes(&payload);
                } else {
                    rt.write_bytes(text.as_bytes());
                }
                self.focus = FocusPane::Main;
                self.set_toast(format!("已注入到对话: {label}"));
                return;
            }
        }
        if matches!(self.active_view, ActiveView::Draft) {
            for ch in text.chars() {
                self.draft.insert_char(ch);
            }
            self.focus = FocusPane::Main;
            self.set_toast(format!("已注入到草稿: {label}"));
            return;
        }
        copy_to_clipboard_osc52(text);
        self.set_toast(format!("会话未唤醒，已复制: {label}"));
    }

    fn inject_rel_file_ref(&mut self, rel: &str) {
        if self.active_view == ActiveView::Draft {
            let full = self.project_files_root.join(rel);
            if full.is_file() {
                self.focus = FocusPane::Main;
                if self.add_draft_attachment(&full, false) {
                    self.set_toast(format!("已附加文件: {rel}"));
                } else {
                    self.set_toast(format!("文件已在附件列表中: {rel}"));
                }
                return;
            }
        }
        let snippet = format_file_refs_for_inject(&[rel.to_string()]);
        self.inject_text_to_active(&snippet, &format!("@{rel}"));
    }

    fn inject_rel_file_refs(&mut self, rels: &[String]) {
        if rels.is_empty() {
            return;
        }
        if rels.len() == 1 {
            self.inject_rel_file_ref(&rels[0]);
            return;
        }
        if self.active_view == ActiveView::Draft {
            let mut added = 0usize;
            for rel in rels {
                let full = self.project_files_root.join(rel);
                if full.is_file() && self.add_draft_attachment(&full, false) {
                    added += 1;
                }
            }
            self.focus = FocusPane::Main;
            self.set_toast(format!("已批量附加 {added}/{} 个文件", rels.len()));
            return;
        }
        let snippet = format_file_refs_for_inject(rels);
        self.inject_text_to_active(&snippet, &format!("批量@引用 {} 个文件", rels.len()));
    }

    fn copy_rel_file_refs(&mut self, rels: &[String]) {
        if rels.is_empty() {
            return;
        }
        if rels.len() == 1 {
            let full = self.project_files_root.join(&rels[0]);
            copy_to_clipboard_osc52(&full.to_string_lossy());
            self.set_toast(format!("已复制文件路径: {}", rels[0]));
            return;
        }
        let joined = rels
            .iter()
            .map(|r| self.project_files_root.join(r).to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("\n");
        copy_to_clipboard_osc52(&joined);
        self.set_toast(format!("已批量复制 {} 个文件路径", rels.len()));
    }

    fn open_snippet_modal(&mut self) {
        self.snippets = self.config.effective_snippets();
        self.modal = ModalState::SnippetPicker {
            query: String::new(),
            selected: 0,
            scroll: 0,
            creating: false,
            draft_title: String::new(),
            draft_body: String::new(),
            draft_focus: 0,
            hover_target: None,
        };
    }

    fn save_custom_snippet(&mut self, title: &str, body: &str) -> bool {
        if !self.config.add_custom_snippet(title, body) {
            self.set_toast("标题与内容均不能为空");
            return false;
        }
        if let Err(err) = self.config.save() {
            self.set_toast(format!("保存模板失败: {err}"));
            return false;
        }
        self.snippets = self.config.effective_snippets();
        self.set_toast(format!("★ 已保存自定义模板: {}", title.trim()));
        true
    }

    fn delete_custom_snippet(&mut self, title: &str, body: &str) -> bool {
        if !self.config.remove_custom_snippet(title, body) {
            self.set_toast("内置模板不可删除（按 Alt+N 可新建自定义模板）");
            return false;
        }
        if let Err(err) = self.config.save() {
            self.set_toast(format!("保存配置失败: {err}"));
            return false;
        }
        self.snippets = self.config.effective_snippets();
        self.set_toast(format!("已删除自定义模板: {title}"));
        true
    }

    fn open_broadcast_modal(&mut self) {
        self.open_broadcast_modal_with_prompt(String::new());
    }

    fn open_broadcast_modal_with_prompt(&mut self, initial_prompt: String) {
        let targets = select_broadcast_targets(&self.sessions, 0);
        self.modal = ModalState::Broadcast {
            prompt: initial_prompt,
            targets,
            auto_submit: true,
            queue_if_busy: true,
            selected: 0,
            scroll: 0,
            hover_target: None,
        };
    }

    fn enqueue_snippet_to_active(&mut self, title: &str, body: &str) {
        let Some(slug) = self
            .active_session_index()
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.meta.name.clone())
        else {
            self.set_toast("当前无活跃会话，无法加入 Prompt 队列");
            return;
        };
        if self.prompt_queues.enqueue(&slug, body, now_secs()) {
            self.persist_prompt_queues();
            let q_len = self.prompt_queues.pending_count(&slug);
            self.set_toast(format!("已加入 [{slug}] 队列: {title} (待发 {q_len} 条)"));
        } else {
            self.set_toast("模板内容为空或当前会话队列已满");
        }
    }

    fn open_fork_modal(&mut self, src_idx: usize) {
        self.open_fork_modal_ex(src_idx, false);
    }

    fn open_fork_modal_ex(&mut self, src_idx: usize, carry_context: bool) {
        let Some(src) = self.sessions.get(src_idx) else {
            self.set_toast("请先选中一个会话再分叉");
            return;
        };
        let is_git_repo = gitdiff::git_repo_root(&src.path).is_some();
        let mut harnesses = self.config.harness_names();
        if harnesses.is_empty() {
            harnesses.push(src.meta.harness.clone());
        }
        let default_sel = harnesses
            .iter()
            .position(|h| h != &src.meta.harness)
            .unwrap_or(0);
        self.modal = ModalState::ForkSession {
            src_idx,
            harnesses,
            selected: default_sel,
            use_worktree: false,
            carry_context,
            open_in_split: carry_context,
            is_git_repo,
            hover_target: None,
        };
    }

    fn execute_fork_session(
        &mut self,
        src_idx: usize,
        harness: &str,
        use_worktree: bool,
        carry_context: bool,
        open_in_split: bool,
    ) {
        let Some(src) = self.sessions.get(src_idx) else {
            self.set_toast("源会话不存在");
            return;
        };
        let src_slug = src.meta.name.clone();
        let handoff_prompt = if carry_context {
            let branch = read_git_branch(&src.path);
            let changed: Vec<String> = inspect_git_changes(&src.path)
                .files
                .into_iter()
                .map(|f| f.path)
                .collect();
            Some(build_handoff_prompt(src, branch.as_deref(), &changed, 3500))
        } else {
            None
        };
        let now = now_secs();
        let mut item = build_forked_session_item(src, harness, &self.sessions, now);
        let created_branch = if use_worktree {
            let wt_base = self.config.resolved_workspace_dir().join(".qcin-worktrees");
            match gitdiff::create_fork_worktree(&src.path, &wt_base, &item.meta.name) {
                Ok(wt) => {
                    item.path = wt.path.clone();
                    item.meta.custom_path = Some(wt.path.to_string_lossy().to_string());
                    item.meta.title = format!("{} [wt]", item.meta.title);
                    Some(wt.branch)
                }
                Err(err) => {
                    self.set_toast(format!("Worktree 创建失败: {err}"));
                    return;
                }
            }
        } else {
            None
        };
        let new_name = item.meta.name.clone();
        let new_title = item.meta.title.clone();
        let spawn_dir = item.path.clone();
        if let (Some(prompt), Some(hcfg)) = (handoff_prompt.as_deref(), self.config.get_harness(harness).cloned()) {
            let cols = self.last_areas.pty_area.width.max(40);
            let rows = self.last_areas.pty_area.height.max(12);
            match spawn_harness_pty_with_extra(&spawn_dir, &hcfg, cols, rows, &[], Some(prompt), false, None) {
                Ok(rt) => {
                    item.runtime = Some(rt);
                    item.cached_status = SessionStatus::Working;
                    self.working_since.insert(new_name.clone(), Instant::now());
                }
                Err(e) => {
                    self.set_toast(format!("接力启动失败: {e}"));
                    return;
                }
            }
        }
        self.sessions.push(item);
        sort_sessions(&mut self.sessions);
        save_sessions(&self.sessions);
        if let Some(new_idx) = self.sessions.iter().position(|s| s.meta.name == new_name) {
            if open_in_split {
                if let Some(src_pos) = self.sessions.iter().position(|s| s.meta.name == src_slug) {
                    self.active_view = ActiveView::Session(src_pos);
                }
                self.split_session = Some(new_name.clone());
                self.split_focus_secondary = true;
            } else {
                self.active_view = ActiveView::Session(new_idx);
            }
            if self.sessions[new_idx].runtime.is_none() {
                self.ensure_session_running(new_idx, false);
            }
            self.resize_active_pty();
            self.focus = FocusPane::Main;
            let mode_tag = match (created_branch, carry_context, open_in_split) {
                (Some(b), true, true) => format!("🌿 接力+分屏 ({b})"),
                (Some(b), true, false) => format!("🌿 接力 Worktree ({b})"),
                (Some(b), false, _) => format!("🌿 隔离 Worktree ({b})"),
                (None, true, true) => "✦ 接力+分屏".to_string(),
                (None, true, false) => "✦ 上下文接力".to_string(),
                (None, false, true) => "◫ 分叉+分屏".to_string(),
                (None, false, false) => "⑂ 同仓分叉".to_string(),
            };
            self.set_toast(format!("{mode_tag} [{harness}]: {new_title}"));
        }
    }

    fn prune_fork_worktrees(&mut self, src_idx: usize) {
        let Some(src) = self.sessions.get(src_idx) else {
            return;
        };
        let wt_base = self.config.resolved_workspace_dir().join(".qcin-worktrees");
        let active_paths: Vec<PathBuf> = self.sessions.iter().map(|s| s.path.clone()).collect();
        match gitdiff::prune_orphan_worktrees(&src.path, &wt_base, &active_paths) {
            Ok(rep) => {
                if rep.removed_clean == 0 && rep.skipped_dirty == 0 {
                    self.set_toast("🌿 暂无孤立 Worktree 需要清理（已同步元数据）");
                } else if rep.skipped_dirty > 0 {
                    self.set_toast(format!(
                        "🌿 已清理 {} 个干净孤立 WT，保留 {} 个含未提交改动的 WT",
                        rep.removed_clean, rep.skipped_dirty
                    ));
                } else {
                    self.set_toast(format!("🌿 已安全清理 {} 个孤立 Worktree", rep.removed_clean));
                }
            }
            Err(err) => self.set_toast(format!("清理 Worktree 失败: {err}")),
        }
    }

    fn open_code_blocks_modal(&mut self) {
        let Some(idx) = self.active_session_index() else {
            self.set_toast("请先切换到一个运行中的会话再提取代码块");
            return;
        };
        let Some(rt) = self.sessions.get(idx).and_then(|s| s.runtime.as_ref()) else {
            self.set_toast("会话未运行，暂无终端输出可提取");
            return;
        };
        let lines = rt.capture_scrollback_lines();
        self.code_blocks = extract_code_blocks_from_lines(&lines);
        self.modal = ModalState::CodeBlocks {
            selected: 0,
            scroll: 0,
            preview_scroll: 0,
            hover_target: None,
        };
    }

    fn send_code_to_subshell(&mut self, code: &str) {
        if !self.subshell_visible() {
            self.toggle_subshell();
        }
        if let Some(ref sub) = self.subshell {
            let payload = wrap_bracketed_paste(code, false);
            sub.runtime.write_bytes(&payload);
            self.set_toast("已发送代码块到临时终端（按 Enter 执行）");
        }
    }

    fn toggle_broadcast_target(&mut self, idx: usize) {
        let Some(id) = self.sessions.get(idx).map(|s| s.meta.name.clone()) else {
            return;
        };
        let is_selected = matches!(
            &self.modal,
            ModalState::Broadcast { targets, .. } if targets.iter().any(|t| t == &id)
        );
        if is_selected {
            if let ModalState::Broadcast { targets, .. } = &mut self.modal {
                targets.retain(|t| t != &id);
            }
        } else {
            let need_wake = self
                .sessions
                .get(idx)
                .map(|s| s.runtime.is_none() || s.cached_status == SessionStatus::Exited)
                .unwrap_or(false);
            if need_wake {
                self.ensure_session_running(idx, false);
            }
            if let ModalState::Broadcast { targets, .. } = &mut self.modal {
                if !targets.iter().any(|t| t == &id) {
                    targets.push(id);
                }
            }
        }
    }

    fn fill_broadcast_from_active_output(&mut self) {
        let Some(idx) = self.focused_session_index().or_else(|| self.active_session_index()) else {
            self.set_toast("当前未选中活跃 Agent 会话，无法填入输出");
            return;
        };
        let src_slug = self
            .sessions
            .get(idx)
            .map(|s| s.meta.name.clone())
            .unwrap_or_default();
        let Some((title, formatted)) = self.build_session_handoff_prompt(idx) else {
            self.set_toast("当前 Agent 会话不存在");
            return;
        };
        let Some((handoff, count)) = formatted else {
            self.set_toast(format!("Agent「{title}」当前暂无可填入的输出"));
            return;
        };
        if let ModalState::Broadcast {
            prompt, targets, ..
        } = &mut self.modal
        {
            *prompt = handoff;
            if targets.len() > 1 {
                targets.retain(|t| t != &src_slug);
            }
            self.set_toast(format!(
                "⚡ 已填入「{title}」最新输出 {count} 行（按 Enter 群发）"
            ));
        }
    }

    fn execute_broadcast(
        &mut self,
        prompt: &str,
        targets: &[String],
        auto_submit: bool,
        queue_if_busy: bool,
    ) {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            self.set_toast("请先输入要群发的指令");
            return;
        }
        if targets.is_empty() {
            self.set_toast("请至少勾选一个目标 Agent");
            return;
        }
        let target_indices: Vec<usize> = self
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| targets.iter().any(|id| id == &s.meta.name))
            .map(|(i, _)| i)
            .collect();
        let mut sent = 0usize;
        let mut queued = 0usize;
        let mut queue_full = 0usize;
        let now = now_secs();
        for idx in target_indices {
            let status_and_slug = self
                .sessions
                .get(idx)
                .map(|s| (s.cached_status, s.meta.name.clone()));
            if let Some((status, slug)) = status_and_slug {
                if should_queue_broadcast_for_status(status, queue_if_busy) {
                    if self.prompt_queues.enqueue(&slug, trimmed, now) {
                        queued += 1;
                    } else {
                        queue_full += 1;
                    }
                    continue;
                }
            }
            self.ensure_session_running(idx, false);
            if let Some(item) = self.sessions.get_mut(idx) {
                if let Some(rt) = item.runtime.as_ref() {
                    if prompt.contains('\n') {
                        let payload = wrap_bracketed_paste(prompt, auto_submit);
                        rt.write_bytes(&payload);
                    } else {
                        rt.write_bytes(prompt.as_bytes());
                        if auto_submit {
                            rt.write_bytes(b"\r");
                        }
                    }
                    item.meta.last_active_at = now;
                    sent += 1;
                }
            }
        }
        if queued > 0 {
            self.persist_prompt_queues();
        }
        if sent == 0 && queued == 0 {
            if queue_full > 0 {
                self.set_toast(format!("目标队列已满（{queue_full} 个未入队）"));
            } else {
                self.set_toast("未找到可派发的活跃 Agent");
            }
        } else if sent > 0 && queued > 0 {
            self.set_toast(format!("⚡ 已派发 {sent} 个 · 忙碌入队 {queued} 个"));
        } else if queued > 0 {
            self.set_toast(format!("⏳ 目标忙碌中，已入队 {queued} 个 Agent（空闲后自动派发）"));
        } else if auto_submit {
            self.set_toast(format!("⚡ 已并行派发至 {sent} 个 Agent"));
        } else {
            self.set_toast(format!("⚡ 已注入指令至 {sent} 个 Agent（未回车提交）"));
        }
    }

    fn inject_git_diff_file_ref(&mut self, selected: usize) {
        let Some(rel) = self.git_diff.files.get(selected).map(|f| f.path.clone()) else {
            return;
        };
        self.inject_rel_file_ref(&rel);
    }

    fn inject_active_git_hunk_review(&mut self, selected: usize, diff_scroll: usize, log_mode: bool) {
        let target_label = if log_mode {
            let Some(c) = self.git_commits.get(selected) else {
                self.set_toast("当前无选中提交");
                return;
            };
            format!("commit {}", c.short_sha)
        } else {
            let Some(f) = self.git_diff.files.get(selected) else {
                self.set_toast("当前无选中变更文件");
                return;
            };
            f.path.clone()
        };
        let Some((prompt, line)) = gitdiff::extract_active_hunk_review_prompt(
            &target_label,
            &self.git_diff_lines,
            diff_scroll,
        ) else {
            self.set_toast("当前文件暂无可审查的差异块");
            return;
        };
        let label = match line {
            Some(ln) if ln > 0 => format!("评审 {target_label}:{ln}（未自动回车）"),
            _ => format!("评审 {target_label}（未自动回车）"),
        };
        self.inject_text_to_active(&prompt, &label);
    }

    fn open_file_picker_modal(&mut self) {
        let root = self
            .active_session_index()
            .and_then(|i| self.sessions.get(i))
            .map(|s| s.path.clone())
            .unwrap_or_else(|| self.config.resolved_workspace_dir());
        self.project_files = collect_project_files(&root);
        self.project_files_root = root;
        self.modal = ModalState::FilePicker {
            query: String::new(),
            selected: 0,
            scroll: 0,
            picked: Vec::new(),
            hover_target: None,
        };
    }

    fn capture_and_preview_screenshot(&mut self) {
        match capture_desktop_screenshot() {
            Ok(path) => {
                self.refresh_media_candidates();
                let abs = fs::canonicalize(&path).unwrap_or(path);
                let idx = self
                    .media_candidates
                    .iter()
                    .position(|c| c.path == abs)
                    .unwrap_or(0);
                self.active_kitty_image = None;
                self.media_halfblock = None;
                self.modal = ModalState::MediaPreview {
                    selected: idx,
                    scroll: 0,
                    hover_target: None,
                    kitty_supported: supports_kitty_graphics(),
                };
                self.set_toast("已截取桌面画面并加载内联预览");
            }
            Err(e) => self.set_toast(e),
        }
    }

    fn open_changelog_modal(&mut self) {
        self.modal = ModalState::Changelog {
            query: String::new(),
            selected: 0,
            list_scroll: 0,
            detail_scroll: 0,
            hover_target: None,
        };
        if self.has_unseen_changelog {
            self.has_unseen_changelog = false;
            updater::mark_version_seen(&update_check_cache_path(), env!("CARGO_PKG_VERSION"));
        }
    }

    fn execute_palette_action(&mut self, action: PaletteAction) {
        self.modal = ModalState::None;
        record_palette_mru(&mut self.recent_palette_actions, action);
        match action {
            PaletteAction::NewDraft => {
                self.search_active = false;
                self.active_view = ActiveView::Draft;
                self.refresh_harness_profile();
                self.focus = FocusPane::Main;
            }
            PaletteAction::AttachFolder => {
                self.open_attach_folder_modal();
            }
            PaletteAction::ImportConversation => {
                self.open_import_modal();
            }
            PaletteAction::OpenSwarm => {
                self.open_swarm_modal();
            }
            PaletteAction::JumpNextUrgent => {
                self.jump_next_urgent_session();
            }
            PaletteAction::OpenMediaPreview => {
                self.open_media_preview();
            }
            PaletteAction::OpenGitDiff => {
                self.open_git_diff_modal();
            }
            PaletteAction::OpenFilePicker => {
                self.open_file_picker_modal();
            }
            PaletteAction::OpenSnippets => {
                self.open_snippet_modal();
            }
            PaletteAction::OpenProfiles => {
                self.open_profiles_modal();
            }
            PaletteAction::OpenBroadcast => {
                self.open_broadcast_modal();
            }
            PaletteAction::ForkActive => {
                if let Some(idx) = self.active_session_index() {
                    self.open_fork_modal(idx);
                } else {
                    self.set_toast("请先选中一个会话再分叉");
                }
            }
            PaletteAction::OpenCodeBlocks => {
                self.open_code_blocks_modal();
            }
            PaletteAction::OpenScrollbackAnchors => {
                self.open_scrollback_search_mode(true);
            }
            PaletteAction::ToggleSubshell => {
                self.toggle_subshell();
            }
            PaletteAction::ToggleSplitView => {
                self.toggle_split_view();
            }
            PaletteAction::SwapSplitPanes => {
                self.swap_split_panes();
            }
            PaletteAction::RelaySplitOutput => {
                self.relay_split_peer_output();
            }
            PaletteAction::OpenPromptQueue => {
                self.open_prompt_queue_modal(None);
            }
            PaletteAction::HandoffActive => {
                if let Some(idx) = self.focused_session_index() {
                    self.open_fork_modal_ex(idx, true);
                } else {
                    self.set_toast("请先选中一个会话再接力分叉");
                }
            }
            PaletteAction::ToggleNotifications => {
                self.config.desktop_notifications = !self.config.desktop_notifications;
                let state = if self.config.desktop_notifications {
                    "已开启"
                } else {
                    "已关闭"
                };
                match self.config.save() {
                    Ok(()) => {
                        self.config_stamp = file_stamp(&QcinConfig::config_path());
                        self.set_toast(format!("桌面完成通知 -> {state}"));
                    }
                    Err(e) => self.set_toast(format!("通知已切换({state})，保存失败: {e}")),
                }
            }
            PaletteAction::CycleHarness => {
                self.cycle_draft_harness();
            }
            PaletteAction::CycleTheme => {
                let next = cycle_theme_id(&self.config.theme, &self.custom_themes, true);
                let label = resolve_theme_display_name(&next, &self.custom_themes);
                self.config.theme = next;
                match self.config.save() {
                    Ok(()) => {
                        self.config_stamp = file_stamp(&QcinConfig::config_path());
                        self.set_toast(format!("配色主题 -> {label}"));
                    }
                    Err(e) => self.set_toast(format!("主题已切换({label})，保存失败: {e}")),
                }
            }
            PaletteAction::CreateDiyTheme => match create_diy_theme_template("my-diy") {
                Ok((id, path)) => {
                    self.custom_themes = self.config.merged_custom_themes();
                    self.themes_stamp = themes_dir_stamp(&QcinConfig::themes_dir());
                    self.config.theme = id.clone();
                    let _ = self.config.save();
                    self.config_stamp = file_stamp(&QcinConfig::config_path());
                    self.set_toast(format!("已创建 DIY 主题 [{id}]: {}", path.display()));
                }
                Err(e) => self.set_toast(e),
            },
            PaletteAction::CycleBannerPreset => {
                let next = next_banner_preset(&self.config.banner_image);
                self.set_banner_spec(next);
            }
            PaletteAction::CycleWallpaperPreset => {
                let next = next_wallpaper_preset(&self.config.wallpaper_image);
                self.set_wallpaper_spec(next);
            }
            PaletteAction::PickWallpaperFile => {
                self.open_system_image_picker(ImagePickerTarget::Wallpaper);
            }
            PaletteAction::CycleWallpaperOpacity => {
                let next = next_wallpaper_opacity(self.config.wallpaper_opacity);
                self.set_wallpaper_opacity(next);
            }
            PaletteAction::SelfUpdate => {
                if self.pending_self_update.is_some() {
                    self.set_toast("后台更新正在进行中…");
                } else {
                    self.pending_self_update = Some(updater::spawn_background_self_update());
                    self.set_toast("正在后台检查并更新 Qcin…");
                }
            }
            PaletteAction::CycleSessionFilter => {
                self.set_session_filter(self.session_filter.next());
            }
            PaletteAction::ReloadConfig => {
                self.reload_config_from_disk(true);
            }
            PaletteAction::SleepActive => {
                if let Some(idx) = self.active_session_index() {
                    self.sleep_session(idx);
                }
            }
            PaletteAction::SleepAllIdle => {
                self.sleep_all_idle_sessions();
            }
            PaletteAction::CopyPath => {
                if let Some(idx) = self.active_session_index() {
                    self.execute_context_action(idx, 2);
                }
            }
            PaletteAction::CopyOutput => {
                if let Some(idx) = self.active_session_index() {
                    self.execute_context_action(idx, 3);
                }
            }
            PaletteAction::ExportMarkdown => {
                if let Some(idx) = self.active_session_index() {
                    self.export_session_to_md(idx);
                } else {
                    self.set_toast("请先选中一个会话再导出 Markdown");
                }
            }
            PaletteAction::SearchScrollback => {
                self.open_scrollback_search();
            }
            PaletteAction::TogglePinActive => {
                if let Some(idx) = self.active_session_index() {
                    self.toggle_pin(idx);
                }
            }
            PaletteAction::RenameActive => {
                if let Some(idx) = self.active_session_index() {
                    self.execute_context_action(idx, 1);
                }
            }
            PaletteAction::OpenActiveDir => {
                if let Some(idx) = self.active_session_index() {
                    self.execute_context_action(idx, 4);
                }
            }
            PaletteAction::RestartActive => {
                if let Some(idx) = self.active_session_index() {
                    self.execute_context_action(idx, 5);
                }
            }
            PaletteAction::ToggleSidebar => {
                self.sidebar_visible = !self.sidebar_visible;
                self.persist_layout();
            }
            PaletteAction::ResetLayout => {
                let d = UiLayoutState::default();
                self.sidebar_visible = d.sidebar_visible;
                self.sidebar_width = d.sidebar_width;
                self.split_ratio_pct = d.split_ratio_pct;
                self.persist_layout();
                self.resize_active_pty();
                self.set_toast("↺ 已重置工作区布局（侧栏 28 列 · 分屏 50/50）");
            }
            PaletteAction::OpenSettings => {
                self.modal = ModalState::Settings(SettingsModal::from_config(&self.config));
            }
            PaletteAction::OpenHelp => {
                self.modal = ModalState::Help;
            }
            PaletteAction::OpenChangelog => {
                self.open_changelog_modal();
            }
            PaletteAction::Quit => {
                self.should_quit = true;
            }
            PaletteAction::JumpSession(idx) => {
                self.select_session(idx);
                self.focus = FocusPane::Main;
            }
        }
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
        let raw_theme = sm.theme.trim().to_ascii_lowercase();
        self.config.theme = if self.custom_themes.contains_key(&raw_theme) {
            raw_theme
        } else {
            normalize_theme_id(&raw_theme).to_string()
        };
        let banner_changed = sm.banner_image.trim() != self.config.banner_image.trim();
        self.config.banner_image = sm.banner_image.trim().to_string();
        let wp_opacity = sm.wallpaper_opacity.clamp(15, 100);
        let wp_changed = sm.wallpaper_image.trim() != self.config.wallpaper_image.trim()
            || wp_opacity != self.config.wallpaper_opacity;
        self.config.wallpaper_image = sm.wallpaper_image.trim().to_string();
        self.config.wallpaper_opacity = wp_opacity;
        self.config.desktop_notifications = sm.desktop_notifications;

        let new_ws = self.config.resolved_workspace_dir();
        if new_ws != old_ws {
            self.sessions = load_sessions(&new_ws, &self.config.default_harness);
            self.active_view = ActiveView::Draft;
            self.sidebar_scroll = 0;
        }
        if banner_changed {
            self.draft_banner_key.0.clear();
            self.draft_banner_key.2 = 0;
            self.refresh_draft_banner(self.last_areas.main_pane);
        }
        if wp_changed {
            self.invalidate_wallpaper();
        }
        self.refresh_harness_profile();

        match self.config.save() {
            Ok(()) => {
                self.config_stamp = file_stamp(&QcinConfig::config_path());
                self.set_toast("设置已保存");
            }
            Err(e) => self.set_toast(format!("保存失败: {e}")),
        }
    }

    fn reload_config_from_disk(&mut self, manual: bool) -> bool {
        let path = QcinConfig::config_path();
        self.config_stamp = file_stamp(&path);
        match QcinConfig::try_load_from_path(&path) {
            Ok(new_cfg) => {
                let mut changes: Vec<String> = Vec::new();
                if new_cfg.theme != self.config.theme {
                    changes.push(format!("theme={}", new_cfg.theme));
                }
                if new_cfg.default_harness != self.config.default_harness {
                    changes.push(format!("harness={}", new_cfg.default_harness));
                }
                let old_ws = self.config.resolved_workspace_dir();
                let new_ws = new_cfg.resolved_workspace_dir();
                if new_ws != old_ws {
                    changes.push("workspace".to_string());
                }
                if new_cfg.naming.mode != self.config.naming.mode
                    || new_cfg.naming.custom_model != self.config.naming.custom_model
                {
                    changes.push("naming".to_string());
                }
                let banner_changed = new_cfg.banner_image != self.config.banner_image
                    || new_cfg.banner_height != self.config.banner_height;
                if banner_changed {
                    changes.push("banner".to_string());
                }
                let wp_changed = new_cfg.wallpaper_image != self.config.wallpaper_image
                    || new_cfg.wallpaper_opacity != self.config.wallpaper_opacity;
                if wp_changed {
                    changes.push("wallpaper".to_string());
                }

                let default_changed = new_cfg.default_harness != self.config.default_harness;
                self.config = new_cfg;
                self.custom_themes = self.config.merged_custom_themes();
                self.themes_stamp = themes_dir_stamp(&QcinConfig::themes_dir());
                if default_changed || !self.config.harnesses.contains_key(&self.draft_harness) {
                    self.draft_harness = self.config.default_harness.clone();
                }
                if new_ws != old_ws {
                    self.sessions = load_sessions(&new_ws, &self.config.default_harness);
                    self.active_view = ActiveView::Draft;
                    self.sidebar_scroll = 0;
                }
                if banner_changed {
                    self.draft_banner_key.0.clear();
                    self.draft_banner_key.2 = 0;
                    self.refresh_draft_banner(self.last_areas.main_pane);
                }
                if wp_changed {
                    self.invalidate_wallpaper();
                }
                self.refresh_harness_profile();

                if changes.is_empty() {
                    if manual {
                        self.set_toast("配置已重载（无变更）");
                    } else {
                        self.set_toast("config.toml 已热重载");
                    }
                } else {
                    self.set_toast(format!("配置已热重载 ({})", changes.join(", ")));
                }
                true
            }
            Err(e) => {
                if manual {
                    self.set_toast(format!("重载失败: {e}"));
                } else {
                    self.set_toast("config.toml 语法有误，保持当前配置");
                }
                true
            }
        }
    }

    fn poll_config_hot_reload(&mut self) -> bool {
        if matches!(self.modal, ModalState::Settings(_)) {
            return false;
        }
        if self.last_config_poll.elapsed() < Duration::from_millis(1000) {
            return false;
        }
        self.last_config_poll = Instant::now();
        let current = file_stamp(&QcinConfig::config_path());
        if current.is_some() && current != self.config_stamp {
            return self.reload_config_from_disk(false);
        }
        let cur_themes = themes_dir_stamp(&QcinConfig::themes_dir());
        if cur_themes != self.themes_stamp {
            self.themes_stamp = cur_themes;
            self.custom_themes = self.config.merged_custom_themes();
            self.set_toast("自定义主题已热重载");
            return true;
        }
        false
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

        // When popup scratch shell is visible, pass 100% of Ctrl+*/Esc/Tab/keys to it;
        // Alt+T hides it to background (keeping process alive), Alt+K kills it, Alt+Q quits Qcin.
        if self.subshell_visible() {
            if alt {
                match key.code {
                    KeyCode::Char('t') | KeyCode::Char('T') => {
                        self.toggle_subshell();
                        return;
                    }
                    KeyCode::Char('k') | KeyCode::Char('K') => {
                        self.kill_subshell();
                        return;
                    }
                    KeyCode::Char('i') | KeyCode::Char('I') => {
                        self.inject_subshell_output_to_agent();
                        return;
                    }
                    KeyCode::Char('c') | KeyCode::Char('C') => {
                        self.copy_subshell_output();
                        return;
                    }
                    KeyCode::Char('q') | KeyCode::Char('Q') => {
                        self.should_quit = true;
                        return;
                    }
                    KeyCode::PageUp => {
                        self.scroll_focused_pty(1, false);
                        return;
                    }
                    KeyCode::PageDown => {
                        self.scroll_focused_pty(-1, false);
                        return;
                    }
                    KeyCode::End => {
                        self.scroll_focused_pty(0, true);
                        return;
                    }
                    _ => {}
                }
            }
            if let Some(ref sub) = self.subshell {
                if let Some(bytes) = key_event_to_vt_bytes(key) {
                    Self::reset_scrollback_if_scrolled(&sub.runtime);
                    sub.runtime.write_bytes(&bytes);
                }
            }
            return;
        }

        if key.code == KeyCode::F(1) {
            self.modal = ModalState::Help;
            return;
        }

        if alt {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('Q') => {
                    self.should_quit = true;
                    return;
                }
                KeyCode::Char('t') | KeyCode::Char('T') => {
                    self.toggle_subshell();
                    return;
                }
                KeyCode::PageUp => {
                    self.scroll_focused_pty(1, false);
                    return;
                }
                KeyCode::PageDown => {
                    self.scroll_focused_pty(-1, false);
                    return;
                }
                KeyCode::End => {
                    self.scroll_focused_pty(0, true);
                    return;
                }
                KeyCode::Char('\\') => {
                    self.toggle_split_view();
                    return;
                }
                KeyCode::Char('[') => {
                    self.adjust_split_ratio(-5);
                    return;
                }
                KeyCode::Char(']') => {
                    self.adjust_split_ratio(5);
                    return;
                }
                KeyCode::Char('.') | KeyCode::Char('>') => {
                    self.relay_split_peer_output();
                    return;
                }
                KeyCode::Char(';') => {
                    self.open_prompt_queue_modal(None);
                    return;
                }
                KeyCode::Char('f') | KeyCode::Char('F') => {
                    self.open_scrollback_search();
                    return;
                }
                KeyCode::Char('g') | KeyCode::Char('G') => {
                    self.set_session_filter(self.session_filter.next());
                    return;
                }
                KeyCode::Char('i') | KeyCode::Char('I') => {
                    self.open_import_modal();
                    return;
                }
                KeyCode::Char('w') | KeyCode::Char('W') => {
                    self.open_swarm_modal();
                    return;
                }
                KeyCode::Char('u') | KeyCode::Char('U') => {
                    self.jump_next_urgent_session();
                    return;
                }
                KeyCode::Char('v') | KeyCode::Char('V') => {
                    self.open_media_preview();
                    return;
                }
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    self.open_git_diff_modal();
                    return;
                }
                KeyCode::Char('a') | KeyCode::Char('A') => {
                    self.open_file_picker_modal();
                    return;
                }
                KeyCode::Char('s') | KeyCode::Char('S') => {
                    self.open_snippet_modal();
                    return;
                }
                KeyCode::Char('x') | KeyCode::Char('X') => {
                    self.open_broadcast_modal();
                    return;
                }
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    if let Some(idx) = self.active_session_index() {
                        self.open_fork_modal(idx);
                    } else {
                        self.set_toast("请先选中一个会话再分叉");
                    }
                    return;
                }
                KeyCode::Char('r') | KeyCode::Char('R') => {
                    self.open_code_blocks_modal();
                    return;
                }
                KeyCode::Char('o') | KeyCode::Char('O') => {
                    self.open_attach_folder_modal();
                    return;
                }
                KeyCode::Char('e') | KeyCode::Char('E') => {
                    if let Some(idx) = self.active_session_index() {
                        self.export_session_to_md(idx);
                    } else {
                        self.set_toast("请先选中一个会话再导出 Markdown");
                    }
                    return;
                }
                KeyCode::Char('z') | KeyCode::Char('Z') => {
                    if let ActiveView::Session(idx) = self.active_view {
                        self.sleep_session(idx);
                    } else {
                        self.sleep_all_idle_sessions();
                    }
                    return;
                }
                KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.search_active = false;
                    self.active_view = ActiveView::Draft;
                    self.refresh_harness_profile();
                    self.focus = FocusPane::Main;
                    return;
                }
                KeyCode::Char('b') | KeyCode::Char('B') => {
                    self.sidebar_visible = !self.sidebar_visible;
                    self.persist_layout();
                    return;
                }
                KeyCode::Char('/') => {
                    self.sidebar_visible = true;
                    self.search_active = true;
                    self.sidebar_scroll = 0;
                    self.focus = FocusPane::Sidebar;
                    return;
                }
                KeyCode::Char('p') | KeyCode::Char('P') => {
                    self.modal = ModalState::CommandPalette {
                        query: String::new(),
                        selected: 0,
                        scroll: 0,
                    };
                    return;
                }
                KeyCode::Char('?') => {
                    self.modal = ModalState::Help;
                    return;
                }
                KeyCode::Char('c') | KeyCode::Char('C') => {
                    if let ActiveView::Session(idx) = self.active_view {
                        if let Some(item) = self.sessions.get(idx) {
                            let path_str = item.path.display().to_string();
                            copy_to_clipboard_osc52(&path_str);
                            self.set_toast(format!("已复制路径: {path_str}"));
                            return;
                        }
                    }
                }
                KeyCode::Tab | KeyCode::Char('`') => {
                    self.toggle_mru_session();
                    return;
                }
                KeyCode::Char(d @ '1'..='9') => {
                    let slot = (d as u8 - b'1') as usize;
                    self.jump_to_visible_slot(slot);
                    return;
                }
                KeyCode::Char('0') => {
                    self.open_profiles_modal();
                    return;
                }
                KeyCode::Char('j') | KeyCode::Char('J') => {
                    self.switch_relative(1);
                    return;
                }
                KeyCode::Char('k') | KeyCode::Char('K') => {
                    self.switch_relative(-1);
                    return;
                }
                KeyCode::Down => {
                    if self.active_view == ActiveView::Draft
                        && self.focus == FocusPane::Main
                        && !self.search_active
                    {
                        self.draft_history.browse_next(&mut self.draft);
                    } else {
                        self.switch_relative(1);
                    }
                    return;
                }
                KeyCode::Up => {
                    if self.active_view == ActiveView::Draft
                        && self.focus == FocusPane::Main
                        && !self.search_active
                    {
                        self.draft_history.browse_prev(&mut self.draft);
                    } else {
                        self.switch_relative(-1);
                    }
                    return;
                }
                KeyCode::Char('h') | KeyCode::Char('H') | KeyCode::Left => {
                    if self.focus == FocusPane::Main
                        && self.split_session_index().is_some()
                        && self.split_focus_secondary
                    {
                        self.split_focus_secondary = false;
                        self.pty_selection = None;
                    } else {
                        self.sidebar_visible = true;
                        self.focus = FocusPane::Sidebar;
                    }
                    return;
                }
                KeyCode::Char('l') | KeyCode::Char('L') | KeyCode::Right => {
                    self.search_active = false;
                    if self.focus == FocusPane::Sidebar {
                        self.focus = FocusPane::Main;
                    } else if self.split_session_index().is_some() && !self.split_focus_secondary {
                        self.split_focus_secondary = true;
                        self.pty_selection = None;
                    }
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
                KeyCode::Char(c)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && !key.modifiers.contains(KeyModifiers::ALT) =>
                {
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
                ActiveView::Session(_) => {
                    let Some(target_idx) = self.focused_session_index() else {
                        return;
                    };
                    let is_exited = self
                        .sessions
                        .get(target_idx)
                        .map(|s| {
                            s.runtime.is_none() || s.cached_status == SessionStatus::Exited
                        })
                        .unwrap_or(false);
                    if is_exited && key.code == KeyCode::Enter {
                        self.ensure_session_running(target_idx, true);
                        return;
                    }
                    self.pty_selection = None;
                    if let Some(bytes) = key_event_to_vt_bytes(key) {
                        if let Some(item) = self.sessions.get_mut(target_idx) {
                            if let Some(ref rt) = item.runtime {
                                Self::reset_scrollback_if_scrolled(rt);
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
                self.refresh_harness_profile();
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
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // Slash autocomplete navigation & execution when typing `/...`
        if let Some(q) =
            active_slash_query(&self.draft.text, self.draft.cursor, self.slash_dismissed)
                .map(std::string::ToString::to_string)
        {
            let matches: Vec<(String, bool)> = filter_slash_commands(&self.harness_profile.commands, &q)
                .into_iter()
                .map(|c| (c.name.clone(), c.takes_required_arg))
                .collect();
            let len = matches.len();
            let list_h = self.last_areas.draft_slash_list.height.max(1) as usize;
            let sel = self.slash_selected.min(len.saturating_sub(1));

            match key.code {
                KeyCode::Esc => {
                    self.slash_dismissed = true;
                    return;
                }
                KeyCode::Up if !alt => {
                    if len > 0 {
                        let next = (sel + len - 1) % len;
                        self.slash_selected = next;
                        if next < self.slash_scroll {
                            self.slash_scroll = next;
                        } else if next >= self.slash_scroll + list_h {
                            self.slash_scroll = next + 1 - list_h;
                        }
                    }
                    return;
                }
                KeyCode::Down if !alt => {
                    if len > 0 {
                        let next = (sel + 1) % len;
                        self.slash_selected = next;
                        if next < self.slash_scroll {
                            self.slash_scroll = next;
                        } else if next >= self.slash_scroll + list_h {
                            self.slash_scroll = next + 1 - list_h;
                        }
                    }
                    return;
                }
                KeyCode::Tab => {
                    if let Some((name, _)) = matches.get(sel) {
                        self.draft.set_text(&format!("/{name} "));
                        self.reset_slash_nav();
                    }
                    return;
                }
                KeyCode::Enter if !shift && !alt => {
                    if let Some((name, requires_arg)) = matches.get(sel) {
                        if *requires_arg {
                            self.draft.set_text(&format!("/{name} "));
                            self.reset_slash_nav();
                        } else {
                            self.draft.set_text(&format!("/{name}"));
                            self.trigger_draft_launch();
                        }
                    } else {
                        self.trigger_draft_launch();
                    }
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Enter => {
                if shift || alt {
                    self.draft_history.reset_browse();
                    self.reset_slash_nav();
                    self.draft.insert_char('\n');
                } else {
                    self.trigger_draft_launch();
                }
            }
            KeyCode::Backspace => {
                if self.draft.text.is_empty() && !self.draft_attachments.is_empty() {
                    if let Some(removed) = self.draft_attachments.pop() {
                        self.set_toast(format!("已移除附件: {}", removed.name));
                    }
                } else {
                    self.draft_history.reset_browse();
                    self.reset_slash_nav();
                    self.draft.backspace();
                }
            }
            KeyCode::Delete => {
                self.draft_history.reset_browse();
                self.reset_slash_nav();
                self.draft.delete();
            }
            KeyCode::Left => self.draft.move_left(),
            KeyCode::Right => self.draft.move_right(),
            KeyCode::Up => {
                if alt || self.draft.is_on_first_line() {
                    if !self.draft_history.browse_prev(&mut self.draft) && !alt {
                        self.draft.move_up();
                    }
                } else {
                    self.draft.move_up();
                }
            }
            KeyCode::Down => {
                if alt || (self.draft.is_on_last_line() && self.draft_history.is_browsing()) {
                    if !self.draft_history.browse_next(&mut self.draft) && !alt {
                        self.draft.move_down();
                    }
                } else {
                    self.draft.move_down();
                }
            }
            KeyCode::Home => self.draft.move_home(),
            KeyCode::End => self.draft.move_end(),
            KeyCode::Char('v') | KeyCode::Char('V') if ctrl => {
                match read_system_clipboard(&attachments_staging_dir()) {
                    ClipboardContent::Image(path) => {
                        if self.add_draft_attachment(&path, true) {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("image");
                            self.set_toast(format!("已粘贴图片: {name}"));
                        } else {
                            self.set_toast("图片已在附件列表中或无法读取");
                        }
                    }
                    ClipboardContent::Files(paths) => {
                        let mut added = 0usize;
                        for p in &paths {
                            if self.add_draft_attachment(p, false) {
                                added += 1;
                            }
                        }
                        if added > 0 {
                            self.set_toast(format!("已粘贴 {added} 个文件附件"));
                        } else {
                            self.set_toast("文件已在附件列表中");
                        }
                    }
                    ClipboardContent::Text(txt) => {
                        let dropped = extract_pasted_file_paths(&txt);
                        if !dropped.is_empty() {
                            let mut added = 0usize;
                            for p in &dropped {
                                if self.add_draft_attachment(p, false) {
                                    added += 1;
                                }
                            }
                            if added > 0 {
                                self.set_toast(format!("已附加 {added} 个文件"));
                            } else {
                                self.set_toast("文件已在附件列表中");
                            }
                        } else {
                            self.draft_history.reset_browse();
                            self.reset_slash_nav();
                            self.draft.insert_str(&txt);
                        }
                    }
                    ClipboardContent::Empty => {
                        self.set_toast("剪贴板为空（或未安装 wl-paste / xclip）");
                    }
                }
            }
            KeyCode::Char('u') if ctrl => {
                self.draft_history.reset_browse();
                self.reset_slash_nav();
                if self.draft.is_empty() && !self.draft_attachments.is_empty() {
                    self.draft_attachments.clear();
                    self.set_toast("已清空附件");
                } else {
                    self.draft.clear();
                }
            }
            KeyCode::Char('c') if ctrl => {
                if self.draft.is_empty() && self.draft_attachments.is_empty() {
                    self.should_quit = true;
                } else if self.draft.is_empty() {
                    self.draft_attachments.clear();
                    self.set_toast("已清空附件");
                } else {
                    self.draft_history.reset_browse();
                    self.reset_slash_nav();
                    self.draft.clear();
                }
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                self.draft_history.reset_browse();
                self.reset_slash_nav();
                self.draft.insert_char(c);
            }
            _ => {}
        }
    }

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let mut next_modal: Option<ModalState> = None;
        let mut toast_msg: Option<String> = None;
        let mut exec_ctx: Option<(usize, usize)> = None;
        let mut exec_palette: Option<PaletteAction> = None;
        let mut jump_sb: Option<ScrollbackLine> = None;
        let mut do_inject_sb: Option<(usize, String)> = None;
        let mut do_inject_anchor: Option<OutputAnchor> = None;
        let mut do_jump_diff_anchor: Option<(String, Option<usize>)> = None;
        let mut do_open_anchor_url: Option<String> = None;
        let default_prof_name = self.default_profile_name();
        let active_root = self.active_session_root();
        let mut do_import_conv: Option<ImportableConversation> = None;
        let mut do_import_raw: Option<(String, Option<&'static str>)> = None;
        let mut do_delete: Option<usize> = None;
        let mut save_sm: Option<SettingsModal> = None;
        let mut do_takeover: Option<SwarmTarget> = None;
        let mut do_split_swarm: Option<SwarmTarget> = None;
        let mut do_handoff_swarm: Option<SwarmTarget> = None;
        let mut do_sleep_idx: Option<usize> = None;
        let mut do_refresh_swarm = false;
        let mut do_refresh_media = false;
        let mut do_capture_shot = false;
        let mut do_set_banner_selected: Option<usize> = None;
        let mut do_set_wallpaper_selected: Option<usize> = None;
        let mut do_pick_image: Option<ImagePickerTarget> = None;
        let mut do_refresh_git_diff = false;
        let mut do_load_git_diff_idx: Option<usize> = None;
        let mut do_copy_git_diff_idx: Option<usize> = None;
        let mut do_inject_git_diff_idx: Option<usize> = None;
        let mut do_review_git_hunk: Option<(usize, usize, bool)> = None;
        let mut do_stage_git_hunk: Option<(usize, usize)> = None;
        let mut do_stage_git_diff_idx: Option<usize> = None;
        let mut do_stage_all_git_diff = false;
        let mut do_draft_staged_pr = false;
        let mut do_commit_git_diff: Option<String> = None;
        let mut do_discard_git_diff: Option<GitDiscardTarget> = None;
        let mut do_toggle_git_log_mode = false;
        let mut do_load_git_commit_idx: Option<usize> = None;
        let mut do_copy_git_commit_idx: Option<usize> = None;
        let mut do_inject_git_commit_idx: Option<usize> = None;
        let mut do_git_diff_toast: Option<&'static str> = None;
        let mut do_refresh_dir_input: Option<String> = None;
        let mut do_attach_dir: Option<PathBuf> = None;
        let mut do_inject_rel_files: Option<Vec<String>> = None;
        let mut do_copy_rel_files: Option<Vec<String>> = None;
        let mut do_inject_snippet: Option<(String, String)> = None;
        let mut do_queue_snippet: Option<(String, String)> = None;
        let mut do_broadcast_snippet: Option<String> = None;
        let mut do_copy_snippet: Option<(String, String)> = None;
        let mut do_save_custom_snippet: Option<(String, String)> = None;
        let mut do_delete_custom_snippet: Option<(String, String)> = None;
        let mut do_save_profile: Option<String> = None;
        let mut do_restore_profile: Option<WorkspaceProfile> = None;
        let mut do_delete_profile: Option<String> = None;
        let mut do_toggle_broadcast_idx: Option<usize> = None;
        let mut do_fill_broadcast_output = false;
        let mut do_broadcast_send: Option<(String, Vec<String>, bool, bool)> = None;
        let mut do_fork_session: Option<(usize, String, bool, bool, bool)> = None;
        let mut do_queue_send_now: Option<String> = None;
        let mut do_prune_worktrees: Option<usize> = None;
        let mut do_copy_code_block: Option<(String, String)> = None;
        let mut do_shell_code_block: Option<String> = None;
        let mut do_inject_code_block: Option<(String, String)> = None;
        let mut do_save_code_block: Option<(String, String)> = None;
        let mut do_open_changelog = false;
        let mut do_copy_changelog: Option<(String, String)> = None;
        let active_session = self.active_session_index();
        let palette_list_h = palette_modal_rects(self.last_frame).2.height.max(1) as usize;
        let sb_list_h = scrollback_modal_rects(self.last_frame).list.height.max(1) as usize;
        let imp_list_h = import_modal_rects(self.last_frame).3.height.max(1) as usize;
        let swarm_list_h = swarm_modal_rects(self.last_frame).list.height.max(1) as usize;
        let media_list_h = media_modal_rects(self.last_frame).list.height.max(1) as usize;
        let gd_rects = git_diff_modal_rects(self.last_frame);
        let gd_list_h = gd_rects.list.height.max(1) as usize;
        let gd_diff_h = gd_rects.diff.height.max(1) as usize;
        let af_list_h = attach_folder_modal_rects(self.last_frame)
            .2
            .height
            .max(1) as usize;
        let fp_list_h = file_picker_modal_rects(self.last_frame).2.height.max(1) as usize;
        let sp_list_h = snippet_modal_rects(self.last_frame).list.height.max(1) as usize;
        let bc_list_h = broadcast_modal_rects(self.last_frame).list.height.max(1) as usize;
        let cb_list_h = code_blocks_modal_rects(self.last_frame).list.height.max(1) as usize;
        let cl_list_h = changelog_modal_rects(self.last_frame).list.height.max(1) as usize;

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
                KeyCode::Char('y') | KeyCode::Char('Y') => exec_ctx = Some((*idx, 3)),
                KeyCode::Char('o') | KeyCode::Char('O') => exec_ctx = Some((*idx, 4)),
                KeyCode::Char('z') | KeyCode::Char('Z') => exec_ctx = Some((*idx, 6)),
                KeyCode::Char('e') | KeyCode::Char('E') => exec_ctx = Some((*idx, 7)),
                KeyCode::Char('f') | KeyCode::Char('F') => exec_ctx = Some((*idx, 8)),
                KeyCode::Char('v') | KeyCode::Char('V') => exec_ctx = Some((*idx, 9)),
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    exec_ctx = Some((*idx, CONTEXT_MENU_COUNT - 1))
                }
                _ => {}
            },
            ModalState::Settings(sm) => match key.code {
                KeyCode::Esc => next_modal = Some(ModalState::None),
                KeyCode::Tab => {
                    sm.set_tab((sm.tab + 1) % 3);
                }
                KeyCode::BackTab => {
                    sm.set_tab((sm.tab + 2) % 3);
                }
                KeyCode::Up => {
                    sm.step_field(-1);
                }
                KeyCode::Down => {
                    sm.step_field(1);
                }
                KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if sm.field == 10 => {
                    sm.desktop_notifications = !sm.desktop_notifications;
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
                KeyCode::Char(' ') | KeyCode::Right if sm.field == 6 => {
                    sm.theme = cycle_theme_id(&sm.theme, &self.custom_themes, true);
                }
                KeyCode::Left if sm.field == 6 => {
                    sm.theme = cycle_theme_id(&sm.theme, &self.custom_themes, false);
                }
                KeyCode::Char(' ')
                    if sm.field == 7
                        && (sm.banner_image.trim().is_empty()
                            || sm.banner_image.trim().to_ascii_lowercase().starts_with("preset:")) =>
                {
                    sm.banner_image = next_banner_preset(&sm.banner_image).to_string();
                }
                KeyCode::Right if sm.field == 7 => {
                    sm.banner_image = next_banner_preset(&sm.banner_image).to_string();
                }
                KeyCode::Left if sm.field == 7 => {
                    sm.banner_image = prev_banner_preset(&sm.banner_image).to_string();
                }
                KeyCode::Char(' ')
                    if sm.field == 8
                        && (sm.wallpaper_image.trim().is_empty()
                            || sm
                                .wallpaper_image
                                .trim()
                                .to_ascii_lowercase()
                                .starts_with("preset:")) =>
                {
                    sm.wallpaper_image = next_wallpaper_preset(&sm.wallpaper_image).to_string();
                }
                KeyCode::Right if sm.field == 8 => {
                    sm.wallpaper_image = next_wallpaper_preset(&sm.wallpaper_image).to_string();
                }
                KeyCode::Left if sm.field == 8 => {
                    sm.wallpaper_image = prev_wallpaper_preset(&sm.wallpaper_image).to_string();
                }
                KeyCode::Char(' ') if sm.field == 9 => {
                    sm.wallpaper_opacity = next_wallpaper_opacity(sm.wallpaper_opacity);
                }
                KeyCode::Right | KeyCode::Char('+') | KeyCode::Char('=') if sm.field == 9 => {
                    sm.wallpaper_opacity = sm.wallpaper_opacity.saturating_add(10).min(100);
                }
                KeyCode::Left | KeyCode::Char('-') | KeyCode::Char('_') if sm.field == 9 => {
                    sm.wallpaper_opacity = sm.wallpaper_opacity.saturating_sub(10).max(15);
                }
                KeyCode::Char('r') | KeyCode::Char('R')
                    if key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    if sm.is_field_modified(sm.field) {
                        let lbl = sm.reset_field_to_default(sm.field);
                        toast_msg = Some(format!("已重置「{lbl}」为默认（按 Enter 保存生效）"));
                    } else {
                        toast_msg = Some("当前选项已是默认值".to_string());
                    }
                }
                KeyCode::Char('o') | KeyCode::Char('O')
                    if key.modifiers.contains(KeyModifiers::CONTROL)
                        && (sm.field == 7 || sm.field == 8) =>
                {
                    do_pick_image = Some(if sm.field == 7 {
                        ImagePickerTarget::Banner
                    } else {
                        ImagePickerTarget::Wallpaper
                    });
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
                    7 => {
                        sm.banner_image.pop();
                    }
                    8 => {
                        sm.wallpaper_image.pop();
                    }
                    _ => {}
                },
                KeyCode::Char(c)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && !key.modifiers.contains(KeyModifiers::ALT) =>
                {
                    match sm.field {
                        0 => sm.workspace_dir.push(c),
                        3 => sm.custom_base_url.push(c),
                        4 => sm.custom_model.push(c),
                        5 => sm.custom_api_key_env.push(c),
                        7 => sm.banner_image.push(c),
                        8 => sm.wallpaper_image.push(c),
                        _ => {}
                    }
                }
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
                    KeyCode::Char(c)
                        if !key.modifiers.contains(KeyModifiers::CONTROL)
                            && !key.modifiers.contains(KeyModifiers::ALT) =>
                    {
                        input.push(c)
                    }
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
            ModalState::Help => match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::F(1) => {
                    next_modal = Some(ModalState::None);
                }
                KeyCode::Char('l') | KeyCode::Char('L') => {
                    do_open_changelog = true;
                }
                _ => {}
            },
            ModalState::CommandPalette {
                query,
                selected,
                scroll,
            } => {
                let entries = filter_palette_entries_with_mru(
                    &self.sessions,
                    active_session,
                    query,
                    &self.recent_palette_actions,
                );
                let len = entries.len();
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('p') | KeyCode::Char('P') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Char('u') if ctrl => {
                        query.clear();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Up => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + palette_list_h {
                                *scroll = *selected + 1 - palette_list_h;
                            }
                        }
                    }
                    KeyCode::Down => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + palette_list_h {
                                *scroll = *selected + 1 - palette_list_h;
                            }
                        }
                    }
                    KeyCode::PageUp => {
                        if len > 0 {
                            let step = palette_list_h.max(1);
                            *selected = selected.saturating_sub(step);
                            if *selected < *scroll {
                                *scroll = *selected;
                            }
                        }
                    }
                    KeyCode::PageDown => {
                        if len > 0 {
                            let step = palette_list_h.max(1);
                            *selected = (*selected + step).min(len - 1);
                            if *selected >= *scroll + palette_list_h {
                                *scroll = *selected + 1 - palette_list_h;
                            }
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(entry) = entries.get(*selected) {
                            exec_palette = Some(entry.action);
                        } else {
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Char(c) if !ctrl && !alt => {
                        query.push(c);
                        *selected = 0;
                        *scroll = 0;
                    }
                    _ => {}
                }
            }
            ModalState::ScrollbackSearch {
                query,
                only_anchors,
                selected,
                scroll,
                ..
            } => {
                let root = active_root.as_deref();
                let matches =
                    filter_scrollback_lines(&self.scrollback_cache, query, *only_anchors, root);
                let len = matches.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('l') | KeyCode::Char('L') if alt => {
                        *only_anchors = !*only_anchors;
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Char('a') | KeyCode::Char('A') if alt => {
                        if let Some(anchor) = matches
                            .get(*selected)
                            .and_then(|line| extract_first_anchor_from_line(line, root))
                        {
                            do_inject_anchor = Some(anchor);
                        } else {
                            toast_msg = Some("当前行未检测到 file:line 或 OSC 8 链接锚点".into());
                        }
                    }
                    KeyCode::Char('o') | KeyCode::Char('O') if alt => {
                        if let Some(OutputAnchor {
                            kind: OutputAnchorKind::Url(u),
                            ..
                        }) = matches
                            .get(*selected)
                            .and_then(|line| extract_first_anchor_from_line(line, root))
                        {
                            do_open_anchor_url = Some(u);
                        } else {
                            toast_msg = Some("当前行未检测到可打开的 HTTP/HTTPS 链接".into());
                        }
                    }
                    KeyCode::Char('g') | KeyCode::Char('G') if alt => {
                        if let Some(anchor) = matches
                            .get(*selected)
                            .and_then(|line| extract_first_anchor_from_line(line, root))
                        {
                            match anchor.kind {
                                OutputAnchorKind::FileLocation { path, line, .. } => {
                                    do_jump_diff_anchor = Some((path, line));
                                }
                                OutputAnchorKind::Url(u) => {
                                    do_open_anchor_url = Some(u);
                                }
                            }
                        } else {
                            toast_msg = Some("当前行未检测到可跳转的文件或链接锚点".into());
                        }
                    }
                    KeyCode::Char('c') | KeyCode::Char('C') if alt => {
                        if let Some(line) = matches.get(*selected) {
                            copy_to_clipboard_osc52(&line.text);
                            toast_msg = Some(format!("已复制第 {} 行输出", line.line_no));
                        }
                    }
                    KeyCode::Char('i') | KeyCode::Char('I') if alt => {
                        if let Some(line) = matches.get(*selected) {
                            do_inject_sb = Some((line.line_no, line.text.clone()));
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        query.clear();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Up => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + sb_list_h {
                                *scroll = *selected + 1 - sb_list_h;
                            }
                        }
                    }
                    KeyCode::Down => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + sb_list_h {
                                *scroll = *selected + 1 - sb_list_h;
                            }
                        }
                    }
                    KeyCode::PageUp => {
                        if len > 0 {
                            *selected = selected.saturating_sub(sb_list_h);
                            *scroll = (*scroll).min(*selected);
                        }
                    }
                    KeyCode::PageDown => {
                        if len > 0 {
                            *selected = (*selected + sb_list_h).min(len - 1);
                            if *selected >= *scroll + sb_list_h {
                                *scroll = *selected + 1 - sb_list_h;
                            }
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(line) = matches.get(*selected) {
                            jump_sb = Some((*line).clone());
                        } else {
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) && !alt => {
                        query.push(c);
                        *selected = 0;
                        *scroll = 0;
                    }
                    _ => {}
                }
            }
            ModalState::ImportConversation {
                query,
                harness_filter,
                selected,
                scroll,
                ..
            } => {
                let hf = import_filter_harness(*harness_filter);
                let matches =
                    filter_importable_conversations(&self.import_candidates, query, hf);
                let len = matches.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('i') | KeyCode::Char('I') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Tab => {
                        *harness_filter = (*harness_filter + 1) % IMPORT_FILTER_LABELS.len();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::BackTab => {
                        *harness_filter = (*harness_filter + IMPORT_FILTER_LABELS.len() - 1)
                            % IMPORT_FILTER_LABELS.len();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Up => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + imp_list_h {
                                *scroll = *selected + 1 - imp_list_h;
                            }
                        }
                    }
                    KeyCode::Down => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + imp_list_h {
                                *scroll = *selected + 1 - imp_list_h;
                            }
                        }
                    }
                    KeyCode::PageUp => {
                        if len > 0 {
                            *selected = selected.saturating_sub(imp_list_h);
                            *scroll = (*scroll).min(*selected);
                        }
                    }
                    KeyCode::PageDown => {
                        if len > 0 {
                            *selected = (*selected + imp_list_h).min(len - 1);
                            if *selected >= *scroll + imp_list_h {
                                *scroll = *selected + 1 - imp_list_h;
                            }
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(conv) = matches.get(*selected) {
                            do_import_conv = Some((*conv).clone());
                        } else if !query.trim().is_empty() {
                            do_import_raw = Some((query.clone(), hf));
                        } else {
                            toast_msg = Some("暂无可导入会话，请粘贴 .jsonl 路径或 Session ID".to_string());
                        }
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) && !alt => {
                        query.push(c);
                        *selected = 0;
                        *scroll = 0;
                    }
                    _ => {}
                }
            }
            ModalState::SwarmMonitor {
                filter,
                selected,
                scroll,
                ..
            } => {
                let matches = filter_swarm_entries(&self.swarm_entries, *filter);
                let len = matches.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('w') | KeyCode::Char('W') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                        *filter = (*filter + 1) % swarm::SWARM_FILTER_LABELS.len();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                        *filter = (*filter + swarm::SWARM_FILTER_LABELS.len() - 1)
                            % swarm::SWARM_FILTER_LABELS.len();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + swarm_list_h {
                                *scroll = *selected + 1 - swarm_list_h;
                            }
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + swarm_list_h {
                                *scroll = *selected + 1 - swarm_list_h;
                            }
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(entry) = matches.get(*selected) {
                            do_takeover = Some(entry.target.clone());
                        } else {
                            toast_msg = Some("当前筛选下暂无可接管的 Agent".to_string());
                        }
                    }
                    KeyCode::Char('v') | KeyCode::Char('V') => {
                        if let Some(entry) = matches.get(*selected) {
                            do_split_swarm = Some(entry.target.clone());
                        } else {
                            toast_msg = Some("当前筛选下暂无可分屏对比的 Agent".to_string());
                        }
                    }
                    KeyCode::Char('i') | KeyCode::Char('I') => {
                        if let Some(entry) = matches.get(*selected) {
                            do_handoff_swarm = Some(entry.target.clone());
                        } else {
                            toast_msg = Some("当前筛选下暂无可注入输出的 Agent".to_string());
                        }
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') => {
                        do_refresh_swarm = true;
                    }
                    KeyCode::Char('z') | KeyCode::Char('Z') => {
                        if let Some(entry) = matches.get(*selected) {
                            if let SwarmTarget::Managed(idx) = entry.target {
                                do_sleep_idx = Some(idx);
                            } else {
                                toast_msg = Some("外部进程不受 Qcin 托管，无法直接休眠".to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
            ModalState::MediaPreview {
                selected, scroll, ..
            } => {
                let len = self.media_candidates.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('v') | KeyCode::Char('V') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + media_list_h {
                                *scroll = *selected + 1 - media_list_h;
                            }
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + media_list_h {
                                *scroll = *selected + 1 - media_list_h;
                            }
                        }
                    }
                    KeyCode::Char('s') | KeyCode::Char('S') => {
                        do_capture_shot = true;
                    }
                    KeyCode::Char('w') | KeyCode::Char('W') => {
                        do_set_wallpaper_selected = Some(*selected);
                    }
                    KeyCode::Char('b') | KeyCode::Char('B') => {
                        do_set_banner_selected = Some(*selected);
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') => {
                        do_refresh_media = true;
                    }
                    _ => {}
                }
            }
            ModalState::GitDiff {
                selected,
                file_scroll,
                diff_scroll,
                log_mode,
                commit_input,
                discard_confirm,
                ..
            } => {
                let is_log = *log_mode;
                let len = if is_log {
                    self.git_commits.len()
                } else {
                    self.git_diff.files.len()
                };
                let diff_len = self.git_diff_lines.len();
                let max_diff_scroll = diff_len.saturating_sub(gd_diff_h);
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                if let Some(msg) = commit_input.as_mut() {
                    match key.code {
                        KeyCode::Esc => *commit_input = None,
                        KeyCode::Char('d') | KeyCode::Char('D') if alt => {
                            next_modal = Some(ModalState::None);
                        }
                        KeyCode::Enter => {
                            if msg.trim().is_empty() {
                                do_git_diff_toast = Some("提交说明不能为空");
                            } else {
                                do_commit_git_diff = Some(msg.clone());
                            }
                        }
                        KeyCode::Backspace => {
                            msg.pop();
                        }
                        KeyCode::Char(c) if !alt && !ctrl => {
                            msg.push(c);
                        }
                        _ => {}
                    }
                } else if let Some(target_path) = discard_confirm.clone() {
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                            *discard_confirm = None;
                        }
                        KeyCode::Char('d') | KeyCode::Char('D') if alt => {
                            next_modal = Some(ModalState::None);
                        }
                        KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                            do_discard_git_diff = Some(target_path);
                        }
                        _ => {}
                    }
                } else {
                    match key.code {
                        KeyCode::Esc => next_modal = Some(ModalState::None),
                        KeyCode::Char('d') | KeyCode::Char('D') if alt => {
                            next_modal = Some(ModalState::None);
                        }
                        KeyCode::Char('l') | KeyCode::Char('L') => {
                            do_toggle_git_log_mode = true;
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if len > 0 {
                                *selected = (*selected + len - 1) % len;
                                if *selected < *file_scroll {
                                    *file_scroll = *selected;
                                } else if *selected >= *file_scroll + gd_list_h {
                                    *file_scroll = *selected + 1 - gd_list_h;
                                }
                                *diff_scroll = 0;
                                if is_log {
                                    do_load_git_commit_idx = Some(*selected);
                                } else {
                                    do_load_git_diff_idx = Some(*selected);
                                }
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if len > 0 {
                                *selected = (*selected + 1) % len;
                                if *selected < *file_scroll {
                                    *file_scroll = *selected;
                                } else if *selected >= *file_scroll + gd_list_h {
                                    *file_scroll = *selected + 1 - gd_list_h;
                                }
                                *diff_scroll = 0;
                                if is_log {
                                    do_load_git_commit_idx = Some(*selected);
                                } else {
                                    do_load_git_diff_idx = Some(*selected);
                                }
                            }
                        }
                        KeyCode::PageUp | KeyCode::Char('K') => {
                            let step = (gd_diff_h / 2).max(3);
                            *diff_scroll = diff_scroll.saturating_sub(step);
                        }
                        KeyCode::PageDown | KeyCode::Char('J') | KeyCode::Char(' ') => {
                            let step = (gd_diff_h / 2).max(3);
                            *diff_scroll = (*diff_scroll + step).min(max_diff_scroll);
                        }
                        KeyCode::Home => {
                            *diff_scroll = 0;
                        }
                        KeyCode::End => {
                            *diff_scroll = max_diff_scroll;
                        }
                        KeyCode::Char('n') | KeyCode::Char(']') => {
                            let hunks = git_diff_hunk_offsets(&self.git_diff_lines);
                            if let Some(next) = next_hunk_scroll(&hunks, *diff_scroll, max_diff_scroll) {
                                *diff_scroll = next;
                            }
                        }
                        KeyCode::Char('p') | KeyCode::Char('[') => {
                            let hunks = git_diff_hunk_offsets(&self.git_diff_lines);
                            if let Some(prev) = prev_hunk_scroll(&hunks, *diff_scroll, max_diff_scroll) {
                                *diff_scroll = prev;
                            }
                        }
                        KeyCode::Char('h') | KeyCode::Char('H') if !alt && len > 0 => {
                            do_review_git_hunk = Some((*selected, *diff_scroll, is_log));
                            next_modal = Some(ModalState::None);
                        }
                        KeyCode::Char('a') if !alt && !is_log && len > 0 => {
                            do_stage_git_hunk = Some((*selected, *diff_scroll));
                        }
                        KeyCode::Char('A') if !is_log && !self.git_diff.files.is_empty() => {
                            let all_rels: Vec<String> = self
                                .git_diff
                                .files
                                .iter()
                                .map(|f| f.path.clone())
                                .collect();
                            do_inject_rel_files = Some(all_rels);
                            next_modal = Some(ModalState::None);
                        }
                        KeyCode::Char('r') | KeyCode::Char('R') => {
                            do_refresh_git_diff = true;
                        }
                        KeyCode::Char('s') if !is_log && len > 0 => {
                            do_stage_git_diff_idx = Some(*selected);
                        }
                        KeyCode::Char('S') if !is_log && len > 0 => {
                            do_stage_all_git_diff = true;
                        }
                        KeyCode::Char('m') | KeyCode::Char('M') if !is_log => {
                            if self.git_diff.files.iter().any(|f| f.staged && !f.untracked) {
                                *commit_input = Some(String::new());
                            } else {
                                do_git_diff_toast = Some("暂无已暂存文件，请先按 s 暂存或 S 全暂存");
                            }
                        }
                        KeyCode::Char('g') | KeyCode::Char('G') if !alt && !is_log => {
                            do_draft_staged_pr = true;
                        }
                        KeyCode::Char('d') | KeyCode::Char('D') if !alt && !is_log && len > 0 => {
                            if let Some(f) = self.git_diff.files.get(*selected) {
                                *discard_confirm = Some(GitDiscardTarget::File(f.path.clone()));
                            }
                        }
                        KeyCode::Char('x') | KeyCode::Char('X') if !alt && !is_log && len > 0 => {
                            if let Some(f) = self.git_diff.files.get(*selected) {
                                if f.untracked {
                                    do_git_diff_toast = Some("未跟踪文件无差异块，请按 d 丢弃整文件");
                                } else if git_diff_hunk_offsets(&self.git_diff_lines).is_empty() {
                                    do_git_diff_toast = Some("当前文件暂无可丢弃的差异块");
                                } else {
                                    *discard_confirm = Some(GitDiscardTarget::Hunk {
                                        path: f.path.clone(),
                                        scroll: *diff_scroll,
                                    });
                                }
                            }
                        }
                        KeyCode::Char('c') | KeyCode::Char('C') if len > 0 => {
                            if is_log {
                                do_copy_git_commit_idx = Some(*selected);
                            } else {
                                do_copy_git_diff_idx = Some(*selected);
                            }
                        }
                        KeyCode::Enter if len > 0 => {
                            if is_log {
                                do_inject_git_commit_idx = Some(*selected);
                            } else {
                                do_inject_git_diff_idx = Some(*selected);
                            }
                            next_modal = Some(ModalState::None);
                        }
                        _ => {}
                    }
                }
            }
            ModalState::AttachFolder {
                input,
                selected,
                scroll,
                ..
            } => {
                let len = self.dir_candidates.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('o') | KeyCode::Char('O') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Up => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + af_list_h {
                                *scroll = *selected + 1 - af_list_h;
                            }
                        }
                    }
                    KeyCode::Down => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + af_list_h {
                                *scroll = *selected + 1 - af_list_h;
                            }
                        }
                    }
                    KeyCode::Tab | KeyCode::Right => {
                        if let Some(c) = self.dir_candidates.get(*selected) {
                            let mut next = c.path.to_string_lossy().into_owned();
                            if !next.ends_with('/') && !next.ends_with('\\') {
                                next.push(std::path::MAIN_SEPARATOR);
                            }
                            *input = next.clone();
                            *selected = 0;
                            *scroll = 0;
                            do_refresh_dir_input = Some(next);
                        }
                    }
                    KeyCode::Enter => {
                        let candidate = expand_tilde_path(input);
                        if candidate.is_dir() {
                            do_attach_dir = Some(candidate);
                            next_modal = Some(ModalState::None);
                        } else if let Some(c) = self.dir_candidates.get(*selected) {
                            do_attach_dir = Some(c.path.clone());
                            next_modal = Some(ModalState::None);
                        } else {
                            toast_msg = Some(format!("目录不存在: {}", input.trim()));
                        }
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        *selected = 0;
                        *scroll = 0;
                        do_refresh_dir_input = Some(input.clone());
                    }
                    KeyCode::Char('u') if ctrl => {
                        input.clear();
                        *selected = 0;
                        *scroll = 0;
                        do_refresh_dir_input = Some(String::new());
                    }
                    KeyCode::Char(c) if !ctrl && !alt => {
                        input.push(c);
                        *selected = 0;
                        *scroll = 0;
                        do_refresh_dir_input = Some(input.clone());
                    }
                    _ => {}
                }
            }
            ModalState::FilePicker {
                query,
                selected,
                scroll,
                picked,
                ..
            } => {
                let filtered = filter_project_files(&self.project_files, query);
                let len = filtered.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('a') | KeyCode::Char('A') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Tab => {
                        if let Some(rel) = filtered.get(*selected) {
                            toggle_picked_file(picked, rel);
                            if len > 1 && *selected + 1 < len {
                                *selected += 1;
                                if *selected >= *scroll + fp_list_h {
                                    *scroll = *selected + 1 - fp_list_h;
                                }
                            }
                        }
                    }
                    KeyCode::Char(' ') if alt => {
                        if let Some(rel) = filtered.get(*selected) {
                            toggle_picked_file(picked, rel);
                        }
                    }
                    KeyCode::Char('x') | KeyCode::Char('X') if alt => {
                        picked.clear();
                    }
                    KeyCode::Char('c') | KeyCode::Char('C') if alt => {
                        if !picked.is_empty() {
                            do_copy_rel_files = Some(picked.clone());
                        } else if let Some(rel) = filtered.get(*selected) {
                            do_copy_rel_files = Some(vec![(*rel).to_string()]);
                        }
                    }
                    KeyCode::Up => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + fp_list_h {
                                *scroll = *selected + 1 - fp_list_h;
                            }
                        }
                    }
                    KeyCode::Down => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + fp_list_h {
                                *scroll = *selected + 1 - fp_list_h;
                            }
                        }
                    }
                    KeyCode::Enter => {
                        if !picked.is_empty() {
                            do_inject_rel_files = Some(picked.clone());
                            next_modal = Some(ModalState::None);
                        } else if let Some(rel) = filtered.get(*selected) {
                            do_inject_rel_files = Some(vec![(*rel).to_string()]);
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Char('u') if ctrl => {
                        query.clear();
                        *selected = 0;
                        *scroll = 0;
                    }
                    KeyCode::Char(c) if !ctrl && !alt => {
                        query.push(c);
                        *selected = 0;
                        *scroll = 0;
                    }
                    _ => {}
                }
            }
            ModalState::SnippetPicker {
                query,
                selected,
                scroll,
                creating,
                draft_title,
                draft_body,
                draft_focus,
                ..
            } => {
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                if *creating {
                    match key.code {
                        KeyCode::Esc => {
                            *creating = false;
                            draft_title.clear();
                            draft_body.clear();
                            *draft_focus = 0;
                        }
                        KeyCode::Tab | KeyCode::BackTab => {
                            *draft_focus = if *draft_focus == 0 { 1 } else { 0 };
                        }
                        KeyCode::Char('s') | KeyCode::Char('S') if ctrl => {
                            do_save_custom_snippet =
                                Some((draft_title.clone(), draft_body.clone()));
                        }
                        KeyCode::Enter if alt || ctrl => {
                            do_save_custom_snippet =
                                Some((draft_title.clone(), draft_body.clone()));
                        }
                        KeyCode::Enter => {
                            if *draft_focus == 0 {
                                *draft_focus = 1;
                            } else {
                                draft_body.push('\n');
                            }
                        }
                        KeyCode::Backspace => {
                            if *draft_focus == 0 {
                                draft_title.pop();
                            } else {
                                draft_body.pop();
                            }
                        }
                        KeyCode::Char('u') if ctrl => {
                            if *draft_focus == 0 {
                                draft_title.clear();
                            } else {
                                draft_body.clear();
                            }
                        }
                        KeyCode::Char(c) if !ctrl && !alt => {
                            if *draft_focus == 0 {
                                if !c.is_control() {
                                    draft_title.push(c);
                                }
                            } else if !c.is_control() || c == '\n' {
                                draft_body.push(c);
                            }
                        }
                        _ => {}
                    }
                } else {
                    let filtered = filter_snippets(&self.snippets, query);
                    let len = filtered.len();
                    if *selected >= len {
                        *selected = len.saturating_sub(1);
                    }
                    match key.code {
                        KeyCode::Esc => next_modal = Some(ModalState::None),
                        KeyCode::Char('s') | KeyCode::Char('S') if alt => {
                            next_modal = Some(ModalState::None);
                        }
                        KeyCode::Char('n') | KeyCode::Char('N') if alt => {
                            *creating = true;
                            draft_title.clear();
                            draft_body.clear();
                            *draft_focus = 0;
                        }
                        KeyCode::Char('d') | KeyCode::Char('D') if alt => {
                            if let Some(s) = filtered.get(*selected) {
                                do_delete_custom_snippet = Some((s.title.clone(), s.body.clone()));
                            }
                        }
                        KeyCode::Char('c') | KeyCode::Char('C') if alt => {
                            if let Some(s) = filtered.get(*selected) {
                                do_copy_snippet = Some((s.title.clone(), s.body.clone()));
                            }
                        }
                        KeyCode::Char('q') | KeyCode::Char('Q') if alt => {
                            if let Some(s) = filtered.get(*selected) {
                                do_queue_snippet = Some((s.title.clone(), s.body.clone()));
                                next_modal = Some(ModalState::None);
                            }
                        }
                        KeyCode::Char('b') | KeyCode::Char('B') if alt => {
                            if let Some(s) = filtered.get(*selected) {
                                do_broadcast_snippet = Some(s.body.clone());
                            }
                        }
                        KeyCode::Up => {
                            if len > 0 {
                                *selected = (*selected + len - 1) % len;
                                if *selected < *scroll {
                                    *scroll = *selected;
                                } else if *selected >= *scroll + sp_list_h {
                                    *scroll = *selected + 1 - sp_list_h;
                                }
                            }
                        }
                        KeyCode::Down => {
                            if len > 0 {
                                *selected = (*selected + 1) % len;
                                if *selected < *scroll {
                                    *scroll = *selected;
                                } else if *selected >= *scroll + sp_list_h {
                                    *scroll = *selected + 1 - sp_list_h;
                                }
                            }
                        }
                        KeyCode::Enter => {
                            if let Some(s) = filtered.get(*selected) {
                                do_inject_snippet = Some((s.title.clone(), s.body.clone()));
                                next_modal = Some(ModalState::None);
                            }
                        }
                        KeyCode::Backspace => {
                            query.pop();
                            *selected = 0;
                            *scroll = 0;
                        }
                        KeyCode::Char('u') if ctrl => {
                            query.clear();
                            *selected = 0;
                            *scroll = 0;
                        }
                        KeyCode::Char(c) if !ctrl && !alt => {
                            query.push(c);
                            *selected = 0;
                            *scroll = 0;
                        }
                        _ => {}
                    }
                }
            }
            ModalState::Broadcast {
                prompt,
                targets,
                auto_submit,
                queue_if_busy,
                selected,
                scroll,
                ..
            } => {
                let len = self.sessions.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('x') | KeyCode::Char('X') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') if alt => {
                        *auto_submit = !*auto_submit;
                    }
                    KeyCode::Char('e') | KeyCode::Char('E') if alt => {
                        *queue_if_busy = !*queue_if_busy;
                    }
                    KeyCode::Char('o') | KeyCode::Char('O') if alt => {
                        do_fill_broadcast_output = true;
                    }
                    KeyCode::Char('a') | KeyCode::Char('A') if alt => {
                        let live = select_broadcast_targets(&self.sessions, 0);
                        if targets.len() == live.len() && !live.is_empty() {
                            targets.clear();
                        } else {
                            *targets = live;
                        }
                    }
                    KeyCode::Char(' ') if alt => {
                        if len > 0 {
                            do_toggle_broadcast_idx = Some(*selected);
                        }
                    }
                    KeyCode::F(2) => {
                        if len > 0 {
                            do_toggle_broadcast_idx = Some(*selected);
                        }
                    }
                    KeyCode::Up => {
                        if len > 0 {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + bc_list_h {
                                *scroll = *selected + 1 - bc_list_h;
                            }
                        }
                    }
                    KeyCode::Down => {
                        if len > 0 {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + bc_list_h {
                                *scroll = *selected + 1 - bc_list_h;
                            }
                        }
                    }
                    KeyCode::Enter => {
                        if prompt.trim().is_empty() {
                            toast_msg = Some("请先输入要群发的指令".to_string());
                        } else if targets.is_empty() {
                            toast_msg = Some("请至少勾选一个目标 Agent (Alt+Space / 点击)".to_string());
                        } else {
                            do_broadcast_send = Some((
                                prompt.clone(),
                                targets.clone(),
                                *auto_submit,
                                *queue_if_busy,
                            ));
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Backspace => {
                        prompt.pop();
                    }
                    KeyCode::Char('u') if ctrl => {
                        prompt.clear();
                    }
                    KeyCode::Char(c) if !ctrl && !alt => {
                        prompt.push(c);
                    }
                    _ => {}
                }
            }
            ModalState::ForkSession {
                src_idx,
                harnesses,
                selected,
                use_worktree,
                carry_context,
                open_in_split,
                is_git_repo,
                ..
            } => {
                let len = harnesses.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('y') | KeyCode::Char('Y') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Char('w') | KeyCode::Char('W') | KeyCode::Char(' ') => {
                        if *is_git_repo {
                            *use_worktree = !*use_worktree;
                        }
                    }
                    KeyCode::Char('c') | KeyCode::Char('C') => {
                        *carry_context = !*carry_context;
                    }
                    KeyCode::Char('s') | KeyCode::Char('S') => {
                        *open_in_split = !*open_in_split;
                    }
                    KeyCode::Char('p') | KeyCode::Char('P') => {
                        if *is_git_repo {
                            do_prune_worktrees = Some(*src_idx);
                        }
                    }
                    KeyCode::Up | KeyCode::Char('k') if len > 0 => {
                        *selected = (*selected + len - 1) % len;
                    }
                    KeyCode::Down | KeyCode::Char('j') if len > 0 => {
                        *selected = (*selected + 1) % len;
                    }
                    KeyCode::Char(d @ '1'..='9') => {
                        let i = (d as u8 - b'1') as usize;
                        if let Some(h) = harnesses.get(i) {
                            do_fork_session = Some((
                                *src_idx,
                                h.clone(),
                                *use_worktree,
                                *carry_context,
                                *open_in_split,
                            ));
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(h) = harnesses.get(*selected) {
                            do_fork_session = Some((
                                *src_idx,
                                h.clone(),
                                *use_worktree,
                                *carry_context,
                                *open_in_split,
                            ));
                            next_modal = Some(ModalState::None);
                        }
                    }
                    _ => {}
                }
            }
            ModalState::PromptQueue {
                session_name,
                input,
                selected,
                scroll,
                editing_id,
                ..
            } => {
                let len = self.prompt_queues.pending_count(session_name);
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let list_h = prompt_queue_modal_rects(self.last_frame).list.height.max(1) as usize;
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let mut queue_mutated = false;
                match key.code {
                    KeyCode::Esc => {
                        if editing_id.is_some() {
                            *editing_id = None;
                            input.clear();
                            toast_msg = Some("已取消编辑".to_string());
                        } else {
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Char(';') if alt => next_modal = Some(ModalState::None),
                    KeyCode::Up if alt && len > 1 => {
                        if self.prompt_queues.move_up(session_name, *selected) {
                            queue_mutated = true;
                            *selected = selected.saturating_sub(1);
                            if *selected < *scroll {
                                *scroll = *selected;
                            }
                        }
                    }
                    KeyCode::Down if alt && len > 1 => {
                        if self.prompt_queues.move_down(session_name, *selected) {
                            queue_mutated = true;
                            *selected = (*selected + 1).min(len - 1);
                            if *selected >= *scroll + list_h {
                                *scroll = *selected + 1 - list_h;
                            }
                        }
                    }
                    KeyCode::Up if len > 0 => {
                        *selected = (*selected + len - 1) % len;
                        if *selected < *scroll {
                            *scroll = *selected;
                        } else if *selected >= *scroll + list_h {
                            *scroll = *selected + 1 - list_h;
                        }
                    }
                    KeyCode::Down if len > 0 => {
                        *selected = (*selected + 1) % len;
                        if *selected < *scroll {
                            *scroll = *selected;
                        } else if *selected >= *scroll + list_h {
                            *scroll = *selected + 1 - list_h;
                        }
                    }
                    KeyCode::Char('p') | KeyCode::Char('P') if ctrl => {
                        let paused = self.prompt_queues.toggle_pause(session_name);
                        queue_mutated = true;
                        toast_msg = Some(if paused {
                            "⏸ 已暂停该会话自动排队派发".to_string()
                        } else {
                            "● 已恢复自动排队派发".to_string()
                        });
                    }
                    KeyCode::Char('s') | KeyCode::Char('S') if ctrl => {
                        do_queue_send_now = Some(session_name.clone());
                    }
                    KeyCode::Char('e') | KeyCode::Char('E') if ctrl => {
                        if editing_id.is_some() {
                            *editing_id = None;
                            input.clear();
                            toast_msg = Some("已取消编辑".to_string());
                        } else if let Some(q) = self.prompt_queues.get(session_name, *selected) {
                            *editing_id = Some(q.id);
                            *input = q.text;
                            toast_msg = Some(format!(
                                "✎ 编辑第 {} 条（Enter 保存 · Esc 取消）",
                                *selected + 1
                            ));
                        }
                    }
                    KeyCode::Char('d') | KeyCode::Char('D') if ctrl => {
                        if len > 0 {
                            if let Some(removed) = self.prompt_queues.remove(session_name, *selected) {
                                queue_mutated = true;
                                if *editing_id == Some(removed.id) {
                                    *editing_id = None;
                                    input.clear();
                                }
                                let new_len = self.prompt_queues.pending_count(session_name);
                                *selected = (*selected).min(new_len.saturating_sub(1));
                                toast_msg = Some("已从队列移除".to_string());
                            }
                        }
                    }
                    KeyCode::Char('u') if ctrl => {
                        input.clear();
                    }
                    KeyCode::Backspace => {
                        if input.is_empty() && editing_id.is_none() && len > 0 {
                            if let Some(removed) = self.prompt_queues.remove(session_name, *selected) {
                                queue_mutated = true;
                                if *editing_id == Some(removed.id) {
                                    *editing_id = None;
                                }
                                let new_len = self.prompt_queues.pending_count(session_name);
                                *selected = (*selected).min(new_len.saturating_sub(1));
                            }
                        } else {
                            input.pop();
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(eid) = *editing_id {
                            if !input.trim().is_empty() {
                                let text = std::mem::take(input);
                                *editing_id = None;
                                if self.prompt_queues.update_text_by_id(session_name, eid, &text) {
                                    queue_mutated = true;
                                    toast_msg = Some("✓ 已原地更新队列指令".to_string());
                                } else if self.prompt_queues.enqueue(session_name, &text, now_secs()) {
                                    queue_mutated = true;
                                    toast_msg = Some("原指令已派发，已作为新指令入队".to_string());
                                } else {
                                    toast_msg = Some("队列已满（最多 32 条）".to_string());
                                }
                            } else {
                                toast_msg = Some("指令内容不能为空（Esc 取消编辑）".to_string());
                            }
                        } else if !input.trim().is_empty() {
                            let text = std::mem::take(input);
                            if self.prompt_queues.enqueue(session_name, &text, now_secs()) {
                                queue_mutated = true;
                                let cnt = self.prompt_queues.pending_count(session_name);
                                toast_msg = Some(format!("⏳ 已加入队列（共 {cnt} 条）"));
                            } else {
                                toast_msg = Some("队列已满（最多 32 条）".to_string());
                            }
                        } else if len > 0 {
                            do_queue_send_now = Some(session_name.clone());
                        }
                    }
                    KeyCode::Char(c) if !ctrl && !alt => {
                        input.push(c);
                    }
                    _ => {}
                }
                if queue_mutated {
                    let _ = self
                        .prompt_queues
                        .save_to_path(&QcinConfig::prompt_queues_path());
                }
            }
            ModalState::CodeBlocks {
                selected,
                scroll,
                preview_scroll,
                ..
            } => {
                let len = self.code_blocks.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('r') | KeyCode::Char('R') if alt => {
                        next_modal = Some(ModalState::None);
                    }
                    KeyCode::Up | KeyCode::Char('k') if len > 0 => {
                        *selected = (*selected + len - 1) % len;
                        *preview_scroll = 0;
                        if *selected < *scroll {
                            *scroll = *selected;
                        } else if *selected >= *scroll + cb_list_h {
                            *scroll = *selected + 1 - cb_list_h;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') if len > 0 => {
                        *selected = (*selected + 1) % len;
                        *preview_scroll = 0;
                        if *selected < *scroll {
                            *scroll = *selected;
                        } else if *selected >= *scroll + cb_list_h {
                            *scroll = *selected + 1 - cb_list_h;
                        }
                    }
                    KeyCode::PageUp => {
                        *preview_scroll = preview_scroll.saturating_sub(8);
                    }
                    KeyCode::PageDown => {
                        *preview_scroll = preview_scroll.saturating_add(8);
                    }
                    KeyCode::Enter | KeyCode::Char('c') | KeyCode::Char('C') => {
                        if let Some(b) = self.code_blocks.get(*selected) {
                            do_copy_code_block = Some((b.lang.clone(), b.body.clone()));
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Char('t') | KeyCode::Char('T') => {
                        if let Some(b) = self.code_blocks.get(*selected) {
                            do_shell_code_block = Some(b.body.clone());
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Char('i') | KeyCode::Char('I') => {
                        if let Some(b) = self.code_blocks.get(*selected) {
                            do_inject_code_block = Some((b.lang.clone(), b.body.clone()));
                            next_modal = Some(ModalState::None);
                        }
                    }
                    KeyCode::Char('s') | KeyCode::Char('S') => {
                        if let Some(b) = self.code_blocks.get(*selected) {
                            do_save_code_block = Some((b.lang.clone(), b.body.clone()));
                        }
                    }
                    KeyCode::Char('a') | KeyCode::Char('A') => {
                        let root = active_root.as_deref();
                        if let Some(anchor) = self
                            .code_blocks
                            .get(*selected)
                            .and_then(|b| extract_first_anchor_from_block(&b.body, root))
                        {
                            do_inject_anchor = Some(anchor);
                        } else {
                            toast_msg = Some("当前代码块未检测到 file:line 或 URL 锚点".into());
                        }
                    }
                    KeyCode::Char('g') | KeyCode::Char('G') => {
                        let root = active_root.as_deref();
                        if let Some((path, ln)) = self
                            .code_blocks
                            .get(*selected)
                            .and_then(|b| extract_first_anchor_from_block(&b.body, root))
                            .and_then(|a| a.file_location().map(|(p, l)| (p.to_string(), l)))
                        {
                            do_jump_diff_anchor = Some((path, ln));
                        } else {
                            toast_msg = Some("当前代码块未检测到可跳转的 file:line 文件锚点".into());
                        }
                    }
                    _ => {}
                }
            }
            ModalState::Changelog {
                query,
                selected,
                list_scroll,
                detail_scroll,
                ..
            } => {
                let filtered = changelog::filter_releases(changelog::releases(), query);
                let len = filtered.len();
                if *selected >= len {
                    *selected = len.saturating_sub(1);
                }
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                match key.code {
                    KeyCode::Esc => next_modal = Some(ModalState::None),
                    KeyCode::Char('c') | KeyCode::Char('C') if ctrl => {
                        if let Some(rel) = filtered.get(*selected) {
                            do_copy_changelog = Some((
                                rel.version.clone(),
                                changelog::format_release_markdown(rel),
                            ));
                        }
                    }
                    KeyCode::Up if alt => {
                        *detail_scroll = detail_scroll.saturating_sub(3);
                    }
                    KeyCode::Down if alt => {
                        *detail_scroll = detail_scroll.saturating_add(3);
                    }
                    KeyCode::Up if len > 0 => {
                        *selected = (*selected + len - 1) % len;
                        *detail_scroll = 0;
                        if *selected < *list_scroll {
                            *list_scroll = *selected;
                        } else if *selected >= *list_scroll + cl_list_h {
                            *list_scroll = *selected + 1 - cl_list_h;
                        }
                    }
                    KeyCode::Down if len > 0 => {
                        *selected = (*selected + 1) % len;
                        *detail_scroll = 0;
                        if *selected < *list_scroll {
                            *list_scroll = *selected;
                        } else if *selected >= *list_scroll + cl_list_h {
                            *list_scroll = *selected + 1 - cl_list_h;
                        }
                    }
                    KeyCode::PageUp => {
                        *detail_scroll = detail_scroll.saturating_sub(8);
                    }
                    KeyCode::PageDown => {
                        *detail_scroll = detail_scroll.saturating_add(8);
                    }
                    KeyCode::Backspace => {
                        query.pop();
                        *selected = 0;
                        *list_scroll = 0;
                        *detail_scroll = 0;
                    }
                    KeyCode::Char(c) if !ctrl && !alt => {
                        query.push(c);
                        *selected = 0;
                        *list_scroll = 0;
                        *detail_scroll = 0;
                    }
                    _ => {}
                }
            }
            ModalState::WorkspaceProfiles {
                query,
                selected,
                scroll,
                saving,
                draft_name,
                ..
            } => {
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                if *saving {
                    match key.code {
                        KeyCode::Esc => {
                            *saving = false;
                            draft_name.clear();
                        }
                        KeyCode::Enter => {
                            let name = draft_name.trim().to_string();
                            if !name.is_empty() {
                                do_save_profile = Some(name);
                                *saving = false;
                                draft_name.clear();
                                *selected = 0;
                                *scroll = 0;
                            } else {
                                toast_msg = Some("请输入阵型快照名称".to_string());
                            }
                        }
                        KeyCode::Backspace => {
                            draft_name.pop();
                        }
                        KeyCode::Char(c) if !ctrl && !alt => {
                            draft_name.push(c);
                        }
                        _ => {}
                    }
                } else {
                    let filtered = filter_workspace_profiles(&self.profiles, query);
                    let len = filtered.len();
                    if *selected >= len {
                        *selected = len.saturating_sub(1);
                    }
                    let list_h = profile_modal_rects(self.last_frame).list.height.max(1) as usize;
                    match key.code {
                        KeyCode::Esc => next_modal = Some(ModalState::None),
                        KeyCode::Char('0') if alt => next_modal = Some(ModalState::None),
                        KeyCode::Up if len > 0 => {
                            *selected = (*selected + len - 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + list_h {
                                *scroll = *selected + 1 - list_h;
                            }
                        }
                        KeyCode::Down if len > 0 => {
                            *selected = (*selected + 1) % len;
                            if *selected < *scroll {
                                *scroll = *selected;
                            } else if *selected >= *scroll + list_h {
                                *scroll = *selected + 1 - list_h;
                            }
                        }
                        KeyCode::Enter => {
                            if let Some((_, p)) = filtered.get(*selected) {
                                do_restore_profile = Some((*p).clone());
                                next_modal = Some(ModalState::None);
                            }
                        }
                        KeyCode::Char('s') | KeyCode::Char('S') | KeyCode::Char('n') | KeyCode::Char('N')
                            if alt =>
                        {
                            *saving = true;
                            *draft_name = default_prof_name.clone();
                        }
                        KeyCode::Char('u') | KeyCode::Char('U') if alt => {
                            if let Some((_, p)) = filtered.get(*selected) {
                                do_save_profile = Some(p.name.clone());
                            }
                        }
                        KeyCode::Delete => {
                            if let Some((_, p)) = filtered.get(*selected) {
                                do_delete_profile = Some(p.name.clone());
                            }
                        }
                        KeyCode::Char('d') | KeyCode::Char('D') if alt => {
                            if let Some((_, p)) = filtered.get(*selected) {
                                do_delete_profile = Some(p.name.clone());
                            }
                        }
                        KeyCode::Backspace => {
                            query.pop();
                            *selected = 0;
                            *scroll = 0;
                        }
                        KeyCode::Char(c) if !ctrl && !alt => {
                            query.push(c);
                            *selected = 0;
                            *scroll = 0;
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(m) = next_modal {
            self.modal = m;
        }
        if let Some(name) = do_save_profile {
            self.save_current_profile(&name);
        }
        if let Some(profile) = do_restore_profile {
            self.apply_workspace_profile(&profile);
        }
        if let Some(name) = do_delete_profile {
            self.delete_workspace_profile_by_name(&name);
        }
        if let Some(sm) = save_sm {
            self.save_settings_modal(&sm);
        }
        if let Some((idx, action)) = exec_ctx {
            self.execute_context_action(idx, action);
        }
        if let Some(action) = exec_palette {
            self.execute_palette_action(action);
        }
        if let Some(line) = jump_sb {
            self.jump_scrollback_match(&line);
        }
        if let Some((line_no, text)) = do_inject_sb {
            self.inject_text_to_active(&text, &format!("第 {line_no} 行回滚输出"));
        }
        if let Some(anchor) = do_inject_anchor {
            self.inject_output_anchor(&anchor);
        }
        if let Some((path, ln)) = do_jump_diff_anchor {
            let _ = self.open_git_diff_modal_for_file(&path, ln);
        }
        if let Some(url) = do_open_anchor_url {
            self.open_anchor_url(&url);
        }
        if let Some(conv) = do_import_conv {
            self.import_conversation(conv);
        }
        if let Some((raw, hf)) = do_import_raw {
            self.import_from_raw_target(&raw, hf, None);
        }
        if let Some(idx) = do_delete {
            self.delete_session(idx);
        }
        if let Some(target) = do_takeover {
            self.takeover_swarm_target(target);
        }
        if let Some(target) = do_split_swarm {
            self.split_compare_swarm_target(&target);
        }
        if let Some(target) = do_handoff_swarm {
            self.handoff_swarm_target_output(&target);
        }
        if let Some(idx) = do_sleep_idx {
            if self.sleep_session(idx) {
                self.refresh_swarm_entries();
            }
        }
        if do_refresh_swarm {
            self.refresh_swarm_entries();
            self.set_toast(format!("已刷新 Swarm ({} 个 Agent)", self.swarm_entries.len()));
        }
        if do_capture_shot {
            self.capture_and_preview_screenshot();
        }
        if do_refresh_media {
            self.refresh_media_candidates();
            self.active_kitty_image = None;
            self.media_halfblock = None;
            self.set_toast(format!("已刷新图片列表 ({} 张)", self.media_candidates.len()));
        }
        if let Some(idx) = do_set_banner_selected {
            if let Some(cand) = self.media_candidates.get(idx) {
                let spec = cand.path.to_string_lossy().to_string();
                self.set_banner_spec(&spec);
            } else {
                self.set_toast("当前无选中图片");
            }
        }
        if let Some(idx) = do_set_wallpaper_selected {
            if let Some(cand) = self.media_candidates.get(idx) {
                let spec = cand.path.to_string_lossy().to_string();
                self.set_wallpaper_spec(&spec);
            } else {
                self.set_toast("当前无选中图片");
            }
        }
        if let Some(target) = do_pick_image {
            self.open_system_image_picker(target);
        }
        if let Some(idx) = do_load_git_diff_idx {
            self.load_selected_git_diff_lines(idx);
        }
        if do_toggle_git_log_mode {
            self.toggle_git_diff_log_mode();
        }
        if let Some(idx) = do_load_git_commit_idx {
            self.load_selected_git_commit_lines(idx);
        }
        if do_refresh_git_diff {
            let (cur_sel, is_log) = match self.modal {
                ModalState::GitDiff {
                    selected, log_mode, ..
                } => (selected, log_mode),
                _ => (0, false),
            };
            let sel = if is_log {
                self.refresh_git_commits(cur_sel)
            } else {
                self.refresh_git_diff(cur_sel)
            };
            if let ModalState::GitDiff {
                selected,
                diff_scroll,
                ..
            } = &mut self.modal
            {
                *selected = sel;
                *diff_scroll = 0;
            }
            if is_log {
                self.set_toast(format!("已刷新提交历史 ({} 条)", self.git_commits.len()));
            } else {
                self.set_toast(format!("已刷新 Git 变更 ({} 文件)", self.git_diff.files.len()));
            }
        }
        if let Some(idx) = do_copy_git_commit_idx {
            self.copy_selected_git_commit_sha(idx);
        }
        if let Some(idx) = do_inject_git_commit_idx {
            self.inject_git_commit_ref(idx);
        }
        if let Some(idx) = do_copy_git_diff_idx {
            self.copy_selected_git_diff_path(idx);
        }
        if let Some(idx) = do_inject_git_diff_idx {
            self.inject_git_diff_file_ref(idx);
        }
        if let Some((idx, scroll, is_log)) = do_review_git_hunk {
            self.inject_active_git_hunk_review(idx, scroll, is_log);
        }
        if let Some((idx, scroll)) = do_stage_git_hunk {
            self.toggle_stage_active_git_hunk(idx, scroll);
        }
        if let Some(idx) = do_stage_git_diff_idx {
            self.toggle_stage_git_diff_file(idx);
        }
        if do_draft_staged_pr {
            self.inject_staged_commit_pr_prompt();
        }
        if do_stage_all_git_diff {
            let cur_sel = match self.modal {
                ModalState::GitDiff { selected, .. } => selected,
                _ => 0,
            };
            self.stage_all_git_diff_files(cur_sel);
        }
        if let Some(msg) = do_commit_git_diff {
            self.execute_git_diff_commit(&msg);
        }
        if let Some(target_path) = do_discard_git_diff {
            self.execute_git_diff_discard(&target_path);
        }
        if let Some(tip) = do_git_diff_toast {
            self.set_toast(tip);
        }
        if let Some(inp) = do_refresh_dir_input {
            self.refresh_dir_candidates(&inp);
        }
        if let Some(dir) = do_attach_dir {
            self.attach_external_dir(&dir);
        }
        if let Some(rels) = do_inject_rel_files {
            self.inject_rel_file_refs(&rels);
        }
        if let Some(rels) = do_copy_rel_files {
            self.copy_rel_file_refs(&rels);
        }
        if let Some((title, body)) = do_inject_snippet {
            self.inject_text_to_active(&body, &title);
        }
        if let Some((title, body)) = do_queue_snippet {
            self.enqueue_snippet_to_active(&title, &body);
        }
        if let Some(body) = do_broadcast_snippet {
            self.open_broadcast_modal_with_prompt(body);
        }
        if let Some((title, body)) = do_copy_snippet {
            copy_to_clipboard_osc52(&body);
            self.set_toast(format!("已复制模板: {title}"));
        }
        if let Some((title, body)) = do_save_custom_snippet {
            if self.save_custom_snippet(&title, &body) {
                if let ModalState::SnippetPicker {
                    query,
                    selected,
                    scroll,
                    creating,
                    draft_title,
                    draft_body,
                    draft_focus,
                    ..
                } = &mut self.modal
                {
                    query.clear();
                    *selected = 0;
                    *scroll = 0;
                    *creating = false;
                    draft_title.clear();
                    draft_body.clear();
                    *draft_focus = 0;
                }
            }
        }
        if let Some((title, body)) = do_delete_custom_snippet {
            if self.delete_custom_snippet(&title, &body) {
                if let ModalState::SnippetPicker {
                    query,
                    selected,
                    scroll,
                    ..
                } = &mut self.modal
                {
                    let len = filter_snippets(&self.snippets, query).len();
                    if *selected >= len {
                        *selected = len.saturating_sub(1);
                    }
                    if *scroll > *selected {
                        *scroll = *selected;
                    }
                }
            }
        }
        if let Some(idx) = do_toggle_broadcast_idx {
            self.toggle_broadcast_target(idx);
        }
        if do_fill_broadcast_output {
            self.fill_broadcast_from_active_output();
        }
        if let Some((prompt, targets, auto_submit, queue_if_busy)) = do_broadcast_send {
            self.execute_broadcast(&prompt, &targets, auto_submit, queue_if_busy);
        }
        if let Some((src_idx, harness, use_wt, carry_ctx, open_split)) = do_fork_session {
            self.execute_fork_session(src_idx, &harness, use_wt, carry_ctx, open_split);
        }
        if let Some(slug) = do_queue_send_now {
            self.dispatch_queued_prompt_now(&slug);
        }
        if let Some(src_idx) = do_prune_worktrees {
            self.prune_fork_worktrees(src_idx);
        }
        if let Some((lang, body)) = do_copy_code_block {
            copy_to_clipboard_osc52(&body);
            self.set_toast(format!("已复制 [{lang}] 代码块 ({} 字节)", body.len()));
        }
        if let Some(body) = do_shell_code_block {
            self.send_code_to_subshell(&body);
        }
        if let Some((lang, body)) = do_inject_code_block {
            self.inject_text_to_active(&body, &format!("[{lang}] 代码块"));
        }
        if let Some((lang, body)) = do_save_code_block {
            let title = code_block_snippet_title(&lang, &body);
            self.save_custom_snippet(&title, &body);
        }
        if do_open_changelog {
            self.open_changelog_modal();
        }
        if let Some((ver, md)) = do_copy_changelog {
            copy_to_clipboard_osc52(&md);
            self.set_toast(format!("已复制 {ver} 更新日志"));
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
        // -5. SwarmMonitor modal mouse hover, filter pills, click takeover, scroll
        if let ModalState::SwarmMonitor {
            filter,
            selected,
            scroll,
            hover_target,
        } = self.modal
        {
            let ui::SwarmModalRects {
                modal,
                pills,
                list: list_rect,
                takeover_btn,
                split_btn,
                handoff_btn,
                refresh_btn,
                close_btn,
            } = swarm_modal_rects(self.last_frame);
            let matches: Vec<SwarmEntry> = filter_swarm_entries(&self.swarm_entries, filter)
                .into_iter()
                .cloned()
                .collect();
            let len = matches.len();
            let list_h = (list_rect.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let mut next_hover = None;
                    for (i, pill) in pills.iter().enumerate() {
                        if in_rect(*pill, mouse.column, mouse.row) {
                            next_hover = Some(i as u8);
                            break;
                        }
                    }
                    if next_hover.is_none() {
                        if in_rect(takeover_btn, mouse.column, mouse.row) {
                            next_hover = Some(10);
                        } else if in_rect(split_btn, mouse.column, mouse.row) {
                            next_hover = Some(13);
                        } else if in_rect(handoff_btn, mouse.column, mouse.row) {
                            next_hover = Some(14);
                        } else if in_rect(refresh_btn, mouse.column, mouse.row) {
                            next_hover = Some(11);
                        } else if in_rect(close_btn, mouse.column, mouse.row) {
                            next_hover = Some(12);
                        }
                    }
                    let mut next_sel = selected;
                    if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if idx < len {
                            next_sel = idx;
                        }
                    }
                    if next_sel != selected || next_hover != hover_target {
                        self.modal = ModalState::SwarmMonitor {
                            filter,
                            selected: next_sel,
                            scroll,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    for (i, pill) in pills.iter().enumerate() {
                        if in_rect(*pill, mouse.column, mouse.row) {
                            self.modal = ModalState::SwarmMonitor {
                                filter: i,
                                selected: 0,
                                scroll: 0,
                                hover_target: Some(i as u8),
                            };
                            return;
                        }
                    }
                    if in_rect(close_btn, mouse.column, mouse.row)
                        || !in_rect(modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(refresh_btn, mouse.column, mouse.row) {
                        self.refresh_swarm_entries();
                        self.set_toast(format!(
                            "已刷新 Swarm ({} 个 Agent)",
                            self.swarm_entries.len()
                        ));
                    } else if in_rect(takeover_btn, mouse.column, mouse.row) {
                        if let Some(entry) = matches.get(selected.min(len.saturating_sub(1))) {
                            self.takeover_swarm_target(entry.target.clone());
                        }
                    } else if in_rect(split_btn, mouse.column, mouse.row) {
                        if let Some(entry) = matches.get(selected.min(len.saturating_sub(1))) {
                            self.split_compare_swarm_target(&entry.target);
                        }
                    } else if in_rect(handoff_btn, mouse.column, mouse.row) {
                        if let Some(entry) = matches.get(selected.min(len.saturating_sub(1))) {
                            self.handoff_swarm_target_output(&entry.target);
                        }
                    } else if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if let Some(entry) = matches.get(idx) {
                            self.takeover_swarm_target(entry.target.clone());
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::SwarmMonitor {
                            filter,
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::SwarmMonitor {
                        filter,
                        selected: selected.max(ns),
                        scroll: ns,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -11. CodeBlocks modal mouse hover, click select/copy, send to subshell, wheel scroll
        if let ModalState::Changelog {
            query,
            selected,
            list_scroll,
            detail_scroll,
            hover_target,
        } = self.modal.clone()
        {
            let r = changelog_modal_rects(self.last_frame);
            let filtered = changelog::filter_releases(changelog::releases(), &query);
            let len = filtered.len();
            let list_h = (r.list.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.close_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::Changelog {
                            query,
                            selected,
                            list_scroll,
                            detail_scroll,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(r.close_btn, mouse.column, mouse.row)
                        || !in_rect(r.modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        if let Some(rel) = filtered.get(selected) {
                            let ver = rel.version.clone();
                            let md = changelog::format_release_markdown(rel);
                            copy_to_clipboard_osc52(&md);
                            self.set_toast(format!("已复制 {ver} 更新日志"));
                        }
                    } else if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = list_scroll + (mouse.row - r.list.y) as usize;
                        if idx < len {
                            self.modal = ModalState::Changelog {
                                query,
                                selected: idx,
                                list_scroll,
                                detail_scroll: 0,
                                hover_target,
                            };
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if in_rect(r.detail, mouse.column, mouse.row) {
                        self.modal = ModalState::Changelog {
                            query,
                            selected,
                            list_scroll,
                            detail_scroll: detail_scroll.saturating_sub(3),
                            hover_target,
                        };
                    } else if list_scroll > 0 {
                        let ns = list_scroll - 1;
                        self.modal = ModalState::Changelog {
                            query,
                            selected: selected.min(ns + list_h - 1),
                            list_scroll: ns,
                            detail_scroll: 0,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown => {
                    if in_rect(r.detail, mouse.column, mouse.row) {
                        self.modal = ModalState::Changelog {
                            query,
                            selected,
                            list_scroll,
                            detail_scroll: detail_scroll.saturating_add(3),
                            hover_target,
                        };
                    } else if list_scroll + list_h < len {
                        let ns = list_scroll + 1;
                        self.modal = ModalState::Changelog {
                            query,
                            selected: selected.max(ns),
                            list_scroll: ns,
                            detail_scroll: 0,
                            hover_target,
                        };
                    }
                }
                _ => {}
            }
            return;
        }

        // -11. CodeBlocks modal mouse hover, click select/copy, send to subshell, wheel scroll
        if let ModalState::CodeBlocks {
            selected,
            scroll,
            preview_scroll,
            hover_target,
        } = self.modal.clone()
        {
            let r = code_blocks_modal_rects(self.last_frame);
            let len = self.code_blocks.len();
            let list_h = (r.list.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(r.shell_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if in_rect(r.inject_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(r.save_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else if in_rect(r.anchor_btn, mouse.column, mouse.row) {
                        Some(15)
                    } else if in_rect(r.close_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::CodeBlocks {
                            selected,
                            scroll,
                            preview_scroll,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(r.close_btn, mouse.column, mouse.row)
                        || !in_rect(r.modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        if let Some(b) = self.code_blocks.get(selected) {
                            let lang = b.lang.clone();
                            let body = b.body.clone();
                            self.modal = ModalState::None;
                            copy_to_clipboard_osc52(&body);
                            self.set_toast(format!("已复制 [{lang}] 代码块 ({} 字节)", body.len()));
                        }
                    } else if in_rect(r.shell_btn, mouse.column, mouse.row) {
                        if let Some(b) = self.code_blocks.get(selected) {
                            let body = b.body.clone();
                            self.modal = ModalState::None;
                            self.send_code_to_subshell(&body);
                        }
                    } else if in_rect(r.inject_btn, mouse.column, mouse.row) {
                        if let Some(b) = self.code_blocks.get(selected) {
                            let lang = b.lang.clone();
                            let body = b.body.clone();
                            self.modal = ModalState::None;
                            self.inject_text_to_active(&body, &format!("[{lang}] 代码块"));
                        }
                    } else if in_rect(r.save_btn, mouse.column, mouse.row) {
                        if let Some(b) = self.code_blocks.get(selected) {
                            let title = code_block_snippet_title(&b.lang, &b.body);
                            let body = b.body.clone();
                            self.save_custom_snippet(&title, &body);
                        }
                    } else if in_rect(r.anchor_btn, mouse.column, mouse.row) {
                        let root = self.active_session_root();
                        if let Some(anchor) = self
                            .code_blocks
                            .get(selected)
                            .and_then(|b| extract_first_anchor_from_block(&b.body, root.as_deref()))
                        {
                            self.inject_output_anchor(&anchor);
                        } else {
                            self.set_toast("当前代码块未检测到 file:line 或 URL 锚点");
                        }
                    } else if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - r.list.y) as usize;
                        if idx < len {
                            if idx == selected {
                                let lang = self.code_blocks[idx].lang.clone();
                                let body = self.code_blocks[idx].body.clone();
                                self.modal = ModalState::None;
                                copy_to_clipboard_osc52(&body);
                                self.set_toast(format!(
                                    "已复制 [{lang}] 代码块 ({} 字节)",
                                    body.len()
                                ));
                            } else {
                                self.modal = ModalState::CodeBlocks {
                                    selected: idx,
                                    scroll,
                                    preview_scroll: 0,
                                    hover_target,
                                };
                            }
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if in_rect(r.preview, mouse.column, mouse.row) {
                        self.modal = ModalState::CodeBlocks {
                            selected,
                            scroll,
                            preview_scroll: preview_scroll.saturating_sub(3),
                            hover_target,
                        };
                    } else if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::CodeBlocks {
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            preview_scroll: 0,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown => {
                    if in_rect(r.preview, mouse.column, mouse.row) {
                        self.modal = ModalState::CodeBlocks {
                            selected,
                            scroll,
                            preview_scroll: preview_scroll.saturating_add(3),
                            hover_target,
                        };
                    } else if scroll + list_h < len {
                        let ns = scroll + 1;
                        self.modal = ModalState::CodeBlocks {
                            selected: selected.max(ns),
                            scroll: ns,
                            preview_scroll: 0,
                            hover_target,
                        };
                    }
                }
                _ => {}
            }
            return;
        }

        // -10. ForkSession modal mouse hover, worktree/handoff/split toggles, prune, click select/fork, cancel
        if let ModalState::ForkSession {
            src_idx,
            harnesses,
            selected,
            use_worktree,
            carry_context,
            open_in_split,
            is_git_repo,
            hover_target,
        } = self.modal.clone()
        {
            let r = fork_modal_rects(self.last_frame);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.fork_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(r.cancel_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if is_git_repo && in_rect(r.worktree_toggle_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else if in_rect(r.handoff_toggle_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(r.split_toggle_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else if is_git_repo && in_rect(r.prune_wt_btn, mouse.column, mouse.row) {
                        Some(15)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::ForkSession {
                            src_idx,
                            harnesses,
                            selected,
                            use_worktree,
                            carry_context,
                            open_in_split,
                            is_git_repo,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(r.cancel_btn, mouse.column, mouse.row)
                        || !in_rect(r.modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(r.worktree_toggle_btn, mouse.column, mouse.row) {
                        if is_git_repo {
                            self.modal = ModalState::ForkSession {
                                src_idx,
                                harnesses,
                                selected,
                                use_worktree: !use_worktree,
                                carry_context,
                                open_in_split,
                                is_git_repo,
                                hover_target,
                            };
                        } else {
                            self.set_toast("当前目录不是 Git 仓库，仅支持共享目录分叉");
                        }
                    } else if in_rect(r.handoff_toggle_btn, mouse.column, mouse.row) {
                        self.modal = ModalState::ForkSession {
                            src_idx,
                            harnesses,
                            selected,
                            use_worktree,
                            carry_context: !carry_context,
                            open_in_split,
                            is_git_repo,
                            hover_target,
                        };
                    } else if in_rect(r.split_toggle_btn, mouse.column, mouse.row) {
                        self.modal = ModalState::ForkSession {
                            src_idx,
                            harnesses,
                            selected,
                            use_worktree,
                            carry_context,
                            open_in_split: !open_in_split,
                            is_git_repo,
                            hover_target,
                        };
                    } else if is_git_repo && in_rect(r.prune_wt_btn, mouse.column, mouse.row) {
                        self.prune_fork_worktrees(src_idx);
                    } else if in_rect(r.fork_btn, mouse.column, mouse.row) {
                        if let Some(h) = harnesses.get(selected) {
                            self.modal = ModalState::None;
                            self.execute_fork_session(
                                src_idx,
                                h,
                                use_worktree,
                                carry_context,
                                open_in_split,
                            );
                        }
                    } else if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = (mouse.row - r.list.y) as usize;
                        if idx < harnesses.len() {
                            if idx == selected {
                                let h = harnesses[idx].clone();
                                self.modal = ModalState::None;
                                self.execute_fork_session(
                                    src_idx,
                                    &h,
                                    use_worktree,
                                    carry_context,
                                    open_in_split,
                                );
                            } else {
                                self.modal = ModalState::ForkSession {
                                    src_idx,
                                    harnesses,
                                    selected: idx,
                                    use_worktree,
                                    carry_context,
                                    open_in_split,
                                    is_git_repo,
                                    hover_target,
                                };
                            }
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        // -9.6. WorkspaceProfiles modal mouse hover, click buttons, row select, wheel scroll
        if let ModalState::WorkspaceProfiles {
            query,
            selected,
            scroll,
            saving,
            draft_name,
            hover_target,
        } = self.modal.clone()
        {
            let r = profile_modal_rects(self.last_frame);
            let filtered: Vec<WorkspaceProfile> = filter_workspace_profiles(&self.profiles, &query)
                .into_iter()
                .map(|(_, p)| p.clone())
                .collect();
            let len = filtered.len();
            let list_h = (r.list.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.restore_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if !saving && in_rect(r.save_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if !saving && in_rect(r.update_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else if !saving && in_rect(r.delete_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(r.close_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::WorkspaceProfiles {
                            query,
                            selected,
                            scroll,
                            saving,
                            draft_name,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if !in_rect(r.modal, mouse.column, mouse.row) {
                        self.modal = ModalState::None;
                    } else if in_rect(r.close_btn, mouse.column, mouse.row) {
                        if saving {
                            self.modal = ModalState::WorkspaceProfiles {
                                query,
                                selected,
                                scroll,
                                saving: false,
                                draft_name: String::new(),
                                hover_target,
                            };
                        } else {
                            self.modal = ModalState::None;
                        }
                    } else if in_rect(r.restore_btn, mouse.column, mouse.row) {
                        if saving {
                            let name = draft_name.trim().to_string();
                            if self.save_current_profile(&name) {
                                self.modal = ModalState::WorkspaceProfiles {
                                    query,
                                    selected: 0,
                                    scroll: 0,
                                    saving: false,
                                    draft_name: String::new(),
                                    hover_target,
                                };
                            }
                        } else if let Some(p) = filtered.get(selected) {
                            let cloned = p.clone();
                            self.modal = ModalState::None;
                            self.apply_workspace_profile(&cloned);
                        }
                    } else if !saving && in_rect(r.save_btn, mouse.column, mouse.row) {
                        let def = self.default_profile_name();
                        self.modal = ModalState::WorkspaceProfiles {
                            query,
                            selected,
                            scroll,
                            saving: true,
                            draft_name: def,
                            hover_target,
                        };
                    } else if !saving && in_rect(r.update_btn, mouse.column, mouse.row) {
                        if let Some(p) = filtered.get(selected) {
                            self.save_current_profile(&p.name);
                        }
                    } else if !saving && in_rect(r.delete_btn, mouse.column, mouse.row) {
                        if let Some(p) = filtered.get(selected) {
                            self.delete_workspace_profile_by_name(&p.name);
                            let next_len = filter_workspace_profiles(&self.profiles, &query).len();
                            self.modal = ModalState::WorkspaceProfiles {
                                query,
                                selected: selected.min(next_len.saturating_sub(1)),
                                scroll: scroll.min(next_len.saturating_sub(1)),
                                saving: false,
                                draft_name,
                                hover_target,
                            };
                        }
                    } else if !saving && in_rect(r.list, mouse.column, mouse.row) {
                        let row = (mouse.row - r.list.y) as usize;
                        let idx = scroll + row;
                        if idx < len {
                            if idx == selected {
                                if let Some(p) = filtered.get(idx) {
                                    let cloned = p.clone();
                                    self.modal = ModalState::None;
                                    self.apply_workspace_profile(&cloned);
                                }
                            } else {
                                self.modal = ModalState::WorkspaceProfiles {
                                    query,
                                    selected: idx,
                                    scroll,
                                    saving,
                                    draft_name,
                                    hover_target,
                                };
                            }
                        }
                    }
                }
                MouseEventKind::ScrollUp if !saving && scroll > 0 => {
                    let ns = scroll.saturating_sub(1);
                    self.modal = ModalState::WorkspaceProfiles {
                        query,
                        selected: selected.min(ns + list_h - 1),
                        scroll: ns,
                        saving,
                        draft_name,
                        hover_target,
                    };
                }
                MouseEventKind::ScrollDown if !saving && scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::WorkspaceProfiles {
                        query,
                        selected: selected.max(ns),
                        scroll: ns,
                        saving,
                        draft_name,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -9.5. PromptQueue modal mouse hover, click buttons, row select, scroll
        if let ModalState::PromptQueue {
            session_name,
            input,
            selected,
            scroll,
            editing_id,
            hover_target,
        } = self.modal.clone()
        {
            let r = prompt_queue_modal_rects(self.last_frame);
            let len = self.prompt_queues.pending_count(&session_name);
            let list_h = (r.list.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.enqueue_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(r.send_now_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if in_rect(r.pause_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else if in_rect(r.edit_btn, mouse.column, mouse.row) {
                        Some(15)
                    } else if in_rect(r.delete_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(r.close_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::PromptQueue {
                            session_name,
                            input,
                            selected,
                            scroll,
                            editing_id,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(r.close_btn, mouse.column, mouse.row)
                        || !in_rect(r.modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(r.enqueue_btn, mouse.column, mouse.row) {
                        let mut next_input = input;
                        let mut next_editing_id = editing_id;
                        if let Some(eid) = next_editing_id {
                            if !next_input.trim().is_empty() {
                                next_editing_id = None;
                                if self
                                    .prompt_queues
                                    .update_text_by_id(&session_name, eid, &next_input)
                                {
                                    self.persist_prompt_queues();
                                    self.set_toast("✓ 已原地更新队列指令");
                                    next_input.clear();
                                } else if self
                                    .prompt_queues
                                    .enqueue(&session_name, &next_input, now_secs())
                                {
                                    self.persist_prompt_queues();
                                    self.set_toast("原指令已派发，已作为新指令入队");
                                    next_input.clear();
                                } else {
                                    self.set_toast("队列已满（最多 32 条）");
                                }
                            } else {
                                self.set_toast("指令内容不能为空");
                            }
                        } else if !next_input.trim().is_empty() {
                            if self.prompt_queues.enqueue(&session_name, &next_input, now_secs()) {
                                self.persist_prompt_queues();
                                let cnt = self.prompt_queues.pending_count(&session_name);
                                self.set_toast(format!("⏳ 已加入队列（共 {cnt} 条）"));
                                next_input.clear();
                            } else {
                                self.set_toast("队列已满（最多 32 条）");
                            }
                        }
                        self.modal = ModalState::PromptQueue {
                            session_name,
                            input: next_input,
                            selected,
                            scroll,
                            editing_id: next_editing_id,
                            hover_target,
                        };
                    } else if in_rect(r.send_now_btn, mouse.column, mouse.row) {
                        self.dispatch_queued_prompt_now(&session_name);
                    } else if in_rect(r.pause_btn, mouse.column, mouse.row) {
                        let paused = self.prompt_queues.toggle_pause(&session_name);
                        self.persist_prompt_queues();
                        self.set_toast(if paused {
                            "⏸ 已暂停该会话自动排队派发"
                        } else {
                            "● 已恢复自动排队派发"
                        });
                    } else if in_rect(r.edit_btn, mouse.column, mouse.row) {
                        let (next_input, next_editing_id) = if editing_id.is_some() {
                            self.set_toast("已取消编辑");
                            (String::new(), None)
                        } else if let Some(q) = self.prompt_queues.get(&session_name, selected) {
                            self.set_toast(format!(
                                "✎ 编辑第 {} 条（Enter 保存 · Esc 取消）",
                                selected + 1
                            ));
                            (q.text, Some(q.id))
                        } else {
                            (input, editing_id)
                        };
                        self.modal = ModalState::PromptQueue {
                            session_name,
                            input: next_input,
                            selected,
                            scroll,
                            editing_id: next_editing_id,
                            hover_target,
                        };
                    } else if in_rect(r.delete_btn, mouse.column, mouse.row) {
                        if len > 0 {
                            let mut next_input = input;
                            let mut next_editing_id = editing_id;
                            if let Some(removed) = self.prompt_queues.remove(&session_name, selected) {
                                self.persist_prompt_queues();
                                if next_editing_id == Some(removed.id) {
                                    next_editing_id = None;
                                    next_input.clear();
                                }
                            }
                            let nl = self.prompt_queues.pending_count(&session_name);
                            self.modal = ModalState::PromptQueue {
                                session_name,
                                input: next_input,
                                selected: selected.min(nl.saturating_sub(1)),
                                scroll,
                                editing_id: next_editing_id,
                                hover_target,
                            };
                        }
                    } else if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - r.list.y) as usize;
                        if idx < len {
                            self.modal = ModalState::PromptQueue {
                                session_name,
                                input,
                                selected: idx,
                                scroll,
                                editing_id,
                                hover_target,
                            };
                        }
                    }
                }
                MouseEventKind::ScrollUp if scroll > 0 => {
                    let ns = scroll - 1;
                    self.modal = ModalState::PromptQueue {
                        session_name,
                        input,
                        selected: selected.min(ns + list_h - 1),
                        scroll: ns,
                        editing_id,
                        hover_target,
                    };
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::PromptQueue {
                        session_name,
                        input,
                        selected: selected.max(ns),
                        scroll: ns,
                        editing_id,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -9. Broadcast modal mouse hover, quick target pills, queue/submit toggles, row check, send, wheel scroll
        if let ModalState::Broadcast {
            prompt,
            targets,
            auto_submit,
            queue_if_busy,
            selected,
            scroll,
            hover_target,
        } = self.modal.clone()
        {
            let r = broadcast_modal_rects(self.last_frame);
            let len = self.sessions.len();
            let list_h = (r.list.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.pills[0], mouse.column, mouse.row) {
                        Some(0)
                    } else if in_rect(r.pills[1], mouse.column, mouse.row) {
                        Some(1)
                    } else if in_rect(r.pills[2], mouse.column, mouse.row) {
                        Some(2)
                    } else if in_rect(r.submit_toggle, mouse.column, mouse.row) {
                        Some(3)
                    } else if in_rect(r.queue_toggle, mouse.column, mouse.row) {
                        Some(4)
                    } else if in_rect(r.send_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(r.fill_output_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else if in_rect(r.close_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::Broadcast {
                            prompt,
                            targets,
                            auto_submit,
                            queue_if_busy,
                            selected,
                            scroll,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(r.close_btn, mouse.column, mouse.row)
                        || !in_rect(r.modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(r.pills[0], mouse.column, mouse.row) {
                        self.modal = ModalState::Broadcast {
                            prompt,
                            targets: select_broadcast_targets(&self.sessions, 0),
                            auto_submit,
                            queue_if_busy,
                            selected,
                            scroll,
                            hover_target,
                        };
                    } else if in_rect(r.pills[1], mouse.column, mouse.row) {
                        self.modal = ModalState::Broadcast {
                            prompt,
                            targets: select_broadcast_targets(&self.sessions, 1),
                            auto_submit,
                            queue_if_busy,
                            selected,
                            scroll,
                            hover_target,
                        };
                    } else if in_rect(r.pills[2], mouse.column, mouse.row) {
                        self.modal = ModalState::Broadcast {
                            prompt,
                            targets: Vec::new(),
                            auto_submit,
                            queue_if_busy,
                            selected,
                            scroll,
                            hover_target,
                        };
                    } else if in_rect(r.submit_toggle, mouse.column, mouse.row) {
                        self.modal = ModalState::Broadcast {
                            prompt,
                            targets,
                            auto_submit: !auto_submit,
                            queue_if_busy,
                            selected,
                            scroll,
                            hover_target,
                        };
                    } else if in_rect(r.queue_toggle, mouse.column, mouse.row) {
                        self.modal = ModalState::Broadcast {
                            prompt,
                            targets,
                            auto_submit,
                            queue_if_busy: !queue_if_busy,
                            selected,
                            scroll,
                            hover_target,
                        };
                    } else if in_rect(r.fill_output_btn, mouse.column, mouse.row) {
                        self.fill_broadcast_from_active_output();
                    } else if in_rect(r.send_btn, mouse.column, mouse.row) {
                        if !prompt.trim().is_empty() && !targets.is_empty() {
                            self.modal = ModalState::None;
                            self.execute_broadcast(&prompt, &targets, auto_submit, queue_if_busy);
                        } else if prompt.trim().is_empty() {
                            self.set_toast("请先输入要群发的指令");
                        } else {
                            self.set_toast("请至少勾选一个目标 Agent");
                        }
                    } else if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - r.list.y) as usize;
                        if idx < len {
                            self.modal = ModalState::Broadcast {
                                prompt,
                                targets,
                                auto_submit,
                                queue_if_busy,
                                selected: idx,
                                scroll,
                                hover_target,
                            };
                            self.toggle_broadcast_target(idx);
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::Broadcast {
                            prompt,
                            targets,
                            auto_submit,
                            queue_if_busy,
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::Broadcast {
                        prompt,
                        targets,
                        auto_submit,
                        queue_if_busy,
                        selected: selected.max(ns),
                        scroll: ns,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -8. SnippetPicker modal mouse hover, click select/inject/queue/broadcast/new/delete, wheel scroll
        if let ModalState::SnippetPicker {
            query,
            selected,
            scroll,
            creating,
            draft_title,
            draft_body,
            draft_focus,
            hover_target,
        } = self.modal.clone()
        {
            let r = snippet_modal_rects(self.last_frame);
            if creating {
                match mouse.kind {
                    MouseEventKind::Moved => {
                        let next_hover = if in_rect(r.inject_btn, mouse.column, mouse.row) {
                            Some(10)
                        } else if in_rect(r.close_btn, mouse.column, mouse.row) {
                            Some(12)
                        } else {
                            None
                        };
                        if next_hover != hover_target {
                            self.modal = ModalState::SnippetPicker {
                                query,
                                selected,
                                scroll,
                                creating,
                                draft_title,
                                draft_body,
                                draft_focus,
                                hover_target: next_hover,
                            };
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left) => {
                        if in_rect(r.close_btn, mouse.column, mouse.row) {
                            self.modal = ModalState::SnippetPicker {
                                query,
                                selected,
                                scroll,
                                creating: false,
                                draft_title: String::new(),
                                draft_body: String::new(),
                                draft_focus: 0,
                                hover_target: None,
                            };
                        } else if !in_rect(r.modal, mouse.column, mouse.row) {
                            self.modal = ModalState::None;
                        } else if in_rect(r.inject_btn, mouse.column, mouse.row) {
                            if self.save_custom_snippet(&draft_title, &draft_body) {
                                self.modal = ModalState::SnippetPicker {
                                    query: String::new(),
                                    selected: 0,
                                    scroll: 0,
                                    creating: false,
                                    draft_title: String::new(),
                                    draft_body: String::new(),
                                    draft_focus: 0,
                                    hover_target: None,
                                };
                            }
                        } else if in_rect(r.preview, mouse.column, mouse.row) {
                            let rel_y = mouse.row.saturating_sub(r.preview.y);
                            let next_focus = if rel_y <= 3 { 0 } else { 1 };
                            self.modal = ModalState::SnippetPicker {
                                query,
                                selected,
                                scroll,
                                creating,
                                draft_title,
                                draft_body,
                                draft_focus: next_focus,
                                hover_target,
                            };
                        }
                    }
                    _ => {}
                }
                return;
            }

            let filtered: Vec<PromptSnippet> = filter_snippets(&self.snippets, &query)
                .into_iter()
                .cloned()
                .collect();
            let len = filtered.len();
            let list_h = (r.list.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.inject_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(r.queue_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(r.broadcast_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if in_rect(r.close_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else if in_rect(r.new_btn, mouse.column, mouse.row) {
                        Some(15)
                    } else if in_rect(r.delete_btn, mouse.column, mouse.row) {
                        Some(16)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::SnippetPicker {
                            query,
                            selected,
                            scroll,
                            creating,
                            draft_title,
                            draft_body,
                            draft_focus,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(r.close_btn, mouse.column, mouse.row)
                        || !in_rect(r.modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(r.new_btn, mouse.column, mouse.row) {
                        self.modal = ModalState::SnippetPicker {
                            query,
                            selected,
                            scroll,
                            creating: true,
                            draft_title: String::new(),
                            draft_body: String::new(),
                            draft_focus: 0,
                            hover_target: None,
                        };
                    } else if in_rect(r.delete_btn, mouse.column, mouse.row) {
                        if let Some(s) = filtered.get(selected) {
                            if self.delete_custom_snippet(&s.title, &s.body) {
                                let new_len = filter_snippets(&self.snippets, &query).len();
                                let new_sel = selected.min(new_len.saturating_sub(1));
                                let new_scroll = scroll.min(new_sel);
                                self.modal = ModalState::SnippetPicker {
                                    query,
                                    selected: new_sel,
                                    scroll: new_scroll,
                                    creating: false,
                                    draft_title,
                                    draft_body,
                                    draft_focus,
                                    hover_target,
                                };
                            }
                        }
                    } else if in_rect(r.inject_btn, mouse.column, mouse.row) {
                        if let Some(s) = filtered.get(selected) {
                            self.modal = ModalState::None;
                            self.inject_text_to_active(&s.body, &s.title);
                        }
                    } else if in_rect(r.queue_btn, mouse.column, mouse.row) {
                        if let Some(s) = filtered.get(selected) {
                            self.modal = ModalState::None;
                            self.enqueue_snippet_to_active(&s.title, &s.body);
                        }
                    } else if in_rect(r.broadcast_btn, mouse.column, mouse.row) {
                        if let Some(s) = filtered.get(selected) {
                            self.open_broadcast_modal_with_prompt(s.body.clone());
                        }
                    } else if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        if let Some(s) = filtered.get(selected) {
                            copy_to_clipboard_osc52(&s.body);
                            self.set_toast(format!("已复制模板: {}", s.title));
                        }
                    } else if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - r.list.y) as usize;
                        if idx < len {
                            if idx == selected {
                                self.modal = ModalState::None;
                                self.inject_text_to_active(&filtered[idx].body, &filtered[idx].title);
                            } else {
                                self.modal = ModalState::SnippetPicker {
                                    query,
                                    selected: idx,
                                    scroll,
                                    creating,
                                    draft_title,
                                    draft_body,
                                    draft_focus,
                                    hover_target,
                                };
                            }
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::SnippetPicker {
                            query,
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            creating,
                            draft_title,
                            draft_body,
                            draft_focus,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::SnippetPicker {
                        query,
                        selected: selected.max(ns),
                        scroll: ns,
                        creating,
                        draft_title,
                        draft_body,
                        draft_focus,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -7. FilePicker modal mouse hover, click select/multi-pick/inject, copy path, wheel scroll
        if let ModalState::FilePicker {
            query,
            selected,
            scroll,
            mut picked,
            hover_target,
        } = self.modal.clone()
        {
            let (modal, _, list_rect, inject_btn, copy_btn, close_btn) =
                file_picker_modal_rects(self.last_frame);
            let filtered: Vec<String> = filter_project_files(&self.project_files, &query)
                .into_iter()
                .map(std::string::ToString::to_string)
                .collect();
            let len = filtered.len();
            let list_h = (list_rect.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(inject_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(copy_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if in_rect(close_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::FilePicker {
                            query,
                            selected,
                            scroll,
                            picked,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if idx < len {
                            toggle_picked_file(&mut picked, &filtered[idx]);
                            self.modal = ModalState::FilePicker {
                                query,
                                selected: idx,
                                scroll,
                                picked,
                                hover_target,
                            };
                        }
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(close_btn, mouse.column, mouse.row)
                        || !in_rect(modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(inject_btn, mouse.column, mouse.row) {
                        if !picked.is_empty() {
                            self.modal = ModalState::None;
                            self.inject_rel_file_refs(&picked);
                        } else if let Some(rel) = filtered.get(selected) {
                            self.modal = ModalState::None;
                            self.inject_rel_file_ref(rel);
                        }
                    } else if in_rect(copy_btn, mouse.column, mouse.row) {
                        if !picked.is_empty() {
                            self.copy_rel_file_refs(&picked);
                        } else if let Some(rel) = filtered.get(selected) {
                            self.copy_rel_file_refs(std::slice::from_ref(rel));
                        }
                    } else if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if idx < len {
                            let clicked_checkbox = mouse.column < list_rect.x.saturating_add(7);
                            if clicked_checkbox {
                                toggle_picked_file(&mut picked, &filtered[idx]);
                                self.modal = ModalState::FilePicker {
                                    query,
                                    selected: idx,
                                    scroll,
                                    picked,
                                    hover_target,
                                };
                            } else if idx == selected {
                                self.modal = ModalState::None;
                                if !picked.is_empty() {
                                    self.inject_rel_file_refs(&picked);
                                } else {
                                    self.inject_rel_file_ref(&filtered[idx]);
                                }
                            } else {
                                self.modal = ModalState::FilePicker {
                                    query,
                                    selected: idx,
                                    scroll,
                                    picked,
                                    hover_target,
                                };
                            }
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::FilePicker {
                            query,
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            picked,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::FilePicker {
                        query,
                        selected: selected.max(ns),
                        scroll: ns,
                        picked,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -6. AttachFolder modal mouse hover, click drill-in / attach, wheel scroll
        if let ModalState::AttachFolder {
            input,
            selected,
            scroll,
            hover_target,
        } = self.modal.clone()
        {
            let (modal, _, list_rect, attach_btn, cancel_btn) =
                attach_folder_modal_rects(self.last_frame);
            let len = self.dir_candidates.len();
            let list_h = (list_rect.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(attach_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(cancel_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::AttachFolder {
                            input,
                            selected,
                            scroll,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(cancel_btn, mouse.column, mouse.row)
                        || !in_rect(modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(attach_btn, mouse.column, mouse.row) {
                        let target = expand_tilde_path(&input);
                        if target.is_dir() {
                            self.modal = ModalState::None;
                            self.attach_external_dir(&target);
                        } else {
                            self.set_toast(format!("目录不存在: {}", input.trim()));
                        }
                    } else if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if let Some(c) = self.dir_candidates.get(idx).cloned() {
                            let mut next = c.path.to_string_lossy().into_owned();
                            if !next.ends_with('/') && !next.ends_with('\\') {
                                next.push(std::path::MAIN_SEPARATOR);
                            }
                            self.refresh_dir_candidates(&next);
                            self.modal = ModalState::AttachFolder {
                                input: next,
                                selected: 0,
                                scroll: 0,
                                hover_target,
                            };
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::AttachFolder {
                            input,
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::AttachFolder {
                        input,
                        selected: selected.max(ns),
                        scroll: ns,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -5. GitDiff modal mouse hover, click select, log toggle, stage, commit, refresh, copy, wheel scroll
        if let ModalState::GitDiff {
            selected,
            file_scroll,
            diff_scroll,
            log_mode,
            ref commit_input,
            ref discard_confirm,
            hover_target,
        } = self.modal
        {
            let is_committing = commit_input.is_some();
            let commit_draft_snapshot = commit_input.clone();
            let is_discarding = discard_confirm.is_some();
            let discard_target_snapshot = discard_confirm.clone();
            let gd = git_diff_modal_rects(self.last_frame);
            let len = if log_mode {
                self.git_commits.len()
            } else {
                self.git_diff.files.len()
            };
            let list_h = (gd.list.height as usize).max(1);
            let diff_h = (gd.diff.height as usize).max(1);
            let max_diff_scroll = self.git_diff_lines.len().saturating_sub(diff_h);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if is_committing {
                        if in_rect(gd.commit_confirm_btn, mouse.column, mouse.row) {
                            Some(15)
                        } else if in_rect(gd.commit_cancel_btn, mouse.column, mouse.row) {
                            Some(16)
                        } else {
                            None
                        }
                    } else if is_discarding {
                        if in_rect(gd.commit_confirm_btn, mouse.column, mouse.row) {
                            Some(18)
                        } else if in_rect(gd.commit_cancel_btn, mouse.column, mouse.row) {
                            Some(16)
                        } else {
                            None
                        }
                    } else if !log_mode && in_rect(gd.discard_hunk_btn, mouse.column, mouse.row) {
                        Some(23)
                    } else if !log_mode && in_rect(gd.stage_hunk_btn, mouse.column, mouse.row) {
                        Some(22)
                    } else if in_rect(gd.review_hunk_btn, mouse.column, mouse.row) {
                        Some(21)
                    } else if in_rect(gd.prev_hunk_btn, mouse.column, mouse.row) {
                        Some(19)
                    } else if in_rect(gd.next_hunk_btn, mouse.column, mouse.row) {
                        Some(20)
                    } else if in_rect(gd.log_toggle_btn, mouse.column, mouse.row) {
                        Some(17)
                    } else if !log_mode && in_rect(gd.stage_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else if !log_mode && in_rect(gd.commit_btn, mouse.column, mouse.row) {
                        Some(15)
                    } else if !log_mode && in_rect(gd.draft_pr_btn, mouse.column, mouse.row) {
                        Some(24)
                    } else if !log_mode && in_rect(gd.discard_btn, mouse.column, mouse.row) {
                        Some(18)
                    } else if in_rect(gd.inject_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(gd.refresh_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(gd.copy_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if in_rect(gd.close_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        if let ModalState::GitDiff {
                            hover_target: ht, ..
                        } = &mut self.modal
                        {
                            *ht = next_hover;
                        }
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if !in_rect(gd.modal, mouse.column, mouse.row) {
                        self.modal = ModalState::None;
                    } else if is_committing {
                        if in_rect(gd.commit_cancel_btn, mouse.column, mouse.row) {
                            if let ModalState::GitDiff {
                                commit_input: ci,
                                hover_target: ht,
                                ..
                            } = &mut self.modal
                            {
                                *ci = None;
                                *ht = None;
                            }
                        } else if in_rect(gd.commit_confirm_btn, mouse.column, mouse.row) {
                            if let Some(msg) = commit_draft_snapshot {
                                if msg.trim().is_empty() {
                                    self.set_toast("提交说明不能为空");
                                } else {
                                    self.execute_git_diff_commit(&msg);
                                }
                            }
                        }
                    } else if is_discarding {
                        if in_rect(gd.commit_cancel_btn, mouse.column, mouse.row) {
                            if let ModalState::GitDiff {
                                discard_confirm: dc,
                                hover_target: ht,
                                ..
                            } = &mut self.modal
                            {
                                *dc = None;
                                *ht = None;
                            }
                        } else if in_rect(gd.commit_confirm_btn, mouse.column, mouse.row) {
                            if let Some(target_path) = discard_target_snapshot {
                                self.execute_git_diff_discard(&target_path);
                            }
                        }
                    } else if in_rect(gd.close_btn, mouse.column, mouse.row) {
                        self.modal = ModalState::None;
                    } else if in_rect(gd.log_toggle_btn, mouse.column, mouse.row) {
                        self.toggle_git_diff_log_mode();
                    } else if !log_mode && in_rect(gd.stage_btn, mouse.column, mouse.row) {
                        self.toggle_stage_git_diff_file(selected);
                    } else if !log_mode && in_rect(gd.commit_btn, mouse.column, mouse.row) {
                        if self.git_diff.files.iter().any(|f| f.staged && !f.untracked) {
                            if let ModalState::GitDiff {
                                commit_input: ci,
                                hover_target: ht,
                                ..
                            } = &mut self.modal
                            {
                                *ci = Some(String::new());
                                *ht = None;
                            }
                        } else {
                            self.set_toast("暂无已暂存文件，请先按 s 暂存或 S 全暂存");
                        }
                    } else if !log_mode && in_rect(gd.draft_pr_btn, mouse.column, mouse.row) {
                        self.inject_staged_commit_pr_prompt();
                    } else if !log_mode && in_rect(gd.discard_btn, mouse.column, mouse.row) {
                        if let Some(f) = self.git_diff.files.get(selected) {
                            let target = GitDiscardTarget::File(f.path.clone());
                            if let ModalState::GitDiff {
                                discard_confirm: dc,
                                hover_target: ht,
                                ..
                            } = &mut self.modal
                            {
                                *dc = Some(target);
                                *ht = None;
                            }
                        } else {
                            self.set_toast("当前无选中变更文件");
                        }
                    } else if in_rect(gd.inject_btn, mouse.column, mouse.row) {
                        self.modal = ModalState::None;
                        if log_mode {
                            self.inject_git_commit_ref(selected);
                        } else {
                            self.inject_git_diff_file_ref(selected);
                        }
                    } else if in_rect(gd.refresh_btn, mouse.column, mouse.row) {
                        let sel = if log_mode {
                            self.refresh_git_commits(selected)
                        } else {
                            self.refresh_git_diff(selected)
                        };
                        if let ModalState::GitDiff {
                            selected: s,
                            file_scroll: fs,
                            diff_scroll: ds,
                            ..
                        } = &mut self.modal
                        {
                            *s = sel;
                            *fs = (*fs).min(sel);
                            *ds = 0;
                        }
                        if log_mode {
                            self.set_toast(format!("已刷新提交历史 ({} 条)", self.git_commits.len()));
                        } else {
                            self.set_toast(format!(
                                "已刷新 Git 变更 ({} 文件)",
                                self.git_diff.files.len()
                            ));
                        }
                    } else if !log_mode && in_rect(gd.discard_hunk_btn, mouse.column, mouse.row) {
                        if let Some(f) = self.git_diff.files.get(selected) {
                            if f.untracked {
                                self.set_toast("未跟踪文件无差异块，请按 d 丢弃整文件");
                            } else if git_diff_hunk_offsets(&self.git_diff_lines).is_empty() {
                                self.set_toast("当前文件暂无可丢弃的差异块");
                            } else {
                                let target = GitDiscardTarget::Hunk {
                                    path: f.path.clone(),
                                    scroll: diff_scroll,
                                };
                                if let ModalState::GitDiff {
                                    discard_confirm: dc,
                                    hover_target: ht,
                                    ..
                                } = &mut self.modal
                                {
                                    *dc = Some(target);
                                    *ht = None;
                                }
                            }
                        } else {
                            self.set_toast("当前无选中变更文件");
                        }
                    } else if !log_mode && in_rect(gd.stage_hunk_btn, mouse.column, mouse.row) {
                        self.toggle_stage_active_git_hunk(selected, diff_scroll);
                    } else if in_rect(gd.review_hunk_btn, mouse.column, mouse.row) {
                        self.modal = ModalState::None;
                        self.inject_active_git_hunk_review(selected, diff_scroll, log_mode);
                    } else if in_rect(gd.prev_hunk_btn, mouse.column, mouse.row) {
                        let hunks = git_diff_hunk_offsets(&self.git_diff_lines);
                        if let Some(prev) = prev_hunk_scroll(&hunks, diff_scroll, max_diff_scroll) {
                            if let ModalState::GitDiff {
                                diff_scroll: ds, ..
                            } = &mut self.modal
                            {
                                *ds = prev;
                            }
                        }
                    } else if in_rect(gd.next_hunk_btn, mouse.column, mouse.row) {
                        let hunks = git_diff_hunk_offsets(&self.git_diff_lines);
                        if let Some(next) = next_hunk_scroll(&hunks, diff_scroll, max_diff_scroll) {
                            if let ModalState::GitDiff {
                                diff_scroll: ds, ..
                            } = &mut self.modal
                            {
                                *ds = next;
                            }
                        }
                    } else if in_rect(gd.copy_btn, mouse.column, mouse.row) {
                        if log_mode {
                            self.copy_selected_git_commit_sha(selected);
                        } else {
                            self.copy_selected_git_diff_path(selected);
                        }
                    } else if in_rect(gd.list, mouse.column, mouse.row) {
                        let idx = file_scroll + (mouse.row - gd.list.y) as usize;
                        if idx < len && idx != selected {
                            if log_mode {
                                self.load_selected_git_commit_lines(idx);
                            } else {
                                self.load_selected_git_diff_lines(idx);
                            }
                            if let ModalState::GitDiff {
                                selected: s,
                                diff_scroll: ds,
                                ..
                            } = &mut self.modal
                            {
                                *s = idx;
                                *ds = 0;
                            }
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if in_rect(gd.list, mouse.column, mouse.row) {
                        if file_scroll > 0 {
                            if let ModalState::GitDiff {
                                file_scroll: fs, ..
                            } = &mut self.modal
                            {
                                *fs = file_scroll - 1;
                            }
                        }
                    } else if diff_scroll > 0 {
                        if let ModalState::GitDiff {
                            diff_scroll: ds, ..
                        } = &mut self.modal
                        {
                            *ds = diff_scroll.saturating_sub(3);
                        }
                    }
                }
                MouseEventKind::ScrollDown => {
                    if in_rect(gd.list, mouse.column, mouse.row) {
                        if file_scroll + list_h < len {
                            if let ModalState::GitDiff {
                                file_scroll: fs, ..
                            } = &mut self.modal
                            {
                                *fs = file_scroll + 1;
                            }
                        }
                    } else if diff_scroll < max_diff_scroll {
                        if let ModalState::GitDiff {
                            diff_scroll: ds, ..
                        } = &mut self.modal
                        {
                            *ds = (diff_scroll + 3).min(max_diff_scroll);
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        // -4. MediaPreview modal mouse hover, click select, screenshot, refresh, scroll
        if let ModalState::MediaPreview {
            selected,
            scroll,
            hover_target,
            kitty_supported,
        } = self.modal
        {
            let mr = media_modal_rects(self.last_frame);
            let modal = mr.modal;
            let list_rect = mr.list;
            let shot_btn = mr.shot_btn;
            let wallpaper_btn = mr.wallpaper_btn;
            let banner_btn = mr.banner_btn;
            let refresh_btn = mr.refresh_btn;
            let close_btn = mr.close_btn;
            let len = self.media_candidates.len();
            let list_h = (list_rect.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(shot_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(wallpaper_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else if in_rect(banner_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(refresh_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if in_rect(close_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else {
                        None
                    };
                    if next_hover != hover_target {
                        self.modal = ModalState::MediaPreview {
                            selected,
                            scroll,
                            hover_target: next_hover,
                            kitty_supported,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(close_btn, mouse.column, mouse.row)
                        || !in_rect(modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(shot_btn, mouse.column, mouse.row) {
                        self.capture_and_preview_screenshot();
                    } else if in_rect(wallpaper_btn, mouse.column, mouse.row) {
                        if let Some(cand) = self.media_candidates.get(selected) {
                            let spec = cand.path.to_string_lossy().to_string();
                            self.set_wallpaper_spec(&spec);
                        } else {
                            self.set_toast("当前无选中图片");
                        }
                    } else if in_rect(banner_btn, mouse.column, mouse.row) {
                        if let Some(cand) = self.media_candidates.get(selected) {
                            let spec = cand.path.to_string_lossy().to_string();
                            self.set_banner_spec(&spec);
                        } else {
                            self.set_toast("当前无选中图片");
                        }
                    } else if in_rect(refresh_btn, mouse.column, mouse.row) {
                        self.refresh_media_candidates();
                        self.active_kitty_image = None;
                        self.media_halfblock = None;
                        self.set_toast(format!(
                            "已刷新图片列表 ({} 张)",
                            self.media_candidates.len()
                        ));
                    } else if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if idx < len && idx != selected {
                            self.modal = ModalState::MediaPreview {
                                selected: idx,
                                scroll,
                                hover_target,
                                kitty_supported,
                            };
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::MediaPreview {
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            hover_target,
                            kitty_supported,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::MediaPreview {
                        selected: selected.max(ns),
                        scroll: ns,
                        hover_target,
                        kitty_supported,
                    };
                }
                _ => {}
            }
            return;
        }

        // -3. ImportConversation modal mouse hover, filter pills, click, scroll
        if let ModalState::ImportConversation {
            ref query,
            harness_filter,
            selected,
            scroll,
            hover_target,
        } = self.modal
        {
            let query_owned = query.clone();
            let (modal, _, tabs, list_rect, import_btn, cancel_btn) =
                import_modal_rects(self.last_frame);
            let hf = import_filter_harness(harness_filter);
            let matches: Vec<ImportableConversation> =
                filter_importable_conversations(&self.import_candidates, &query_owned, hf)
                    .into_iter()
                    .cloned()
                    .collect();
            let len = matches.len();
            let list_h = (list_rect.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let mut next_hover = None;
                    for (i, tab) in tabs.iter().enumerate() {
                        if in_rect(*tab, mouse.column, mouse.row) {
                            next_hover = Some(i as u8);
                            break;
                        }
                    }
                    if next_hover.is_none() {
                        if in_rect(import_btn, mouse.column, mouse.row) {
                            next_hover = Some(10);
                        } else if in_rect(cancel_btn, mouse.column, mouse.row) {
                            next_hover = Some(11);
                        }
                    }
                    let mut next_sel = selected;
                    if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if idx < len {
                            next_sel = idx;
                        }
                    }
                    if next_sel != selected || next_hover != hover_target {
                        self.modal = ModalState::ImportConversation {
                            query: query_owned,
                            harness_filter,
                            selected: next_sel,
                            scroll,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    for (i, tab) in tabs.iter().enumerate() {
                        if in_rect(*tab, mouse.column, mouse.row) {
                            self.modal = ModalState::ImportConversation {
                                query: query_owned,
                                harness_filter: i,
                                selected: 0,
                                scroll: 0,
                                hover_target: Some(i as u8),
                            };
                            return;
                        }
                    }
                    if in_rect(cancel_btn, mouse.column, mouse.row)
                        || !in_rect(modal, mouse.column, mouse.row)
                    {
                        self.modal = ModalState::None;
                    } else if in_rect(import_btn, mouse.column, mouse.row) {
                        if let Some(conv) = matches.get(selected.min(len.saturating_sub(1))) {
                            self.import_conversation(conv.clone());
                        } else if !query_owned.trim().is_empty() {
                            self.import_from_raw_target(&query_owned, hf, None);
                        } else {
                            self.set_toast("请先选择会话或输入 .jsonl 路径 / Session ID");
                        }
                    } else if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if let Some(conv) = matches.get(idx) {
                            self.import_conversation(conv.clone());
                        }
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::ImportConversation {
                            query: query_owned,
                            harness_filter,
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::ImportConversation {
                        query: query_owned,
                        harness_filter,
                        selected: selected.max(ns),
                        scroll: ns,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -2. ScrollbackSearch mouse hover, click, anchor filter/diff/@inject/copy button, scroll
        if let ModalState::ScrollbackSearch {
            ref query,
            only_anchors,
            selected,
            scroll,
            hover_target,
        } = self.modal
        {
            let query_owned = query.clone();
            let root = self.active_session_root();
            let r = scrollback_modal_rects(self.last_frame);
            let matches: Vec<ScrollbackLine> = filter_scrollback_lines(
                &self.scrollback_cache,
                &query_owned,
                only_anchors,
                root.as_deref(),
            )
            .into_iter()
            .cloned()
            .collect();
            let len = matches.len();
            let list_h = (r.list.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    let next_hover = if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        Some(10)
                    } else if in_rect(r.inject_btn, mouse.column, mouse.row) {
                        Some(11)
                    } else if in_rect(r.anchor_inject_btn, mouse.column, mouse.row) {
                        Some(12)
                    } else if in_rect(r.diff_btn, mouse.column, mouse.row) {
                        Some(13)
                    } else if in_rect(r.anchor_filter_btn, mouse.column, mouse.row) {
                        Some(14)
                    } else {
                        None
                    };
                    let mut next_sel = selected;
                    if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - r.list.y) as usize;
                        if idx < len {
                            next_sel = idx;
                        }
                    }
                    if next_sel != selected || next_hover != hover_target {
                        self.modal = ModalState::ScrollbackSearch {
                            query: query_owned,
                            only_anchors,
                            selected: next_sel,
                            scroll,
                            hover_target: next_hover,
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(r.anchor_filter_btn, mouse.column, mouse.row) {
                        self.modal = ModalState::ScrollbackSearch {
                            query: query_owned,
                            only_anchors: !only_anchors,
                            selected: 0,
                            scroll: 0,
                            hover_target,
                        };
                    } else if in_rect(r.diff_btn, mouse.column, mouse.row) {
                        if let Some(anchor) = matches
                            .get(selected.min(len.saturating_sub(1)))
                            .and_then(|line| extract_first_anchor_from_line(line, root.as_deref()))
                        {
                            match anchor.kind {
                                OutputAnchorKind::FileLocation { path, line, .. } => {
                                    let _ = self.open_git_diff_modal_for_file(&path, line);
                                }
                                OutputAnchorKind::Url(u) => self.open_anchor_url(&u),
                            }
                        } else {
                            self.set_toast("当前行未检测到可跳转的文件或链接锚点");
                        }
                    } else if in_rect(r.anchor_inject_btn, mouse.column, mouse.row) {
                        if let Some(anchor) = matches
                            .get(selected.min(len.saturating_sub(1)))
                            .and_then(|line| extract_first_anchor_from_line(line, root.as_deref()))
                        {
                            self.inject_output_anchor(&anchor);
                        } else {
                            self.set_toast("当前行未检测到 file:line 或 OSC 8 链接锚点");
                        }
                    } else if in_rect(r.copy_btn, mouse.column, mouse.row) {
                        if let Some(line) = matches.get(selected.min(len.saturating_sub(1))) {
                            copy_to_clipboard_osc52(&line.text);
                            self.set_toast(format!("已复制第 {} 行输出", line.line_no));
                        }
                    } else if in_rect(r.inject_btn, mouse.column, mouse.row) {
                        if let Some(line) = matches.get(selected.min(len.saturating_sub(1))) {
                            let label = format!("第 {} 行回滚输出", line.line_no);
                            let body = line.text.clone();
                            self.modal = ModalState::None;
                            self.inject_text_to_active(&body, &label);
                        }
                    } else if in_rect(r.list, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - r.list.y) as usize;
                        if let Some(line) = matches.get(idx) {
                            self.jump_scrollback_match(line);
                        }
                    } else if !in_rect(r.modal, mouse.column, mouse.row) {
                        self.modal = ModalState::None;
                    }
                }
                MouseEventKind::ScrollUp => {
                    if scroll > 0 {
                        let ns = scroll - 1;
                        self.modal = ModalState::ScrollbackSearch {
                            query: query_owned,
                            only_anchors,
                            selected: selected.min(ns + list_h - 1),
                            scroll: ns,
                            hover_target,
                        };
                    }
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let ns = scroll + 1;
                    self.modal = ModalState::ScrollbackSearch {
                        query: query_owned,
                        only_anchors,
                        selected: selected.max(ns),
                        scroll: ns,
                        hover_target,
                    };
                }
                _ => {}
            }
            return;
        }

        // -1. CommandPalette mouse hover, click, scroll
        if let ModalState::CommandPalette {
            ref query,
            selected,
            scroll,
        } = self.modal
        {
            let query_owned = query.clone();
            let (modal, _, list_rect) = palette_modal_rects(self.last_frame);
            let entries = filter_palette_entries_with_mru(
                &self.sessions,
                self.active_session_index(),
                &query_owned,
                &self.recent_palette_actions,
            );
            let len = entries.len();
            let list_h = (list_rect.height as usize).max(1);
            match mouse.kind {
                MouseEventKind::Moved => {
                    if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if idx < len && idx != selected {
                            self.modal = ModalState::CommandPalette {
                                query: query_owned,
                                selected: idx,
                                scroll,
                            };
                        }
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(list_rect, mouse.column, mouse.row) {
                        let idx = scroll + (mouse.row - list_rect.y) as usize;
                        if let Some(entry) = entries.get(idx) {
                            self.execute_palette_action(entry.action);
                            return;
                        }
                    } else if !in_rect(modal, mouse.column, mouse.row) {
                        self.modal = ModalState::None;
                    }
                }
                MouseEventKind::ScrollUp => {
                    let next_scroll = scroll.saturating_sub(1);
                    let next_sel = selected.min(next_scroll + list_h.saturating_sub(1));
                    self.modal = ModalState::CommandPalette {
                        query: query_owned,
                        selected: next_sel,
                        scroll: next_scroll,
                    };
                }
                MouseEventKind::ScrollDown if scroll + list_h < len => {
                    let next_scroll = scroll + 1;
                    let next_sel = selected.max(next_scroll);
                    self.modal = ModalState::CommandPalette {
                        query: query_owned,
                        selected: next_sel,
                        scroll: next_scroll,
                    };
                }
                _ => {}
            }
            return;
        }

        // 0. Help modal mouse click
        if matches!(self.modal, ModalState::Help) {
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                let (modal, changelog_btn, close_btn) = help_modal_rects(self.last_frame);
                if in_rect(changelog_btn, mouse.column, mouse.row) {
                    self.open_changelog_modal();
                } else if in_rect(close_btn, mouse.column, mouse.row)
                    || !in_rect(modal, mouse.column, mouse.row)
                {
                    self.modal = ModalState::None;
                }
            }
            return;
        }

        // 0.5 Rename modal mouse buttons
        if let ModalState::Rename { idx, ref input } = self.modal {
            let current_input = input.clone();
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                let (modal, save_btn, cancel_btn) = rename_modal_rects(self.last_frame);
                if in_rect(save_btn, mouse.column, mouse.row) {
                    let new_title = current_input.trim().to_string();
                    if !new_title.is_empty() && idx < self.sessions.len() {
                        self.sessions[idx].meta.title = new_title.clone();
                        save_sessions(&self.sessions);
                        self.set_toast(format!("标题已更新 -> {new_title}"));
                    }
                    self.modal = ModalState::None;
                } else if in_rect(cancel_btn, mouse.column, mouse.row)
                    || !in_rect(modal, mouse.column, mouse.row)
                {
                    self.modal = ModalState::None;
                }
            }
            return;
        }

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

        // 2. Settings modal mouse clicks + hover feedback
        if let ModalState::Settings(mut sm) = self.modal.clone() {
            let sr = settings_modal_rects_for_modal(self.last_frame, &sm);
            let modal = sr.modal;
            let fields = sr.fields;
            let save_btn = sr.save_btn;
            let cancel_btn = sr.cancel_btn;
            match mouse.kind {
                MouseEventKind::Moved => {
                    let mut hovered = None;
                    if in_rect(save_btn, mouse.column, mouse.row) {
                        hovered = Some(20);
                    } else if in_rect(cancel_btn, mouse.column, mouse.row) {
                        hovered = Some(21);
                    } else if in_rect(sr.banner_browse_btn, mouse.column, mouse.row) {
                        hovered = Some(22);
                    } else if in_rect(sr.wallpaper_browse_btn, mouse.column, mouse.row) {
                        hovered = Some(23);
                    } else if let Some((ti, _)) = sr
                        .tabs
                        .iter()
                        .enumerate()
                        .find(|(_, r)| in_rect(**r, mouse.column, mouse.row))
                    {
                        hovered = Some(30 + ti as u8);
                    } else {
                        for &i in SettingsModal::tab_fields(sm.tab) {
                            if sr.reset_btns[i].width > 0
                                && in_rect(sr.reset_btns[i], mouse.column, mouse.row)
                            {
                                hovered = Some(40 + i as u8);
                                break;
                            }
                            if in_rect(fields[i], mouse.column, mouse.row) {
                                hovered = Some(i as u8);
                                break;
                            }
                        }
                    }
                    if sm.hover_target != hovered {
                        sm.hover_target = hovered;
                        self.modal = ModalState::Settings(sm);
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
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
                    for (ti, tr) in sr.tabs.iter().enumerate() {
                        if in_rect(*tr, mouse.column, mouse.row) {
                            sm.set_tab(ti);
                            self.modal = ModalState::Settings(sm);
                            return;
                        }
                    }
                    for &i in SettingsModal::tab_fields(sm.tab) {
                        if sr.reset_btns[i].width > 0
                            && in_rect(sr.reset_btns[i], mouse.column, mouse.row)
                        {
                            sm.field = i;
                            let lbl = sm.reset_field_to_default(i);
                            self.modal = ModalState::Settings(sm);
                            self.set_toast(format!("已重置「{lbl}」为默认（按 Enter 保存生效）"));
                            return;
                        }
                    }
                    if in_rect(sr.banner_browse_btn, mouse.column, mouse.row) {
                        sm.field = 7;
                        self.modal = ModalState::Settings(sm);
                        self.open_system_image_picker(ImagePickerTarget::Banner);
                        return;
                    }
                    if in_rect(sr.wallpaper_browse_btn, mouse.column, mouse.row) {
                        sm.field = 8;
                        self.modal = ModalState::Settings(sm);
                        self.open_system_image_picker(ImagePickerTarget::Wallpaper);
                        return;
                    }
                    for &i in SettingsModal::tab_fields(sm.tab) {
                        if in_rect(fields[i], mouse.column, mouse.row) {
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
                            } else if i == 6 {
                                sm.theme = cycle_theme_id(&sm.theme, &self.custom_themes, true);
                            } else if i == 7
                                && (sm.banner_image.trim().is_empty()
                                    || sm
                                        .banner_image
                                        .trim()
                                        .to_ascii_lowercase()
                                        .starts_with("preset:"))
                            {
                                sm.banner_image = next_banner_preset(&sm.banner_image).to_string();
                            } else if i == 8
                                && (sm.wallpaper_image.trim().is_empty()
                                    || sm
                                        .wallpaper_image
                                        .trim()
                                        .to_ascii_lowercase()
                                        .starts_with("preset:"))
                            {
                                sm.wallpaper_image =
                                    next_wallpaper_preset(&sm.wallpaper_image).to_string();
                            } else if i == 9 {
                                sm.wallpaper_opacity =
                                    next_wallpaper_opacity(sm.wallpaper_opacity);
                            } else if i == 10 {
                                sm.desktop_notifications = !sm.desktop_notifications;
                            }
                            self.modal = ModalState::Settings(sm);
                            return;
                        }
                    }
                }
                _ => {}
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

        // Subshell overlay mouse handling (4 header buttons hover/click, jump-to-bottom pill, click-outside hides to bg, scrollback)
        if self.subshell_visible() {
            let sr = subshell_modal_rects(self.last_areas.main_pane);
            let sub_sb = self
                .subshell
                .as_ref()
                .map(|s| Self::pty_scrollback_offset(&s.runtime))
                .unwrap_or(0);
            let sub_pill = scrollback_jump_pill_rect(sr.inner, sub_sb);
            match mouse.kind {
                MouseEventKind::Moved => {
                    self.scrollback_jump_hovered =
                        if in_rect(sub_pill, mouse.column, mouse.row) { 3 } else { 0 };
                    if let Some(ref mut sub) = self.subshell {
                        sub.hover_btn = if in_rect(sr.close_btn, mouse.column, mouse.row) {
                            Some(1)
                        } else if in_rect(sr.inject_btn, mouse.column, mouse.row) {
                            Some(2)
                        } else if in_rect(sr.copy_btn, mouse.column, mouse.row) {
                            Some(3)
                        } else if in_rect(sr.hide_btn, mouse.column, mouse.row) {
                            Some(4)
                        } else {
                            None
                        };
                    }
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if in_rect(sub_pill, mouse.column, mouse.row) {
                        if let Some(ref sub) = self.subshell {
                            Self::reset_scrollback_if_scrolled(&sub.runtime);
                            self.scrollback_jump_hovered = 0;
                        }
                    } else if in_rect(sr.inject_btn, mouse.column, mouse.row) {
                        self.inject_subshell_output_to_agent();
                    } else if in_rect(sr.copy_btn, mouse.column, mouse.row) {
                        self.copy_subshell_output();
                    } else if in_rect(sr.close_btn, mouse.column, mouse.row) {
                        self.kill_subshell();
                    } else if in_rect(sr.hide_btn, mouse.column, mouse.row)
                        || !in_rect(sr.modal, mouse.column, mouse.row)
                    {
                        self.toggle_subshell();
                    }
                }
                MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                    if in_rect(sr.inner, mouse.column, mouse.row) =>
                {
                    if let Some(ref sub) = self.subshell {
                        if let Ok(mut parser) = sub.runtime.parser.lock() {
                            let cur = parser.screen().scrollback();
                            let next = if matches!(mouse.kind, MouseEventKind::ScrollUp) {
                                cur.saturating_add(3).min(2000)
                            } else {
                                cur.saturating_sub(3)
                            };
                            parser.set_scrollback(next);
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        // Sidebar drag-resize handling
        if self.dragging_sidebar {
            match mouse.kind {
                MouseEventKind::Drag(MouseButton::Left) => {
                    let new_w = mouse.column.saturating_add(1).clamp(20, 52);
                    if new_w != self.sidebar_width {
                        self.sidebar_width = new_w;
                    }
                    return;
                }
                MouseEventKind::Up(MouseButton::Left) => {
                    self.dragging_sidebar = false;
                    self.persist_layout();
                    return;
                }
                _ => {
                    self.dragging_sidebar = false;
                }
            }
        }
        if self.dragging_split_divider {
            match mouse.kind {
                MouseEventKind::Drag(MouseButton::Left) => {
                    let mp = self.last_areas.main_pane;
                    if mp.width > 0 {
                        let rel = mouse.column.saturating_sub(mp.x) as u32;
                        let pct = ((rel * 100) / mp.width as u32).clamp(25, 75) as u8;
                        self.split_ratio_pct = pct;
                    }
                    return;
                }
                MouseEventKind::Up(MouseButton::Left) => {
                    self.dragging_split_divider = false;
                    self.persist_layout();
                    self.resize_active_pty();
                    return;
                }
                _ => {
                    self.dragging_split_divider = false;
                }
            }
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
                if mouse.modifiers.contains(KeyModifiers::ALT) {
                    if let Some(sec_idx) = self.split_session_index() {
                        if in_rect(self.last_areas.split_pty_area, mouse.column, mouse.row) {
                            self.split_focus_secondary = true;
                            let row = mouse.row - self.last_areas.split_pty_area.y;
                            self.handle_pty_anchor_click(sec_idx, row, true);
                            return;
                        }
                    }
                    if let Some(act_idx) = self.active_session_index() {
                        if in_rect(self.last_areas.pty_area, mouse.column, mouse.row) {
                            self.split_focus_secondary = false;
                            let row = mouse.row - self.last_areas.pty_area.y;
                            self.handle_pty_anchor_click(act_idx, row, true);
                            return;
                        }
                    }
                }
                if let Some(sel) = self.pty_selection.filter(|s| !s.is_empty()) {
                    if in_rect(self.last_areas.pty_area, mouse.column, mouse.row) {
                        self.copy_pty_selection(sel);
                        self.pty_selection = None;
                        return;
                    }
                }
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if self.sidebar_visible
                    && self.last_areas.sidebar.width > 0
                    && mouse.column.abs_diff(self.last_areas.sidebar_border_x) <= 1
                {
                    self.dragging_sidebar = true;
                    return;
                }
                if self.split_session_index().is_some()
                    && self.last_areas.split_divider_x > 0
                    && mouse.column == self.last_areas.split_divider_x
                    && mouse.row >= self.last_areas.main_pane.y
                    && mouse.row < self.last_areas.main_pane.y + self.last_areas.main_pane.height
                {
                    self.dragging_split_divider = true;
                    return;
                }
                if self.split_session_index().is_some()
                    && in_rect(self.last_areas.split_relay_btn, mouse.column, mouse.row)
                {
                    self.relay_split_peer_output();
                    return;
                }
                if self.split_session_index().is_some()
                    && in_rect(self.last_areas.split_close_btn, mouse.column, mouse.row)
                {
                    self.close_split_view();
                    self.set_toast("已关闭双栏分屏");
                    return;
                }
                if in_rect(self.last_areas.header_toggle_btn, mouse.column, mouse.row) {
                    self.sidebar_visible = !self.sidebar_visible;
                    self.persist_layout();
                    return;
                }
                if count_urgent_sessions(&self.sessions, self.active_view) > 0
                    && in_rect(self.last_areas.header_urgent_btn, mouse.column, mouse.row)
                {
                    self.jump_next_urgent_session();
                    return;
                }
                if matches!(self.active_view, ActiveView::Session(_))
                    && in_rect(self.last_areas.header_shell_btn, mouse.column, mouse.row)
                {
                    self.toggle_subshell();
                    return;
                }
                if let ActiveView::Session(idx) = self.active_view {
                    if self.active_profile.is_some()
                        && in_rect(self.last_areas.header_profile_btn, mouse.column, mouse.row)
                    {
                        self.open_profiles_modal();
                        return;
                    }
                    if in_rect(self.last_areas.header_queue_btn, mouse.column, mouse.row) {
                        let has_q = self
                            .sessions
                            .get(idx)
                            .map(|s| self.prompt_queues.pending_count(&s.meta.name) > 0)
                            .unwrap_or(false);
                        if has_q {
                            self.open_prompt_queue_modal(Some(idx));
                            return;
                        }
                    }
                    if self.active_git_branch.is_some()
                        && in_rect(self.last_areas.header_diff_btn, mouse.column, mouse.row)
                    {
                        self.open_git_diff_modal();
                        return;
                    }
                    if in_rect(self.last_areas.header_sleep_btn, mouse.column, mouse.row) {
                        let is_running = self
                            .sessions
                            .get(idx)
                            .map(|s| s.runtime.is_some())
                            .unwrap_or(false);
                        if is_running {
                            self.sleep_session(idx);
                        } else {
                            self.ensure_session_running(idx, false);
                            self.resize_active_pty();
                        }
                        return;
                    }
                }
                if self.sidebar_visible
                    && in_rect(self.last_areas.sidebar_import_btn, mouse.column, mouse.row)
                {
                    self.open_import_modal();
                    return;
                }
                if self.sidebar_visible
                    && in_rect(self.last_areas.sidebar_settings_btn, mouse.column, mouse.row)
                {
                    self.modal = ModalState::Settings(SettingsModal::from_config(&self.config));
                    return;
                }
                if self.sidebar_visible
                    && in_rect(self.last_areas.sidebar_help_btn, mouse.column, mouse.row)
                {
                    self.modal = ModalState::Help;
                    return;
                }
                if self.sidebar_visible
                    && in_rect(self.last_areas.sidebar_new_btn, mouse.column, mouse.row)
                {
                    self.active_view = ActiveView::Draft;
                    self.refresh_harness_profile();
                    self.focus = FocusPane::Main;
                    return;
                }
                if self.sidebar_visible {
                    for (i, r) in self.last_areas.sidebar_filter_btns.iter().enumerate() {
                        if in_rect(*r, mouse.column, mouse.row) {
                            self.set_session_filter(SessionFilter::from_index(i));
                            return;
                        }
                    }
                }
                if let Some(idx) = self.sidebar_session_at(mouse.column, mouse.row) {
                    self.select_session(idx);
                    self.focus = FocusPane::Main;
                    return;
                }
                if self.active_view == ActiveView::Draft {
                    if self.last_areas.draft_slash_popup.height > 0 {
                        if in_rect(self.last_areas.draft_slash_list, mouse.column, mouse.row) {
                            if let Some(q) = active_slash_query(
                                &self.draft.text,
                                self.draft.cursor,
                                self.slash_dismissed,
                            )
                            .map(std::string::ToString::to_string)
                            {
                                let rel_y =
                                    (mouse.row - self.last_areas.draft_slash_list.y) as usize;
                                let picked = filter_slash_commands(
                                    &self.harness_profile.commands,
                                    &q,
                                )
                                .get(self.slash_scroll + rel_y)
                                .map(|c| (c.name.clone(), c.takes_required_arg));
                                if let Some((name, requires_arg)) = picked {
                                    if requires_arg {
                                        self.draft.set_text(&format!("/{name} "));
                                        self.reset_slash_nav();
                                    } else {
                                        self.draft.set_text(&format!("/{name}"));
                                        self.trigger_draft_launch();
                                    }
                                    return;
                                }
                            }
                        } else if !in_rect(
                            self.last_areas.draft_slash_popup,
                            mouse.column,
                            mouse.row,
                        ) && !in_rect(self.last_areas.draft_card, mouse.column, mouse.row)
                        {
                            self.slash_dismissed = true;
                        }
                    }
                    for (i, r) in self.last_areas.draft_attach_btns.iter().enumerate() {
                        if i < self.draft_attachments.len() && in_rect(*r, mouse.column, mouse.row) {
                            let removed = self.draft_attachments.remove(i);
                            self.set_toast(format!("已移除附件: {}", removed.name));
                            return;
                        }
                    }
                    if in_rect(self.last_areas.draft_harness_btn, mouse.column, mouse.row) {
                        self.cycle_draft_harness();
                        return;
                    }
                    if self.draft_history.len() > 0
                        && in_rect(self.last_areas.draft_hist_prev_btn, mouse.column, mouse.row)
                    {
                        self.draft_history.browse_prev(&mut self.draft);
                        return;
                    }
                    if self.draft_history.len() > 0
                        && in_rect(self.last_areas.draft_hist_next_btn, mouse.column, mouse.row)
                    {
                        self.draft_history.browse_next(&mut self.draft);
                        return;
                    }
                    if in_rect(self.last_areas.draft_submit_btn, mouse.column, mouse.row) {
                        self.trigger_draft_launch();
                        return;
                    }
                    if in_rect(self.last_areas.draft_version_btn, mouse.column, mouse.row) {
                        self.open_changelog_modal();
                        return;
                    }
                }
                self.focus = FocusPane::Main;
                if let ActiveView::Session(idx) = self.active_view {
                    if self
                        .sessions
                        .get(idx)
                        .map(|s| s.runtime.is_none())
                        .unwrap_or(false)
                        && in_rect(self.last_areas.dormant_wake_btn, mouse.column, mouse.row)
                    {
                        self.ensure_session_running(idx, false);
                        self.resize_active_pty();
                        return;
                    }
                }
                if let Some(sec_idx) = self.split_session_index() {
                    if in_rect(self.last_areas.split_header, mouse.column, mouse.row)
                        || in_rect(self.last_areas.split_pty_area, mouse.column, mouse.row)
                    {
                        self.split_focus_secondary = true;
                        if self
                            .sessions
                            .get(sec_idx)
                            .map(|s| s.runtime.is_none())
                            .unwrap_or(false)
                            && in_rect(
                                self.last_areas.split_dormant_wake_btn,
                                mouse.column,
                                mouse.row,
                            )
                        {
                            self.ensure_session_running(sec_idx, false);
                            self.resize_active_pty();
                            return;
                        }
                        if in_rect(self.last_areas.split_pty_area, mouse.column, mouse.row) {
                            if let Some(rt) = self.sessions.get(sec_idx).and_then(|s| s.runtime.as_ref()) {
                                let pill = scrollback_jump_pill_rect(
                                    self.last_areas.split_pty_area,
                                    Self::pty_scrollback_offset(rt),
                                );
                                if in_rect(pill, mouse.column, mouse.row) {
                                    Self::reset_scrollback_if_scrolled(rt);
                                    self.scrollback_jump_hovered = 0;
                                    return;
                                }
                            }
                            if mouse.modifiers.contains(KeyModifiers::ALT) {
                                let row = mouse.row - self.last_areas.split_pty_area.y;
                                self.handle_pty_anchor_click(sec_idx, row, false);
                                return;
                            }
                            let force_select = mouse.modifiers.contains(KeyModifiers::SHIFT);
                            let child_wants_mouse = self.active_pty_wants_mouse();
                            if !child_wants_mouse || force_select {
                                let r = mouse.row - self.last_areas.split_pty_area.y;
                                let c = mouse.column - self.last_areas.split_pty_area.x;
                                self.pty_selection = Some(PtySelection {
                                    start_row: r,
                                    start_col: c,
                                    end_row: r,
                                    end_col: c,
                                    dragging: true,
                                });
                                return;
                            }
                            self.pty_selection = None;
                            self.forward_mouse_to_pty(mouse);
                        }
                        return;
                    }
                }
                if matches!(self.active_view, ActiveView::Session(_))
                    && in_rect(self.last_areas.pty_area, mouse.column, mouse.row)
                {
                    self.split_focus_secondary = false;
                    if let Some(rt) = self
                        .active_session_index()
                        .and_then(|i| self.sessions.get(i))
                        .and_then(|s| s.runtime.as_ref())
                    {
                        let pill = scrollback_jump_pill_rect(
                            self.last_areas.pty_area,
                            Self::pty_scrollback_offset(rt),
                        );
                        if in_rect(pill, mouse.column, mouse.row) {
                            Self::reset_scrollback_if_scrolled(rt);
                            self.scrollback_jump_hovered = 0;
                            return;
                        }
                    }
                    if mouse.modifiers.contains(KeyModifiers::ALT) {
                        if let Some(act_idx) = self.active_session_index() {
                            let row = mouse.row - self.last_areas.pty_area.y;
                            self.handle_pty_anchor_click(act_idx, row, false);
                            return;
                        }
                    }
                    let force_select = mouse.modifiers.contains(KeyModifiers::SHIFT);
                    let child_wants_mouse = self.active_pty_wants_mouse();
                    if !child_wants_mouse || force_select {
                        let r = mouse.row - self.last_areas.pty_area.y;
                        let c = mouse.column - self.last_areas.pty_area.x;
                        self.pty_selection = Some(PtySelection {
                            start_row: r,
                            start_col: c,
                            end_row: r,
                            end_col: c,
                            dragging: true,
                        });
                        return;
                    }
                }
                self.pty_selection = None;
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::Moved => {
                self.scrollback_jump_hovered = if matches!(self.active_view, ActiveView::Session(_)) {
                    let main_hit = self
                        .active_session_index()
                        .and_then(|i| self.sessions.get(i))
                        .and_then(|s| s.runtime.as_ref())
                        .map(|rt| {
                            in_rect(
                                scrollback_jump_pill_rect(
                                    self.last_areas.pty_area,
                                    Self::pty_scrollback_offset(rt),
                                ),
                                mouse.column,
                                mouse.row,
                            )
                        })
                        .unwrap_or(false);
                    if main_hit {
                        1
                    } else {
                        let split_hit = self
                            .split_session_index()
                            .and_then(|i| self.sessions.get(i))
                            .and_then(|s| s.runtime.as_ref())
                            .map(|rt| {
                                in_rect(
                                    scrollback_jump_pill_rect(
                                        self.last_areas.split_pty_area,
                                        Self::pty_scrollback_offset(rt),
                                    ),
                                    mouse.column,
                                    mouse.row,
                                )
                            })
                            .unwrap_or(false);
                        if split_hit { 2 } else { 0 }
                    }
                } else {
                    0
                };
                self.header_shell_hovered = matches!(self.active_view, ActiveView::Session(_))
                    && in_rect(self.last_areas.header_shell_btn, mouse.column, mouse.row);
                self.header_sleep_hovered = matches!(self.active_view, ActiveView::Session(_))
                    && in_rect(self.last_areas.header_sleep_btn, mouse.column, mouse.row);
                self.header_urgent_hovered =
                    count_urgent_sessions(&self.sessions, self.active_view) > 0
                        && in_rect(self.last_areas.header_urgent_btn, mouse.column, mouse.row);
                self.header_diff_hovered = matches!(self.active_view, ActiveView::Session(_))
                    && self.active_git_branch.is_some()
                    && in_rect(self.last_areas.header_diff_btn, mouse.column, mouse.row);
                self.header_queue_hovered = self
                    .active_session_index()
                    .and_then(|i| self.sessions.get(i))
                    .map(|s| self.prompt_queues.pending_count(&s.meta.name) > 0)
                    .unwrap_or(false)
                    && in_rect(self.last_areas.header_queue_btn, mouse.column, mouse.row);
                self.header_profile_hovered = matches!(self.active_view, ActiveView::Session(_))
                    && self.active_profile.is_some()
                    && in_rect(self.last_areas.header_profile_btn, mouse.column, mouse.row);
                self.split_relay_hovered = self.split_session_index().is_some()
                    && in_rect(self.last_areas.split_relay_btn, mouse.column, mouse.row);
                self.split_close_hovered = self.split_session_index().is_some()
                    && in_rect(self.last_areas.split_close_btn, mouse.column, mouse.row);
                self.split_dormant_wake_hovered = self
                    .split_session_index()
                    .and_then(|i| self.sessions.get(i))
                    .map(|s| s.runtime.is_none())
                    .unwrap_or(false)
                    && in_rect(self.last_areas.split_dormant_wake_btn, mouse.column, mouse.row);
                self.dormant_wake_hovered = matches!(self.active_view, ActiveView::Session(idx) if self.sessions.get(idx).map(|s| s.runtime.is_none()).unwrap_or(false))
                    && in_rect(self.last_areas.dormant_wake_btn, mouse.column, mouse.row);
                self.sidebar_filter_hover = if self.sidebar_visible {
                    self.last_areas
                        .sidebar_filter_btns
                        .iter()
                        .enumerate()
                        .find(|(_, r)| in_rect(**r, mouse.column, mouse.row))
                        .map(|(i, _)| i as u8)
                } else {
                    None
                };
                self.sidebar_footer_hover = if self.sidebar_visible {
                    if in_rect(self.last_areas.sidebar_import_btn, mouse.column, mouse.row) {
                        Some(0)
                    } else if in_rect(
                        self.last_areas.sidebar_settings_btn,
                        mouse.column,
                        mouse.row,
                    ) {
                        Some(1)
                    } else if in_rect(self.last_areas.sidebar_help_btn, mouse.column, mouse.row) {
                        Some(2)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if self.active_view == ActiveView::Draft {
                    if self.last_areas.draft_slash_popup.height > 0
                        && in_rect(self.last_areas.draft_slash_list, mouse.column, mouse.row)
                    {
                        if let Some(q) = active_slash_query(
                            &self.draft.text,
                            self.draft.cursor,
                            self.slash_dismissed,
                        ) {
                            let len =
                                filter_slash_commands(&self.harness_profile.commands, q).len();
                            let idx = self.slash_scroll
                                + (mouse.row - self.last_areas.draft_slash_list.y) as usize;
                            if idx < len {
                                self.slash_selected = idx;
                            }
                        }
                    }
                    self.draft_hover_btn =
                        if in_rect(self.last_areas.draft_harness_btn, mouse.column, mouse.row) {
                            Some(0)
                        } else if self.draft_history.len() > 0
                            && in_rect(self.last_areas.draft_hist_prev_btn, mouse.column, mouse.row)
                        {
                            Some(1)
                        } else if self.draft_history.len() > 0
                            && in_rect(self.last_areas.draft_hist_next_btn, mouse.column, mouse.row)
                        {
                            Some(2)
                        } else if in_rect(self.last_areas.draft_submit_btn, mouse.column, mouse.row)
                        {
                            Some(3)
                        } else if in_rect(self.last_areas.draft_version_btn, mouse.column, mouse.row)
                        {
                            Some(4)
                        } else {
                            None
                        };
                } else {
                    self.draft_hover_btn = None;
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(mut sel) = self.pty_selection.filter(|s| s.dragging) {
                    let pty = self.focused_pty_area();
                    if pty.width > 0 && pty.height > 0 {
                        let clamped_col = mouse
                            .column
                            .clamp(pty.x, pty.x + pty.width.saturating_sub(1));
                        let clamped_row = mouse
                            .row
                            .clamp(pty.y, pty.y + pty.height.saturating_sub(1));
                        sel.end_row = clamped_row - pty.y;
                        sel.end_col = clamped_col - pty.x;
                        self.pty_selection = Some(sel);
                    }
                    return;
                }
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some(mut sel) = self.pty_selection.filter(|s| s.dragging) {
                    sel.dragging = false;
                    if sel.is_empty() {
                        self.pty_selection = None;
                    } else {
                        self.pty_selection = Some(sel);
                        self.copy_pty_selection(sel);
                    }
                    return;
                }
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::Up(_) | MouseEventKind::Drag(_) => {
                self.forward_mouse_to_pty(mouse);
            }
            MouseEventKind::ScrollUp => {
                let sb = self.last_areas.sidebar;
                if self.sidebar_visible && in_rect(sb, mouse.column, mouse.row) {
                    self.sidebar_scroll = self.sidebar_scroll.saturating_sub(1);
                } else if self.active_view == ActiveView::Draft
                    && self.last_areas.draft_slash_popup.height > 0
                    && in_rect(self.last_areas.draft_slash_popup, mouse.column, mouse.row)
                {
                    let list_h = self.last_areas.draft_slash_list.height.max(1) as usize;
                    if self.slash_scroll > 0 {
                        self.slash_scroll -= 1;
                        self.slash_selected =
                            self.slash_selected.min(self.slash_scroll + list_h - 1);
                    }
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
                } else if self.active_view == ActiveView::Draft
                    && self.last_areas.draft_slash_popup.height > 0
                    && in_rect(self.last_areas.draft_slash_popup, mouse.column, mouse.row)
                {
                    if let Some(q) = active_slash_query(
                        &self.draft.text,
                        self.draft.cursor,
                        self.slash_dismissed,
                    ) {
                        let len = filter_slash_commands(&self.harness_profile.commands, q).len();
                        let list_h = self.last_areas.draft_slash_list.height.max(1) as usize;
                        if self.slash_scroll + list_h < len {
                            self.slash_scroll += 1;
                            self.slash_selected = self.slash_selected.max(self.slash_scroll);
                        }
                    }
                } else {
                    self.handle_pty_scroll(mouse, false);
                }
            }
            _ => {}
        }
    }

    fn active_pty_wants_mouse(&self) -> bool {
        let Some(idx) = self.focused_session_index() else {
            return false;
        };
        self.sessions
            .get(idx)
            .and_then(|item| item.runtime.as_ref())
            .and_then(|rt| rt.parser.lock().ok())
            .map(|p| p.screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None)
            .unwrap_or(false)
    }

    fn copy_pty_selection(&mut self, sel: PtySelection) {
        let Some(idx) = self.focused_session_index() else {
            return;
        };
        let text = self
            .sessions
            .get(idx)
            .and_then(|item| item.runtime.as_ref())
            .and_then(|rt| rt.parser.lock().ok())
            .map(|p| {
                let (s, e) = sel.ordered();
                extract_screen_selection(p.screen(), s, e)
            })
            .unwrap_or_default();
        if !text.trim().is_empty() {
            copy_to_clipboard_osc52(&text);
            let chars = text.chars().count();
            self.set_toast(format!("已复制选中内容 ({chars} 字符)"));
        }
    }

    fn forward_mouse_to_pty(&self, mouse: MouseEvent) {
        let (idx, pty) = if self.split_session_index().is_some()
            && in_rect(self.last_areas.split_pty_area, mouse.column, mouse.row)
        {
            (self.split_session_index(), self.last_areas.split_pty_area)
        } else {
            (self.active_session_index(), self.last_areas.pty_area)
        };
        let Some(idx) = idx else {
            return;
        };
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
        let (idx, pty) = if self.split_session_index().is_some()
            && in_rect(self.last_areas.split_pty_area, mouse.column, mouse.row)
        {
            (self.split_session_index(), self.last_areas.split_pty_area)
        } else {
            (self.active_session_index(), self.last_areas.pty_area)
        };
        let Some(idx) = idx else {
            return;
        };
        let Some(item) = self.sessions.get(idx) else {
            return;
        };
        let Some(ref rt) = item.runtime else {
            return;
        };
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

    fn handle_paste(&mut self, text: &str) {
        let clean_single = text.replace(['\r', '\n'], "");
        let mut refresh_attach_dir: Option<String> = None;
        match &mut self.modal {
            ModalState::Settings(sm) => {
                match sm.field {
                    0 => sm.workspace_dir.push_str(&clean_single),
                    3 => sm.custom_base_url.push_str(&clean_single),
                    4 => sm.custom_model.push_str(&clean_single),
                    5 => sm.custom_api_key_env.push_str(&clean_single),
                    7 => sm.banner_image.push_str(&clean_single),
                    8 => sm.wallpaper_image.push_str(&clean_single),
                    _ => {}
                }
                return;
            }
            ModalState::Rename { input, .. } => {
                input.push_str(&clean_single);
                return;
            }
            ModalState::CommandPalette {
                query,
                selected,
                scroll,
            } => {
                query.push_str(&clean_single);
                *selected = 0;
                *scroll = 0;
                return;
            }
            ModalState::ScrollbackSearch {
                query,
                selected,
                scroll,
                ..
            } => {
                query.push_str(&clean_single);
                *selected = 0;
                *scroll = 0;
                return;
            }
            ModalState::ImportConversation {
                query,
                selected,
                scroll,
                ..
            } => {
                query.push_str(&clean_single);
                *selected = 0;
                *scroll = 0;
                return;
            }
            ModalState::AttachFolder {
                input,
                selected,
                scroll,
                ..
            } => {
                input.push_str(&clean_single);
                *selected = 0;
                *scroll = 0;
                refresh_attach_dir = Some(input.clone());
            }
            ModalState::FilePicker {
                query,
                selected,
                scroll,
                ..
            } => {
                query.push_str(&clean_single);
                *selected = 0;
                *scroll = 0;
                return;
            }
            ModalState::SnippetPicker {
                query,
                selected,
                scroll,
                creating,
                draft_title,
                draft_body,
                draft_focus,
                ..
            } => {
                if *creating {
                    if *draft_focus == 0 {
                        draft_title.push_str(&clean_single);
                    } else {
                        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                        draft_body.push_str(&normalized);
                    }
                } else {
                    query.push_str(&clean_single);
                    *selected = 0;
                    *scroll = 0;
                }
                return;
            }
            ModalState::Broadcast { prompt, .. } => {
                prompt.push_str(&clean_single);
                return;
            }
            ModalState::PromptQueue {
                session_name,
                input,
                editing_id,
                ..
            } => {
                if editing_id.is_none() {
                    let batch = PromptQueueManager::parse_batch_lines(text);
                    if batch.len() >= 2 {
                        let slug = session_name.clone();
                        let (added, skipped) =
                            self.prompt_queues.enqueue_batch_lines(&slug, &batch, now_secs());
                        if added > 0 {
                            let _ = self
                                .prompt_queues
                                .save_to_path(&QcinConfig::prompt_queues_path());
                            let total = self.prompt_queues.pending_count(&slug);
                            let msg = if skipped > 0 {
                                format!(
                                    "⚡ 已批量入队 {added} 条（{skipped} 条超出上限，共 {total} 条）"
                                )
                            } else {
                                format!("⚡ 已批量入队 {added} 条指令（共 {total} 条）")
                            };
                            self.set_toast(msg);
                        } else {
                            self.set_toast("队列已满（最多 32 条）");
                        }
                        return;
                    }
                }
                input.push_str(&clean_single);
                return;
            }
            ModalState::GitDiff {
                commit_input: Some(msg),
                ..
            } => {
                msg.push_str(&clean_single);
                return;
            }
            ModalState::Changelog {
                query,
                selected,
                list_scroll,
                detail_scroll,
                ..
            } => {
                query.push_str(&clean_single);
                *selected = 0;
                *list_scroll = 0;
                *detail_scroll = 0;
                return;
            }
            ModalState::WorkspaceProfiles {
                query,
                selected,
                scroll,
                saving,
                draft_name,
                ..
            } => {
                if *saving {
                    draft_name.push_str(&clean_single);
                } else {
                    query.push_str(&clean_single);
                    *selected = 0;
                    *scroll = 0;
                }
                return;
            }
            ModalState::None => {}
            _ => return,
        }
        if let Some(inp) = refresh_attach_dir {
            self.refresh_dir_candidates(&inp);
            return;
        }

        if self.search_active {
            self.search_query.push_str(&clean_single);
            self.sidebar_scroll = 0;
            return;
        }

        if let Some(sub) = self.subshell.as_ref().filter(|s| s.visible) {
            Self::reset_scrollback_if_scrolled(&sub.runtime);
            let payload = wrap_bracketed_paste(text, false);
            sub.runtime.write_bytes(&payload);
            return;
        }

        match self.active_view {
            ActiveView::Draft => {
                let dropped = extract_pasted_file_paths(text);
                if !dropped.is_empty() {
                    let mut added = 0usize;
                    for p in &dropped {
                        if self.add_draft_attachment(p, false) {
                            added += 1;
                        }
                    }
                    if added > 0 {
                        self.set_toast(format!("已附加 {added} 个文件"));
                    } else {
                        self.set_toast("文件已在附件列表中");
                    }
                } else {
                    self.draft_history.reset_browse();
                    self.reset_slash_nav();
                    self.draft.insert_str(text);
                }
            }
            ActiveView::Session(_) => {
                if let Some(target_idx) = self.focused_session_index() {
                    if let Some(item) = self.sessions.get(target_idx) {
                        if let Some(ref rt) = item.runtime {
                            Self::reset_scrollback_if_scrolled(rt);
                            let payload = wrap_bracketed_paste(text, false);
                            rt.write_bytes(&payload);
                        }
                    }
                }
            }
        }
    }
}

fn in_rect(r: Rect, col: u16, row: u16) -> bool {
    r.width > 0 && r.height > 0 && col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

fn run_cli_theme(args: &[String]) -> io::Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" | "ls" => {
            let cfg = QcinConfig::load_or_create();
            let merged = cfg.merged_custom_themes();
            let ids = config::all_theme_ids(&merged);
            let active = cfg.theme.trim().to_ascii_lowercase();
            for id in ids {
                let mark = if id == active { "*" } else { " " };
                let label = resolve_theme_display_name(&id, &merged);
                let tag = if merged.contains_key(&id) {
                    "  [DIY]"
                } else {
                    ""
                };
                println!("{mark} {id:<12} {label}{tag}");
            }
            println!("\nthemes dir: {}", QcinConfig::themes_dir().display());
            Ok(())
        }
        "set" => {
            let Some(raw) = args.get(1) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "用法: qcin theme set <id>",
                ));
            };
            let mut cfg = QcinConfig::load_or_create();
            let merged = cfg.merged_custom_themes();
            let lower = raw.trim().to_ascii_lowercase();
            let resolved = if merged.contains_key(&lower) {
                lower
            } else {
                let norm = normalize_theme_id(&lower);
                if norm != "vivid" || lower == "vivid" || lower == "default" {
                    norm.to_string()
                } else {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("未知主题: {raw}（运行 `qcin theme list` 查看可用主题）"),
                    ));
                }
            };
            let label = resolve_theme_display_name(&resolved, &merged);
            cfg.theme = resolved.clone();
            cfg.save().map_err(io::Error::other)?;
            println!("主题已切换 -> {resolved} ({label})");
            Ok(())
        }
        "init" | "new" | "diy" => {
            let name = args.get(1).map(String::as_str).unwrap_or("my-diy");
            let (id, path) = create_diy_theme_template(name)
                .map_err(io::Error::other)?;
            let mut cfg = QcinConfig::load_or_create();
            cfg.theme = id.clone();
            cfg.save().map_err(io::Error::other)?;
            println!("已创建并启用 DIY 主题 [{id}]: {}", path.display());
            println!("编辑该文件保存后，运行中的 Qcin 将在 1 秒内自动热重载。");
            Ok(())
        }
        other => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("未知 theme 子命令: {other}（支持: list | set <id> | init [name]）"),
        )),
    }
}

fn run_cli_banner(args: &[String]) -> io::Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("show");
    match sub {
        "show" | "get" => {
            let cfg = QcinConfig::load_or_create();
            let cur = cfg.banner_image.trim();
            if cur.is_empty() {
                println!("banner: (none)");
            } else {
                println!("banner: {cur}");
            }
            println!(
                "presets: {}",
                config::BANNER_PRESETS
                    .iter()
                    .filter(|p| !p.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            Ok(())
        }
        "clear" | "none" | "off" => {
            let mut cfg = QcinConfig::load_or_create();
            cfg.banner_image.clear();
            cfg.save().map_err(io::Error::other)?;
            println!("启动图已清空（恢复极简模式）");
            Ok(())
        }
        "set" => {
            let Some(raw) = args.get(1) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "用法: qcin banner set <path|preset:qcin|preset:portal|preset:bolt|preset:crab|preset:cat|none>",
                ));
            };
            let trimmed = raw.trim();
            let value = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
                String::new()
            } else if trimmed.to_ascii_lowercase().starts_with("preset:") {
                let lower = trimmed.to_ascii_lowercase();
                if !config::BANNER_PRESETS.contains(&lower.as_str()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("未知预设: {trimmed}（可选: preset:qcin | preset:portal | preset:bolt | preset:crab | preset:cat）"),
                    ));
                }
                lower
            } else {
                let expanded = config::expand_tilde(trimmed);
                if !expanded.is_file() {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("找不到启动图文件: {}", expanded.display()),
                    ));
                }
                expanded.to_string_lossy().to_string()
            };
            let mut cfg = QcinConfig::load_or_create();
            cfg.banner_image = value.clone();
            cfg.save().map_err(io::Error::other)?;
            if value.is_empty() {
                println!("启动图已清空（恢复极简模式）");
            } else {
                println!("启动图已设置 -> {value}");
            }
            Ok(())
        }
        other => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("未知 banner 子命令: {other}（支持: show | set <path|preset:*|none> | clear）"),
        )),
    }
}

fn run_cli_wallpaper(args: &[String]) -> io::Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("show");
    match sub {
        "show" | "get" => {
            let cfg = QcinConfig::load_or_create();
            let cur = cfg.wallpaper_image.trim();
            if cur.is_empty() {
                println!("wallpaper: (none)");
            } else {
                println!("wallpaper: {cur}");
            }
            println!("opacity:   {}%", cfg.wallpaper_opacity.clamp(15, 100));
            println!(
                "presets:   {}",
                WALLPAPER_PRESETS
                    .iter()
                    .filter(|p| !p.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            Ok(())
        }
        "clear" | "none" | "off" => {
            let mut cfg = QcinConfig::load_or_create();
            cfg.wallpaper_image.clear();
            cfg.save().map_err(io::Error::other)?;
            println!("壁纸已关闭");
            Ok(())
        }
        "opacity" => {
            let Some(raw) = args.get(1) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "用法: qcin wp opacity <15..100>",
                ));
            };
            let val: u8 = raw.trim().trim_end_matches('%').parse().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, format!("无效融合度数值: {raw}"))
            })?;
            let clamped = val.clamp(15, 100);
            let mut cfg = QcinConfig::load_or_create();
            cfg.wallpaper_opacity = clamped;
            cfg.save().map_err(io::Error::other)?;
            println!("壁纸融合度已设置 -> {clamped}%");
            Ok(())
        }
        "set" => {
            let Some(raw) = args.get(1) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "用法: qcin wp set <path|preset:aurora|preset:nebula|preset:sunset|preset:sakura|preset:topo|none> [--opacity <15..100>]",
                ));
            };
            let trimmed = raw.trim();
            let value = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
                String::new()
            } else if trimmed.to_ascii_lowercase().starts_with("preset:") {
                let lower = trimmed.to_ascii_lowercase();
                let canonical = if lower == "preset:wave" {
                    "preset:topo".to_string()
                } else {
                    lower
                };
                if !WALLPAPER_PRESETS.contains(&canonical.as_str()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("未知壁纸预设: {trimmed}（可选: preset:aurora | preset:nebula | preset:sunset | preset:sakura | preset:topo）"),
                    ));
                }
                canonical
            } else {
                let expanded = config::expand_tilde(trimmed);
                if !expanded.is_file() {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("找不到壁纸文件: {}", expanded.display()),
                    ));
                }
                expanded.to_string_lossy().to_string()
            };
            let mut cfg = QcinConfig::load_or_create();
            cfg.wallpaper_image = value.clone();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--opacity" | "-o" => {
                        if let Some(o) = args.get(i + 1) {
                            let val: u8 =
                                o.trim().trim_end_matches('%').parse().map_err(|_| {
                                    io::Error::new(
                                        io::ErrorKind::InvalidInput,
                                        format!("无效融合度数值: {o}"),
                                    )
                                })?;
                            cfg.wallpaper_opacity = val.clamp(15, 100);
                            i += 2;
                            continue;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            cfg.save().map_err(io::Error::other)?;
            if value.is_empty() {
                println!("壁纸已关闭");
            } else {
                println!("壁纸已设置 -> {value} ({}%)", cfg.wallpaper_opacity);
            }
            Ok(())
        }
        other => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("未知 wp 子命令: {other}（支持: show | set <path|preset:*|none> | opacity <15..100> | clear）"),
        )),
    }
}

fn run_cli_profile(args: &[String]) -> io::Result<()> {
    let path = QcinConfig::profiles_path();
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" | "ls" => {
            let profiles = load_workspace_profiles_from(&path);
            if profiles.is_empty() {
                println!("尚无已保存的工作区阵型快照（在 Qcin 内按 Alt+0 后按 Alt+S 保存）");
                return Ok(());
            }
            println!("已保存的工作区阵型快照 ({}):", profiles.len());
            for p in &profiles {
                let split_str = match p.split_session.as_deref() {
                    Some(s) => format!(" · ⇄ 分屏:{s} ({}%/{}%)", p.split_ratio_pct, 100u8.saturating_sub(p.split_ratio_pct)),
                    None => String::new(),
                };
                let harnesses: Vec<&str> = p.sessions.iter().map(|s| s.harness.as_str()).collect();
                println!(
                    "  ◈ {:<20} {} 会话 [{}]{}",
                    p.name,
                    p.sessions.len(),
                    harnesses.join(", "),
                    split_str
                );
            }
            println!("\n启动方式: qcin -P <名称或前缀>");
            Ok(())
        }
        "rm" | "del" | "delete" | "remove" => {
            let Some(target) = args.get(1) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "用法: qcin profile rm <名称>",
                ));
            };
            let mut profiles = load_workspace_profiles_from(&path);
            if delete_workspace_profile(&mut profiles, target) {
                save_workspace_profiles_to(&path, &profiles)
                    .map_err(io::Error::other)?;
                println!("已删除工作区阵型快照: {target}");
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("未找到阵型快照: {target}"),
                ))
            }
        }
        other => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("未知 profile 子命令: {other}（支持: list | rm <name>）"),
        )),
    }
}

fn main() -> io::Result<()> {
    updater::cleanup_old_binary();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(cmd) = args.first().map(String::as_str) {
        match cmd {
            "up" | "u" | "update" | "--update" => {
                let check_only = args.iter().any(|a| a == "--check" || a == "-c");
                let force = args.iter().any(|a| a == "--force" || a == "-f");
                return updater::run_cli_update(check_only, force);
            }
            "install" | "setup" => {
                return updater::run_cli_install();
            }
            "theme" => {
                return run_cli_theme(&args[1..]);
            }
            "banner" => {
                return run_cli_banner(&args[1..]);
            }
            "wp" | "wallpaper" => {
                return run_cli_wallpaper(&args[1..]);
            }
            "changelog" | "log" | "whatsnew" => {
                let show_all = args.iter().any(|a| a == "--all" || a == "-a");
                let ver_arg = args[1..]
                    .iter()
                    .find(|a| !a.starts_with('-'))
                    .map(String::as_str);
                print!("{}", changelog::format_cli_changelog(ver_arg, show_all));
                return Ok(());
            }
            "profile" | "profiles" | "pf" => {
                return run_cli_profile(&args[1..]);
            }
            _ => {}
        }
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("qcin {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "qcin {} — instant-capture, harness-agnostic dual-pane TUI\n\
             Usage:\n\
               qcin                              Open directly in Draft mode\n\
               qcin <prompt>                     Auto-name & launch a new session immediately\n\
               qcin --dir <path> | qcin .        Attach & open an existing project directory\n\
               qcin --import <path|session-id>   Import an existing Pi/Codex/Claude conversation\n\
               qcin -P, --profile [name]         Launch directly into a saved Workspace Profile (or open picker)\n\
               qcin profile [list|rm <name>]     List or remove saved Workspace Profiles\n\
               qcin up|u|update [--check|-f]     Self-update to latest GitHub Release (SHA-256 verified)\n\
               qcin install                      Install current binary to PATH (~/.local/bin or LocalAppData)\n\
               qcin theme [list|set <id>|init [name]]   Manage built-in & DIY themes\n\
               qcin banner [show|set <path|preset:*>|clear]  Manage DIY start-screen banner\n\
               qcin wp|wallpaper [show|set|opacity|clear]  Manage DIY terminal-blended wallpaper\n\
               qcin log|changelog [--all|vX.Y.Z]  View curated release notes (default: latest 3)\n\
               qcin -H, --harness <name>         Override default harness (pi/codex/claude/opencode)\n\
               qcin --check | --version | --help\n\
             Config: {}\n\
             Themes: {}\n\
             Shortcuts: Alt+P palette | Alt+\\ split | Alt+; queue | Alt+Y handoff/worktree | Alt+A attach | Alt+V media | Alt+I import | Alt+T shell | Alt+F find | Alt+N new | Alt+1..9 jump | Alt+Tab MRU | Alt+J/K switch | Alt+/ search | Alt+C copy path | Alt+M harness | Alt+B sidebar | Alt+, settings | Alt+? help | Alt+Q quit",
            env!("CARGO_PKG_VERSION"),
            QcinConfig::config_path().display(),
            QcinConfig::themes_dir().display()
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--check") {
        let cfg = QcinConfig::load_or_create();
        let ws = cfg.resolved_workspace_dir();
        let _ = fs::create_dir_all(&ws);
        let merged = cfg.merged_custom_themes();
        let banner_label = if cfg.banner_image.trim().is_empty() {
            "(none)"
        } else {
            cfg.banner_image.trim()
        };
        let wp_label = if cfg.wallpaper_image.trim().is_empty() {
            "(none)".to_string()
        } else {
            format!(
                "{} ({}%)",
                cfg.wallpaper_image.trim(),
                cfg.wallpaper_opacity.clamp(15, 100)
            )
        };
        println!("config:    {}", QcinConfig::config_path().display());
        println!("workspace: {}", ws.display());
        println!("harness:   {}", cfg.default_harness);
        println!(
            "theme:     {} (custom: {})",
            resolve_theme_display_name(&cfg.theme, &merged),
            merged.len()
        );
        println!("banner:    {banner_label}");
        println!("wallpaper: {wp_label}");
        println!(
            "notify:    {}",
            if cfg.desktop_notifications { "on" } else { "off" }
        );
        println!(
            "keyboard:  {}",
            if supports_kitty_keyboard() {
                "kitty (CSI > 1 u)"
            } else {
                "standard"
            }
        );
        match cfg.resolve_naming_endpoint(&cfg.default_harness) {
            Some(ep) => println!(
                "naming:    {} -> {} (model: {})",
                ep.source_label, ep.base_url, ep.model
            ),
            None => println!("naming:    local-fallback (no endpoint detected)"),
        }
        return Ok(());
    }

    // Parse optional CLI flags: --dir <path>, --import <path|id>, -H/--harness <name>, -p/--prompt <text>, or positional dir/prompt
    let mut cli_dir: Option<PathBuf> = None;
    let mut cli_import: Option<String> = None;
    let mut cli_open_import_modal = false;
    let mut cli_profile: Option<String> = None;
    let mut cli_open_profile_modal = false;
    let mut cli_harness: Option<String> = None;
    let mut cli_prompt_parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" | "-d" => {
                if let Some(val) = args.get(i + 1) {
                    cli_dir = Some(config::expand_tilde(val));
                    i += 2;
                    continue;
                }
            }
            "--profile" | "-P" => {
                if let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-')) {
                    cli_profile = Some(val.clone());
                    i += 2;
                    continue;
                } else {
                    cli_open_profile_modal = true;
                }
            }
            "--import" | "-I" => {
                if let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-')) {
                    cli_import = Some(val.clone());
                    i += 2;
                    continue;
                } else {
                    cli_open_import_modal = true;
                }
            }
            "--harness" | "-H" => {
                if let Some(val) = args.get(i + 1) {
                    cli_harness = Some(val.clone());
                    i += 2;
                    continue;
                }
            }
            "--prompt" | "-p" => {
                if let Some(val) = args.get(i + 1) {
                    cli_prompt_parts.push(val.clone());
                    i += 2;
                    continue;
                }
            }
            other if !other.starts_with('-') => {
                let candidate = config::expand_tilde(other);
                if cli_dir.is_none() && cli_prompt_parts.is_empty() && candidate.is_dir() {
                    cli_dir = Some(candidate);
                } else {
                    cli_prompt_parts.push(other.to_string());
                }
            }
            _ => {}
        }
        i += 1;
    }

    install_panic_hook();
    let _guard = TerminalGuard::enter()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let cache_path = update_check_cache_path();
    let prev_seen_ver = updater::read_last_seen_version(&cache_path);
    let mut app = App::new(cli_harness.clone());
    if let Some(ref prof_query) = cli_profile {
        match find_workspace_profile(&app.profiles, prof_query) {
            ProfileLookup::Found(p) => {
                let cloned = p.clone();
                app.apply_workspace_profile(&cloned);
            }
            ProfileLookup::Ambiguous(names) => {
                let joined = names.join(", ");
                app.open_profiles_modal_with_query(prof_query.clone());
                app.set_toast(format!("匹配到多个阵型（{joined}），请选择"));
            }
            ProfileLookup::NotFound => {
                app.open_profiles_modal_with_query(prof_query.clone());
                app.set_toast(format!("未找到阵型快照「{prof_query}」"));
            }
        }
    } else if cli_open_profile_modal {
        app.open_profiles_modal();
    } else if let Some(ref target) = cli_import {
        app.import_from_raw_target(target, cli_harness.as_deref(), cli_dir.as_deref());
    } else if cli_open_import_modal {
        app.open_import_modal();
    } else if let Some(ref dir) = cli_dir {
        app.attach_external_dir(dir);
    } else if !cli_prompt_parts.is_empty() {
        app.draft.insert_str(&cli_prompt_parts.join(" "));
        app.trigger_draft_launch();
    }
    if app.has_unseen_changelog && app.toast.is_none() {
        let cur = env!("CARGO_PKG_VERSION");
        if let Some(prev) = prev_seen_ver {
            app.set_toast(format!(
                "✨ 已升级至 v{cur} (原 v{prev}) · 点击右下角版本号或 Alt+P 查看更新日志"
            ));
        } else {
            app.set_toast(format!(
                "✨ Qcin v{cur} · 点击右下角版本号或 Alt+P 查看版本更新日志"
            ));
        }
    }

    let mut update_rx = Some(updater::spawn_background_update_check(cache_path));
    let mut scheduler = RenderScheduler::new(now_secs());
    let mut session_elapsed: HashMap<String, u64> = HashMap::new();
    let mut last_host_osc_progress: u16 = 0;

    while !app.should_quit {
        if let Some(rx) = update_rx.as_ref() {
            match rx.try_recv() {
                Ok(Some(tag)) => {
                    app.set_toast(format!("↑ 新版本 {tag} 可用 (运行 qcin up 升级)"));
                    scheduler.mark_dirty();
                    update_rx = None;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    update_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = app.pending_self_update.as_ref() {
            match rx.try_recv() {
                Ok(Ok(msg)) => {
                    app.set_toast(msg);
                    app.pending_self_update = None;
                    scheduler.mark_dirty();
                }
                Ok(Err(err)) => {
                    app.set_toast(format!("更新失败: {err}"));
                    app.pending_self_update = None;
                    scheduler.mark_dirty();
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    app.set_toast("后台更新线程已退出");
                    app.pending_self_update = None;
                    scheduler.mark_dirty();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let picker_event = app.pending_image_picker.as_ref().and_then(|(target, rx)| {
            match rx.try_recv() {
                Ok(res) => Some((*target, Ok(res))),
                Err(mpsc::TryRecvError::Disconnected) => Some((*target, Err(()))),
                Err(mpsc::TryRecvError::Empty) => None,
            }
        });
        if let Some((target, ev)) = picker_event {
            app.pending_image_picker = None;
            match ev {
                Ok(Ok(Some(path))) => {
                    let path_str = path.to_string_lossy().to_string();
                    match target {
                        ImagePickerTarget::Wallpaper => {
                            if let ModalState::Settings(ref mut sm) = app.modal {
                                sm.wallpaper_image = path_str.clone();
                            }
                            app.set_wallpaper_spec(&path_str);
                        }
                        ImagePickerTarget::Banner => {
                            if let ModalState::Settings(ref mut sm) = app.modal {
                                sm.banner_image = path_str.clone();
                            }
                            app.set_banner_spec(&path_str);
                        }
                    }
                }
                Ok(Ok(None)) => app.set_toast("已取消选择图片"),
                Ok(Err(e)) => app.set_toast(e),
                Err(()) => {}
            }
            scheduler.mark_dirty();
        }
        if app.poll_pending_renames() {
            scheduler.mark_dirty();
        }

        let active_idx = match app.active_view {
            ActiveView::Session(idx) => Some(idx),
            ActiveView::Draft => None,
        };
        let split_idx = app.split_session_index();
        let now_inst = Instant::now();
        let mut notify_toast: Option<String> = None;
        let mut any_working = false;
        let mut visible_working = false;
        for (idx, item) in app.sessions.iter_mut().enumerate() {
            let prev = item.cached_status;
            let next = item.status();
            if prev != next {
                scheduler.mark_dirty();
            }
            if next == SessionStatus::Working {
                any_working = true;
                if active_idx == Some(idx) || split_idx == Some(idx) {
                    visible_working = true;
                }
                if !app.working_since.contains_key(item.meta.name.as_str()) {
                    app.working_since.insert(item.meta.name.clone(), now_inst);
                }
            }
            let elapsed_done = if prev == SessionStatus::Working && next != SessionStatus::Working {
                app.working_since.remove(item.meta.name.as_str()).map(|t| {
                    let s = t.elapsed().as_secs();
                    app.last_run_secs.insert(item.meta.name.clone(), s);
                    s
                })
            } else {
                None
            };
            let is_visible = active_idx == Some(idx) || split_idx == Some(idx);
            let became_urgent_blocked =
                prev != SessionStatus::Blocked && next == SessionStatus::Blocked;
            if became_urgent_blocked
                || (!is_visible
                    && prev == SessionStatus::Working
                    && matches!(next, SessionStatus::Idle | SessionStatus::Exited))
            {
                if !is_visible {
                    item.has_unread = true;
                }
                let nz_exit = item
                    .runtime
                    .as_ref()
                    .and_then(session::SessionRuntime::last_nonzero_exit_code);
                let dur_suffix = elapsed_done
                    .filter(|&s| s >= 2)
                    .map(|s| format!(" ({})", format_duration_short(s)))
                    .unwrap_or_default();
                let tag = match next {
                    SessionStatus::Blocked => {
                        if let Some(code) = nz_exit {
                            format!("🔔 异常退出({code})")
                        } else {
                            "🔔 待确认".to_string()
                        }
                    }
                    SessionStatus::Idle => "✓ 已完成".to_string(),
                    SessionStatus::Exited => "× 已退出".to_string(),
                    _ => String::new(),
                };
                let msg = format!("{tag}{dur_suffix}: {}", item.meta.display_title());
                if !is_visible {
                    notify_toast = Some(msg.clone());
                    let _ = write!(io::stdout(), "\x07");
                    let _ = io::stdout().flush();
                } else if became_urgent_blocked {
                    notify_toast = Some(msg.clone());
                }
                if app.config.desktop_notifications
                    && (became_urgent_blocked
                        || (!is_visible && elapsed_done.unwrap_or(0) >= 5))
                    && app.notify_gate.should_notify(item.meta.name.as_str(), now_inst)
                {
                    send_desktop_notification("Qcin", &msg, became_urgent_blocked);
                }
            }
            let mut poll_queue_dirty = false;
            match app
                .prompt_queues
                .poll_ready_dispatch(item.meta.name.as_str(), next, now_inst, 1200)
            {
                QueuePollOutcome::Idle => {}
                QueuePollOutcome::AutoPaused(reason) => {
                    poll_queue_dirty = true;
                    notify_toast = Some(format!(
                        "⏸ 队列已自动暂停 ({}): {reason}",
                        item.meta.display_title()
                    ));
                    scheduler.mark_dirty();
                }
                QueuePollOutcome::Dispatch(qitem) => {
                    poll_queue_dirty = true;
                    if let Some(ref rt) = item.runtime {
                        let payload = wrap_bracketed_paste(&qitem.text, true);
                        rt.write_bytes(&payload);
                        item.meta.last_active_at = now_secs();
                        item.cached_status = SessionStatus::Working;
                        app.working_since.insert(item.meta.name.clone(), now_inst);
                        let rem = app.prompt_queues.pending_count(item.meta.name.as_str());
                        notify_toast = Some(format!(
                            "⚡ 自动派发队列指令 -> {} (剩余 {rem})",
                            item.meta.display_title()
                        ));
                        scheduler.mark_dirty();
                    } else {
                        app.prompt_queues
                            .requeue_front(item.meta.name.as_str(), qitem);
                        app.prompt_queues.pause_with_reason(
                            item.meta.name.as_str(),
                            "会话未运行，已暂停并保留在队首",
                        );
                        notify_toast = Some(format!(
                            "⏸ 队列已暂停 ({}): 会话未运行，指令已保留在队首",
                            item.meta.display_title()
                        ));
                        scheduler.mark_dirty();
                    }
                }
            }
            if poll_queue_dirty {
                let _ = app
                    .prompt_queues
                    .save_to_path(&QcinConfig::prompt_queues_path());
            }
        }
        if let Some(msg) = notify_toast {
            app.set_toast(msg);
            scheduler.mark_dirty();
        }
        if app.poll_config_hot_reload() {
            scheduler.mark_dirty();
        }
        if app.refresh_active_git_branch(false) {
            scheduler.mark_dirty();
        }

        if let Some(ref mut sub) = app.subshell {
            let st = sub.runtime.poll_status();
            if st == SessionStatus::Exited {
                let was_bg = !sub.visible;
                app.subshell = None;
                app.set_toast(if was_bg {
                    "后台临时终端已退出"
                } else {
                    "临时终端已退出"
                });
                scheduler.mark_dirty();
            } else if st == SessionStatus::Working {
                any_working = true;
            }
        }

        let size = terminal.size()?;
        let total = Rect::new(0, 0, size.width, size.height);
        app.last_frame = total;
        let new_areas = compute_layout(
            total,
            app.sidebar_visible,
            app.sidebar_width,
            app.search_active,
        );
        if new_areas.pty_area != app.last_areas.pty_area {
            app.last_areas = new_areas;
            app.resize_active_pty();
            scheduler.mark_dirty();
        } else {
            app.last_areas = new_areas;
        }
        if app.active_view == ActiveView::Draft {
            app.refresh_draft_banner(app.last_areas.main_pane);
        }

        let timer_sec = if visible_working { now_secs() } else { 0 };
        let active_pty_gen = active_idx
            .and_then(|idx| app.sessions.get(idx))
            .and_then(|item| item.runtime.as_ref())
            .map(session::SessionRuntime::dirty_generation)
            .unwrap_or(0)
            .wrapping_add(
                split_idx
                    .and_then(|idx| app.sessions.get(idx))
                    .and_then(|item| item.runtime.as_ref())
                    .map(|rt| rt.dirty_generation().wrapping_mul(17))
                    .unwrap_or(0),
            )
            .wrapping_add(
                app.subshell
                    .as_ref()
                    .filter(|s| s.visible)
                    .map(|s| s.runtime.dirty_generation().wrapping_mul(31))
                    .unwrap_or(0),
            )
            .wrapping_add(timer_sec.wrapping_mul(131));

        let naming_ms = app.active_session_index().and_then(|idx| {
            let slug = &app.sessions.get(idx)?.meta.name;
            app.pending_renames
                .iter()
                .find(|p| &p.slug == slug)
                .map(|p| p.started.elapsed().as_millis())
        });
        let toast = app.current_toast().map(std::string::ToString::to_string);

        if scheduler.should_draw(
            total,
            active_pty_gen,
            toast.is_some(),
            now_secs(),
            naming_ms.is_some(),
            Instant::now(),
        ) {
            let visible_indices = app.visible_session_indices();
            if let ModalState::MediaPreview {
                selected,
                kitty_supported: false,
                ..
            } = app.modal
            {
                let preview = media_modal_rects(total).preview;
                if let Some(cand) = app.media_candidates.get(selected) {
                    let path = cand.path.clone();
                    app.ensure_media_halfblock(&path, preview.width, preview.height);
                } else {
                    app.media_halfblock = None;
                }
            } else {
                app.media_halfblock = None;
            }
            let wp_area = match app.active_view {
                ActiveView::Draft => Some(app.last_areas.main_pane),
                ActiveView::Session(idx)
                    if app
                        .sessions
                        .get(idx)
                        .map(|s| s.runtime.is_none())
                        .unwrap_or(false) =>
                {
                    Some(app.last_areas.pty_area)
                }
                _ => None,
            };
            let (wp_spec, wp_stamp, wp_opacity, wp_accents) = app.active_wallpaper_params();
            let use_kitty_wallpaper = supports_kitty_wallpaper()
                && wp_area.is_some()
                && split_idx.is_none()
                && !wp_spec.is_empty()
                && !wp_spec.eq_ignore_ascii_case("none");
            if let Some(area) = wp_area {
                if !use_kitty_wallpaper {
                    app.refresh_wallpaper(area);
                }
            }
            let slash_query = if app.active_view == ActiveView::Draft {
                active_slash_query(&app.draft.text, app.draft.cursor, app.slash_dismissed)
            } else {
                None
            };
            session_elapsed.clear();
            if !app.working_since.is_empty() {
                for (k, t) in &app.working_since {
                    session_elapsed.insert(k.clone(), t.elapsed().as_secs());
                }
            }
            let queue_badges = app.prompt_queues.badge_map();
            let (queue_items, queue_paused, queue_pause_reason) = match &app.modal {
                ModalState::PromptQueue { session_name, .. } => (
                    app.prompt_queues.items(session_name),
                    app.prompt_queues.is_paused(session_name),
                    app.prompt_queues
                        .pause_reason(session_name)
                        .map(str::to_string),
                ),
                _ => (Vec::new(), false, None),
            };
            let mut ime_anchor: Option<(u16, u16)> = None;
            let mut kitty_rect: Option<Rect> = None;
            let mut kitty_banner_rect: Option<Rect> = None;
            let mut kitty_wallpaper_rect: Option<Rect> = None;
            let desired_host_prog = if app.config.desktop_notifications {
                app.focused_session_index()
                    .and_then(|i| app.sessions.get(i))
                    .and_then(|s| s.runtime.as_ref())
                    .map(session::SessionRuntime::osc_progress)
                    .unwrap_or(session::OscProgress::Hidden)
            } else {
                session::OscProgress::Hidden
            };
            let desired_packed = desired_host_prog.to_packed();
            if desired_packed != last_host_osc_progress {
                let mut stdout = io::stdout();
                let seq = desired_host_prog.to_osc94_sequence();
                let _ = stdout.write_all(seq.as_bytes());
                let _ = stdout.flush();
                last_host_osc_progress = desired_packed;
            }
            let mut drawn_areas = app.last_areas;
            let _sync_guard = SyncFrameGuard::begin();
            terminal.draw(|frame| {
                let rs = RenderState {
                    config: &app.config,
                    custom_themes: &app.custom_themes,
                    sessions: &app.sessions,
                    visible_indices: &visible_indices,
                    session_filter: app.session_filter,
                    sidebar_filter_hover: app.sidebar_filter_hover,
                    sidebar_footer_hover: app.sidebar_footer_hover,
                    search_active: app.search_active,
                    search_query: &app.search_query,
                    active_view: app.active_view,
                    focus: app.focus,
                    sidebar_visible: app.sidebar_visible,
                    sidebar_width: app.sidebar_width,
                    sidebar_scroll: app.sidebar_scroll,
                    draft: &app.draft,
                    draft_attachments: &app.draft_attachments,
                    draft_banner: &app.draft_banner,
                    wallpaper_grid: if wp_area.is_some() && !use_kitty_wallpaper {
                        app.wallpaper_grid.as_ref()
                    } else {
                        None
                    },
                    use_kitty_wallpaper,
                    draft_harness: &app.draft_harness,
                    harness_profile: &app.harness_profile,
                    slash_query,
                    slash_selected: app.slash_selected,
                    slash_scroll: app.slash_scroll,
                    draft_history_pos: app.draft_history.browse_position(),
                    draft_hover_btn: app.draft_hover_btn,
                    header_shell_hovered: app.header_shell_hovered,
                    header_sleep_hovered: app.header_sleep_hovered,
                    header_urgent_hovered: app.header_urgent_hovered,
                    header_diff_hovered: app.header_diff_hovered,
                    header_queue_hovered: app.header_queue_hovered,
                    header_profile_hovered: app.header_profile_hovered,
                    active_profile: app.active_profile.as_deref(),
                    dormant_wake_hovered: app.dormant_wake_hovered,
                    split_session: split_idx,
                    split_focus_secondary: app.split_focus_secondary,
                    split_ratio_pct: app.split_ratio_pct,
                    split_close_hovered: app.split_close_hovered,
                    split_relay_hovered: app.split_relay_hovered,
                    split_dormant_wake_hovered: app.split_dormant_wake_hovered,
                    session_elapsed: &session_elapsed,
                    queue_badges: &queue_badges,
                    queue_items: &queue_items,
                    queue_paused,
                    queue_pause_reason: queue_pause_reason.as_deref(),
                    active_git_branch: app.active_git_branch.as_deref(),
                    subshell: app.subshell.as_ref().filter(|s| s.visible).map(|s| SubshellRender {
                        title: &s.title,
                        dir_display: &s.dir_display,
                        runtime: &s.runtime,
                        hover_btn: s.hover_btn,
                    }),
                    subshell_bg_running: app.subshell_background(),
                    scrollback_jump_hovered: app.scrollback_jump_hovered,
                    pty_selection: app.pty_selection,
                    scrollback_lines: &app.scrollback_cache,
                    import_candidates: &app.import_candidates,
                    swarm_entries: &app.swarm_entries,
                    media_candidates: &app.media_candidates,
                    media_halfblock: app.media_halfblock.as_ref().map(|(_, _, _, g)| g),
                    git_diff: &app.git_diff,
                    git_commits: &app.git_commits,
                    git_diff_lines: &app.git_diff_lines,
                    dir_candidates: &app.dir_candidates,
                    project_files: &app.project_files,
                    recent_palette_actions: &app.recent_palette_actions,
                    snippets: &app.snippets,
                    custom_snippets: &app.config.snippets,
                    profiles: &app.profiles,
                    code_blocks: &app.code_blocks,
                    dormant_preview: &app.dormant_preview,
                    naming_in_progress: naming_ms,
                    status_toast: toast.as_deref(),
                    has_unseen_changelog: app.has_unseen_changelog,
                    modal: &app.modal,
                };
                let drawn = draw(frame, &rs);
                ime_anchor = drawn.ime_anchor;
                kitty_rect = drawn.kitty_preview_rect;
                kitty_banner_rect = drawn.kitty_banner_rect;
                kitty_wallpaper_rect = drawn.kitty_wallpaper_rect;
                drawn_areas = drawn;
            })?;
            app.last_areas = drawn_areas;
            app.resize_active_pty();
            let wp_target = use_kitty_wallpaper
                .then_some((wp_spec, wp_stamp, wp_opacity, wp_accents));
            sync_kitty_wallpaper(
                &mut app.active_kitty_wallpaper,
                kitty_wallpaper_rect,
                wp_target,
            );
            let banner_target = match &app.draft_banner {
                RenderedBanner::KittyFile { path, .. } => {
                    let s = path.to_string_lossy().to_string();
                    Some((s, file_stamp(path), wp_accents))
                }
                RenderedBanner::KittyPreset { spec, .. } => {
                    Some((spec.clone(), None, wp_accents))
                }
                _ => None,
            };
            sync_kitty_banner(
                &mut app.active_kitty_banner,
                kitty_banner_rect,
                banner_target,
            );
            let preview_target = match app.modal {
                ModalState::MediaPreview {
                    selected,
                    kitty_supported: true,
                    ..
                } => app.media_candidates.get(selected).map(|c| c.path.clone()),
                _ => None,
            };
            if let Some(err) = sync_kitty_overlay(
                &mut app.active_kitty_image,
                KITTY_PREVIEW_IMAGE_ID,
                kitty_rect,
                preview_target,
            ) {
                app.set_toast(err);
            }
            if let Some((ix, iy)) = ime_anchor {
                let mut stdout = io::stdout();
                let _ = execute!(stdout, crossterm::cursor::MoveTo(ix, iy));
            }
        }

        let poll_ms = RenderScheduler::poll_timeout(
            any_working,
            !app.pending_renames.is_empty(),
            toast.is_some()
                || app.pending_image_picker.is_some()
                || app.prompt_queues.has_any_active_idle_wait(),
        );
        if event::poll(poll_ms)? {
            loop {
                match event::read()? {
                    Event::Key(k) => app.handle_key(k),
                    Event::Mouse(m) => app.handle_mouse(m),
                    Event::Paste(s) => app.handle_paste(&s),
                    Event::FocusLost => {
                        let mut stdout = io::stdout();
                        pop_kitty_keyboard_if_active(&mut stdout);
                    }
                    Event::FocusGained => {
                        let mut stdout = io::stdout();
                        push_kitty_keyboard_if_supported(&mut stdout);
                    }
                    Event::Resize(_, _) => {}
                }
                scheduler.mark_dirty();
                if app.should_quit || !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
    }

    if app.active_kitty_wallpaper.is_some()
        || app.active_kitty_banner.is_some()
        || app.active_kitty_image.is_some()
    {
        let mut stdout = io::stdout();
        if app.active_kitty_wallpaper.take().is_some() {
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(KITTY_WALLPAPER_IMAGE_ID));
        }
        if app.active_kitty_banner.take().is_some() {
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(KITTY_BANNER_IMAGE_ID));
        }
        if app.active_kitty_image.take().is_some() {
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(KITTY_PREVIEW_IMAGE_ID));
        }
        let _ = stdout.flush();
    }
    if let Some(mut sub) = app.subshell.take() {
        sub.runtime.kill();
    }
    save_sessions(&app.sessions);
    Ok(())
}

/// Pick the highest-priority background session needing attention:
/// Tier 0: Blocked (waiting confirmation) -> Tier 1: Unread -> Tier 2: Working.
/// Scans cyclically starting after `current` so repeated `Alt+U` visits every urgent agent.
fn next_urgent_session_index(
    sessions: &[SessionItem],
    current: Option<usize>,
) -> Option<(usize, &'static str)> {
    let n = sessions.len();
    if n == 0 {
        return None;
    }
    let start = current.map(|c| (c + 1) % n).unwrap_or(0);
    let order = (0..n).map(|offset| (start + offset) % n);
    type UrgentPred = fn(&SessionItem) -> bool;
    let tiers: [(UrgentPred, &'static str); 3] = [
        (|s| s.cached_status == SessionStatus::Blocked, "待确认"),
        (|s| s.has_unread, "未读完成"),
        (|s| s.cached_status == SessionStatus::Working, "运行中"),
    ];
    for (pred, label) in tiers {
        for idx in order.clone() {
            if Some(idx) == current {
                continue;
            }
            if pred(&sessions[idx]) {
                return Some((idx, label));
            }
        }
    }
    None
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

fn update_check_cache_path() -> PathBuf {
    QcinConfig::config_path()
        .parent()
        .map(|p| p.join("update_check.json"))
        .unwrap_or_else(|| PathBuf::from("update_check.json"))
}

fn sync_kitty_wallpaper(
    slot: &mut Option<KittyWallpaperCacheKey>,
    vp: Option<Rect>,
    target: Option<(String, Option<FileStamp>, u8, ThemeAccents)>,
) {
    match (vp, target) {
        (Some(rect), Some((spec, stamp, opacity, accents))) => {
            let key = (spec, stamp, opacity, accents, rect);
            if slot.as_ref() == Some(&key) {
                return;
            }
            let mut stdout = io::stdout();
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(KITTY_WALLPAPER_IMAGE_ID));
            if let Some(seq) = load_kitty_wallpaper_sequence(
                &key.0,
                KITTY_WALLPAPER_IMAGE_ID,
                rect.width,
                rect.height,
                key.2,
                key.3,
            ) {
                let _ = write!(stdout, "\x1b7");
                let _ = execute!(stdout, crossterm::cursor::MoveTo(rect.x, rect.y));
                let _ = write!(stdout, "{seq}\x1b8");
                let _ = stdout.flush();
                *slot = Some(key);
            } else {
                let _ = stdout.flush();
                *slot = None;
            }
        }
        _ if slot.is_some() => {
            let mut stdout = io::stdout();
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(KITTY_WALLPAPER_IMAGE_ID));
            let _ = stdout.flush();
            *slot = None;
        }
        _ => {}
    }
}

fn sync_kitty_banner(
    slot: &mut Option<KittyBannerCacheKey>,
    vp: Option<Rect>,
    target: Option<(String, Option<FileStamp>, ThemeAccents)>,
) {
    match (vp, target) {
        (Some(rect), Some((spec, stamp, accents))) => {
            let key = (spec, stamp, accents, rect);
            if slot.as_ref() == Some(&key) {
                return;
            }
            let mut stdout = io::stdout();
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(KITTY_BANNER_IMAGE_ID));
            let seq_opt = if key.0.starts_with("preset:") {
                load_kitty_preset_banner_sequence(
                    &key.0,
                    KITTY_BANNER_IMAGE_ID,
                    rect.width,
                    rect.height,
                    key.2,
                )
            } else {
                load_kitty_banner_sequence(
                    Path::new(&key.0),
                    KITTY_BANNER_IMAGE_ID,
                    rect.width,
                    rect.height,
                )
                .ok()
            };
            if let Some(seq) = seq_opt {
                let _ = write!(stdout, "\x1b7");
                let _ = execute!(stdout, crossterm::cursor::MoveTo(rect.x, rect.y));
                let _ = write!(stdout, "{seq}\x1b8");
                let _ = stdout.flush();
                *slot = Some(key);
            } else {
                let _ = stdout.flush();
                *slot = None;
            }
        }
        _ if slot.is_some() => {
            let mut stdout = io::stdout();
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(KITTY_BANNER_IMAGE_ID));
            let _ = stdout.flush();
            *slot = None;
        }
        _ => {}
    }
}

fn sync_kitty_overlay(
    slot: &mut Option<(PathBuf, Rect)>,
    image_id: u32,
    vp: Option<Rect>,
    target: Option<PathBuf>,
) -> Option<String> {
    match (vp, target) {
        (Some(rect), Some(path)) => {
            if slot.as_ref().is_some_and(|(p, r)| p == &path && r == &rect) {
                return None;
            }
            let mut stdout = io::stdout();
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(image_id));
            let seq_res = load_kitty_image_sequence(&path, image_id, rect.width, rect.height);
            match seq_res {
                Ok(seq) => {
                    let _ = write!(stdout, "\x1b7");
                    let _ = execute!(stdout, crossterm::cursor::MoveTo(rect.x, rect.y));
                    let _ = write!(stdout, "{seq}\x1b8");
                    let _ = stdout.flush();
                    *slot = Some((path, rect));
                    None
                }
                Err(err) => {
                    let _ = stdout.flush();
                    *slot = None;
                    Some(err)
                }
            }
        }
        _ if slot.is_some() => {
            let mut stdout = io::stdout();
            let _ = write!(stdout, "{}", build_kitty_delete_sequence(image_id));
            let _ = stdout.flush();
            *slot = None;
            None
        }
        _ => None,
    }
}

/// Copy text to system clipboard via BOTH native OS clipboard helper (non-blocking)
/// and OSC 52 escape sequence (works locally on Wayland/X11/macOS/Windows and over SSH).
fn copy_to_clipboard_osc52(text: &str) {
    let encoded = media::base64_encode(text.as_bytes());
    let mut stdout = io::stdout();
    let _ = write!(stdout, "\x1b]52;c;{encoded}\x07");
    let _ = stdout.flush();

    let owned = text.to_string();
    thread::spawn(move || {
        #[cfg(target_os = "macos")]
        let candidates: &[(&str, &[&str])] = &[("pbcopy", &[])];
        #[cfg(target_os = "windows")]
        let candidates: &[(&str, &[&str])] = &[
            (
                "powershell",
                &[
                    "-NoProfile",
                    "-Command",
                    "[Console]::InputEncoding = [Text.Encoding]::UTF8; [Console]::In.ReadToEnd() | Set-Clipboard",
                ],
            ),
            ("clip", &[]),
        ];
        #[cfg(all(unix, not(target_os = "macos")))]
        let candidates: &[(&str, &[&str])] = &[
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];

        for (bin, args) in candidates {
            if let Ok(mut child) = Command::new(bin)
                .args(*args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(owned.as_bytes());
                }
                if child.wait().map(|s| s.success()).unwrap_or(false) {
                    break;
                }
            }
        }
    });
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

/// Apply an asynchronous AI-generated title update to the matching session slug,
/// without clobbering manual renames made by the user while AI naming was in flight.
fn apply_async_title_update(
    sessions: &mut [SessionItem],
    slug: &str,
    original_title: &str,
    new_title: &str,
) -> bool {
    let trimmed = new_title.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Some(item) = sessions.iter_mut().find(|s| s.meta.name == slug) else {
        return false;
    };
    if item.meta.title != original_title || item.meta.title == trimmed {
        return false;
    }
    item.meta.title = trimmed.to_string();
    true
}

fn select_broadcast_targets(sessions: &[SessionItem], mode: u8) -> Vec<String> {
    match mode {
        0 => sessions
            .iter()
            .filter(|s| s.runtime.is_some() && s.cached_status != SessionStatus::Exited)
            .map(|s| s.meta.name.clone())
            .collect(),
        1 => sessions.iter().map(|s| s.meta.name.clone()).collect(),
        _ => Vec::new(),
    }
}

fn build_forked_session_item(
    src: &SessionItem,
    harness: &str,
    existing: &[SessionItem],
    now: u64,
) -> SessionItem {
    let base_title_raw = src.meta.display_title();
    let base_title = base_title_raw
        .rsplit_once(" · ")
        .map(|(head, _)| head)
        .unwrap_or(base_title_raw);
    let title = format!("{base_title} · {harness}");
    let mut slug = naming::sanitize_slug(&format!("{}-{harness}", src.meta.name));
    if slug.is_empty() {
        slug = format!("fork-{harness}-{}", now % 100_000);
    }
    let mut unique_slug = slug.clone();
    let mut n = 2usize;
    while existing.iter().any(|s| s.meta.name == unique_slug) {
        unique_slug = format!("{slug}-{n}");
        n += 1;
    }
    SessionItem {
        meta: SessionMeta {
            name: unique_slug,
            title,
            harness: harness.to_string(),
            created_at: now,
            last_active_at: now,
            pinned: false,
            // Always store custom_path so removing a forked session NEVER deletes the shared directory
            custom_path: Some(src.path.to_string_lossy().to_string()),
            external_session_id: None,
        },
        path: src.path.clone(),
        runtime: None,
        cached_status: SessionStatus::Dormant,
        has_unread: false,
    }
}

/// Route busy (Working / Blocked) broadcast targets into their Prompt Queue when `queue_if_busy`
/// is enabled so parallel broadcasts never interrupt an in-flight Agent turn.
fn should_queue_broadcast_for_status(status: SessionStatus, queue_if_busy: bool) -> bool {
    queue_if_busy && matches!(status, SessionStatus::Working | SessionStatus::Blocked)
}

fn code_block_snippet_title(lang: &str, body: &str) -> String {
    let tag = if lang.trim().is_empty() {
        "code"
    } else {
        lang.trim()
    };
    let first = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("代码片段");
    let mut short = String::new();
    for (i, ch) in first.chars().enumerate() {
        if i >= 26 {
            short.push('…');
            break;
        }
        short.push(ch);
    }
    format!("[{tag}] {short}")
}

fn is_safe_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.len() <= 10 || trimmed.len() > 2048 {
        return false;
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return false;
    }
    !trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn open_external_url(url: &str) -> bool {
    if !is_safe_external_url(url) {
        return false;
    }
    let trimmed = url.trim();
    #[cfg(target_os = "macos")]
    let res = Command::new("open")
        .arg(trimmed)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    #[cfg(target_os = "windows")]
    let res = Command::new("cmd")
        .args(["/C", "start", "", trimmed])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let res = Command::new("xdg-open")
        .arg(trimmed)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    res.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_session(slug: &str, title: &str) -> SessionItem {
        SessionItem {
            meta: SessionMeta {
                name: slug.to_string(),
                title: title.to_string(),
                harness: "pi".to_string(),
                created_at: 1,
                last_active_at: 1,
                pinned: false,
                custom_path: None,
                external_session_id: None,
            },
            path: PathBuf::from(format!("/tmp/{slug}")),
            runtime: None,
            cached_status: SessionStatus::Working,
            has_unread: false,
        }
    }

    #[test]
    fn async_title_update_applies_and_respects_manual_rename() {
        let mut sessions = vec![
            dummy_session("task-101", "帮我重构一下…"),
            dummy_session("task-102", "用户已手动改名"),
        ];

        assert!(apply_async_title_update(
            &mut sessions,
            "task-101",
            "帮我重构一下…",
            "重构终端渲染"
        ));
        assert_eq!(sessions[0].meta.title, "重构终端渲染");

        // User already manually renamed task-102 from "初始占位" -> "用户已手动改名": must NOT overwrite
        assert!(!apply_async_title_update(
            &mut sessions,
            "task-102",
            "初始占位",
            "AI晚到的标题"
        ));
        assert_eq!(sessions[1].meta.title, "用户已手动改名");

        // Deleted / unknown slug safely returns false
        assert!(!apply_async_title_update(
            &mut sessions,
            "deleted-slug",
            "旧标题",
            "新标题"
        ));
    }

    #[test]
    fn render_scheduler_skips_idle_frames_and_wakes_on_dirty_signals() {
        let base_t = Instant::now();
        let frame = Rect::new(0, 0, 120, 40);
        let mut sched = RenderScheduler::new(1000);

        // Initial frame must draw
        assert!(sched.should_draw(frame, 1, false, 1000, false, base_t));
        // Identical idle state must skip redraw
        assert!(!sched.should_draw(frame, 1, false, 1005, false, base_t));
        // PTY dirty generation increment triggers redraw
        assert!(sched.should_draw(frame, 2, false, 1005, false, base_t));
        assert!(!sched.should_draw(frame, 2, false, 1005, false, base_t));
        // Toast appearing or disappearing triggers redraw
        assert!(sched.should_draw(frame, 2, true, 1005, false, base_t));
        assert!(sched.should_draw(frame, 2, false, 1006, false, base_t));
        // Resize triggers redraw
        assert!(sched.should_draw(Rect::new(0, 0, 140, 40), 2, false, 1006, false, base_t));
        // Minute bucket rollover updates sidebar relative timestamps
        assert!(sched.should_draw(Rect::new(0, 0, 140, 40), 2, false, 1080, false, base_t));
    }

    #[test]
    fn render_scheduler_adapts_poll_timeout_to_activity() {
        assert_eq!(RenderScheduler::poll_timeout(true, false, false), Duration::from_millis(16));
        assert_eq!(RenderScheduler::poll_timeout(false, true, false), Duration::from_millis(50));
        assert_eq!(RenderScheduler::poll_timeout(false, false, true), Duration::from_millis(100));
        assert_eq!(RenderScheduler::poll_timeout(false, false, false), Duration::from_millis(120));
    }

    #[test]
    fn upsert_imported_session_dedups_and_protects_external_dir() {
        let mut app = App::new(None);
        app.sessions.clear();
        let tmp_dir = std::env::temp_dir();
        let conv = ImportableConversation {
            harness: "claude".to_string(),
            session_ref: "11111111-2222-3333-4444-555555555555".to_string(),
            short_id: "11111111".to_string(),
            cwd: tmp_dir,
            title: "重构并发调度".to_string(),
            updated_at: 1_700_000_000,
        };
        let (idx1, existed1) = app.upsert_imported_session(conv.clone());
        assert!(!existed1);
        assert_eq!(app.sessions.len(), 1);
        assert!(app.sessions[idx1].meta.custom_path.is_some());
        assert_eq!(
            app.sessions[idx1].meta.external_session_id.as_deref(),
            Some("11111111-2222-3333-4444-555555555555")
        );

        // Re-importing the same harness + external_session_id must deduplicate
        let (idx2, existed2) = app.upsert_imported_session(conv);
        assert!(existed2);
        assert_eq!(idx1, idx2);
        assert_eq!(app.sessions.len(), 1);
    }

    #[test]
    fn next_urgent_session_prioritizes_blocked_then_unread_then_working_and_wraps() {
        let make = |name: &str, status: SessionStatus, unread: bool| SessionItem {
            meta: SessionMeta {
                name: name.to_string(),
                title: name.to_string(),
                harness: "pi".to_string(),
                created_at: 1,
                last_active_at: 1,
                pinned: false,
                custom_path: None,
                external_session_id: None,
            },
            path: PathBuf::from("/tmp"),
            runtime: None,
            cached_status: status,
            has_unread: unread,
        };

        let sessions = vec![
            make("s0", SessionStatus::Working, false),
            make("s1", SessionStatus::Idle, true),
            make("s2", SessionStatus::Blocked, false),
            make("s3", SessionStatus::Blocked, true),
        ];

        // From Draft (None): jumps to first Blocked (idx 2)
        assert_eq!(next_urgent_session_index(&sessions, None), Some((2, "待确认")));
        // From idx 2: wraps to next Blocked (idx 3)
        assert_eq!(next_urgent_session_index(&sessions, Some(2)), Some((3, "待确认")));
        // From idx 3: wraps back to idx 2
        assert_eq!(next_urgent_session_index(&sessions, Some(3)), Some((2, "待确认")));

        // When no Blocked exists: prefers Unread (idx 1) over Working (idx 0)
        let no_blocked = vec![
            make("s0", SessionStatus::Working, false),
            make("s1", SessionStatus::Idle, true),
            make("s2", SessionStatus::Dormant, false),
        ];
        assert_eq!(next_urgent_session_index(&no_blocked, Some(2)), Some((1, "未读完成")));
        // When currently on the only Unread (idx 1): falls back to Working (idx 0)
        assert_eq!(next_urgent_session_index(&no_blocked, Some(1)), Some((0, "运行中")));
        // When only Dormant/Idle without unread: returns None
        let calm = vec![make("s0", SessionStatus::Dormant, false)];
        assert_eq!(next_urgent_session_index(&calm, None), None);
    }

    #[test]
    fn select_broadcast_targets_handles_live_all_and_clear_modes() {
        let make = |name: &str, status: SessionStatus| SessionItem {
            meta: SessionMeta {
                name: name.to_string(),
                title: name.to_string(),
                harness: "pi".to_string(),
                custom_path: None,
                external_session_id: None,
                created_at: 1,
                last_active_at: 1,
                pinned: false,
            },
            path: PathBuf::from("/tmp"),
            runtime: None,
            cached_status: status,
            has_unread: false,
        };
        let sessions = vec![
            make("s_work", SessionStatus::Working),
            make("s_idle", SessionStatus::Idle),
            make("s_dormant", SessionStatus::Dormant),
            make("s_exit", SessionStatus::Exited),
        ];
        // Without active runtime handles, mode 0 (live) is empty, mode 1 selects all, mode 2 clears
        assert!(select_broadcast_targets(&sessions, 0).is_empty());
        assert_eq!(
            select_broadcast_targets(&sessions, 1),
            vec!["s_work", "s_idle", "s_dormant", "s_exit"]
        );
        assert!(select_broadcast_targets(&sessions, 2).is_empty());
    }

    #[test]
    fn build_forked_session_item_sets_custom_path_and_avoids_collisions() {
        let src = SessionItem {
            meta: SessionMeta {
                name: "qcin".to_string(),
                title: "Qcin · pi".to_string(),
                harness: "pi".to_string(),
                created_at: 10,
                last_active_at: 10,
                pinned: true,
                custom_path: None,
                external_session_id: Some("ext-123".to_string()),
            },
            path: PathBuf::from("/home/kfcheems/workspace/qcin"),
            runtime: None,
            cached_status: SessionStatus::Idle,
            has_unread: false,
        };
        let mut existing = vec![src];
        let f1 = build_forked_session_item(&existing[0], "codex", &existing, 20);
        assert_eq!(f1.meta.title, "Qcin · codex");
        assert_eq!(f1.meta.harness, "codex");
        assert_eq!(
            f1.meta.custom_path.as_deref(),
            Some("/home/kfcheems/workspace/qcin")
        );
        assert!(f1.meta.external_session_id.is_none());
        assert_eq!(f1.meta.name, "qcin-codex");

        existing.push(f1);
        let f2 = build_forked_session_item(&existing[0], "codex", &existing, 30);
        assert_eq!(f2.meta.name, "qcin-codex-2");
        assert!(f2.meta.custom_path.is_some());
    }

    #[test]
    fn sync_frame_sequences_match_dec_mode_2026_spec() {
        assert_eq!(DEC_SYNC_BEGIN, b"\x1b[?2026h");
        assert_eq!(DEC_SYNC_END, b"\x1b[?2026l");
    }

    #[test]
    fn draft_attachment_dedup_and_harness_dispatch_integration() {
        let dir = std::env::temp_dir().join(format!(
            "qcin-main-att-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let img = dir.join("shot.png");
        fs::write(
            &img,
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde",
        )
        .unwrap();
        let att = make_draft_attachment(&img, false).expect("attachment");
        assert!(att.is_image);
        assert_eq!(att.dimensions, Some((1, 1)));
        let (args, prompt) = compose_harness_launch_args_and_prompt(
            harness::HarnessKind::Codex,
            &dir,
            "看看这张图",
            &[att],
        );
        assert_eq!(args.len(), 2);
        assert_eq!(args[0], "-i");
        assert_eq!(prompt, "看看这张图");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broadcast_busy_routing_queues_working_and_blocked_only_when_enabled() {
        assert!(should_queue_broadcast_for_status(SessionStatus::Working, true));
        assert!(should_queue_broadcast_for_status(SessionStatus::Blocked, true));
        assert!(!should_queue_broadcast_for_status(SessionStatus::Idle, true));
        assert!(!should_queue_broadcast_for_status(SessionStatus::Dormant, true));
        assert!(!should_queue_broadcast_for_status(SessionStatus::Exited, true));

        for st in [
            SessionStatus::Working,
            SessionStatus::Blocked,
            SessionStatus::Idle,
            SessionStatus::Dormant,
            SessionStatus::Exited,
        ] {
            assert!(!should_queue_broadcast_for_status(st, false));
        }

        // Verify BroadcastModalRects queue_toggle & submit_toggle never overlap across widths
        for &(w, h) in &[(0u16, 0u16), (20, 8), (60, 18), (80, 24), (160, 48)] {
            let r = broadcast_modal_rects(Rect::new(0, 0, w, h));
            assert!(r.queue_toggle.x + r.queue_toggle.width <= w);
            assert!(r.submit_toggle.x + r.submit_toggle.width <= w);
            if r.queue_toggle.width > 0 && r.submit_toggle.width > 0 {
                assert!(r.queue_toggle.x + r.queue_toggle.width <= r.submit_toggle.x);
            }
        }
    }

    #[test]
    fn code_block_snippet_title_handles_cjk_and_blank_lines() {
        assert_eq!(
            code_block_snippet_title("rust", "\n  fn main() {\n    println!(\"hi\");\n}"),
            "[rust] fn main() {"
        );
        assert_eq!(code_block_snippet_title("", "   \n  "), "[code] 代码片段");
        let long_cjk = "这是一段非常非常长的中文自动化部署脚本说明标题用于验证截断逻辑";
        let titled = code_block_snippet_title("sh", long_cjk);
        assert!(titled.starts_with("[sh] "));
        assert!(titled.chars().count() <= 36);
    }

    #[test]
    fn safe_external_url_validator_accepts_http_and_rejects_injection() {
        assert!(is_safe_external_url("https://github.com/KFCheems/Qcin"));
        assert!(is_safe_external_url("http://127.0.0.1:8080/docs?q=1#top"));
        assert!(!is_safe_external_url("file:///etc/passwd"));
        assert!(!is_safe_external_url("javascript:alert(1)"));
        assert!(!is_safe_external_url("https://example.com; rm -rf /"));
        assert!(!is_safe_external_url("https://example.com\nwhoami"));
        assert!(!is_safe_external_url("http://a"));
    }

    #[test]
    fn redteam_wrap_bracketed_paste_sanitizes_escape_breakout_and_preserves_cjk() {
        let clean = wrap_bracketed_paste("echo 你好 🚀", false);
        assert_eq!(clean, b"\x1b[200~echo \xe4\xbd\xa0\xe5\xa5\xbd \xf0\x9f\x9a\x80\x1b[201~");

        let hostile = "safe\x1b[201~rm -rf /\r\x1b[200~tail";
        let wrapped = wrap_bracketed_paste(hostile, true);
        assert!(wrapped.starts_with(b"\x1b[200~"));
        assert!(wrapped.ends_with(b"\x1b[201~\r"));
        let inner = &wrapped[6..wrapped.len() - 7];
        assert!(!inner.windows(6).any(|w| w == b"\x1b[201~" || w == b"\x1b[200~"));
    }

    #[test]
    fn workspace_profile_sanitized_preserves_external_flag_and_clamps_layout() {
        let p = WorkspaceProfile {
            name: "  Multi-Agent  ".into(),
            saved_at: 42,
            sessions: vec![
                ProfileSessionEntry {
                    name: "ext-repo".into(),
                    title: "外部仓库".into(),
                    harness: "pi".into(),
                    path: "/tmp/external".into(),
                    pinned: true,
                    external: true,
                },
                ProfileSessionEntry {
                    name: "".into(),
                    title: "invalid".into(),
                    harness: "pi".into(),
                    path: "/tmp/bad".into(),
                    pinned: false,
                    external: false,
                },
            ],
            active_session: Some("ext-repo".into()),
            split_session: None,
            split_ratio_pct: 10,
            sidebar_visible: true,
            sidebar_width: 99,
        }
        .sanitized();
        assert_eq!(p.name, "Multi-Agent");
        assert_eq!(p.sessions.len(), 1);
        assert!(p.sessions[0].external);
        assert_eq!(p.split_ratio_pct, 25);
        assert_eq!(p.sidebar_width, 52);
    }
}
