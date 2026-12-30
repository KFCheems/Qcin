package main

import (
	"fmt"
	"log"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/egoist/mygo"
	"github.com/egoist/mygo/plugins/terminal"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

const appVersion = "0.1.0"

var ghosttyThemePresets = []string{
	"Catppuccin Mocha",
	"TokyoNight",
	"Dracula",
	"Rose Pine",
	"Catppuccin Latte",
}

type filterMode uint8

const (
	filterAll filterMode = iota
	filterRunning
	filterPinned
)

type qcinApp struct {
	cfg QcinConfig

	sessions      *ui.Signal[[]*Session]
	activeID      *ui.Signal[string]
	splitID       *ui.Signal[string]
	splitFocused  *ui.Signal[bool]
	sidebarOpen   *ui.Signal[bool]
	sidebarWidth  *ui.Signal[float32]
	splitRatio    *ui.Signal[float32]
	subshellRatio *ui.Signal[float32]

	searchQuery *ui.Signal[string]
	filter      *ui.Signal[filterMode]
	themeName   *ui.Signal[string]

	// Draft launcher signals
	draftTitle   *ui.Signal[string]
	draftPrompt  *ui.Signal[string]
	draftHarness *ui.Signal[string]
	draftDir     *ui.Signal[string]

	// Built-in FindBar signals for active terminal scrollback search
	findOpen    *ui.Signal[bool]
	findQuery   *ui.Signal[string]
	findCurrent *ui.Signal[int]
	findTotal   *ui.Signal[int]

	// Persistent background subshell signals
	subshellTerm    *ui.Signal[*terminal.Terminal]
	subshellVisible *ui.Signal[bool]
	subshellDir     *ui.Signal[string]

	// Delete confirmation dialog state
	deleteTarget *ui.Signal[*Session]
	deleteOpen   *ui.Signal[bool]

	// Rename dialog state
	renameTarget *ui.Signal[*Session]
	renameDraft  *ui.Signal[string]
	renameOpen   *ui.Signal[bool]

	// Help modal
	helpOpen *ui.Signal[bool]

	uiCtx       *ui.Context
	hydrateOnce sync.Once
}

func newQcinApp(cfg QcinConfig) *qcinApp {
	metas := discoverSessionMetas(cfg.WorkspaceDir)
	list := make([]*Session, 0, len(metas))
	for _, m := range metas {
		list = append(list, newSessionFromMeta(cfg.WorkspaceDir, m))
	}
	defaultHarness := cfg.DefaultHarness
	if defaultHarness == "" {
		defaultHarness = "pi"
	}
	theme := cfg.Theme
	if !slices.Contains(ghosttyThemePresets, theme) {
		theme = ghosttyThemePresets[0]
	}

	return &qcinApp{
		cfg:             cfg,
		sessions:        ui.NewSignalFunc(list, func(a, b []*Session) bool { return slices.Equal(a, b) }),
		activeID:        ui.NewSignal(""),
		splitID:         ui.NewSignal(""),
		splitFocused:    ui.NewSignal(false),
		sidebarOpen:     ui.NewSignal(true),
		sidebarWidth:    ui.NewSignal[float32](276),
		splitRatio:      ui.NewSignal[float32](0.5),
		subshellRatio:   ui.NewSignal[float32](0.68),
		searchQuery:     ui.NewSignal(""),
		filter:          ui.NewSignal(filterAll),
		themeName:       ui.NewSignal(theme),
		draftTitle:      ui.NewSignal(""),
		draftPrompt:     ui.NewSignal(""),
		draftHarness:    ui.NewSignal(defaultHarness),
		draftDir:        ui.NewSignal(""),
		findOpen:        ui.NewSignal(false),
		findQuery:       ui.NewSignal(""),
		findCurrent:     ui.NewSignal(0),
		findTotal:       ui.NewSignal(0),
		subshellTerm:    ui.NewSignal[*terminal.Terminal](nil),
		subshellVisible: ui.NewSignal(false),
		subshellDir:     ui.NewSignal(""),
		deleteTarget:    ui.NewSignal[*Session](nil),
		deleteOpen:      ui.NewSignal(false),
		renameTarget:    ui.NewSignal[*Session](nil),
		renameDraft:     ui.NewSignal(""),
		renameOpen:      ui.NewSignal(false),
		helpOpen:        ui.NewSignal(false),
	}
}

func (a *qcinApp) pal() uiPalette {
	return paletteForTheme(a.themeName.Get())
}

func (a *qcinApp) findSession(id string) *Session {
	if id == "" {
		return nil
	}
	for _, sess := range a.sessions.Peek() {
		if sess.ID == id {
			return sess
		}
	}
	return nil
}

func (a *qcinApp) activeSession() *Session {
	return a.findSession(a.activeID.Peek())
}

func (a *qcinApp) splitSession() *Session {
	return a.findSession(a.splitID.Peek())
}

func (a *qcinApp) focusedSession() *Session {
	if a.splitFocused.Peek() {
		if sp := a.splitSession(); sp != nil {
			return sp
		}
	}
	return a.activeSession()
}

func (a *qcinApp) notify(msg string) {
	if a.uiCtx != nil {
		a.uiCtx.Toast(msg)
	}
}

func (a *qcinApp) existingSlugs() map[string]bool {
	out := make(map[string]bool)
	for _, sess := range a.sessions.Peek() {
		out[sess.ID] = true
	}
	return out
}

func (a *qcinApp) filteredListSnapshot() []*Session {
	all := a.sessions.Peek()
	q := strings.ToLower(strings.TrimSpace(a.searchQuery.Peek()))
	fm := a.filter.Peek()
	out := make([]*Session, 0, len(all))
	for _, sess := range all {
		switch fm {
		case filterRunning:
			if sess.Term.Peek() == nil && sess.Status.Peek() != StatusRunning {
				continue
			}
		case filterPinned:
			if !sess.Pinned.Peek() {
				continue
			}
		}
		if q != "" {
			hay := strings.ToLower(sess.Title.Peek() + " " + sess.Harness.Peek() + " " + sess.WorkDir)
			if !strings.Contains(hay, q) {
				continue
			}
		}
		out = append(out, sess)
	}
	return out
}

func (a *qcinApp) selectByIndex(ctx *ui.Context, idx int) {
	list := a.filteredListSnapshot()
	if idx < 0 || idx >= len(list) {
		return
	}
	a.selectSession(ctx, list[idx].ID)
}

func (a *qcinApp) stepSession(ctx *ui.Context, delta int) {
	list := a.filteredListSnapshot()
	if len(list) == 0 {
		return
	}
	curID := a.activeID.Peek()
	curIdx := -1
	for i, sess := range list {
		if sess.ID == curID {
			curIdx = i
			break
		}
	}
	if curIdx < 0 {
		if delta > 0 {
			a.selectSession(ctx, list[0].ID)
		} else {
			a.selectSession(ctx, list[len(list)-1].ID)
		}
		return
	}
	nextIdx := (curIdx + delta + len(list)) % len(list)
	a.selectSession(ctx, list[nextIdx].ID)
}

func (a *qcinApp) restartSession(ctx *ui.Context, sess *Session) {
	if sess == nil {
		return
	}
	sess.Sleep()
	if err := sess.Start(ctx, a.cfg, a.themeName.Peek(), "", true, func(msg string) {
		if ctx != nil {
			ctx.Post(func() { ctx.Toast(msg) })
		}
	}); err != nil {
		a.notify("重启会话失败: " + err.Error())
		return
	}
	a.notify("已重启会话「" + sess.Title.Peek() + "」")
}

func (a *qcinApp) openRenameDialog(sess *Session) {
	if sess == nil {
		return
	}
	a.renameTarget.Set(sess)
	a.renameDraft.Set(sess.Title.Peek())
	a.renameOpen.Set(true)
}

func (a *qcinApp) commitRename() {
	sess := a.renameTarget.Peek()
	nextTitle := strings.TrimSpace(a.renameDraft.Peek())
	a.renameOpen.Set(false)
	a.renameTarget.Set(nil)
	if sess == nil || nextTitle == "" {
		return
	}
	sess.Title.Set(nextTitle)
	_ = saveSessionMeta(a.cfg.WorkspaceDir, sess.Meta())
	a.notify("已重命名为「" + nextTitle + "」")
}

func (a *qcinApp) copyPath(ctx *ui.Context, path string) {
	if path == "" {
		return
	}
	if ctx != nil {
		ctx.WriteClipboard(path)
	}
	a.notify("已复制路径: " + shortPath(path))
}

func (a *qcinApp) launchFromDraft(ctx *ui.Context) {
	prompt := strings.TrimSpace(a.draftPrompt.Peek())
	title := strings.TrimSpace(a.draftTitle.Peek())
	customDir := expandTilde(a.draftDir.Peek())
	harness := a.draftHarness.Peek()
	if harness == "" {
		harness = a.cfg.DefaultHarness
	}

	if title == "" {
		switch {
		case customDir != "":
			title = filepath.Base(customDir)
		case prompt != "":
			firstLine := strings.SplitN(prompt, "\n", 2)[0]
			r := []rune(strings.TrimSpace(firstLine))
			if len(r) > 28 {
				title = string(r[:28]) + "…"
			} else {
				title = string(r)
			}
		default:
			title = fmt.Sprintf("%s-%s", harness, time.Now().Format("15:04"))
		}
	}

	now := time.Now().Unix()
	slug := makeSlug(title, a.existingSlugs())
	meta := SessionMeta{
		Name:         slug,
		Title:        title,
		Harness:      harness,
		CustomPath:   customDir,
		CreatedAt:    now,
		LastActiveAt: now,
	}
	if err := saveSessionMeta(a.cfg.WorkspaceDir, meta); err != nil {
		a.notify("保存会话元数据失败: " + err.Error())
		return
	}

	sess := newSessionFromMeta(a.cfg.WorkspaceDir, meta)
	cur := a.sessions.Peek()
	next := make([]*Session, 0, len(cur)+1)
	next = append(next, sess)
	next = append(next, cur...)
	a.sessions.Set(next)

	a.draftTitle.Set("")
	a.draftPrompt.Set("")
	a.draftDir.Set("")
	a.activeID.Set(sess.ID)
	a.splitFocused.Set(false)

	if err := sess.Start(ctx, a.cfg, a.themeName.Peek(), prompt, false, func(msg string) {
		if ctx != nil {
			ctx.Post(func() { ctx.Toast(msg) })
		}
	}); err != nil {
		a.notify("启动终端失败: " + err.Error())
		return
	}
	a.notify(fmt.Sprintf("已启动 %s 会话「%s」", harness, title))
}

func (a *qcinApp) mountExternalFolder(ctx *ui.Context, dir string) {
	dir = expandTilde(dir)
	if dir == "" {
		return
	}
	for _, sess := range a.sessions.Peek() {
		if sess.CustomPath == dir || sess.WorkDir == dir {
			a.selectSession(ctx, sess.ID)
			a.notify("已切换到已挂载目录: " + shortPath(dir))
			return
		}
	}
	a.draftDir.Set(dir)
	a.draftTitle.Set(filepath.Base(dir))
	a.launchFromDraft(ctx)
}

func (a *qcinApp) selectSession(ctx *ui.Context, id string) {
	sess := a.findSession(id)
	if sess == nil {
		return
	}
	a.activeID.Set(id)
	a.splitFocused.Set(false)
	sess.Unread.Set(false)
	if sess.Term.Peek() == nil {
		if err := sess.Start(ctx, a.cfg, a.themeName.Peek(), "", true, func(msg string) {
			if ctx != nil {
				ctx.Post(func() { ctx.Toast(msg) })
			}
		}); err != nil {
			a.notify("唤醒会话失败: " + err.Error())
		}
	}
}

func (a *qcinApp) openInSplit(ctx *ui.Context, id string) {
	sess := a.findSession(id)
	if sess == nil {
		return
	}
	if id == a.activeID.Peek() {
		a.notify("该会话已在主窗格中显示")
		return
	}
	a.splitID.Set(id)
	a.splitFocused.Set(true)
	if sess.Term.Peek() == nil {
		if err := sess.Start(ctx, a.cfg, a.themeName.Peek(), "", true, func(msg string) {
			if ctx != nil {
				ctx.Post(func() { ctx.Toast(msg) })
			}
		}); err != nil {
			a.notify("唤醒分屏会话失败: " + err.Error())
		}
	}
}

func (a *qcinApp) toggleSplit(ctx *ui.Context) {
	if a.splitID.Peek() != "" {
		a.splitID.Set("")
		a.splitFocused.Set(false)
		a.notify("已关闭双 Agent 分屏")
		return
	}
	active := a.activeID.Peek()
	for _, sess := range a.sessions.Peek() {
		if sess.ID != active {
			a.openInSplit(ctx, sess.ID)
			a.notify("已开启分屏对比: " + sess.Title.Peek())
			return
		}
	}
	a.notify("需要至少 2 个会话才能开启双 Agent 分屏")
}

func (a *qcinApp) relaySplitOutput() {
	prim := a.activeSession()
	sec := a.splitSession()
	if prim == nil || sec == nil {
		a.notify("请先开启双 Agent 分屏")
		return
	}
	src, dst := sec, prim
	if a.splitFocused.Peek() {
		src, dst = prim, sec
	}
	body, n := extractTerminalTail(src.Term.Peek(), 50, 4096)
	if n == 0 {
		a.notify("对侧终端暂无可交接的输出")
		return
	}
	dt := dst.Term.Peek()
	if dt == nil {
		a.notify("目标会话尚未运行")
		return
	}
	header := fmt.Sprintf("以下是来自「%s」(%s) 的最新终端输出（%d 行）：", src.Title.Peek(), src.Harness.Peek(), n)
	dt.Paste(buildFencedSnippet(header, body))
	a.notify(fmt.Sprintf("已交接「%s」%d 行输出至「%s」（未自动回车）", src.Title.Peek(), n, dst.Title.Peek()))
}

func (a *qcinApp) togglePin(sess *Session) {
	sess.Pinned.Set(!sess.Pinned.Peek())
	_ = saveSessionMeta(a.cfg.WorkspaceDir, sess.Meta())
	cur := slices.Clone(a.sessions.Peek())
	slices.SortStableFunc(cur, func(x, y *Session) int {
		if x.Pinned.Peek() != y.Pinned.Peek() {
			if x.Pinned.Peek() {
				return -1
			}
			return 1
		}
		if x.LastActive.Peek() > y.LastActive.Peek() {
			return -1
		}
		if x.LastActive.Peek() < y.LastActive.Peek() {
			return 1
		}
		return 0
	})
	a.sessions.Set(cur)
}

func (a *qcinApp) confirmDeleteSession(sess *Session) {
	if sess == nil {
		return
	}
	sess.Sleep()
	_ = removeSessionFromDisk(a.cfg.WorkspaceDir, sess.Meta())
	cur := a.sessions.Peek()
	next := make([]*Session, 0, len(cur))
	for _, item := range cur {
		if item.ID != sess.ID {
			next = append(next, item)
		}
	}
	a.sessions.Set(next)
	if a.activeID.Peek() == sess.ID {
		a.activeID.Set("")
	}
	if a.splitID.Peek() == sess.ID {
		a.splitID.Set("")
		a.splitFocused.Set(false)
	}
	if sess.CustomPath != "" {
		a.notify("已从侧栏移除外部挂载项目（本地文件未改动）")
	} else {
		a.notify("已删除会话「" + sess.Title.Peek() + "」")
	}
}

func (a *qcinApp) toggleSubshell(ctx *ui.Context) {
	if existing := a.subshellTerm.Peek(); existing != nil {
		vis := a.subshellVisible.Peek()
		a.subshellVisible.Set(!vis)
		if vis {
			a.notify("临时终端已转入后台保活 (Alt+T 随时唤回)")
		} else {
			a.notify("已唤回后台临时终端")
		}
		return
	}
	dir := a.cfg.WorkspaceDir
	if act := a.focusedSession(); act != nil {
		if cwd := act.Cwd.Peek(); cwd != "" {
			dir = cwd
		} else {
			dir = act.WorkDir
		}
	}
	_ = os.MkdirAll(dir, 0o755)
	th, err := terminal.GhosttyTheme(a.themeName.Peek())
	if err != nil {
		th = terminal.DarkTheme()
	}
	t, err := terminal.New(terminal.Options{
		Dir:              dir,
		Theme:            th,
		DarkTheme:        th,
		Transparent:      true,
		ShellIntegration: true,
		Font:             terminal.Font{Size: 13},
		Padding:          terminal.Padding{X: 10, Y: 8},
		OnExit: func(_ int) {
			if ctx == nil {
				return
			}
			ctx.Post(func() {
				a.subshellTerm.Set(nil)
				a.subshellVisible.Set(false)
				ctx.Toast("临时终端已退出")
			})
		},
	})
	if err != nil {
		a.notify("启动临时终端失败: " + err.Error())
		return
	}
	a.subshellDir.Set(dir)
	a.subshellTerm.Set(t)
	a.subshellVisible.Set(true)
	a.notify("临时终端已启动: " + shortPath(dir))
}

func (a *qcinApp) killSubshell() {
	if t := a.subshellTerm.Peek(); t != nil {
		_ = t.Close()
		a.subshellTerm.Set(nil)
	}
	a.subshellVisible.Set(false)
	a.notify("已结束临时终端进程")
}

func (a *qcinApp) injectSubshellToAgent() {
	sub := a.subshellTerm.Peek()
	dst := a.focusedSession()
	if sub == nil || dst == nil || dst.Term.Peek() == nil {
		a.notify("请确保临时终端和目标 Agent 会话都在运行")
		return
	}
	body, n := extractTerminalTail(sub, 60, 4096)
	if n == 0 {
		a.notify("临时终端暂无可注入的输出")
		return
	}
	header := fmt.Sprintf("以下是临时终端 (%s) 的最新输出（%d 行）：", shortPath(a.subshellDir.Peek()), n)
	dst.Term.Peek().Paste(buildFencedSnippet(header, body))
	a.subshellVisible.Set(false)
	a.notify(fmt.Sprintf("已注入临时终端 %d 行输出至 Agent（终端保持后台运行）", n))
}

func (a *qcinApp) cycleTheme() {
	cur := a.themeName.Peek()
	idx := slices.Index(ghosttyThemePresets, cur)
	next := ghosttyThemePresets[(idx+1)%len(ghosttyThemePresets)]
	a.themeName.Set(next)
	if a.uiCtx != nil {
		a.uiCtx.SetTheme(mygoThemeFor(next))
	}
	for _, sess := range a.sessions.Peek() {
		sess.ApplyTheme(next)
	}
	if sub := a.subshellTerm.Peek(); sub != nil {
		if th, err := terminal.GhosttyTheme(next); err == nil {
			sub.SetTheme(th, th)
		}
	}
	a.notify("已切换主题: " + next)
}

func (a *qcinApp) closeAllTerminals() {
	for _, sess := range a.sessions.Peek() {
		sess.Sleep()
	}
	if t := a.subshellTerm.Peek(); t != nil {
		_ = t.Close()
		a.subshellTerm.Set(nil)
	}
}

func statusColor(p uiPalette, st SessionStatus) s.Color {
	switch st {
	case StatusRunning:
		return p.green
	case StatusIdle:
		return p.cyan
	case StatusAttention:
		return p.amber
	case StatusExited:
		return p.danger
	default:
		return p.textMuted
	}
}

func shortHarnessLabel(h string) string {
	switch h {
	case "pi":
		return "pi"
	case "claude":
		return "claude"
	case "codex":
		return "codex"
	case "opencode":
		return "opencode"
	default:
		r := []rune(h)
		if len(r) > 8 {
			return string(r[:8])
		}
		return h
	}
}

// ---------- Reusable Zero-Chrome UI Primitives ----------

func (a *qcinApp) iconButton(svg *ui.SVG, label string, active bool, hoverColor s.Color, onClick func()) {
	ui.ButtonBase().
		Label(label).
		Style(
			s.Width(28),
			s.Height(28),
			s.NoShrink(true),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Radius(7),
			s.Cursor(s.CursorPointer),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if active {
					return s.Of(
						s.Background(p.accentSoft),
						s.TextColor(p.accentHover),
						s.BorderWidth(1),
						s.BorderColor(p.accentBorder),
					)
				}
				hc := hoverColor
				if hc == (s.Color{}) {
					hc = p.text
				}
				return s.Of(
					s.Background(s.Transparent),
					s.TextColor(p.textMuted),
					s.Hover(s.Of(s.Background(p.hover), s.TextColor(hc))),
					s.Pressed(s.Background(p.pressed)),
				)
			}),
		).
		OnClick(onClick).
		Children(func() {
			ui.Icon(svg).Style(s.Width(15), s.Height(15), s.NoShrink(true))
		})
}

func (a *qcinApp) toolbarButton(svg *ui.SVG, label func() string, active func() bool, highlight func() bool, onClick func()) {
	ui.ButtonBase().
		Style(
			s.Height(30),
			s.NoShrink(true),
			s.Padding(0, 10),
			s.Radius(7),
			s.Cursor(s.CursorPointer),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.BorderWidth(1),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if active != nil && active() {
					return s.Of(
						s.Background(p.accentSoft),
						s.BorderColor(p.accentBorder),
						s.TextColor(p.accentHover),
						s.Hover(s.Background(p.accentSoft)),
					)
				}
				if highlight != nil && highlight() {
					return s.Of(
						s.Background(p.greenSoft),
						s.BorderColor(p.green),
						s.TextColor(p.green),
						s.Hover(s.Background(p.greenSoft)),
					)
				}
				return s.Of(
					s.Background(p.card),
					s.BorderColor(p.border),
					s.TextColor(p.textSecondary),
					s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
					s.Pressed(s.Background(p.pressed)),
				)
			}),
		).
		OnClick(onClick).
		Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
				if svg != nil {
					ui.Icon(svg).Style(s.Width(13), s.Height(13), s.NoShrink(true))
				}
				ui.Text(label).Style(s.FontSize(12), s.FontWeight(s.Medium), s.NoWrap(true))
			})
		})
}

func (a *qcinApp) rowActionIcon(svg *ui.SVG, label string, hoverColor func(uiPalette) s.Color, onClick func()) {
	ui.ButtonBase().
		Label(label).
		Style(
			s.Width(22),
			s.Height(22),
			s.NoShrink(true),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Radius(5),
			s.Cursor(s.CursorPointer),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				hc := p.text
				if hoverColor != nil {
					hc = hoverColor(p)
				}
				return s.Of(
					s.Background(s.Transparent),
					s.TextColor(p.textMuted),
					s.Hover(s.Of(s.Background(p.hover), s.TextColor(hc))),
					s.Pressed(s.Background(p.pressed)),
				)
			}),
		).
		OnClick(onClick).
		Children(func() {
			ui.Icon(svg).Style(s.Width(12), s.Height(12), s.NoShrink(true))
		})
}

// ---------- Native GPU View ----------

func (a *qcinApp) view() {
	ctx := ui.Current()
	a.uiCtx = ctx
	if ctx != nil {
		ctx.SetTheme(mygoThemeFor(a.themeName.Peek()))
		a.hydrateOnce.Do(func() {
			list := a.sessions.Peek()
			limit := len(list)
			if limit > 16 {
				limit = 16
			}
			for i := 0; i < limit; i++ {
				if list[i].GitBranch.Peek() == "" {
					list[i].RefreshGitBranchAsync(ctx)
				}
			}
		})
	}

	// Window shortcuts: Qcin strictly uses Alt+* so 100% of Ctrl+*, Esc, Tab pass through to the CLI.
	ui.Shortcut(ui.Alt, ui.KeyB, func() { a.sidebarOpen.Set(!a.sidebarOpen.Peek()) })
	ui.Shortcut(ui.Alt, ui.KeyN, func() { a.activeID.Set("") })
	ui.Shortcut(ui.Alt, ui.KeyT, func() { a.toggleSubshell(ctx) })
	ui.Shortcut(ui.Alt, ui.KeyBackslash, func() { a.toggleSplit(ctx) })
	ui.Shortcut(ui.Alt, ui.KeyF, func() { a.findOpen.Set(!a.findOpen.Peek()) })
	ui.Shortcut(ui.Alt, ui.KeyPeriod, func() { a.relaySplitOutput() })
	ui.Shortcut(ui.Alt, ui.KeySlash, func() { a.helpOpen.Set(!a.helpOpen.Peek()) })
	ui.Shortcut(ui.Alt, ui.KeyUp, func() { a.stepSession(ctx, -1) })
	ui.Shortcut(ui.Alt, ui.KeyDown, func() { a.stepSession(ctx, 1) })
	ui.Shortcut(ui.Alt, ui.KeyR, func() {
		if focused := a.focusedSession(); focused != nil {
			a.restartSession(ctx, focused)
		}
	})
	numKeys := []ui.Key{ui.Key1, ui.Key2, ui.Key3, ui.Key4, ui.Key5, ui.Key6, ui.Key7, ui.Key8, ui.Key9}
	for i, k := range numKeys {
		idx := i
		ui.Shortcut(ui.Alt, k, func() { a.selectByIndex(ctx, idx) })
	}

	// Reactive FindBar wiring -> active Ghostty terminal search
	type findKey struct {
		open bool
		q    string
		term *terminal.Terminal
	}
	ui.Watch(func() findKey {
		var t *terminal.Terminal
		if sess := a.findSession(a.activeID.Get()); sess != nil {
			t = sess.Term.Get()
		}
		if a.splitFocused.Get() {
			if sp := a.findSession(a.splitID.Get()); sp != nil && sp.Term.Get() != nil {
				t = sp.Term.Get()
			}
		}
		return findKey{open: a.findOpen.Get(), q: a.findQuery.Get(), term: t}
	}, func(k, _ findKey) {
		if k.term == nil {
			a.findTotal.Set(0)
			return
		}
		if !k.open || strings.TrimSpace(k.q) == "" {
			k.term.EndSearch()
			a.findTotal.Set(0)
			return
		}
		k.term.Search(k.q)
		a.findTotal.Set(k.term.SearchStatus().Total)
	})

	// Filtered session list memo
	filtered := ui.NewMemoFunc(func() []*Session {
		all := a.sessions.Get()
		q := strings.ToLower(strings.TrimSpace(a.searchQuery.Get()))
		fm := a.filter.Get()
		out := make([]*Session, 0, len(all))
		for _, sess := range all {
			switch fm {
			case filterRunning:
				if sess.Term.Get() == nil && sess.Status.Get() != StatusRunning {
					continue
				}
			case filterPinned:
				if !sess.Pinned.Get() {
					continue
				}
			}
			if q != "" {
				hay := strings.ToLower(sess.Title.Get() + " " + sess.Harness.Get() + " " + sess.WorkDir)
				if !strings.Contains(hay, q) {
					continue
				}
			}
			out = append(out, sess)
		}
		return out
	}, func(a, b []*Session) bool { return slices.Equal(a, b) })

	// Quick recent mounted project dirs memo (up to 4 unique external paths)
	recentDirs := ui.NewMemoFunc(func() []string {
		all := a.sessions.Get()
		seen := make(map[string]bool)
		var dirs []string
		for _, sess := range all {
			if sess.CustomPath != "" && !seen[sess.CustomPath] {
				seen[sess.CustomPath] = true
				dirs = append(dirs, sess.CustomPath)
				if len(dirs) == 4 {
					break
				}
			}
		}
		return dirs
	}, func(a, b []string) bool { return slices.Equal(a, b) })

	ui.Themed(func() *ui.Theme {
		return mygoThemeFor(a.themeName.Get())
	}).Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
	).Children(func() {
		ui.Box().Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.canvas), s.TextColor(p.text))
			}),
		).Children(func() {
			ui.Split(a.sidebarWidth, func() {
				a.sidebarView(ctx, filtered)
			}, func() {
				a.mainWorkspaceView(ctx, recentDirs)
			}).
				Collapsed(func() bool { return !a.sidebarOpen.Get() }).
				Limits(ui.SplitLimits{FirstMin: 224, FirstMax: 380, SecondMin: 440}).
				Gap(0).
				Style(s.Width(s.Fill), s.Height(s.Fill))

			// Modals
			a.deleteDialogView()
			a.renameDialogView()
			a.helpDialogView()

			ui.ToastViewport(func(v ui.Element) {
				v.Style(s.AlignSelf(s.End), s.Margin(s.AutoMargin, 18, 18, 0))
			})
		})
	})
}

func (a *qcinApp) renameDialogView() {
	ui.Dialog(a.renameOpen, func(panel ui.Element) {
		panel.Style(
			s.Width(400),
			s.Padding(22),
			s.Radius(14),
			s.BorderWidth(1),
			s.Gap(14),
			modalShadow,
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.card), s.BorderColor(p.borderStrong))
			}),
		).Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
				ui.Icon(icoEdit).Style(
					s.Width(16),
					s.Height(16),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accentHover) }),
				)
				ui.Text("重命名会话").Style(s.FontSize(15), s.FontWeight(s.Bold))
			})

			ui.TextInput(a.renameDraft).
				Placeholder("输入新的会话标题…").
				OnSubmit(func() { a.commitRename() }).
				Style(
					s.Width(s.Fill),
					s.Height(36),
					s.Padding(8, 12),
					s.Radius(8),
					s.FontSize(13),
					s.BorderWidth(1),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.input), s.BorderColor(p.borderStrong), s.TextColor(p.text))
					}),
				)

			ui.Row().Style(s.Justify(s.End), s.Gap(8), s.PaddingTop(2)).Children(func() {
				ui.ButtonBase().
					Style(
						s.Height(34),
						s.Padding(0, 14),
						s.Radius(8),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.input),
								s.BorderColor(p.border),
								s.TextColor(p.textSecondary),
								s.Hover(s.Background(p.hover)),
							)
						}),
					).
					OnClick(func() {
						a.renameOpen.Set(false)
						a.renameTarget.Set(nil)
					}).
					Children(func() {
						ui.Text("取消").Style(s.FontSize(12), s.FontWeight(s.Medium))
					})

				ui.ButtonBase().
					Style(
						s.Height(34),
						s.Padding(0, 16),
						s.Radius(8),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.accent),
								s.TextColor(p.accentText),
								s.Hover(s.Background(p.accentHover)),
							)
						}),
					).
					OnClick(func() { a.commitRename() }).
					Children(func() {
						ui.Text("保存名称").Style(s.FontSize(12), s.FontWeight(s.Bold))
					})
			})
		})
	})
}

func (a *qcinApp) deleteDialogView() {
	ui.Dialog(a.deleteOpen, func(panel ui.Element) {
		panel.Style(
			s.Width(420),
			s.Padding(22),
			s.Radius(14),
			s.BorderWidth(1),
			s.Gap(14),
			modalShadow,
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.card), s.BorderColor(p.borderStrong))
			}),
		).Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Gap(10)).Children(func() {
				ui.Box().Style(
					s.Width(32),
					s.Height(32),
					s.NoShrink(true),
					s.Radius(8),
					s.Align(s.Center),
					s.Justify(s.Center),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.dangerSoft), s.TextColor(p.danger))
					}),
				).Children(func() {
					ui.Icon(icoAlert).Style(s.Width(16), s.Height(16))
				})
				ui.Text(func() string {
					if t := a.deleteTarget.Get(); t != nil {
						if t.CustomPath != "" {
							return "从侧栏移除外部项目？"
						}
						return "确认删除会话「" + t.Title.Get() + "」？"
					}
					return "确认删除会话？"
				}).Style(s.FontSize(15), s.FontWeight(s.Bold), s.Grow(1), s.MinWidth(0))
			})

			ui.Text(func() string {
				if t := a.deleteTarget.Get(); t != nil {
					if t.CustomPath != "" {
						return "外部挂载目录 " + shortPath(t.CustomPath) + " 的任何文件都不会被删除，仅从 Qcin 侧栏移除。"
					}
					return "将停止该会话终端并删除 ~/QcinSpace 内的对应会话目录。"
				}
				return ""
			}).Style(
				s.FontSize(13),
				s.LineHeight(1.5),
				s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
			)

			ui.Row().Style(s.Justify(s.End), s.Gap(8), s.PaddingTop(4)).Children(func() {
				ui.ButtonBase().
					Style(
						s.Height(34),
						s.Padding(0, 14),
						s.Radius(8),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.input),
								s.BorderColor(p.border),
								s.TextColor(p.textSecondary),
								s.Hover(s.Background(p.hover)),
							)
						}),
					).
					OnClick(func() {
						a.deleteOpen.Set(false)
						a.deleteTarget.Set(nil)
					}).
					Children(func() {
						ui.Text("取消").Style(s.FontSize(12), s.FontWeight(s.Medium))
					})

				ui.ButtonBase().
					Style(
						s.Height(34),
						s.Padding(0, 16),
						s.Radius(8),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.danger),
								s.TextColor(s.Hex("#FFFFFF")),
								s.Hover(s.Opacity(0.9)),
							)
						}),
					).
					OnClick(func() {
						target := a.deleteTarget.Peek()
						a.deleteOpen.Set(false)
						a.deleteTarget.Set(nil)
						a.confirmDeleteSession(target)
					}).
					Children(func() {
						ui.Text("确认移除").Style(s.FontSize(12), s.FontWeight(s.Bold))
					})
			})
		})
	})
}

func (a *qcinApp) helpDialogView() {
	ui.Dialog(a.helpOpen, func(panel ui.Element) {
		panel.Style(
			s.Width(490),
			s.Padding(22),
			s.Radius(14),
			s.BorderWidth(1),
			s.Gap(12),
			modalShadow,
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.card), s.BorderColor(p.borderStrong))
			}),
		).Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
					ui.Icon(icoKeyboard).Style(
						s.Width(16),
						s.Height(16),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accentHover) }),
					)
					ui.Text("Qcin GUI 快捷键").Style(s.FontSize(15), s.FontWeight(s.Bold))
				})
				ui.Text("Ctrl+* / Esc / Tab 全量透传 CLI").Style(
					s.FontSize(11),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
				)
			})

			ui.Box().Style(
				s.Width(s.Fill),
				s.Height(1),
				s.Dynamic(func() s.Attr { return s.Background(a.pal().border) }),
			)

			rows := [][2]string{
				{"Alt+N", "新建 Agent 会话（草稿启动器）"},
				{"Alt+1~9", "快速直达第 1~9 个侧栏会话"},
				{"Alt+↑ / ↓", "切换上一个 / 下一个会话"},
				{"Alt+B", "折叠 / 展开左侧工作区侧栏"},
				{"Alt+\\", "开启 / 关闭双 Agent 并排分屏"},
				{"Alt+.", "分屏一键交接对侧 Agent 最新输出"},
				{"Alt+T", "唤出 / 后台保活临时终端抽屉"},
				{"Alt+F", "在当前终端历史中搜索（Ghostty 引擎）"},
				{"Alt+R", "重启当前聚焦的 Agent 会话"},
				{"Alt+/", "打开 / 关闭此快捷键面板"},
			}
			ui.Column().Style(s.Width(s.Fill), s.Gap(5)).Children(func() {
				for _, r := range rows {
					row := r
					ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Padding(2, 0)).Children(func() {
						ui.Text(row[1]).Style(
							s.FontSize(12),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
						)
						ui.Box().Style(
							s.Padding(2, 8),
							s.Radius(6),
							s.BorderWidth(1),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(p.input),
									s.BorderColor(p.borderStrong),
									s.TextColor(p.accentHover),
								)
							}),
						).Children(func() {
							ui.Text(row[0]).Style(s.FontSize(11), s.FontWeight(s.Bold), s.NoWrap(true))
						})
					})
				}
			})

			ui.Row().Style(s.Justify(s.End), s.PaddingTop(6)).Children(func() {
				ui.ButtonBase().
					Style(
						s.Height(34),
						s.Padding(0, 18),
						s.Radius(8),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.accent),
								s.TextColor(p.accentText),
								s.Hover(s.Background(p.accentHover)),
							)
						}),
					).
					OnClick(func() { a.helpOpen.Set(false) }).
					Children(func() {
						ui.Text("知道了").Style(s.FontSize(12), s.FontWeight(s.Bold))
					})
			})
		})
	})
}

func (a *qcinApp) sidebarView(ctx *ui.Context, filtered *ui.Memo[[]*Session]) {
	ui.Column().
		Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.BorderWidth(0, 1, 0, 0),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.sidebar), s.BorderColor(p.border))
			}),
		).
		Children(func() {
			// Brand bar (48px fixed height, aligned with right header)
			ui.Row().Style(
				s.Width(s.Fill),
				s.Height(48),
				s.NoShrink(true),
				s.Padding(0, 12),
				s.Align(s.Center),
				s.Justify(s.SpaceBetween),
				s.BorderWidth(0, 0, 1, 0),
				s.Dynamic(func() s.Attr { return s.BorderColor(a.pal().border) }),
			).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
					ui.Box().Style(
						s.Width(24),
						s.Height(24),
						s.NoShrink(true),
						s.Radius(7),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.accent), s.TextColor(p.accentText))
						}),
					).Children(func() {
						ui.Icon(icoBolt).Style(s.Width(13), s.Height(13))
					})
					ui.Text("Qcin").Style(s.FontSize(15), s.FontWeight(s.Bold))
					ui.Box().Style(
						s.Padding(2, 6),
						s.Radius(5),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.badgeBg), s.TextColor(p.textMuted))
						}),
					).Children(func() {
						ui.Text("v" + appVersion).Style(s.FontSize(10), s.FontWeight(s.Medium))
					})
				})

				a.iconButton(icoKeyboard, "打开快捷键面板", false, s.Color{}, func() {
					a.helpOpen.Set(true)
				})
			})

			// Controls section
			ui.Column().Style(
				s.Width(s.Fill),
				s.NoShrink(true),
				s.Padding(12, 12, 8, 12),
				s.Gap(8),
			).Children(func() {
				// Primary actions: New Session + Mount Folder
				ui.Row().Style(s.Width(s.Fill), s.Gap(6)).Children(func() {
					ui.ButtonBase().
						Style(
							s.Grow(1),
							s.Height(34),
							s.Padding(0, 12),
							s.Radius(8),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.Cursor(s.CursorPointer),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(p.accent),
									s.TextColor(p.accentText),
									s.Hover(s.Background(p.accentHover)),
								)
							}),
						).
						OnClick(func() { a.activeID.Set("") }).
						Children(func() {
							ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
								ui.Icon(icoPlus).Style(s.Width(14), s.Height(14), s.NoShrink(true))
								ui.Text("新建会话").Style(s.FontSize(12), s.FontWeight(s.Bold), s.NoWrap(true))
							})
						})

					ui.ButtonBase().
						Label("挂载目录").
						Style(
							s.NoShrink(true),
							s.Height(34),
							s.Padding(0, 10),
							s.Radius(8),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.BorderWidth(1),
							s.Cursor(s.CursorPointer),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(p.card),
									s.BorderColor(p.border),
									s.TextColor(p.textSecondary),
									s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
								)
							}),
						).
						OnClick(func() {
							go func() {
								paths, err := mygo.Dialog.Open(mygo.OpenDialogOptions{
									Title:     "选择要挂载的本地项目目录",
									Directory: true,
								})
								if err == nil && len(paths) > 0 && ctx != nil {
									p := paths[0]
									ctx.Post(func() { a.mountExternalFolder(ctx, p) })
								}
							}()
						}).
						Children(func() {
							ui.Row().Style(s.Align(s.Center), s.Gap(5)).Children(func() {
								ui.Icon(icoFolder).Style(s.Width(13), s.Height(13), s.NoShrink(true))
								ui.Text("挂载").Style(s.FontSize(12), s.FontWeight(s.Medium), s.NoWrap(true))
							})
						})
				})

				// Search input
				ui.TextInput(a.searchQuery).
					Placeholder("搜索会话 / 路径 / CLI…").
					Style(
						s.Width(s.Fill),
						s.Height(32),
						s.Padding(6, 10),
						s.Radius(8),
						s.FontSize(12),
						s.BorderWidth(1),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.input),
								s.BorderColor(p.border),
								s.TextColor(p.text),
							)
						}),
					)

				// Segmented filter bar
				ui.Row().Style(
					s.Width(s.Fill),
					s.Padding(3),
					s.Radius(8),
					s.Gap(2),
					s.BorderWidth(1),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.input), s.BorderColor(p.border))
					}),
				).Children(func() {
					a.filterSegment("全部", filterAll)
					a.filterSegment("运行中", filterRunning)
					a.filterSegment("已固定", filterPinned)
				})
			})

			// Reactive session list
			ui.ScrollView().Style(
				s.Grow(1),
				s.MinHeight(0),
				s.Width(s.Fill),
				s.Padding(4, 10, 10, 10),
			).Children(func() {
				ui.Column().Style(s.Width(s.Fill), s.Gap(4)).Children(func() {
					ui.Show(func() bool { return len(filtered.Get()) == 0 }, func() {
						ui.Column().Style(
							s.Width(s.Fill),
							s.Padding(24, 12),
							s.Align(s.Center),
							s.Gap(6),
						).Children(func() {
							ui.Text("暂无匹配会话").Style(
								s.FontSize(12),
								s.FontWeight(s.Medium),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
							)
							ui.Text("点击「新建会话」或按 Alt+N 开始").Style(
								s.FontSize(11),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
							)
						})
					})
					ui.For(filtered, func(item *Session) string { return item.ID }, func(item *Session) {
						a.sessionRow(ctx, filtered, item)
					})
				})
			})

			// Bottom status & theme footer (40px fixed)
			ui.Row().Style(
				s.Width(s.Fill),
				s.Height(40),
				s.NoShrink(true),
				s.Padding(0, 10),
				s.Align(s.Center),
				s.Justify(s.SpaceBetween),
				s.Gap(6),
				s.BorderWidth(1, 0, 0, 0),
				s.Dynamic(func() s.Attr { return s.BorderColor(a.pal().border) }),
			).Children(func() {
				ui.ButtonBase().
					Label("切换主题").
					Style(
						s.Height(26),
						s.Padding(0, 8),
						s.Radius(6),
						s.Align(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(s.Transparent),
								s.TextColor(p.textMuted),
								s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.text))),
							)
						}),
					).
					OnClick(func() { a.cycleTheme() }).
					Children(func() {
						ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
							ui.Icon(icoPalette).Style(s.Width(13), s.Height(13), s.NoShrink(true))
							ui.Text(func() string { return a.themeName.Get() }).Style(s.FontSize(11), s.FontWeight(s.Medium), s.NoWrap(true))
						})
					})

				ui.Text(func() string {
					all := a.sessions.Get()
					running := 0
					for _, sess := range all {
						if sess.Term.Get() != nil || sess.Status.Get() == StatusRunning {
							running++
						}
					}
					if running > 0 {
						return fmt.Sprintf("%d/%d 运行", running, len(all))
					}
					return fmt.Sprintf("%d 会话", len(all))
				}).Style(
					s.FontSize(11),
					s.NoWrap(true),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
				)
			})
		})
}

func (a *qcinApp) filterSegment(label string, mode filterMode) {
	ui.ButtonBase().
		Style(
			s.Grow(1),
			s.Height(24),
			s.Radius(6),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Cursor(s.CursorPointer),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if a.filter.Get() == mode {
					return s.Of(
						s.Background(p.elevated),
						s.TextColor(p.text),
						s.BorderWidth(1),
						s.BorderColor(p.border),
					)
				}
				return s.Of(
					s.Background(s.Transparent),
					s.TextColor(p.textMuted),
					s.Hover(s.TextColor(p.textSecondary)),
				)
			}),
		).
		OnClick(func() { a.filter.Set(mode) }).
		Children(func() {
			ui.Text(label).Style(s.FontSize(11), s.FontWeight(s.Medium), s.NoWrap(true))
		})
}

func (a *qcinApp) sessionRow(ctx *ui.Context, filtered *ui.Memo[[]*Session], item *Session) {
	ui.Column().
		Style(
			s.Width(s.Fill),
			s.Padding(9, 10),
			s.Radius(9),
			s.Gap(5),
			s.BorderWidth(1),
			s.Cursor(s.CursorPointer),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				isAct := a.activeID.Get() == item.ID
				isSplit := a.splitID.Get() == item.ID
				switch {
				case isAct:
					return s.Of(
						s.Background(p.accentSoft),
						s.BorderColor(p.accentBorder),
					)
				case isSplit:
					return s.Of(
						s.Background(p.cyanSoft),
						s.BorderColor(p.cyan),
					)
				default:
					return s.Of(
						s.Background(s.Transparent),
						s.BorderColor(s.Transparent),
						s.Hover(s.Of(s.Background(p.hover), s.BorderColor(p.border))),
					)
				}
			}),
		).
		OnClick(func() { a.selectSession(ctx, item.ID) }).
		Children(func() {
			// Row 1: status dot + title + shortcut index hint + harness pill
			ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Gap(6)).Children(func() {
				ui.Box().Style(
					s.Width(7),
					s.Height(7),
					s.NoShrink(true),
					s.Radius(4),
					s.Dynamic(func() s.Attr {
						return s.Background(statusColor(a.pal(), item.Status.Get()))
					}),
				)

				ui.Text(func() string { return item.Title.Get() }).Style(
					s.Grow(1),
					s.MinWidth(0),
					s.Overflow(s.Clip),
					s.MaxLines(1),
					s.Ellipsis("…"),
					s.FontSize(13),
					s.FontWeight(s.Medium),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
				)

				ui.Show(func() bool {
					idx := slices.Index(filtered.Get(), item)
					return idx >= 0 && idx < 9
				}, func() {
					ui.Text(func() string {
						idx := slices.Index(filtered.Get(), item)
						if idx < 0 || idx >= 9 {
							return ""
						}
						return strconv.Itoa(idx + 1)
					}).Style(
						s.FontSize(10),
						s.NoShrink(true),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
				})

				ui.Box().Style(
					s.NoShrink(true),
					s.Padding(1, 6),
					s.Radius(5),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.badgeBg), s.TextColor(p.badgeText))
					}),
				).Children(func() {
					ui.Text(func() string { return shortHarnessLabel(item.Harness.Get()) }).
						Style(s.FontSize(10), s.FontWeight(s.Medium), s.NoWrap(true))
				})
			})

			// Row 2: status/branch metadata + compact icon actions
			ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(4)).Children(func() {
				ui.Row().Style(
					s.Grow(1),
					s.MinWidth(0),
					s.Overflow(s.Clip),
					s.Align(s.Center),
					s.Gap(5),
					s.PaddingLeft(13),
				).Children(func() {
					ui.Text(func() string { return item.Status.Get().Label() }).Style(
						s.FontSize(10),
						s.FontWeight(s.Bold),
						s.NoShrink(true),
						s.Dynamic(func() s.Attr {
							return s.TextColor(statusColor(a.pal(), item.Status.Get()))
						}),
					)

					ui.Show(func() bool { return item.GitBranch.Get() != "" }, func() {
						ui.Icon(icoGitBranch).Style(
							s.Width(11),
							s.Height(11),
							s.NoShrink(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
						ui.Text(func() string { return item.GitBranch.Get() }).Style(
							s.Grow(1),
							s.MinWidth(0),
							s.Overflow(s.Clip),
							s.MaxLines(1),
							s.Ellipsis("…"),
							s.FontSize(11),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
					}, func() {
						ui.Show(func() bool { return item.CustomPath != "" }, func() {
							ui.Text("外部挂载").Style(
								s.FontSize(11),
								s.NoWrap(true),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
							)
						})
					})
				})

				ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(1)).Children(func() {
					a.rowActionIcon(icoEdit, "重命名会话", func(p uiPalette) s.Color { return p.accentHover }, func() {
						a.openRenameDialog(item)
					})
					a.rowActionIcon(icoSplit, "分屏打开", func(p uiPalette) s.Color { return p.cyan }, func() {
						a.openInSplit(ctx, item.ID)
					})
					ui.ButtonBase().
						Label("固定会话").
						Style(
							s.Width(22),
							s.Height(22),
							s.NoShrink(true),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.Radius(5),
							s.Cursor(s.CursorPointer),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								if item.Pinned.Get() {
									return s.Of(s.Background(p.amberSoft), s.TextColor(p.amber))
								}
								return s.Of(
									s.Background(s.Transparent),
									s.TextColor(p.textMuted),
									s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.amber))),
								)
							}),
						).
						OnClick(func() { a.togglePin(item) }).
						Children(func() {
							ui.Icon(icoPin).Style(s.Width(12), s.Height(12), s.NoShrink(true))
						})
					a.rowActionIcon(icoClose, "删除会话", func(p uiPalette) s.Color { return p.danger }, func() {
						a.deleteTarget.Set(item)
						a.deleteOpen.Set(true)
					})
				})
			})
		})
}

func (a *qcinApp) mainWorkspaceView(ctx *ui.Context, recentDirs *ui.Memo[[]string]) {
	ui.Column().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Dynamic(func() s.Attr { return s.Background(a.pal().canvas) }),
	).Children(func() {
		// Unified 48px Top Header Bar
		a.headerBarView(ctx)

		// Built-in Ghostty terminal search bar
		ui.FindBar(a.findOpen, a.findQuery, func() int { return a.findTotal.Get() }, a.findCurrent)

		// Main content + collapsible persistent bottom subshell drawer
		ui.SplitVerticalPercent(a.subshellRatio, func() {
			ui.Show(func() bool { return a.activeID.Get() == "" }, func() {
				a.draftLauncherView(ctx, recentDirs)
			}, func() {
				a.terminalStageView(ctx)
			})
		}, func() {
			a.subshellDrawerView(ctx)
		}).
			Second().
			Collapsed(func() bool { return !a.subshellVisible.Get() }).
			Limits(ui.SplitLimits{FirstMin: 180, SecondMin: 140}).
			Gap(0).
			Style(s.Grow(1), s.MinHeight(0), s.Width(s.Fill))
	})
}

func (a *qcinApp) headerBarView(ctx *ui.Context) {
	ui.Row().
		Style(
			s.Width(s.Fill),
			s.Height(48),
			s.NoShrink(true),
			s.Padding(0, 14),
			s.Align(s.Center),
			s.Justify(s.SpaceBetween),
			s.Gap(10),
			s.BorderWidth(0, 0, 1, 0),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.header), s.BorderColor(p.border))
			}),
		).
		Children(func() {
			// Left: Sidebar toggle + Active session title + Status/Branch/Cwd pills
			ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(8)).Children(func() {
				a.iconButton(icoSidebar, "切换侧栏", false, s.Color{}, func() {
					a.sidebarOpen.Set(!a.sidebarOpen.Peek())
				})

				ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
					ui.Box().Style(
						s.Width(8),
						s.Height(8),
						s.NoShrink(true),
						s.Radius(4),
						s.Dynamic(func() s.Attr {
							if act := a.findSession(a.activeID.Get()); act != nil {
								return s.Background(statusColor(a.pal(), act.Status.Get()))
							}
							return s.Background(a.pal().textMuted)
						}),
					)
				})

				ui.Text(func() string {
					if act := a.findSession(a.activeID.Get()); act != nil {
						return act.Title.Get()
					}
					return "新建会话"
				}).Style(
					s.FontSize(14),
					s.FontWeight(s.Bold),
					s.MaxLines(1),
					s.Ellipsis("…"),
					s.Overflow(s.Clip),
				)

				ui.Show(func() bool {
					act := a.findSession(a.activeID.Get())
					return act != nil && act.GitBranch.Get() != ""
				}, func() {
					ui.Row().Style(
						s.NoShrink(true),
						s.Align(s.Center),
						s.Gap(4),
						s.Padding(3, 8),
						s.Radius(6),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.badgeBg), s.TextColor(p.textMuted))
						}),
					).Children(func() {
						ui.Icon(icoGitBranch).Style(s.Width(11), s.Height(11), s.NoShrink(true))
						ui.Text(func() string {
							if act := a.findSession(a.activeID.Get()); act != nil {
								return act.GitBranch.Get()
							}
							return ""
						}).Style(s.FontSize(11), s.FontWeight(s.Medium), s.NoWrap(true))
					})
				})

				// Clickable working directory path chip (click to copy)
				ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
					ui.ButtonBase().
						Label("复制工作目录").
						Style(
							s.Height(24),
							s.Padding(0, 8),
							s.Radius(6),
							s.Align(s.Center),
							s.Cursor(s.CursorPointer),
							s.MaxWidth(200),
							s.Overflow(s.Clip),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(s.Transparent),
									s.TextColor(p.textMuted),
									s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.textSecondary))),
								)
							}),
						).
						OnClick(func() {
							if act := a.activeSession(); act != nil {
								cwd := act.Cwd.Peek()
								if cwd == "" {
									cwd = act.WorkDir
								}
								a.copyPath(ctx, cwd)
							}
						}).
						Children(func() {
							ui.Row().Style(s.Align(s.Center), s.Gap(4)).Children(func() {
								ui.Icon(icoCopy).Style(s.Width(11), s.Height(11), s.NoShrink(true))
								ui.Text(func() string {
									if act := a.findSession(a.activeID.Get()); act != nil {
										cwd := act.Cwd.Get()
										if cwd == "" {
											cwd = act.WorkDir
										}
										return shortPath(cwd)
									}
									return ""
								}).Style(s.FontSize(11), s.MaxLines(1), s.Ellipsis("…"), s.Overflow(s.Clip))
							})
						})
				})
			})

			// Right: Crisp toolbar actions
			ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(6)).Children(func() {
				ui.Show(func() bool { return a.splitID.Get() != "" }, func() {
					a.toolbarButton(icoRelay, func() string { return "交接" }, nil, nil, func() {
						a.relaySplitOutput()
					})
				})

				a.toolbarButton(
					icoSplit,
					func() string {
						if a.splitID.Get() != "" {
							return "关闭分屏"
						}
						return "分屏"
					},
					func() bool { return a.splitID.Get() != "" },
					nil,
					func() { a.toggleSplit(ctx) },
				)

				a.toolbarButton(
					icoSearch,
					func() string { return "搜索" },
					func() bool { return a.findOpen.Get() },
					nil,
					func() { a.findOpen.Set(!a.findOpen.Peek()) },
				)

				a.toolbarButton(
					icoTerminal,
					func() string {
						if a.subshellVisible.Get() {
							return "收起终端"
						}
						if a.subshellTerm.Get() != nil {
							return "后台终端"
						}
						return "Shell"
					},
					func() bool { return a.subshellVisible.Get() },
					func() bool { return !a.subshellVisible.Get() && a.subshellTerm.Get() != nil },
					func() { a.toggleSubshell(ctx) },
				)

				ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
					a.toolbarButton(icoRefresh, func() string { return "重启" }, nil, nil, func() {
						if focused := a.focusedSession(); focused != nil {
							a.restartSession(ctx, focused)
						}
					})
				})

				ui.Show(func() bool {
					if act := a.findSession(a.activeID.Get()); act != nil {
						return act.Term.Get() != nil
					}
					return false
				}, func() {
					a.toolbarButton(icoMoon, func() string { return "休眠" }, nil, nil, func() {
						if act := a.activeSession(); act != nil {
							act.Sleep()
							a.notify("会话已休眠，随时点击即可恢复")
						}
					})
				})
			})
		})
}

func (a *qcinApp) draftLauncherView(ctx *ui.Context, recentDirs *ui.Memo[[]string]) {
	harnesses := a.cfg.HarnessNames()
	ui.Column().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Align(s.Center),
		s.Justify(s.Center),
		s.Padding(28),
		s.Gap(16),
	).Children(func() {
		// Elevated composer card (responsive up to 640px)
		ui.Column().
			Style(
				s.Width(s.Fill),
				s.MaxWidth(640),
				s.Padding(26),
				s.Radius(16),
				s.Gap(18),
				s.BorderWidth(1),
				cardShadow,
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(s.Background(p.card), s.BorderColor(p.border))
				}),
			).
			Children(func() {
				// Hero title
				ui.Row().Style(s.Align(s.Center), s.Gap(12)).Children(func() {
					ui.Box().Style(
						s.Width(40),
						s.Height(40),
						s.NoShrink(true),
						s.Radius(11),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.accentSoft),
								s.BorderColor(p.accentBorder),
								s.TextColor(p.accentHover),
							)
						}),
					).Children(func() {
						ui.Icon(icoBolt).Style(s.Width(20), s.Height(20))
					})

					ui.Column().Style(s.Grow(1), s.MinWidth(0), s.Gap(3)).Children(func() {
						ui.Text("新建 Coding Agent 会话").Style(s.FontSize(18), s.FontWeight(s.Bold))
						ui.Text("MyGo 原生 GPU 界面 · libghostty-vt 终端内核 · 共享 ~/.config/qcin").Style(
							s.FontSize(12),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
					})
				})

				// Agent CLI selector pills
				ui.Column().Style(s.Width(s.Fill), s.Gap(7)).Children(func() {
					ui.Text("Agent CLI").Style(
						s.FontSize(11),
						s.FontWeight(s.Bold),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
					ui.Row().Style(s.Width(s.Fill), s.Gap(6), s.Wrap(true)).Children(func() {
						for _, h := range harnesses {
							name := h
							ui.ButtonBase().
								Label("CLI " + name).
								Style(
									s.Height(32),
									s.Padding(0, 14),
									s.Radius(8),
									s.Align(s.Center),
									s.Justify(s.Center),
									s.BorderWidth(1),
									s.Cursor(s.CursorPointer),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										if a.draftHarness.Get() == name {
											return s.Of(
												s.Background(p.accentSoft),
												s.BorderColor(p.accentBorder),
												s.TextColor(p.accentHover),
											)
										}
										return s.Of(
											s.Background(p.input),
											s.BorderColor(p.border),
											s.TextColor(p.textSecondary),
											s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
										)
									}),
								).
								OnClick(func() { a.draftHarness.Set(name) }).
								Children(func() {
									ui.Text(name).Style(s.FontSize(12), s.FontWeight(s.Medium), s.NoWrap(true))
								})
						}
					})
				})

				// Session title + Working directory picker
				ui.Column().Style(s.Width(s.Fill), s.Gap(7)).Children(func() {
					ui.Text("会话名称与工作目录").Style(
						s.FontSize(11),
						s.FontWeight(s.Bold),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
					ui.Row().Style(s.Width(s.Fill), s.Gap(8), s.Align(s.Center)).Children(func() {
						ui.TextInput(a.draftTitle).
							Placeholder("会话标题（留空将自动生成）").
							OnSubmit(func() { a.launchFromDraft(ctx) }).
							Style(
								s.Grow(1),
								s.Height(36),
								s.Padding(8, 12),
								s.Radius(8),
								s.FontSize(13),
								s.BorderWidth(1),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									return s.Of(
										s.Background(p.input),
										s.BorderColor(p.border),
										s.TextColor(p.text),
									)
								}),
							)

						ui.ButtonBase().
							Style(
								s.NoShrink(true),
								s.Height(36),
								s.Padding(0, 12),
								s.Radius(8),
								s.Align(s.Center),
								s.Justify(s.Center),
								s.BorderWidth(1),
								s.Cursor(s.CursorPointer),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									if a.draftDir.Get() != "" {
										return s.Of(
											s.Background(p.cyanSoft),
											s.BorderColor(p.cyan),
											s.TextColor(p.cyan),
										)
									}
									return s.Of(
										s.Background(p.input),
										s.BorderColor(p.border),
										s.TextColor(p.textSecondary),
										s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
									)
								}),
							).
							OnClick(func() {
								go func() {
									paths, err := mygo.Dialog.Open(mygo.OpenDialogOptions{
										Title:     "选择工作目录（留空则在 ~/QcinSpace 创建独立会话目录）",
										Directory: true,
									})
									if err == nil && len(paths) > 0 && ctx != nil {
										p := paths[0]
										ctx.Post(func() { a.draftDir.Set(p) })
									}
								}()
							}).
							Children(func() {
								ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
									ui.Icon(icoFolder).Style(s.Width(14), s.Height(14), s.NoShrink(true))
									ui.Text(func() string {
										if d := a.draftDir.Get(); d != "" {
											return filepath.Base(d)
										}
										return "选择目录"
									}).Style(s.FontSize(12), s.FontWeight(s.Medium), s.NoWrap(true))
								})
							})

						ui.Show(func() bool { return a.draftDir.Get() != "" }, func() {
							a.iconButton(icoClose, "清除目录", false, s.Color{}, func() {
								a.draftDir.Set("")
							})
						})
					})

					// Quick-pick recent external project directories
					ui.Show(func() bool { return len(recentDirs.Get()) > 0 }, func() {
						ui.Row().Style(s.Width(s.Fill), s.Gap(6), s.Wrap(true), s.PaddingTop(2)).Children(func() {
							ui.For(recentDirs, func(d string) string { return d }, func(dir string) {
								d := dir
								ui.ButtonBase().
									Style(
										s.Height(24),
										s.Padding(0, 8),
										s.Radius(6),
										s.Align(s.Center),
										s.BorderWidth(1),
										s.Cursor(s.CursorPointer),
										s.Dynamic(func() s.Attr {
											p := a.pal()
											if a.draftDir.Get() == d {
												return s.Of(s.Background(p.cyanSoft), s.BorderColor(p.cyan), s.TextColor(p.cyan))
											}
											return s.Of(
												s.Background(s.Transparent),
												s.BorderColor(p.border),
												s.TextColor(p.textMuted),
												s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.textSecondary))),
											)
										}),
									).
									OnClick(func() { a.draftDir.Set(d) }).
									Children(func() {
										ui.Row().Style(s.Align(s.Center), s.Gap(4)).Children(func() {
											ui.Icon(icoFolder).Style(s.Width(11), s.Height(11), s.NoShrink(true))
											ui.Text(filepath.Base(d)).Style(s.FontSize(11), s.NoWrap(true))
										})
									})
							})
						})
					})
				})

				// Prompt composer
				ui.Column().Style(s.Width(s.Fill), s.Gap(7)).Children(func() {
					ui.Text("初始任务 Prompt（可选，Cmd/Ctrl+Enter 快速启动）").Style(
						s.FontSize(11),
						s.FontWeight(s.Bold),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
					ui.TextArea(a.draftPrompt).
						Placeholder("描述你想交办的任务，或留空直接进入交互式 Agent 终端…").
						Lines(5, 10).
						OnSubmit(func() { a.launchFromDraft(ctx) }).
						Style(
							s.Width(s.Fill),
							s.Padding(12),
							s.Radius(10),
							s.FontSize(13),
							s.LineHeight(1.5),
							s.BorderWidth(1),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(p.input),
									s.BorderColor(p.border),
									s.TextColor(p.text),
								)
							}),
						)
				})

				// Footer: Workspace path + Launch CTA
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(12), s.PaddingTop(2)).Children(func() {
					ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(6)).Children(func() {
						ui.Icon(icoFolder).Style(
							s.Width(12),
							s.Height(12),
							s.NoShrink(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
						ui.Text(func() string {
							if d := a.draftDir.Get(); d != "" {
								return shortPath(d)
							}
							return shortPath(a.cfg.WorkspaceDir)
						}).Style(
							s.Grow(1),
							s.MinWidth(0),
							s.Overflow(s.Clip),
							s.MaxLines(1),
							s.Ellipsis("…"),
							s.FontSize(11),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
					})

					ui.ButtonBase().
						Style(
							s.NoShrink(true),
							s.Height(38),
							s.Padding(0, 20),
							s.Radius(9),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.Cursor(s.CursorPointer),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(p.accent),
									s.TextColor(p.accentText),
									s.Hover(s.Background(p.accentHover)),
								)
							}),
						).
						OnClick(func() { a.launchFromDraft(ctx) }).
						Children(func() {
							ui.Row().Style(s.Align(s.Center), s.Gap(7)).Children(func() {
								ui.Icon(icoPlay).Style(s.Width(13), s.Height(13), s.NoShrink(true))
								ui.Text("启动 Coding Agent").Style(s.FontSize(13), s.FontWeight(s.Bold), s.NoWrap(true))
							})
						})
				})
			})

		// Subtle keyboard hint footer below card
		ui.Text("Alt+1~9 切会话 · Alt+N 新建 · Alt+B 侧栏 · Alt+\\ 分屏 · Alt+T 终端 · Alt+/ 快捷键 · Ctrl+*/Esc/Tab 全量透传 CLI").
			Style(
				s.FontSize(11),
				s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
			)
	})
}

func (a *qcinApp) terminalStageView(ctx *ui.Context) {
	ui.Show(func() bool { return a.splitID.Get() == "" }, func() {
		a.terminalPane(ctx, a.activeID, false)
	}, func() {
		ui.SplitPercent(a.splitRatio, func() {
			a.terminalPane(ctx, a.activeID, false)
		}, func() {
			a.terminalPane(ctx, a.splitID, true)
		}).
			Limits(ui.SplitLimits{FirstMin: 240, SecondMin: 240}).
			Gap(2).
			Style(s.Width(s.Fill), s.Height(s.Fill))
	})
}

func (a *qcinApp) terminalPane(ctx *ui.Context, idSig *ui.Signal[string], isSecondary bool) {
	ui.Column().
		Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.BorderWidth(1),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if a.splitID.Get() != "" && a.splitFocused.Get() == isSecondary {
					return s.BorderColor(p.accentBorder)
				}
				return s.BorderColor(s.Transparent)
			}),
		).
		OnClick(func() { a.splitFocused.Set(isSecondary) }).
		Children(func() {
			// Compact pane header shown only during Dual-Agent split mode
			ui.Show(func() bool { return a.splitID.Get() != "" }, func() {
				ui.Row().Style(
					s.Width(s.Fill),
					s.Height(32),
					s.NoShrink(true),
					s.Padding(0, 10),
					s.Align(s.Center),
					s.Justify(s.SpaceBetween),
					s.Gap(8),
					s.BorderWidth(0, 0, 1, 0),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						focused := a.splitFocused.Get() == isSecondary
						bg := p.sidebar
						if focused {
							bg = p.header
						}
						return s.Of(s.Background(bg), s.BorderColor(p.border))
					}),
				).Children(func() {
					ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(6)).Children(func() {
						ui.Box().Style(
							s.Width(7),
							s.Height(7),
							s.NoShrink(true),
							s.Radius(4),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								if a.splitFocused.Get() == isSecondary {
									return s.Background(p.accentHover)
								}
								return s.Background(p.textMuted)
							}),
						)
						ui.Text(func() string {
							if sess := a.findSession(idSig.Get()); sess != nil {
								return sess.Title.Get()
							}
							return ""
						}).Style(s.FontSize(12), s.FontWeight(s.Medium), s.MaxLines(1), s.Ellipsis("…"), s.Overflow(s.Clip))

						ui.Box().Style(
							s.NoShrink(true),
							s.Padding(1, 5),
							s.Radius(4),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(s.Background(p.badgeBg), s.TextColor(p.badgeText))
							}),
						).Children(func() {
							ui.Text(func() string {
								if sess := a.findSession(idSig.Get()); sess != nil {
									return shortHarnessLabel(sess.Harness.Get())
								}
								return ""
							}).Style(s.FontSize(10), s.NoWrap(true))
						})
					})

					ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(4)).Children(func() {
						a.rowActionIcon(icoRelay, "交接至此窗格", func(p uiPalette) s.Color { return p.accentHover }, func() {
							a.splitFocused.Set(isSecondary)
							a.relaySplitOutput()
						})
						if isSecondary {
							a.rowActionIcon(icoClose, "关闭分屏", func(p uiPalette) s.Color { return p.danger }, func() {
								a.splitID.Set("")
								a.splitFocused.Set(false)
							})
						}
					})
				})
			})

			ui.DynamicOn(func() string { return idSig.Get() }, func(id string) {
				sess := a.findSession(id)
				if sess == nil {
					return
				}
				ui.DynamicOn(func() *terminal.Terminal { return sess.Term.Get() }, func(t *terminal.Terminal) {
					if t == nil {
						ui.Column().Style(
							s.Width(s.Fill),
							s.Height(s.Fill),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.Gap(14),
						).Children(func() {
							ui.Text(func() string { return "会话「" + sess.Title.Get() + "」处于休眠状态" }).
								Style(
									s.FontSize(14),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
								)
							ui.ButtonBase().
								Style(
									s.Height(36),
									s.Padding(0, 18),
									s.Radius(9),
									s.Align(s.Center),
									s.Justify(s.Center),
									s.Cursor(s.CursorPointer),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(
											s.Background(p.accent),
											s.TextColor(p.accentText),
											s.Hover(s.Background(p.accentHover)),
										)
									}),
								).
								OnClick(func() {
									if err := sess.Start(ctx, a.cfg, a.themeName.Peek(), "", true, func(msg string) {
										if ctx != nil {
											ctx.Post(func() { ctx.Toast(msg) })
										}
									}); err != nil {
										a.notify("唤醒失败: " + err.Error())
									}
								}).
								Children(func() {
									ui.Row().Style(s.Align(s.Center), s.Gap(7)).Children(func() {
										ui.Icon(icoPlay).Style(s.Width(13), s.Height(13), s.NoShrink(true))
										ui.Text("唤醒并继续会话").Style(s.FontSize(13), s.FontWeight(s.Bold))
									})
								})
						})
						return
					}
					terminal.View(t).Style(s.Width(s.Fill), s.Height(s.Fill)).Focus()
				})
			})
		})
}

func (a *qcinApp) subshellDrawerView(ctx *ui.Context) {
	ui.Column().
		Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.BorderWidth(1, 0, 0, 0),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.sidebar), s.BorderColor(p.accentBorder))
			}),
		).
		Children(func() {
			ui.Row().Style(
				s.Width(s.Fill),
				s.Height(36),
				s.NoShrink(true),
				s.Padding(0, 12),
				s.Align(s.Center),
				s.Justify(s.SpaceBetween),
				s.BorderWidth(0, 0, 1, 0),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(s.Background(p.header), s.BorderColor(p.border))
				}),
			).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(7)).Children(func() {
					ui.Icon(icoTerminal).Style(
						s.Width(13),
						s.Height(13),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().cyan) }),
					)
					ui.Text(func() string {
						return "临时终端 · " + shortPath(a.subshellDir.Get())
					}).Style(
						s.FontSize(12),
						s.FontWeight(s.Medium),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
					)
				})

				ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
					a.toolbarButton(icoSend, func() string { return "注入 Agent" }, nil, nil, func() {
						a.injectSubshellToAgent()
					})
					a.toolbarButton(icoChevronDown, func() string { return "后台" }, nil, nil, func() {
						a.toggleSubshell(ctx)
					})
					a.toolbarButton(icoClose, func() string { return "结束" }, nil, nil, func() {
						a.killSubshell()
					})
				})
			})

			ui.DynamicOn(func() *terminal.Terminal { return a.subshellTerm.Get() }, func(t *terminal.Terminal) {
				if t == nil {
					return
				}
				terminal.View(t).Style(s.Width(s.Fill), s.Height(s.Fill)).Focus()
			})
		})
}

func main() {
	cfg := loadQcinConfig()
	app := newQcinApp(cfg)

	mygo.App.WhenReady(func() {
		menu := mygo.NewMenu([]*mygo.MenuItem{
			{Role: mygo.RoleAppMenu},
			{
				Label: "File",
				Submenu: []*mygo.MenuItem{
					{Label: "New Agent Session", Accelerator: "Alt+N", Click: func(*mygo.MenuItem, *mygo.Window) {
						app.activeID.Set("")
					}},
					mygo.Separator(),
					{Role: mygo.RoleClose},
				},
			},
			{Role: mygo.RoleEditMenu},
			{
				Label: "View",
				Submenu: []*mygo.MenuItem{
					{Label: "Toggle Sidebar", Accelerator: "Alt+B", Click: func(*mygo.MenuItem, *mygo.Window) {
						app.sidebarOpen.Set(!app.sidebarOpen.Peek())
					}},
					{Role: mygo.RoleToggleFullScreen},
				},
			},
			{Role: mygo.RoleWindowMenu},
		})
		mygo.App.SetMenu(menu)

		win := mygo.NewWindow(mygo.WindowOptions{
			Title:     "Qcin GUI",
			Width:     1280,
			Height:    820,
			MinWidth:  820,
			MinHeight: 540,
			StateKey:  "qcin-gui-main",
			Content:   ui.View(app.view),
		})
		win.OnClose(func(_ *mygo.CloseEvent) {
			app.closeAllTerminals()
		})
	})

	if err := mygo.App.Run(); err != nil {
		log.Fatal(err)
	}
}
