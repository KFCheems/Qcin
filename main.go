package main

import (
	"fmt"
	"log"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/egoist/mygo"
	"github.com/egoist/mygo/plugins/terminal"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

const appVersion = "0.1.0"

type filterMode uint8

const (
	filterAll filterMode = iota
	filterRunning
	filterPinned
)

type qcinApp struct {
	cfg       QcinConfig
	prefsPath string

	sessions      *ui.Signal[[]*Session]
	activeID      *ui.Signal[string]
	splitID       *ui.Signal[string]
	splitFocused  *ui.Signal[bool]
	sidebarOpen   *ui.Signal[bool]
	sidebarWidth  *ui.Signal[float32]
	splitRatio    *ui.Signal[float32]
	subshellRatio *ui.Signal[float32]

	searchQuery  *ui.Signal[string]
	filter       *ui.Signal[filterMode]
	themeName    *ui.Signal[string]
	themeTabDark *ui.Signal[bool]
	fontSize     *ui.Signal[float32]
	density      *ui.Signal[float64]

	projectIcons *projectIconStore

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

	// Dialog / modal state
	deleteTarget *ui.Signal[*Session]
	deleteOpen   *ui.Signal[bool]
	renameTarget *ui.Signal[*Session]
	renameDraft  *ui.Signal[string]
	renameOpen   *ui.Signal[bool]
	helpOpen     *ui.Signal[bool]

	// Command palette / theme popover / drag-and-drop state
	cmdOpen          *ui.Signal[bool]
	cmdQuery         *ui.Signal[string]
	cmdIndex         *ui.Signal[int]
	themePopoverOpen *ui.Signal[bool]
	promptMenuOpen   *ui.Signal[bool]
	settingsOpen     *ui.Signal[bool]
	collapsedProject *ui.Signal[[]string]
	fileDragHover    *ui.Signal[bool]

	uiCtx       *ui.Context
	win         *mygo.Window
	maximized   *ui.Signal[bool]
	hydrateOnce sync.Once

	syncingSearch bool
	lastFindIdx   int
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
		theme = defaultThemeName
	}

	return &qcinApp{
		cfg:              cfg,
		sessions:         ui.NewSignalFunc(list, func(a, b []*Session) bool { return slices.Equal(a, b) }),
		activeID:         ui.NewSignal(""),
		splitID:          ui.NewSignal(""),
		splitFocused:     ui.NewSignal(false),
		sidebarOpen:      ui.NewSignal(true),
		sidebarWidth:     ui.NewSignal[float32](280),
		splitRatio:       ui.NewSignal[float32](50),
		subshellRatio:    ui.NewSignal[float32](32),
		searchQuery:      ui.NewSignal(""),
		filter:           ui.NewSignal(filterAll),
		themeName:        ui.NewSignal(theme),
		themeTabDark:     ui.NewSignal(paletteForTheme(theme).dark),
		fontSize:         ui.NewSignal(defaultTermFontSize),
		density:          ui.NewSignal(defaultDensity),
		projectIcons:     newProjectIconStore(),
		draftTitle:       ui.NewSignal(""),
		draftPrompt:      ui.NewSignal(""),
		draftHarness:     ui.NewSignal(defaultHarness),
		draftDir:         ui.NewSignal(""),
		findOpen:         ui.NewSignal(false),
		findQuery:        ui.NewSignal(""),
		findCurrent:      ui.NewSignal(0),
		findTotal:        ui.NewSignal(0),
		subshellTerm:     ui.NewSignal[*terminal.Terminal](nil),
		subshellVisible:  ui.NewSignal(false),
		subshellDir:      ui.NewSignal(""),
		deleteTarget:     ui.NewSignal[*Session](nil),
		deleteOpen:       ui.NewSignal(false),
		renameTarget:     ui.NewSignal[*Session](nil),
		renameDraft:      ui.NewSignal(""),
		renameOpen:       ui.NewSignal(false),
		helpOpen:         ui.NewSignal(false),
		cmdOpen:          ui.NewSignal(false),
		cmdQuery:         ui.NewSignal(""),
		cmdIndex:         ui.NewSignal(0),
		themePopoverOpen: ui.NewSignal(false),
		promptMenuOpen:   ui.NewSignal(false),
		settingsOpen:     ui.NewSignal(false),
		collapsedProject: ui.NewSignalFunc([]string{}, slices.Equal),
		fileDragHover:    ui.NewSignal(false),
		maximized:        ui.NewSignal(false),
	}
}

func (a *qcinApp) pal() uiPalette {
	return paletteForTheme(a.themeName.Get())
}

func (a *qcinApp) persistPrefs() {
	if a.prefsPath == "" {
		return
	}
	_ = saveGUIPrefs(a.prefsPath, GUIPrefs{
		Theme:        a.themeName.Peek(),
		FontSize:     a.fontSize.Peek(),
		SidebarWidth: a.sidebarWidth.Peek(),
		Density:      float32(a.density.Peek()),
	})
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

func (a *qcinApp) minimizeWindow() {
	if a.win != nil {
		a.win.Minimize()
	}
}

func (a *qcinApp) toggleMaximizeWindow() {
	if a.win == nil {
		return
	}
	if a.win.IsMaximized() {
		a.win.Unmaximize()
		a.maximized.Set(false)
	} else {
		a.win.Maximize()
		a.maximized.Set(true)
	}
}

func (a *qcinApp) closeWindow() {
	if a.win != nil {
		a.win.Close()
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
	return orderSessionsForDisplay(out, func(sess *Session) string { return sess.GitRoot.Peek() })
}

func (a *qcinApp) toggleProjectGroup(root string) {
	if root == "" {
		return
	}
	cur := a.collapsedProject.Peek()
	next := make([]string, 0, len(cur)+1)
	for _, r := range cur {
		if r != root {
			next = append(next, r)
		}
	}
	if !slices.Contains(cur, root) {
		next = append(next, root)
	}
	a.collapsedProject.Set(next)
}

func (a *qcinApp) expandProjectGroup(root string) {
	if root == "" {
		return
	}
	cur := a.collapsedProject.Peek()
	if !slices.Contains(cur, root) {
		return
	}
	next := make([]string, 0, len(cur))
	for _, r := range cur {
		if r != root {
			next = append(next, r)
		}
	}
	a.collapsedProject.Set(next)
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

func (a *qcinApp) sessionHooks(ctx *ui.Context, initialPrompt string, resume bool) SessionStartHooks {
	return SessionStartHooks{
		Cfg:           a.cfg,
		ThemeName:     a.themeName.Peek(),
		FontSize:      a.fontSize.Peek(),
		InitialPrompt: initialPrompt,
		Resume:        resume,
		OnNotify: func(msg string) {
			if ctx != nil {
				ctx.Post(func() { ctx.Toast(msg) })
			}
		},
		OnAttention: func(sess *Session, reason string) {
			if ctx == nil {
				return
			}
			ctx.Post(func() {
				if a.focusedSession() != sess {
					sess.Unread.Set(true)
					ctx.AddToast(ui.Toast{
						Title:   reason,
						Type:    "info",
						Timeout: 6 * time.Second,
						Action:  "切换查看",
						OnAction: func() {
							a.selectSession(ctx, sess.ID)
						},
					})
				} else {
					ctx.Toast(reason)
				}
			})
		},
		OnSearch: func(sess *Session, st terminal.SearchStatus) {
			if sess.ID != a.activeID.Peek() && !(a.splitFocused.Peek() && sess.ID == a.splitID.Peek()) {
				return
			}
			if a.findTotal.Peek() != st.Total {
				a.findTotal.Set(st.Total)
			}
			if st.Total > 0 {
				nextCur := st.Selected - 1
				if nextCur < 0 {
					nextCur = 0
				}
				if nextCur >= st.Total {
					nextCur = st.Total - 1
				}
				if a.findCurrent.Peek() != nextCur {
					a.syncingSearch = true
					a.findCurrent.Set(nextCur)
					a.syncingSearch = false
				}
			}
		},
		OnZoom: func(z terminal.Zoom) bool {
			c := ctx
			if c == nil {
				return false
			}
			c.Post(func() {
				if z.Reset {
					a.setFontSize(defaultTermFontSize)
				} else if z.Steps != 0 {
					a.adjustFontSize(float32(z.Steps))
				}
			})
			return true
		},
		OnKey: a.handleAppShortcut,
		BuildContextMenu: func(sess *Session, m *ui.Menu) {
			a.buildSessionMenu(ctx, sess, m)
		},
	}
}

func (a *qcinApp) startSession(ctx *ui.Context, sess *Session, initialPrompt string, resume bool) error {
	return sess.Start(ctx, a.sessionHooks(ctx, initialPrompt, resume))
}

func (a *qcinApp) restartSession(ctx *ui.Context, sess *Session) {
	if sess == nil {
		return
	}
	sess.Sleep()
	if err := a.startSession(ctx, sess, "", true); err != nil {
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
	a.expandProjectGroup(sess.GitRoot.Peek())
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

	if err := a.startSession(ctx, sess, prompt, false); err != nil {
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

func (a *qcinApp) handleFileDrop(ctx *ui.Context, files []string) {
	a.fileDragHover.Set(false)
	if len(files) == 0 {
		return
	}
	target := files[0]
	info, err := os.Stat(target)
	if err == nil && !info.IsDir() {
		target = filepath.Dir(target)
	}
	a.mountExternalFolder(ctx, target)
}

func (a *qcinApp) selectSession(ctx *ui.Context, id string) {
	sess := a.findSession(id)
	if sess == nil {
		return
	}
	a.expandProjectGroup(sess.GitRoot.Peek())
	a.activeID.Set(id)
	a.splitFocused.Set(false)
	sess.Unread.Set(false)
	if sess.Term.Peek() == nil {
		if err := a.startSession(ctx, sess, "", true); err != nil {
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
	a.expandProjectGroup(sess.GitRoot.Peek())
	a.splitID.Set(id)
	a.splitFocused.Set(true)
	if sess.Term.Peek() == nil {
		if err := a.startSession(ctx, sess, "", true); err != nil {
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

func (a *qcinApp) swapSplitPanes() {
	tid := a.splitID.Peek()
	if tid == "" {
		a.notify("请先开启双 Agent 分屏")
		return
	}
	aid := a.activeID.Peek()
	a.activeID.Set(tid)
	a.splitID.Set(aid)
	a.notify("已交换左右分屏窗格")
}

func (a *qcinApp) focusSplitPane(secondary bool) {
	if a.splitID.Peek() == "" {
		return
	}
	a.splitFocused.Set(secondary)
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
		th = terminal.LightTheme()
		if themeIsDark(a.themeName.Peek()) {
			th = terminal.DarkTheme()
		}
	}
	t, err := terminal.New(terminal.Options{
		Dir:              dir,
		Env:              terminalEnvForTheme(a.themeName.Peek()),
		Theme:            th,
		DarkTheme:        th,
		Transparent:      true,
		ShellIntegration: true,
		Font:             terminal.Font{Size: a.fontSize.Peek()},
		Padding:          terminal.Padding{X: 12, Y: 8},
		OnKey:            a.handleAppShortcut,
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

func (a *qcinApp) syncWindowIcon(themeName string) {
	dark := paletteForTheme(themeName).dark
	if a.win != nil {
		if err := a.win.SetIcon(qcinIconPNG(dark)); err != nil {
			log.Printf("设置窗口图标失败: %v", err)
		}
	}
	if runtime.GOOS == "darwin" {
		if err := mygo.App.Dock.SetIcon(qcinDockIconPNG(dark)); err != nil {
			log.Printf("设置 Dock 图标失败: %v", err)
		}
	}
}

func (a *qcinApp) applyTheme(next string) {
	if !slices.Contains(ghosttyThemePresets, next) {
		next = ghosttyThemePresets[0]
	}
	a.themeName.Set(next)
	a.themeTabDark.Set(paletteForTheme(next).dark)
	a.syncWindowIcon(next)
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
	a.persistPrefs()
	a.notify("已切换主题: " + next)
}

func (a *qcinApp) cycleTheme() {
	cur := a.themeName.Peek()
	idx := slices.Index(ghosttyThemePresets, cur)
	next := ghosttyThemePresets[(idx+1)%len(ghosttyThemePresets)]
	a.applyTheme(next)
}

func (a *qcinApp) resetPreferences() {
	theme := defaultThemeName
	a.themeName.Set(theme)
	a.themeTabDark.Set(paletteForTheme(theme).dark)
	a.syncWindowIcon(theme)
	if a.uiCtx != nil {
		a.uiCtx.SetTheme(mygoThemeFor(theme))
	}
	for _, sess := range a.sessions.Peek() {
		sess.ApplyTheme(theme)
		sess.ApplyFontSize(defaultTermFontSize)
	}
	if sub := a.subshellTerm.Peek(); sub != nil {
		if th, err := terminal.GhosttyTheme(theme); err == nil {
			sub.SetTheme(th, th)
		}
		sub.SetFont(terminal.Font{Size: defaultTermFontSize})
	}
	a.fontSize.Set(defaultTermFontSize)
	a.sidebarWidth.Set(280)
	a.density.Set(defaultDensity)
	a.persistPrefs()
	a.notify("已恢复默认设置")
}

func (a *qcinApp) setFontSize(sz float32) {
	sz = clampFontSize(sz)
	a.fontSize.Set(sz)
	for _, sess := range a.sessions.Peek() {
		sess.ApplyFontSize(sz)
	}
	if sub := a.subshellTerm.Peek(); sub != nil {
		sub.SetFont(terminal.Font{Size: sz})
	}
	a.persistPrefs()
	a.notify(fmt.Sprintf("终端字体大小: %.1fpx", sz))
}

func (a *qcinApp) adjustFontSize(delta float32) {
	a.setFontSize(a.fontSize.Peek() + delta)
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

// ---------- Reusable Zero-Chrome UI Primitives ----------

func (a *qcinApp) iconButton(svg *ui.SVG, label, tooltip string, active bool, hoverColor s.Color, onClick func()) {
	btn := ui.ButtonBase().
		Label(label).
		Style(
			s.Width(a.scaledF(30)),
			s.Height(a.scaledF(30)),
			s.NoShrink(true),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Radius(999),
			s.Cursor(s.CursorPointer),
			ui.Animate(trFast),
			s.Pressed(s.Scale(0.94)),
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
					s.Hover(s.Of(s.Background(p.card), s.TextColor(hc), s.BorderWidth(1), s.BorderColor(p.border), pillShadowFor(p))),
					s.Pressed(s.Background(p.pressed)),
				)
			}),
		).
		OnClick(onClick)
	if tooltip != "" {
		btn.Tooltip(tooltip)
	}
	btn.Children(func() {
		ui.Icon(svg).Style(s.Width(15), s.Height(15), s.NoShrink(true))
	})
}

func (a *qcinApp) toolbarIconButton(svg *ui.SVG, label, tooltip string, iconTint func(uiPalette) s.Color, active func() bool, highlight func() bool, onClick func()) {
	btn := ui.ButtonBase().
		Label(label).
		Style(
			s.Width(30),
			s.Height(30),
			s.NoShrink(true),
			s.Radius(999),
			s.Cursor(s.CursorPointer),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.BorderWidth(1),
			ui.Animate(trFast),
			s.Hover(s.Y(-0.5)),
			s.Pressed(s.Scale(0.94), s.Y(0)),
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
						s.BorderColor(p.green.Alpha(0.50)),
						s.TextColor(p.green),
						s.Hover(s.Background(p.greenSoft)),
					)
				}
				ic := p.textSecondary
				if iconTint != nil {
					ic = iconTint(p)
				}
				return s.Of(
					s.Background(p.card),
					s.BorderColor(p.border),
					s.TextColor(ic),
					pillShadowFor(p),
					s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.borderStrong))),
					s.Pressed(s.Background(p.pressed)),
				)
			}),
		).
		OnClick(onClick)
	if tooltip != "" {
		btn.Tooltip(tooltip)
	}
	btn.Children(func() {
		if svg != nil {
			ui.Icon(svg).Style(s.Width(14), s.Height(14), s.NoShrink(true))
		}
		if highlight != nil {
			ui.Show(highlight, func() {
				ui.Box().IgnoreInput(true).Style(
					s.Position(s.Absolute),
					s.Top(3),
					s.Right(3),
					s.Width(6),
					s.Height(6),
					s.Radius(999),
					s.Dynamic(func() s.Attr { return s.Background(a.pal().green) }),
				)
			})
		}
	})
}

func (a *qcinApp) rowActionIcon(svg *ui.SVG, label string, hoverColor func(uiPalette) s.Color, onClick func()) {
	ui.ButtonBase().
		Label(label).
		Style(
			s.Width(a.scaledF(24)),
			s.Height(a.scaledF(24)),
			s.NoShrink(true),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Radius(999),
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
					s.Hover(s.Of(s.Background(p.card), s.TextColor(hc), s.BorderWidth(1), s.BorderColor(p.border))),
					s.Pressed(s.Background(p.pressed)),
				)
			}),
		).
		OnClick(onClick).
		Children(func() {
			ui.Icon(svg).Style(s.Width(12), s.Height(12), s.NoShrink(true))
		})
}

func (a *qcinApp) windowControlButton(svg *ui.SVG, label, tooltip string, isMaxToggle bool, onClick func()) {
	btn := ui.ButtonBase().
		Label(label).
		Style(
			s.Width(28),
			s.Height(28),
			s.NoShrink(true),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Radius(999),
			s.Cursor(s.CursorPointer),
			ui.Animate(trFast),
			s.Pressed(s.Scale(0.92)),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if label == "关闭窗口" {
					return s.Of(
						s.Background(s.Transparent),
						s.TextColor(p.textMuted),
						s.BorderWidth(1),
						s.BorderColor(s.Transparent),
						s.Hover(s.Of(s.Background(p.dangerSoft), s.TextColor(p.danger), s.BorderColor(p.danger.Alpha(0.35)))),
					)
				}
				return s.Of(
					s.Background(s.Transparent),
					s.TextColor(p.textMuted),
					s.BorderWidth(1),
					s.BorderColor(s.Transparent),
					s.Hover(s.Of(s.Background(p.card), s.TextColor(p.text), s.BorderColor(p.border))),
				)
			}),
		).
		OnClick(onClick)
	if isMaxToggle {
		btn.MaximizeButton()
	}
	if tooltip != "" {
		btn.Tooltip(tooltip)
	}
	btn.Children(func() {
		if isMaxToggle {
			ui.Icon(func() *ui.SVG {
				if a.maximized.Get() {
					return icoRestore
				}
				return icoMaximize
			}).Style(s.Width(13), s.Height(13), s.NoShrink(true))
			return
		}
		ui.Icon(svg).Style(s.Width(13), s.Height(13), s.NoShrink(true))
	})
}

// ---------- App shortcuts ----------

var appNumberKeys = []ui.Key{ui.Key1, ui.Key2, ui.Key3, ui.Key4, ui.Key5, ui.Key6, ui.Key7, ui.Key8, ui.Key9}

var appShortcutKeys = []ui.Key{
	ui.KeyB, ui.KeyN, ui.KeyT, ui.KeyBackslash, ui.KeyF,
	ui.KeyPeriod, ui.KeyJ, ui.KeySlash, ui.KeyComma,
	ui.KeyUp, ui.KeyDown, ui.KeyR, ui.KeyK, ui.KeyP,
	ui.KeyBracketLeft, ui.KeyBracketRight,
	ui.KeyEqual, ui.KeyMinus, ui.Key0,
	ui.Key1, ui.Key2, ui.Key3, ui.Key4, ui.Key5, ui.Key6, ui.Key7, ui.Key8, ui.Key9,
}

// appShortcutModsMatch accepts only the exact reserved app modifiers, keeping
// Ctrl+*, Esc, Tab and unknown modifier combos free for the CLI.
func appShortcutModsMatch(mods ui.Modifiers) bool {
	if mods == ui.Alt {
		return true
	}
	return runtime.GOOS == "darwin" && mods == ui.Super
}

// handleAppShortcut is shared by terminal Options.OnKey and window shortcuts so
// the exact same reserved keys work whether a terminal or the launcher has focus.
func (a *qcinApp) handleAppShortcut(mods ui.Modifiers, key ui.Key) bool {
	if mods == 0 && key == ui.KeyEscape {
		if a.promptMenuOpen.Peek() {
			a.promptMenuOpen.Set(false)
			return true
		}
		return false
	}
	if !appShortcutModsMatch(mods) {
		return false
	}
	return a.dispatchAppShortcut(key)
}

func (a *qcinApp) dispatchAppShortcut(key ui.Key) bool {
	ctx := a.uiCtx
	switch key {
	case ui.KeyB:
		a.sidebarOpen.Set(!a.sidebarOpen.Peek())
	case ui.KeyN:
		a.activeID.Set("")
	case ui.KeyT:
		a.toggleSubshell(ctx)
	case ui.KeyBackslash:
		a.toggleSplit(ctx)
	case ui.KeyF:
		a.findOpen.Set(!a.findOpen.Peek())
	case ui.KeyPeriod:
		a.relaySplitOutput()
	case ui.KeyJ:
		a.togglePromptMenu()
	case ui.KeySlash:
		a.helpOpen.Set(!a.helpOpen.Peek())
	case ui.KeyComma:
		a.toggleSettings()
	case ui.KeyUp:
		a.stepSession(ctx, -1)
	case ui.KeyDown:
		a.stepSession(ctx, 1)
	case ui.KeyR:
		if focused := a.focusedSession(); focused != nil {
			a.restartSession(ctx, focused)
		}
	case ui.KeyK, ui.KeyP:
		a.openCommandPalette()
	case ui.KeyBracketLeft:
		a.focusSplitPane(false)
	case ui.KeyBracketRight:
		a.focusSplitPane(true)
	case ui.KeyEqual:
		a.adjustFontSize(1)
	case ui.KeyMinus:
		a.adjustFontSize(-1)
	case ui.Key0:
		a.setFontSize(defaultTermFontSize)
	case ui.Key1, ui.Key2, ui.Key3, ui.Key4, ui.Key5, ui.Key6, ui.Key7, ui.Key8, ui.Key9:
		if idx := slices.Index(appNumberKeys, key); idx >= 0 {
			a.selectByIndex(ctx, idx)
		}
	default:
		return false
	}
	return true
}

type promptScope struct {
	activeID     string
	splitID      string
	splitFocused bool
	focusedID    string
	focusedTerm  *terminal.Terminal
}

func (a *qcinApp) promptMenuScope() promptScope {
	activeID := a.activeID.Get()
	splitID := a.splitID.Get()
	splitFocused := a.splitFocused.Get()
	focusedID := activeID
	if splitID != "" && splitFocused {
		focusedID = splitID
	}
	var focusedTerm *terminal.Terminal
	if focusedID != "" {
		for _, sess := range a.sessions.Get() {
			if sess.ID == focusedID {
				focusedTerm = sess.Term.Get()
				break
			}
		}
	}
	return promptScope{
		activeID:     activeID,
		splitID:      splitID,
		splitFocused: splitFocused,
		focusedID:    focusedID,
		focusedTerm:  focusedTerm,
	}
}

func (a *qcinApp) watchPromptMenuScope() {
	ui.Watch(a.promptMenuScope, func(cur, prev promptScope) {
		if cur != prev {
			a.promptMenuOpen.Set(false)
		}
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
	for _, key := range appShortcutKeys {
		k := key
		bindAppShortcut(k, func() { a.dispatchAppShortcut(k) })
	}

	// Close prompt-template state whenever the active/focused session scope changes.
	a.watchPromptMenuScope()

	// Reactive FindBar wiring -> active Ghostty terminal search
	type findScope struct {
		open    bool
		q       string
		term    *terminal.Terminal
		focused bool
	}
	ui.Watch(func() findScope {
		var t *terminal.Terminal
		if sess := a.findSession(a.activeID.Get()); sess != nil {
			t = sess.Term.Get()
		}
		if a.splitFocused.Get() {
			if sp := a.findSession(a.splitID.Get()); sp != nil && sp.Term.Get() != nil {
				t = sp.Term.Get()
			}
		}
		return findScope{open: a.findOpen.Get(), q: a.findQuery.Get(), term: t, focused: a.splitFocused.Get()}
	}, func(scope, _ findScope) {
		if scope.term == nil {
			a.findTotal.Set(0)
			return
		}
		if !scope.open || strings.TrimSpace(scope.q) == "" {
			scope.term.EndSearch()
			a.findTotal.Set(0)
			a.lastFindIdx = 0
			return
		}
		scope.term.Search(scope.q)
		st := scope.term.SearchStatus()
		a.findTotal.Set(st.Total)
		a.lastFindIdx = 0
	})

	// User-driven Next/Previous navigation in FindBar
	ui.Watch(func() int { return a.findCurrent.Get() }, func(cur, prev int) {
		if a.syncingSearch || prev == cur {
			return
		}
		if !a.findOpen.Peek() || strings.TrimSpace(a.findQuery.Peek()) == "" {
			return
		}
		var t *terminal.Terminal
		if sess := a.findSession(a.activeID.Peek()); sess != nil {
			t = sess.Term.Peek()
		}
		if a.splitFocused.Peek() {
			if sp := a.findSession(a.splitID.Peek()); sp != nil && sp.Term.Peek() != nil {
				t = sp.Term.Peek()
			}
		}
		if t == nil {
			return
		}
		total := a.findTotal.Peek()
		if total > 1 && (a.lastFindIdx-1+total)%total == cur {
			t.SearchPrevious()
		} else {
			t.SearchNext()
		}
		a.lastFindIdx = cur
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
		return orderSessionsForDisplay(out, func(sess *Session) string { return sess.GitRoot.Get() })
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
		ui.Box().
			Style(
				s.Width(s.Fill),
				s.Height(s.Fill),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					if a.maximized.Get() {
						return s.Of(s.Background(p.frameBg), s.TextColor(p.text), s.Radius(0))
					}
					return s.Of(
						s.Background(p.frameBg),
						s.TextColor(p.text),
						s.Radius(20),
						s.Overflow(s.Clip),
						s.BorderWidth(1),
						s.BorderColor(p.borderStrong.Alpha(0.75)),
					)
				}),
			).
			OnFileDragHover(func(over bool) {
				a.fileDragHover.Set(over)
			}).
			OnFileDrop(func(files []string) {
				a.handleFileDrop(ctx, files)
			}).
			Children(func() {
				ui.Split(a.sidebarWidth, func() {
					a.sidebarView(ctx, filtered)
				}, func() {
					a.mainWorkspaceView(ctx, recentDirs)
				}).
					Collapsed(func() bool { return !a.sidebarOpen.Get() }).
					Limits(ui.SplitLimits{FirstMin: 236, FirstMax: 392, SecondMin: 440}).
					Handle(10).
					Gap(0).
					Style(s.Width(s.Fill), s.Height(s.Fill))

				// Overlays & Modals
				a.commandPaletteView(ctx)
				a.renameDialogView()
				a.deleteDialogView()
				a.helpDialogView()
				a.settingsDialogView()
				a.fileDropOverlayView()
				a.toastViewportView()
			})
	})
}

func main() {
	cfg := loadQcinConfig()
	app := newQcinApp(cfg)
	app.prefsPath = defaultGUIPrefsPath()
	if prefs := loadGUIPrefs(app.prefsPath); prefs.Theme != "" || prefs.FontSize > 0 || prefs.SidebarWidth > 0 || prefs.Density > 0 {
		if prefs.Theme != "" && slices.Contains(ghosttyThemePresets, prefs.Theme) {
			app.themeName.Set(prefs.Theme)
		} else {
			app.themeName.Set(defaultThemeName)
		}
		app.themeTabDark.Set(paletteForTheme(app.themeName.Peek()).dark)
		if prefs.FontSize > 0 {
			app.fontSize.Set(clampFontSize(prefs.FontSize))
		}
		if prefs.SidebarWidth >= 236 && prefs.SidebarWidth <= 392 {
			app.sidebarWidth.Set(prefs.SidebarWidth)
		}
		if prefs.Density > 0 {
			app.density.Set(float64(clampDensity(prefs.Density)))
		}
	}

	mygo.App.WhenReady(func() {
		var themesMenu []*mygo.MenuItem
		for _, name := range ghosttyThemePresets {
			th := name
			themesMenu = append(themesMenu, &mygo.MenuItem{
				Label: th,
				Click: func(*mygo.MenuItem, *mygo.Window) {
					app.applyTheme(th)
				},
			})
		}
		themesMenu = append(themesMenu, mygo.Separator(), &mygo.MenuItem{
			Label: "Next Theme",
			Click: func(*mygo.MenuItem, *mygo.Window) {
				app.cycleTheme()
			},
		})

		menu := mygo.NewMenu([]*mygo.MenuItem{
			{Role: mygo.RoleAppMenu},
			{
				Label: "File",
				Submenu: []*mygo.MenuItem{
					{Label: "New Agent Session", Accelerator: appMenuAccelerator("Alt+N"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.activeID.Set("")
					}},
					{Label: "Command Palette", Accelerator: appMenuAccelerator("Alt+K"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.openCommandPalette()
					}},
					mygo.Separator(),
					{Role: mygo.RoleClose},
				},
			},
			{Role: mygo.RoleEditMenu},
			{
				Label: "View",
				Submenu: []*mygo.MenuItem{
					{Label: "Toggle Sidebar", Accelerator: appMenuAccelerator("Alt+B"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.sidebarOpen.Set(!app.sidebarOpen.Peek())
					}},
					{Label: "Toggle Split View", Accelerator: appMenuAccelerator("Alt+\\"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.toggleSplit(app.uiCtx)
					}},
					{Label: "Swap Split Panes", Click: func(*mygo.MenuItem, *mygo.Window) {
						app.swapSplitPanes()
					}},
					{Label: "Toggle Subshell", Accelerator: appMenuAccelerator("Alt+T"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.toggleSubshell(app.uiCtx)
					}},
					{Label: "Prompt Templates", Accelerator: appMenuAccelerator("Alt+J"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.dispatchAppShortcut(ui.KeyJ)
					}},
					mygo.Separator(),
					{Label: "Zoom In", Accelerator: appMenuAccelerator("Alt+="), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.adjustFontSize(1)
					}},
					{Label: "Zoom Out", Accelerator: appMenuAccelerator("Alt+-"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.adjustFontSize(-1)
					}},
					{Label: "Reset Zoom", Accelerator: appMenuAccelerator("Alt+0"), Click: func(*mygo.MenuItem, *mygo.Window) {
						app.setFontSize(defaultTermFontSize)
					}},
					mygo.Separator(),
					{Label: "Themes", Submenu: themesMenu},
					{Role: mygo.RoleToggleFullScreen},
				},
			},
			{Role: mygo.RoleWindowMenu},
		})
		if runtime.GOOS == "darwin" {
			mygo.App.SetMenu(menu)
		}

		win := mygo.NewWindow(mygo.WindowOptions{
			Title:             "Qcin GUI",
			Width:             1280,
			Height:            820,
			MinWidth:          820,
			MinHeight:         540,
			TitleBarStyle:     mygo.TitleBarHidden,
			HideWindowButtons: true,
			AutoHideMenuBar:   true,
			Transparent:       true,
			CornerRadius:      20,
			StateKey:          "qcin-gui-main",
			Content:           ui.View(app.view),
		})
		app.win = win
		app.syncWindowIcon(app.themeName.Peek())
		win.OnMaximize(func() { app.maximized.Set(true) })
		win.OnUnmaximize(func() { app.maximized.Set(false) })
		win.OnClose(func(_ *mygo.CloseEvent) {
			app.persistPrefs()
			app.closeAllTerminals()
		})
	})

	if err := mygo.App.Run(); err != nil {
		log.Fatal(err)
	}
}
