package main

import (
	"fmt"
	"log"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/egoist/mygo"
	"github.com/egoist/mygo/plugins/glass"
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

	// Help modal
	helpOpen *ui.Signal[bool]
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
		sidebarWidth:    ui.NewSignal[float32](272),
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
		helpOpen:        ui.NewSignal(false),
	}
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
	if c := ui.Current(); c != nil {
		c.Toast(msg)
	}
}

func (a *qcinApp) existingSlugs() map[string]bool {
	out := make(map[string]bool)
	for _, sess := range a.sessions.Peek() {
		out[sess.ID] = true
	}
	return out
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
	// If already mounted, focus it instead of duplicating.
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

// relaySplitOutput copies recent output from the opposite split pane into the focused pane.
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
	// Re-sort slice copy so pinned items bubble to top.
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

// toggleSubshell hides/resumes the persistent background subshell without killing it.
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
	a.notify(">_ 临时终端已启动: " + shortPath(dir))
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
	for _, sess := range a.sessions.Peek() {
		sess.ApplyTheme(next)
	}
	if sub := a.subshellTerm.Peek(); sub != nil {
		if th, err := terminal.GhosttyTheme(next); err == nil {
			sub.SetTheme(th, th)
		}
	}
	a.notify("已切换终端主题: " + next)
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

// ---------- UI Styles ----------

var (
	bgCanvas    = s.Hex("#0E1018")
	bgSurface   = s.Hex("#161A26")
	bgCard      = s.Hex("#1C2133")
	borderSub   = s.RGBA(148, 163, 184, 0.16)
	borderFocus = s.Hex("#7C8CFF")
	accentCyan  = s.Hex("#38BDF8")
	accentViol  = s.Hex("#8B5CF6")
	accentGreen = s.Hex("#34D399")
	accentAmber = s.Hex("#FBBF24")
	accentPink  = s.Hex("#FB7185")
	textMain    = s.Hex("#F1F5F9")
	textMuted   = s.Hex("#94A3B8")

	pillBtn = s.Of(
		s.Padding(5, 10),
		s.Radius(8),
		s.FontSize(12),
		s.FontWeight(s.Medium),
		s.Background(s.RGBA(255, 255, 255, 0.06)),
		s.TextColor(textMain),
		s.BorderWidth(1),
		s.BorderColor(borderSub),
		s.Hover(s.Background(s.RGBA(255, 255, 255, 0.12))),
	)
)

func statusColor(st SessionStatus) s.Color {
	switch st {
	case StatusRunning:
		return accentGreen
	case StatusIdle:
		return accentCyan
	case StatusAttention:
		return accentAmber
	case StatusExited:
		return accentPink
	default:
		return textMuted
	}
}

func shortHarnessLabel(h string) string {
	switch h {
	case "pi":
		return "pi"
	case "claude":
		return "cld"
	case "codex":
		return "cdx"
	case "opencode":
		return "oc"
	default:
		r := []rune(h)
		if len(r) > 4 {
			return string(r[:4])
		}
		return h
	}
}

// ---------- Native GPU View ----------

func (a *qcinApp) view() {
	ctx := ui.Current()

	// Window shortcuts: Qcin strictly uses Alt+* so 100% of Ctrl+*, Esc, Tab go to the CLI.
	ui.Shortcut(ui.Alt, ui.KeyB, func() { a.sidebarOpen.Set(!a.sidebarOpen.Peek()) })
	ui.Shortcut(ui.Alt, ui.KeyN, func() { a.activeID.Set("") })
	ui.Shortcut(ui.Alt, ui.KeyT, func() { a.toggleSubshell(ctx) })
	ui.Shortcut(ui.Alt, ui.KeyBackslash, func() { a.toggleSplit(ctx) })
	ui.Shortcut(ui.Alt, ui.KeyF, func() { a.findOpen.Set(!a.findOpen.Peek()) })
	ui.Shortcut(ui.Alt, ui.KeyPeriod, func() { a.relaySplitOutput() })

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
				if sess.Term.Get() == nil {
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

	ui.Box().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Background(bgCanvas),
		s.TextColor(textMain),
	).Children(func() {
		ui.Split(a.sidebarWidth, func() {
			a.sidebarView(ctx, filtered)
		}, func() {
			a.mainWorkspaceView(ctx)
		}).
			Collapsed(func() bool { return !a.sidebarOpen.Get() }).
			Limits(ui.SplitLimits{FirstMin: 210, FirstMax: 400, SecondMin: 420}).
			Gap(1).
			Style(s.Width(s.Fill), s.Height(s.Fill))

		// External-dir-safe delete confirmation modal
		ui.Dialog(a.deleteOpen, func(panel ui.Element) {
			panel.Style(
				s.Width(420),
				s.Padding(20),
				s.Radius(14),
				s.Background(bgCard),
				s.BorderWidth(1),
				s.BorderColor(borderSub),
				s.Gap(12),
			).Children(func() {
				ui.Text(func() string {
					if t := a.deleteTarget.Get(); t != nil {
						if t.CustomPath != "" {
							return "从侧栏移除外部项目？"
						}
						return "确认删除会话「" + t.Title.Get() + "」？"
					}
					return "确认删除会话？"
				}).Style(s.FontSize(16), s.FontWeight(s.Bold), s.TextColor(textMain))

				ui.Text(func() string {
					if t := a.deleteTarget.Get(); t != nil {
						if t.CustomPath != "" {
							return "外部挂载目录 " + shortPath(t.CustomPath) + " 的任何文件都不会被删除，仅从 Qcin 侧栏移除。"
						}
						return "将停止该会话终端并删除 ~/QcinSpace 内的对应会话目录。"
					}
					return ""
				}).Style(s.FontSize(13), s.TextColor(textMuted))

				ui.Row().Style(s.Justify(s.End), s.Gap(8), s.PaddingTop(6)).Children(func() {
					ui.Button("取消").Style(pillBtn).OnClick(func() {
						a.deleteOpen.Set(false)
						a.deleteTarget.Set(nil)
					})
					ui.PrimaryButton("确认移除").Style(
						s.Padding(6, 14),
						s.Radius(8),
						s.Background(accentPink),
						s.TextColor(bgCanvas),
						s.FontWeight(s.Bold),
					).OnClick(func() {
						target := a.deleteTarget.Peek()
						a.deleteOpen.Set(false)
						a.deleteTarget.Set(nil)
						a.confirmDeleteSession(target)
					})
				})
			})
		})

		// Shortcuts help modal
		ui.Dialog(a.helpOpen, func(panel ui.Element) {
			panel.Style(
				s.Width(480),
				s.Padding(20),
				s.Radius(14),
				s.Background(bgCard),
				s.BorderWidth(1),
				s.BorderColor(borderSub),
				s.Gap(10),
			).Children(func() {
				ui.Text("⚡ Qcin GUI 快捷键（全部 Ctrl+* / Esc / Tab 无损透传给 CLI）").
					Style(s.FontSize(15), s.FontWeight(s.Bold), s.TextColor(accentCyan))
				rows := [][2]string{
					{"Alt+N", "新建 Agent 会话（草稿启动器）"},
					{"Alt+B", "折叠 / 展开 Liquid Glass 侧栏"},
					{"Alt+\\", "开启 / 关闭双 Agent 并排分屏"},
					{"Alt+.", "分屏一键交接对侧 Agent 最新输出"},
					{"Alt+T", "唤出 / 后台保活临时终端抽屉"},
					{"Alt+F", "在当前终端历史中搜索（Ghostty 原生引擎）"},
				}
				for _, r := range rows {
					ui.Row().Style(s.Justify(s.SpaceBetween), s.Padding(4, 0)).Children(func() {
						ui.Text(r[0]).Style(s.FontSize(12), s.FontWeight(s.Bold), s.TextColor(accentViol))
						ui.Text(r[1]).Style(s.FontSize(12), s.TextColor(textMuted))
					})
				}
				ui.Row().Style(s.Justify(s.End), s.PaddingTop(6)).Children(func() {
					ui.PrimaryButton("知道了").OnClick(func() { a.helpOpen.Set(false) })
				})
			})
		})

		ui.ToastViewport(func(v ui.Element) {
			v.Style(s.Bottom(16), s.Right(16))
		})
	})
}

func (a *qcinApp) sidebarView(ctx *ui.Context, filtered *ui.Memo[[]*Session]) {
	ui.Column().
		Material(glass.Glass{}).
		Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.Background(s.RGBA(20, 24, 38, 0.88)),
			s.Padding(12),
			s.Gap(10),
			s.BorderWidth(0, 1, 0, 0),
			s.BorderColor(borderSub),
		).
		Children(func() {
			// Brand & top actions
			ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
					ui.Text("⚡ Qcin").Style(s.FontSize(17), s.FontWeight(s.Bold), s.TextColor(textMain))
					ui.Badge("v" + appVersion).Style(
						s.FontSize(10),
						s.Padding(2, 6),
						s.Radius(6),
						s.Background(s.RGBA(139, 92, 246, 0.25)),
						s.TextColor(accentCyan),
					)
				})
				ui.Button("?").Style(pillBtn).OnClick(func() { a.helpOpen.Set(true) })
			})

			// Quick launch / mount buttons
			ui.Row().Style(s.Gap(6)).Children(func() {
				ui.PrimaryButton("+ 新建会话").Style(
					s.Grow(1),
					s.Padding(7, 10),
					s.Radius(8),
					s.FontSize(12),
					s.FontWeight(s.Bold),
					s.Background(accentViol),
					s.TextColor(textMain),
				).OnClick(func() {
					a.activeID.Set("")
				})
				ui.Button("📂 挂载").Style(pillBtn).OnClick(func() {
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
				})
			})

			// Search box
			ui.TextInput(a.searchQuery).
				Placeholder("搜索会话 / 路径 / CLI…").
				Style(
					s.Width(s.Fill),
					s.Padding(6, 10),
					s.Radius(8),
					s.FontSize(12),
					s.Background(s.RGBA(255, 255, 255, 0.05)),
					s.BorderWidth(1),
					s.BorderColor(borderSub),
				)

			// Filter pills
			ui.Row().Style(s.Gap(4)).Children(func() {
				a.filterPill("全部", filterAll)
				a.filterPill("运行中", filterRunning)
				a.filterPill("已固定", filterPinned)
			})

			// Reactive session list
			ui.ScrollView().Style(s.Grow(1), s.Width(s.Fill)).Children(func() {
				ui.Column().Style(s.Width(s.Fill), s.Gap(4)).Children(func() {
					ui.Show(func() bool { return len(filtered.Get()) == 0 }, func() {
						ui.Text("暂无匹配会话，点击「+ 新建会话」立即开始").
							Style(s.FontSize(12), s.TextColor(textMuted), s.Padding(16, 6))
					})
					ui.For(filtered, func(item *Session) string { return item.ID }, func(item *Session) {
						a.sessionRow(ctx, item)
					})
				})
			})

			// Bottom theme & status bar
			ui.Divider().Style(s.Background(borderSub))
			ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(6)).Children(func() {
				ui.Button(func() string { return "🎨 " + a.themeName.Get() }).
					Style(pillBtn, s.Grow(1)).
					OnClick(func() { a.cycleTheme() })
			})
		})
}

func (a *qcinApp) filterPill(label string, mode filterMode) {
	ui.Button(label).Style(
		s.Grow(1),
		s.Padding(4, 6),
		s.Radius(6),
		s.FontSize(11),
		s.Dynamic(func() s.Attr {
			if a.filter.Get() == mode {
				return s.Of(
					s.Background(s.RGBA(56, 189, 248, 0.22)),
					s.TextColor(accentCyan),
					s.FontWeight(s.Bold),
				)
			}
			return s.Of(
				s.Background(s.RGBA(255, 255, 255, 0.04)),
				s.TextColor(textMuted),
			)
		}),
	).OnClick(func() { a.filter.Set(mode) })
}

func (a *qcinApp) sessionRow(ctx *ui.Context, item *Session) {
	ui.Column().
		Style(
			s.Width(s.Fill),
			s.Padding(8, 10),
			s.Radius(10),
			s.Gap(4),
			s.BorderWidth(1),
			s.Dynamic(func() s.Attr {
				isAct := a.activeID.Get() == item.ID
				isSplit := a.splitID.Get() == item.ID
				switch {
				case isAct:
					return s.Of(
						s.Background(s.RGBA(124, 140, 255, 0.18)),
						s.BorderColor(borderFocus),
					)
				case isSplit:
					return s.Of(
						s.Background(s.RGBA(56, 189, 248, 0.12)),
						s.BorderColor(accentCyan),
					)
				default:
					return s.Of(
						s.Background(s.RGBA(255, 255, 255, 0.03)),
						s.BorderColor(s.Transparent),
						s.Hover(s.Background(s.RGBA(255, 255, 255, 0.07))),
					)
				}
			}),
		).
		OnClick(func() { a.selectSession(ctx, item.ID) }).
		Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(6)).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(6), s.Grow(1)).Children(func() {
					// Live status dot
					ui.Box().Style(
						s.Width(8),
						s.Height(8),
						s.Radius(4),
						s.Dynamic(func() s.Attr {
							return s.Background(statusColor(item.Status.Get()))
						}),
					)
					ui.Text(func() string {
						prefix := ""
						if item.Pinned.Get() {
							prefix = "📌 "
						}
						return prefix + item.Title.Get()
					}).Style(s.FontSize(13), s.FontWeight(s.Medium), s.TextColor(textMain))
				})
				ui.Badge(func() string { return shortHarnessLabel(item.Harness.Get()) }).Style(
					s.FontSize(10),
					s.Padding(1, 5),
					s.Radius(5),
					s.Background(s.RGBA(255, 255, 255, 0.08)),
					s.TextColor(accentCyan),
				)
			})

			ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(6)).Children(func() {
				ui.Text(func() string {
					br := item.GitBranch.Get()
					tag := item.Status.Get().Label()
					if br != "" {
						return tag + " · ⎇ " + br
					}
					if item.CustomPath != "" {
						return tag + " · 外部挂载"
					}
					return tag
				}).Style(s.FontSize(11), s.TextColor(textMuted))

				ui.Row().Style(s.Gap(4)).Children(func() {
					ui.Button("◫").Style(s.Padding(1, 5), s.Radius(5), s.FontSize(11), s.TextColor(textMuted), s.Hover(s.TextColor(accentCyan))).
						OnClick(func() { a.openInSplit(ctx, item.ID) })
					ui.Button("📌").Style(s.Padding(1, 4), s.Radius(5), s.FontSize(10), s.TextColor(textMuted), s.Hover(s.TextColor(accentAmber))).
						OnClick(func() { a.togglePin(item) })
					ui.Button("✕").Style(s.Padding(1, 5), s.Radius(5), s.FontSize(11), s.TextColor(textMuted), s.Hover(s.TextColor(accentPink))).
						OnClick(func() {
							a.deleteTarget.Set(item)
							a.deleteOpen.Set(true)
						})
				})
			})
		})
}

func (a *qcinApp) mainWorkspaceView(ctx *ui.Context) {
	ui.Column().Style(s.Width(s.Fill), s.Height(s.Fill), s.Background(bgCanvas)).Children(func() {
		// Top Liquid Glass Header Bar
		a.headerBarView(ctx)

		// Built-in Ghostty terminal search bar
		ui.FindBar(a.findOpen, a.findQuery, func() int { return a.findTotal.Get() }, a.findCurrent)

		// Main content + collapsible persistent bottom subshell drawer
		ui.SplitVerticalPercent(a.subshellRatio, func() {
			ui.Show(func() bool { return a.activeID.Get() == "" }, func() {
				a.draftLauncherView(ctx)
			}, func() {
				a.terminalStageView(ctx)
			})
		}, func() {
			a.subshellDrawerView(ctx)
		}).
			Second().
			Collapsed(func() bool { return !a.subshellVisible.Get() }).
			Limits(ui.SplitLimits{FirstMin: 180, SecondMin: 140}).
			Gap(1).
			Style(s.Grow(1), s.Width(s.Fill))
	})
}

func (a *qcinApp) headerBarView(ctx *ui.Context) {
	ui.Row().
		Material(glass.Glass{}).
		Style(
			s.Width(s.Fill),
			s.Padding(8, 12),
			s.Align(s.Center),
			s.Justify(s.SpaceBetween),
			s.Gap(8),
			s.Background(s.RGBA(22, 26, 40, 0.90)),
			s.BorderWidth(0, 0, 1, 0),
			s.BorderColor(borderSub),
		).
		Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
				ui.Button("☰").Style(pillBtn).OnClick(func() {
					a.sidebarOpen.Set(!a.sidebarOpen.Peek())
				})
				ui.Text(func() string {
					if act := a.findSession(a.activeID.Get()); act != nil {
						br := act.GitBranch.Get()
						if br != "" {
							return act.Title.Get() + "  ·  ⎇ " + br
						}
						return act.Title.Get()
					}
					return "新建 Coding Agent 会话"
				}).Style(s.FontSize(14), s.FontWeight(s.Bold), s.TextColor(textMain))
			})

			ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
				ui.Show(func() bool { return a.splitID.Get() != "" }, func() {
					ui.Button("⇄ 交接").Style(pillBtn).OnClick(func() { a.relaySplitOutput() })
				})
				ui.Button(func() string {
					if a.splitID.Get() != "" {
						return "◫ 关闭分屏"
					}
					return "◫ 分屏"
				}).Style(pillBtn).OnClick(func() { a.toggleSplit(ctx) })

				ui.Button("🔍 搜索").Style(pillBtn).OnClick(func() {
					a.findOpen.Set(!a.findOpen.Peek())
				})

				ui.Button(func() string {
					if a.subshellVisible.Get() {
						return ">_ 收起终端"
					}
					if a.subshellTerm.Get() != nil {
						return ">_● 后台终端"
					}
					return ">_ Shell"
				}).Style(
					pillBtn,
					s.Dynamic(func() s.Attr {
						if a.subshellVisible.Get() {
							return s.Of(s.Background(accentViol), s.TextColor(textMain))
						}
						if a.subshellTerm.Get() != nil {
							return s.Of(s.BorderColor(accentGreen), s.TextColor(accentGreen))
						}
						return s.Of()
					}),
				).OnClick(func() { a.toggleSubshell(ctx) })

				ui.Show(func() bool {
					if act := a.findSession(a.activeID.Get()); act != nil {
						return act.Term.Get() != nil
					}
					return false
				}, func() {
					ui.Button("🌙 休眠").Style(pillBtn).OnClick(func() {
						if act := a.activeSession(); act != nil {
							act.Sleep()
							a.notify("会话已休眠，随时点击即可恢复")
						}
					})
				})
			})
		})
}

func (a *qcinApp) draftLauncherView(ctx *ui.Context) {
	harnesses := a.cfg.HarnessNames()
	ui.Column().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Align(s.Center),
		s.Justify(s.Center),
		s.Padding(28),
	).Children(func() {
		ui.Column().
			Material(glass.Glass{}).
			Style(
				s.Width(640),
				s.Padding(24),
				s.Radius(18),
				s.Gap(14),
				s.Background(s.RGBA(26, 31, 48, 0.92)),
				s.BorderWidth(1),
				s.BorderColor(borderSub),
			).
			Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
					ui.Column().Style(s.Gap(2)).Children(func() {
						ui.Text("⚡ Qcin Native GPU Workspace").
							Style(s.FontSize(22), s.FontWeight(s.Bold), s.TextColor(textMain))
						ui.Text("MyGo 原生 GPU 界面 · libghostty-vt 终端内核 · 共享 ~/.config/qcin 配置").
							Style(s.FontSize(12), s.TextColor(textMuted))
					})
				})

				// Harness + Directory row
				ui.Row().Style(s.Gap(10), s.Align(s.Center)).Children(func() {
					ui.Select(a.draftHarness, harnesses).Style(s.Width(140))
					ui.TextInput(a.draftTitle).
						Placeholder("会话标题（留空自动生成）").
						Style(s.Grow(1), s.Padding(7, 10), s.Radius(8), s.Background(bgSurface))
					ui.Button(func() string {
						if d := a.draftDir.Get(); d != "" {
							return "📂 " + filepath.Base(d)
						}
						return "📂 选择目录"
					}).Style(pillBtn).OnClick(func() {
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
					})
				})

				// Multiline IME-friendly prompt composer
				ui.TextArea(a.draftPrompt).
					Placeholder("输入首个任务 Prompt（可选，留空将直接进入交互式 Agent 终端）…").
					Lines(4, 10).
					Style(
						s.Width(s.Fill),
						s.Padding(12),
						s.Radius(12),
						s.FontSize(14),
						s.Background(bgSurface),
						s.BorderWidth(1),
						s.BorderColor(borderSub),
					)

				ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
					ui.Text(func() string {
						if d := a.draftDir.Get(); d != "" {
							return "工作目录: " + shortPath(d)
						}
						return "默认目录: " + shortPath(a.cfg.WorkspaceDir)
					}).Style(s.FontSize(11), s.TextColor(textMuted))

					ui.PrimaryButton("🚀 启动 Coding Agent").Style(
						s.Padding(9, 18),
						s.Radius(10),
						s.FontSize(13),
						s.FontWeight(s.Bold),
						s.Background(accentViol),
						s.TextColor(textMain),
					).OnClick(func() {
						a.launchFromDraft(ctx)
					})
				})
			})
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
				if a.splitID.Get() != "" && a.splitFocused.Get() == isSecondary {
					return s.BorderColor(borderFocus)
				}
				return s.BorderColor(s.Transparent)
			}),
		).
		OnClick(func() { a.splitFocused.Set(isSecondary) }).
		Children(func() {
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
							s.Gap(12),
						).Children(func() {
							ui.Text(func() string { return "会话「" + sess.Title.Get() + "」处于休眠状态" }).
								Style(s.FontSize(15), s.TextColor(textMuted))
							ui.PrimaryButton("▶ 唤醒并继续会话").OnClick(func() {
								if err := sess.Start(ctx, a.cfg, a.themeName.Peek(), "", true, func(msg string) {
									if ctx != nil {
										ctx.Post(func() { ctx.Toast(msg) })
									}
								}); err != nil {
									a.notify("唤醒失败: " + err.Error())
								}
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
		Material(glass.Glass{}).
		Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.Background(s.RGBA(18, 22, 34, 0.94)),
			s.BorderWidth(1, 0, 0, 0),
			s.BorderColor(accentCyan),
		).
		Children(func() {
			ui.Row().Style(
				s.Width(s.Fill),
				s.Padding(5, 10),
				s.Align(s.Center),
				s.Justify(s.SpaceBetween),
				s.Background(s.RGBA(255, 255, 255, 0.04)),
			).Children(func() {
				ui.Text(func() string {
					return ">_ 临时终端 · " + shortPath(a.subshellDir.Get())
				}).Style(s.FontSize(12), s.FontWeight(s.Bold), s.TextColor(accentCyan))

				ui.Row().Style(s.Gap(6)).Children(func() {
					ui.Button("⚡ 注入 Agent").Style(pillBtn).OnClick(func() { a.injectSubshellToAgent() })
					ui.Button("▾ 后台").Style(pillBtn).OnClick(func() { a.toggleSubshell(ctx) })
					ui.Button("✕ 结束").Style(pillBtn).OnClick(func() { a.killSubshell() })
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
			MinWidth:  780,
			MinHeight: 520,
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
