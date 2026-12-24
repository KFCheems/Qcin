use crate::config::{format_short_path, NamingMode, QcinConfig};
use crate::input::DraftInput;
use crate::session::{format_relative_time, SessionItem, SessionStatus};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

// Vivid high-contrast dark palette (aligned with codex-vivid aesthetic)
const BG_PANEL: Color = Color::Rgb(16, 18, 26);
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
}

pub const CONTEXT_MENU_ITEMS: [&str; 3] = [
    "重命名标题 (Rename)",
    "打开目录 (Open Dir)",
    "删除对话及内容 (Delete)",
];

pub fn context_menu_rect(x: u16, y: u16, frame: Rect) -> Rect {
    let w: u16 = 28;
    let h: u16 = (CONTEXT_MENU_ITEMS.len() as u16) + 2;
    let rx = x.min(frame.width.saturating_sub(w));
    let ry = y.min(frame.height.saturating_sub(h));
    Rect::new(rx, ry, w.min(frame.width), h.min(frame.height))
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

pub struct RenderState<'a> {
    pub config: &'a QcinConfig,
    pub sessions: &'a [SessionItem],
    pub active_view: ActiveView,
    pub focus: FocusPane,
    pub sidebar_visible: bool,
    pub sidebar_scroll: usize,
    pub draft: &'a DraftInput,
    pub draft_harness: &'a str,
    pub naming_in_progress: Option<u128>,
    pub status_toast: Option<&'a str>,
    pub modal: &'a ModalState,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LayoutAreas {
    pub sidebar: Rect,
    pub main_pane: Rect,
    pub pty_area: Rect,
}

pub fn compute_layout(total: Rect, sidebar_visible: bool) -> LayoutAreas {
    let (sidebar, main_pane) = if sidebar_visible && total.width >= 60 {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(28), Constraint::Min(30)])
            .split(total);
        (chunks[0], chunks[1])
    } else {
        (Rect::default(), total)
    };

    // Main pane: 1-line header + full PTY viewport below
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

    LayoutAreas {
        sidebar,
        main_pane,
        pty_area,
    }
}

pub fn draw(frame: &mut Frame, state: &RenderState) -> LayoutAreas {
    let areas = compute_layout(frame.area(), state.sidebar_visible);

    if state.sidebar_visible && areas.sidebar.width > 0 {
        draw_sidebar(frame, areas.sidebar, state);
    }

    match state.active_view {
        ActiveView::Draft => draw_draft(frame, areas.main_pane, state),
        ActiveView::Session(idx) => draw_session(frame, areas.main_pane, areas.pty_area, idx, state),
    }

    match state.modal {
        ModalState::None => {}
        ModalState::Settings(sm) => draw_settings_modal(frame, sm, state.config),
        ModalState::ContextMenu { idx, x, y, selected } => {
            let title = state
                .sessions
                .get(*idx)
                .map(|s| s.meta.display_title())
                .unwrap_or("Session");
            draw_context_menu(frame, title, *x, *y, *selected);
        }
        ModalState::ConfirmDelete(idx) => {
            if let Some(item) = state.sessions.get(*idx) {
                draw_confirm_delete(frame, item.meta.display_title(), &item.meta.name);
            }
        }
        ModalState::Rename { input, .. } => draw_rename_modal(frame, input),
    }

    areas
}

fn draw_sidebar(frame: &mut Frame, area: Rect, state: &RenderState) {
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

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(BG_PANEL))
        .title(Line::from(vec![
            Span::styled(
                " QCIN ",
                Style::default()
                    .fg(Color::Rgb(12, 14, 22))
                    .bg(ACCENT_CYAN)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {ws_name} "), Style::default().fg(TEXT_MUTED)),
        ]));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height < 3 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(2),
        ])
        .split(inner);

    // Pinned [+ New Session] row
    let is_draft = state.active_view == ActiveView::Draft;
    let new_style = if is_draft {
        Style::default()
            .fg(ACCENT_CYAN)
            .bg(BG_SELECTED)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(ACCENT_VIOLET).add_modifier(Modifier::BOLD)
    };
    let new_line = Line::from(vec![
        Span::styled(" + New Session", new_style),
        Span::styled("   Alt+N", Style::default().fg(TEXT_MUTED)),
    ]);
    frame.render_widget(Paragraph::new(new_line).style(new_style), chunks[0]);

    // Session list
    let list_h = chunks[1].height as usize;
    let mut lines: Vec<Line> = Vec::new();
    let max_name_w = (chunks[1].width as usize).saturating_sub(11);

    for (i, item) in state
        .sessions
        .iter()
        .enumerate()
        .skip(state.sidebar_scroll)
        .take(list_h)
    {
        let selected = state.active_view == ActiveView::Session(i);
        let (dot, dot_color) = match item.cached_status {
            SessionStatus::Working => ("●", STATUS_WORKING),
            SessionStatus::Blocked => ("◐", STATUS_BLOCKED),
            SessionStatus::Idle => ("○", STATUS_IDLE),
            SessionStatus::Dormant => ("·", STATUS_DORMANT),
            SessionStatus::Exited => ("×", ACCENT_PINK),
        };

        let (display_title, used_w) = truncate_display_width(item.meta.display_title(), max_name_w);
        let pad = max_name_w.saturating_sub(used_w);
        let rel = format_relative_time(item.meta.last_active_at);
        let tag = short_harness_tag(&item.meta.harness);

        let row_bg = if selected { BG_SELECTED } else { BG_PANEL };
        let name_fg = if selected { TEXT_MAIN } else { Color::Rgb(195, 202, 220) };

        lines.push(Line::from(vec![
            Span::styled(format!(" {dot} "), Style::default().fg(dot_color).bg(row_bg)),
            Span::styled(
                display_title,
                Style::default()
                    .fg(name_fg)
                    .bg(row_bg)
                    .add_modifier(if selected { Modifier::BOLD } else { Modifier::empty() }),
            ),
            Span::styled(" ".repeat(pad + 1), Style::default().bg(row_bg)),
            Span::styled(
                format!("{tag}"),
                Style::default().fg(ACCENT_VIOLET).bg(row_bg),
            ),
            Span::styled(
                format!(" {rel:>3}"),
                Style::default().fg(TEXT_MUTED).bg(row_bg),
            ),
        ]));
    }

    if state.sessions.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (no sessions yet)",
            Style::default().fg(TEXT_MUTED),
        )));
    }

    frame.render_widget(Paragraph::new(lines), chunks[1]);

    // Footer keybind hints
    let footer = vec![
        Line::from(vec![
            Span::styled("Alt+J/K", Style::default().fg(ACCENT_CYAN)),
            Span::styled(" sw  ", Style::default().fg(TEXT_MUTED)),
            Span::styled("Alt+B", Style::default().fg(ACCENT_CYAN)),
            Span::styled(" bar", Style::default().fg(TEXT_MUTED)),
        ]),
        Line::from(vec![
            Span::styled("Alt+,", Style::default().fg(ACCENT_VIOLET)),
            Span::styled(" cfg  ", Style::default().fg(TEXT_MUTED)),
            Span::styled("Alt+Q", Style::default().fg(ACCENT_PINK)),
            Span::styled(" quit", Style::default().fg(TEXT_MUTED)),
        ]),
    ];
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}

fn draw_draft(frame: &mut Frame, area: Rect, state: &RenderState) {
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

    // Top bar
    let top = Line::from(vec![
        Span::styled(
            " NEW ",
            Style::default()
                .fg(Color::Rgb(12, 14, 22))
                .bg(STATUS_WORKING)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {ws_short}/<auto>  "), Style::default().fg(TEXT_MAIN)),
        Span::styled(
            format!("[{}]", state.draft_harness),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  Alt+M switch", Style::default().fg(TEXT_MUTED)),
    ]);
    frame.render_widget(
        Paragraph::new(top).style(Style::default().bg(Color::Rgb(22, 26, 40))),
        chunks[0],
    );

    // Center input card
    let center = centered_rect(86, 60, chunks[1]);
    let border_color = if state.naming_in_progress.is_some() {
        STATUS_WORKING
    } else if state.focus == FocusPane::Main {
        BORDER_ACTIVE
    } else {
        BORDER_DIM
    };

    let title = if let Some(ms) = state.naming_in_progress {
        format!(" Naming workspace & launching {}... ({ms}ms) ", state.draft_harness)
    } else {
        format!(" Qcin — type your task and press Enter ({}) ", state.draft_harness)
    };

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

    if state.draft.text.is_empty() && state.naming_in_progress.is_none() {
        let placeholder = vec![
            Line::from(Span::styled(
                "直接输入你的任务指令，回车立即自动命名目录并拉起 CLI...",
                Style::default().fg(TEXT_MUTED),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("Enter", Style::default().fg(ACCENT_CYAN)),
                Span::styled(" 发送启动   ", Style::default().fg(TEXT_MUTED)),
                Span::styled("Shift+Enter / Alt+Enter", Style::default().fg(ACCENT_CYAN)),
                Span::styled(" 换行   ", Style::default().fg(TEXT_MUTED)),
                Span::styled("Alt+M", Style::default().fg(ACCENT_VIOLET)),
                Span::styled(" 切换 Harness", Style::default().fg(TEXT_MUTED)),
            ]),
        ];
        frame.render_widget(Paragraph::new(placeholder).wrap(Wrap { trim: false }), inner);
    } else {
        let para = Paragraph::new(state.draft.text.as_str())
            .style(Style::default().fg(TEXT_MAIN))
            .wrap(Wrap { trim: false });
        frame.render_widget(para, inner);
    }

    if state.focus == FocusPane::Main
        && matches!(state.modal, ModalState::None)
        && state.naming_in_progress.is_none()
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
            Span::styled(" Naming: ", Style::default().fg(TEXT_MUTED)),
            Span::styled(naming_info, Style::default().fg(ACCENT_VIOLET)),
            Span::styled("  (Alt+, to configure)", Style::default().fg(TEXT_MUTED)),
        ]),
        Line::from(Span::styled(
            format!(" {toast}"),
            Style::default().fg(STATUS_BLOCKED),
        )),
    ];
    frame.render_widget(Paragraph::new(bottom), chunks[2]);
}

fn draw_session(
    frame: &mut Frame,
    main_area: Rect,
    pty_area: Rect,
    idx: usize,
    state: &RenderState,
) {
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
        x: main_area.x,
        y: main_area.y,
        width: main_area.width,
        height: 1,
    };

    let header = Line::from(vec![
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
        Span::styled(
            format!("({}) ", item.meta.name),
            Style::default().fg(TEXT_MUTED),
        ),
        Span::styled(
            format!("[{}] ", item.meta.harness),
            Style::default().fg(ACCENT_CYAN),
        ),
        Span::styled(
            "Alt+N new · Alt+B bar · Alt+, cfg",
            Style::default().fg(TEXT_MUTED),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(header).style(Style::default().bg(Color::Rgb(22, 26, 40))),
        header_area,
    );

    let Some(ref rt) = item.runtime else {
        let msg = Paragraph::new("Session dormant. Press Enter to resume...")
            .style(Style::default().fg(TEXT_MUTED));
        frame.render_widget(msg, pty_area);
        return;
    };

    if let Ok(parser) = rt.parser.lock() {
        let screen = parser.screen();
        let buf = frame.buffer_mut();
        let max_rows = pty_area.height.min(screen.size().0);
        let max_cols = pty_area.width.min(screen.size().1);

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
                        dst.set_style(vt_cell_style(cell));
                    }
                }
            }
        }

        if state.focus == FocusPane::Main
            && matches!(state.modal, ModalState::None)
            && !screen.hide_cursor()
        {
            let (cr, cc) = screen.cursor_position();
            if cr < pty_area.height && cc < pty_area.width {
                frame.set_cursor_position((pty_area.x + cc, pty_area.y + cr));
            }
        }
    }
}

fn draw_settings_modal(frame: &mut Frame, sm: &SettingsModal, _cfg: &QcinConfig) {
    let area = centered_rect(72, 62, frame.area());
    frame.render_widget(Clear, area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_VIOLET))
        .style(Style::default().bg(Color::Rgb(20, 22, 34)))
        .title(Span::styled(
            " Qcin Settings (Enter: Save · Esc: Cancel · ↑/↓: Field) ",
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mode_str = match sm.naming_mode {
        NamingMode::Inherit => "inherit (复用当前对话默认模型) [Space切换]",
        NamingMode::Custom => "custom (使用下方独立命名模型) [Space切换]",
    };

    let rows = [
        ("Workspace Dir", sm.workspace_dir.as_str()),
        ("Default Harness (Space切换)", sm.default_harness.as_str()),
        ("Naming Mode", mode_str),
        ("Custom Base URL", sm.custom_base_url.as_str()),
        ("Custom Model", sm.custom_model.as_str()),
        ("Custom API Key Env", sm.custom_api_key_env.as_str()),
    ];

    let mut lines = Vec::new();
    lines.push(Line::from(""));
    for (i, (label, val)) in rows.iter().enumerate() {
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
        lines.push(Line::from(vec![
            Span::styled(format!("{prefix}{label}: "), lstyle),
            Span::styled(format!(" {val} "), vstyle),
        ]));
        lines.push(Line::from(""));
    }

    lines.push(Line::from(Span::styled(
        format!(" Config file: {}", QcinConfig::config_path().display()),
        Style::default().fg(TEXT_MUTED),
    )));

    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_context_menu(frame: &mut Frame, title: &str, x: u16, y: u16, selected: usize) {
    let area = context_menu_rect(x, y, frame.area());
    frame.render_widget(Clear, area);

    let (short_title, _) = truncate_display_width(title, 20);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(Color::Rgb(22, 26, 40)))
        .title(Span::styled(
            format!(" {short_title} "),
            Style::default()
                .fg(ACCENT_CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let lines: Vec<Line> = CONTEXT_MENU_ITEMS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let is_sel = i == selected;
            let is_danger = i == 2;
            let fg = if is_danger {
                ACCENT_PINK
            } else if is_sel {
                TEXT_MAIN
            } else {
                Color::Rgb(195, 202, 220)
            };
            let bg = if is_sel {
                BG_SELECTED
            } else {
                Color::Rgb(22, 26, 40)
            };
            let prefix = if is_sel { " ▶ " } else { "   " };
            Line::from(Span::styled(
                format!("{prefix}{label:<23}"),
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

pub fn confirm_delete_rects(frame: Rect) -> (Rect, Rect, Rect) {
    let w: u16 = 56.min(frame.width);
    let h: u16 = 9.min(frame.height);
    let x = frame.x + frame.width.saturating_sub(w) / 2;
    let y = frame.y + frame.height.saturating_sub(h) / 2;
    let modal = Rect::new(x, y, w, h);

    let btn_y = modal.y + modal.height.saturating_sub(3);
    let confirm_btn = Rect::new(modal.x + 4, btn_y, 18.min(modal.width.saturating_sub(6)), 1);
    let cancel_btn = Rect::new(
        confirm_btn.x + confirm_btn.width + 4,
        btn_y,
        14.min(modal.width.saturating_sub(confirm_btn.width + 8)),
        1,
    );
    (modal, confirm_btn, cancel_btn)
}

fn draw_confirm_delete(frame: &mut Frame, title: &str, slug: &str) {
    let (area, confirm_btn, cancel_btn) = confirm_delete_rects(frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_PINK))
        .style(Style::default().bg(Color::Rgb(28, 18, 28)))
        .title(" 删除对话及全部内容 ");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  确认删除 ", Style::default().fg(TEXT_MAIN)),
            Span::styled(
                format!("{title} ({slug})"),
                Style::default()
                    .fg(ACCENT_PINK)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" ?", Style::default().fg(TEXT_MAIN)),
        ]),
        Line::from(Span::styled(
            "  将同时删除工作目录内全部文件与会话记录。",
            Style::default().fg(TEXT_MUTED),
        )),
    ];
    frame.render_widget(Paragraph::new(text), inner);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "  [ 确认删除 (Y) ] ",
            Style::default()
                .fg(Color::Rgb(16, 12, 18))
                .bg(ACCENT_PINK)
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
    let area = centered_rect(54, 24, frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT_CYAN))
        .style(Style::default().bg(Color::Rgb(20, 24, 36)))
        .title(" Rename Session Title ");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  New title: ", Style::default().fg(TEXT_MUTED)),
            Span::styled(
                format!(" {input} "),
                Style::default().fg(TEXT_MAIN).bg(BG_SELECTED),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "  [Enter] Save    [Esc] Cancel",
            Style::default().fg(TEXT_MUTED),
        )),
    ];
    frame.render_widget(Paragraph::new(text), inner);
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
