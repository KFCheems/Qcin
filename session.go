package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/egoist/mygo/plugins/terminal"
	"github.com/egoist/mygo/ui"
)

type SessionStatus uint8

const (
	StatusDormant SessionStatus = iota
	StatusRunning
	StatusIdle
	StatusAttention
	StatusExited
)

func (s SessionStatus) Label() string {
	switch s {
	case StatusRunning:
		return "RUN"
	case StatusIdle:
		return "OK"
	case StatusAttention:
		return "WAIT"
	case StatusExited:
		return "END"
	default:
		return "ZZZ"
	}
}

const (
	defaultTermFontSize float32 = 13.5
	minTermFontSize     float32 = 9.0
	maxTermFontSize     float32 = 26.0
)

func clampFontSize(sz float32) float32 {
	if sz <= 0 {
		return defaultTermFontSize
	}
	if sz < minTermFontSize {
		return minTermFontSize
	}
	if sz > maxTermFontSize {
		return maxTermFontSize
	}
	return sz
}

// terminalEnvForTheme tells CLI programs that inspect COLORFGBG the terminal
// background appearance, matching the active light or dark Ghostty palette.
func terminalEnvForTheme(themeName string) []string {
	if themeIsDark(themeName) {
		return []string{"COLORFGBG=15;0"}
	}
	return []string{"COLORFGBG=0;15"}
}

// isPiHarness matches Pi and wrapper commands such as pi-pure.
func isPiHarness(harness, cmd string) bool {
	if strings.EqualFold(strings.TrimSpace(harness), "pi") {
		return true
	}
	base := strings.ToLower(filepath.Base(strings.TrimSpace(cmd)))
	return base == "pi" || strings.HasPrefix(base, "pi-")
}

// piThemeArgs pins Pi to its built-in system theme so it derives readable
// colors from the active light or dark Ghostty palette instead of a configured
// mismatched theme. An explicit --use-theme in harness extra_args always wins.
func piThemeArgs(harness string, hc HarnessConfig) []string {
	if !isPiHarness(harness, hc.Cmd) {
		return nil
	}
	for _, arg := range hc.ExtraArgs {
		if arg == "--use-theme" || strings.HasPrefix(arg, "--use-theme=") {
			return nil
		}
	}
	return []string{"--use-theme", "system"}
}

// SessionStartHooks carries configuration and callbacks for starting a live PTY.
type SessionStartHooks struct {
	Cfg              QcinConfig
	ThemeName        string
	FontSize         float32
	InitialPrompt    string
	Resume           bool
	OnNotify         func(msg string)
	OnAttention      func(sess *Session, reason string)
	OnSearch         func(sess *Session, st terminal.SearchStatus)
	OnZoom           func(z terminal.Zoom) bool
	OnKey            func(mods ui.Modifiers, key ui.Key) bool
	BuildContextMenu func(sess *Session, m *ui.Menu)
}

// Session represents one Coding Agent workspace slot with fine-grained MyGo signals
// and an on-demand libghostty-vt GPU terminal instance.
type Session struct {
	ID         string
	WorkDir    string
	CustomPath string
	CreatedAt  int64

	Title      *ui.Signal[string]
	TermTitle  *ui.Signal[string]
	Harness    *ui.Signal[string]
	Status     *ui.Signal[SessionStatus]
	GitRoot    *ui.Signal[string]
	GitBranch  *ui.Signal[string]
	Cwd        *ui.Signal[string]
	Pinned     *ui.Signal[bool]
	Unread     *ui.Signal[bool]
	LastActive *ui.Signal[int64]

	// OSC 7501 Program Status telemetry
	ProgState       *ui.Signal[terminal.ProgramState]
	ProgSummary     *ui.Signal[string]
	ProgProgress    *ui.Signal[int]
	ProgHasProgress *ui.Signal[bool]

	// Term holds the live libghostty-vt instance (nil when dormant).
	Term *ui.Signal[*terminal.Terminal]

	mu sync.Mutex
}

func newSessionFromMeta(workspaceDir string, m SessionMeta) *Session {
	workDir := m.CustomPath
	if workDir == "" {
		workDir = filepath.Join(workspaceDir, m.Name)
	}
	title := strings.TrimSpace(m.Title)
	if title == "" {
		title = m.Name
	}
	harness := strings.TrimSpace(m.Harness)
	if harness == "" {
		harness = "pi"
	}
	return &Session{
		ID:              m.Name,
		WorkDir:         workDir,
		CustomPath:      m.CustomPath,
		CreatedAt:       m.CreatedAt,
		Title:           ui.NewSignal(title),
		TermTitle:       ui.NewSignal(""),
		Harness:         ui.NewSignal(harness),
		Status:          ui.NewSignal(StatusDormant),
		GitRoot:         ui.NewSignal(detectGitRoot(workDir)),
		GitBranch:       ui.NewSignal(""),
		Cwd:             ui.NewSignal(workDir),
		Pinned:          ui.NewSignal(m.Pinned),
		Unread:          ui.NewSignal(false),
		LastActive:      ui.NewSignal(m.LastActiveAt),
		ProgState:       ui.NewSignal[terminal.ProgramState](0),
		ProgSummary:     ui.NewSignal(""),
		ProgProgress:    ui.NewSignal(0),
		ProgHasProgress: ui.NewSignal(false),
		Term:            ui.NewSignal[*terminal.Terminal](nil),
	}
}

func (s *Session) Meta() SessionMeta {
	return SessionMeta{
		Name:         s.ID,
		Title:        s.Title.Peek(),
		Harness:      s.Harness.Peek(),
		CustomPath:   s.CustomPath,
		CreatedAt:    s.CreatedAt,
		LastActiveAt: s.LastActive.Peek(),
		Pinned:       s.Pinned.Peek(),
	}
}

func (s *Session) RefreshGitBranchAsync(ctx *ui.Context) {
	dir := s.Cwd.Peek()
	if dir == "" {
		dir = s.WorkDir
	}
	go func() {
		root := detectGitRoot(dir)
		br := detectGitBranch(dir)
		if ctx != nil {
			ctx.Post(func() {
				s.GitRoot.Set(root)
				s.GitBranch.Set(br)
			})
		}
	}()
}

// projectSessionGroup collects sessions working in the same Git repository.
type projectSessionGroup struct {
	Root     string
	Name     string
	Sessions []*Session
}

// partitionSessions separates Git-backed project groups from ordinary chats.
// Project order follows first occurrence in list.
func partitionSessions(list []*Session, rootOf func(*Session) string) ([]projectSessionGroup, []*Session) {
	var projects []projectSessionGroup
	index := make(map[string]int)
	var chats []*Session
	for _, sess := range list {
		root := rootOf(sess)
		if root == "" {
			chats = append(chats, sess)
			continue
		}
		if i, ok := index[root]; ok {
			projects[i].Sessions = append(projects[i].Sessions, sess)
			continue
		}
		index[root] = len(projects)
		projects = append(projects, projectSessionGroup{
			Root:     root,
			Name:     filepath.Base(root),
			Sessions: []*Session{sess},
		})
	}
	return projects, chats
}

// orderSessionsForDisplay flattens grouped sessions so shortcut indices match
// the sidebar's visual order: project groups first, ordinary chats after.
func orderSessionsForDisplay(list []*Session, rootOf func(*Session) string) []*Session {
	projects, chats := partitionSessions(list, rootOf)
	out := make([]*Session, 0, len(list))
	for _, g := range projects {
		out = append(out, g.Sessions...)
	}
	return append(out, chats...)
}

func summarizeProgramStatuses(statuses []terminal.ProgramStatus) (state terminal.ProgramState, summary string, progress int, hasProgress bool) {
	if len(statuses) == 0 {
		return 0, "", 0, false
	}
	// Pick the highest priority record: Blocked > Error > Working > Done > Idle.
	priority := func(st terminal.ProgramState) int {
		switch st {
		case terminal.ProgramBlocked:
			return 5
		case terminal.ProgramError:
			return 4
		case terminal.ProgramWorking:
			return 3
		case terminal.ProgramDone:
			return 2
		case terminal.ProgramIdle:
			return 1
		default:
			return 0
		}
	}
	best := statuses[0]
	for _, rec := range statuses[1:] {
		if priority(rec.State) > priority(best.State) {
			best = rec
		}
	}
	label := strings.TrimSpace(best.Title)
	if label == "" {
		label = strings.TrimSpace(best.Message)
	}
	if label == "" && best.Kind != "" {
		switch best.Kind {
		case "permission":
			label = "等待权限确认"
		case "question":
			label = "等待回答"
		case "auth":
			label = "等待认证"
		default:
			label = best.Kind
		}
	}
	if label == "" {
		switch best.State {
		case terminal.ProgramWorking:
			label = "执行中"
		case terminal.ProgramBlocked:
			label = "等待处理"
		case terminal.ProgramDone:
			label = "已完成"
		case terminal.ProgramError:
			label = "发生错误"
		case terminal.ProgramIdle:
			label = "就绪"
		}
	}
	r := []rune(label)
	if len(r) > 42 {
		label = string(r[:42]) + "…"
	}
	return best.State, label, best.Progress, best.HasProgress
}

// Start launches the configured Coding Agent CLI inside a real libghostty-vt PTY.
func (s *Session) Start(ctx *ui.Context, hooks SessionStartHooks) error {
	s.mu.Lock()
	defer s.mu.Unlock()

	if existing := s.Term.Peek(); existing != nil {
		return nil
	}
	_ = os.MkdirAll(s.WorkDir, 0o755)
	hc := hooks.Cfg.Harness(s.Harness.Peek())
	cmdArgs := []string{hc.Cmd}
	cmdArgs = append(cmdArgs, hc.ExtraArgs...)
	cmdArgs = append(cmdArgs, piThemeArgs(s.Harness.Peek(), hc)...)
	if hooks.Resume && len(hc.ResumeArgs) > 0 {
		cmdArgs = append(cmdArgs, hc.ResumeArgs...)
	}
	pastePrompt := ""
	if p := strings.TrimSpace(hooks.InitialPrompt); p != "" {
		if hc.PromptMode == "paste" {
			pastePrompt = p
		} else {
			cmdArgs = append(cmdArgs, p)
		}
	}

	th, err := terminal.GhosttyTheme(hooks.ThemeName)
	if err != nil {
		th = terminal.LightTheme()
		if themeIsDark(hooks.ThemeName) {
			th = terminal.DarkTheme()
		}
	}

	fontSize := clampFontSize(hooks.FontSize)

	term, err := terminal.New(terminal.Options{
		Command:          cmdArgs,
		Dir:              s.WorkDir,
		Env:              terminalEnvForTheme(hooks.ThemeName),
		Theme:            th,
		DarkTheme:        th,
		Transparent:      true,
		ShellIntegration: true,
		Font:             terminal.Font{Size: fontSize},
		Padding:          terminal.Padding{X: 14, Y: 10},
		MinimumContrast:  1.25,
		OnKey:            hooks.OnKey,
		OnTitle: func(title string) {
			if ctx == nil {
				return
			}
			ctx.Post(func() {
				s.TermTitle.Set(strings.TrimSpace(title))
			})
		},
		OnDirChange: func(dir string) {
			if ctx == nil || dir == "" {
				return
			}
			ctx.Post(func() {
				s.Cwd.Set(dir)
				s.RefreshGitBranchAsync(ctx)
			})
		},
		OnShellStatus: func(st terminal.ShellStatus) {
			if ctx == nil {
				return
			}
			ctx.Post(func() {
				switch st.Phase {
				case terminal.ShellRunning:
					s.Status.Set(StatusRunning)
				case terminal.ShellIdle:
					if st.HasExitCode && st.ExitCode != 0 {
						s.Status.Set(StatusAttention)
					} else {
						s.Status.Set(StatusIdle)
					}
				default:
					if s.Status.Peek() == StatusDormant {
						s.Status.Set(StatusIdle)
					}
				}
			})
		},
		OnProgramStatus: func(statuses []terminal.ProgramStatus) {
			if ctx == nil {
				return
			}
			state, summary, prog, hasProg := summarizeProgramStatuses(statuses)
			ctx.Post(func() {
				prev := s.ProgState.Peek()
				s.ProgState.Set(state)
				s.ProgSummary.Set(summary)
				s.ProgProgress.Set(prog)
				s.ProgHasProgress.Set(hasProg)
				switch state {
				case terminal.ProgramWorking:
					s.Status.Set(StatusRunning)
				case terminal.ProgramBlocked:
					s.Status.Set(StatusAttention)
					if prev != terminal.ProgramBlocked && hooks.OnAttention != nil {
						hooks.OnAttention(s, summary)
					}
				case terminal.ProgramError:
					s.Status.Set(StatusAttention)
					if prev != terminal.ProgramError && hooks.OnAttention != nil {
						hooks.OnAttention(s, summary)
					}
				case terminal.ProgramDone:
					s.Status.Set(StatusIdle)
					if prev != terminal.ProgramDone && hooks.OnAttention != nil {
						hooks.OnAttention(s, summary)
					}
				case terminal.ProgramIdle:
					s.Status.Set(StatusIdle)
				}
			})
		},
		OnBell: func() {
			if ctx == nil {
				return
			}
			ctx.Post(func() {
				if hooks.OnAttention != nil {
					hooks.OnAttention(s, "终端响铃提醒")
				}
			})
		},
		OnNotify: func(title, body string) {
			if ctx == nil {
				return
			}
			msg := strings.TrimSpace(title)
			if b := strings.TrimSpace(body); b != "" {
				if msg != "" {
					msg += ": " + b
				} else {
					msg = b
				}
			}
			if msg == "" {
				msg = "收到新通知"
			}
			ctx.Post(func() {
				if hooks.OnAttention != nil {
					hooks.OnAttention(s, msg)
				}
			})
		},
		OnExit: func(code int) {
			if ctx == nil {
				return
			}
			ctx.Post(func() {
				s.Status.Set(StatusExited)
				s.ProgState.Set(0)
				s.ProgSummary.Set("")
				s.ProgHasProgress.Set(false)
				reason := fmt.Sprintf("会话「%s」已退出 (code=%d)", s.Title.Peek(), code)
				if hooks.OnAttention != nil {
					hooks.OnAttention(s, reason)
				} else if hooks.OnNotify != nil {
					hooks.OnNotify(reason)
				}
			})
		},
		OnSearch: func(st terminal.SearchStatus) {
			if hooks.OnSearch != nil {
				hooks.OnSearch(s, st)
			}
		},
		OnZoom: hooks.OnZoom,
		ContextMenu: func(m *ui.Menu) {
			if hooks.BuildContextMenu != nil {
				hooks.BuildContextMenu(s, m)
			}
		},
		OnCopy: func(_ string, _ terminal.CopySource) {
			if hooks.OnNotify != nil {
				hooks.OnNotify("已复制到剪贴板")
			}
		},
		OpenLink: func(link string) bool {
			if ctx != nil && (strings.HasPrefix(link, "http://") || strings.HasPrefix(link, "https://")) {
				ctx.OpenURL(link)
				return true
			}
			return false
		},
	})
	if err != nil {
		return err
	}

	s.Term.Set(term)
	s.Status.Set(StatusRunning)
	s.LastActive.Set(time.Now().Unix())
	s.RefreshGitBranchAsync(ctx)

	if pastePrompt != "" {
		go func(t *terminal.Terminal, p string) {
			time.Sleep(700 * time.Millisecond)
			t.Paste(p)
			t.Send([]byte("\r"))
		}(term, pastePrompt)
	}
	return nil
}

func (s *Session) Sleep() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if t := s.Term.Peek(); t != nil {
		_ = t.Close()
		s.Term.Set(nil)
	}
	s.Status.Set(StatusDormant)
	s.ProgState.Set(0)
	s.ProgSummary.Set("")
	s.ProgHasProgress.Set(false)
}

func (s *Session) ApplyTheme(themeName string) {
	if t := s.Term.Peek(); t != nil {
		if th, err := terminal.GhosttyTheme(themeName); err == nil {
			t.SetTheme(th, th)
		}
	}
}

func (s *Session) ApplyFontSize(sz float32) {
	if t := s.Term.Peek(); t != nil {
		t.SetFont(terminal.Font{Size: clampFontSize(sz)})
	}
}

// formatRelativeTime renders a compact timestamp for sidebar rows.
func formatRelativeTime(ts int64, now time.Time) string {
	if ts <= 0 {
		return ""
	}
	diff := now.Unix() - ts
	if diff < 60 {
		return "刚刚"
	}
	if diff < 3600 {
		return fmt.Sprintf("%dm", diff/60)
	}
	if diff < 86400 {
		return fmt.Sprintf("%dh", diff/3600)
	}
	days := diff / 86400
	if days < 30 {
		return fmt.Sprintf("%dd", days)
	}
	return time.Unix(ts, 0).Format("01/02")
}

// extractTerminalTail returns the last non-empty lines of the terminal screen/scrollback
// formatted as a fenced markdown block for cross-Agent handoff or subshell injection.
func extractTerminalTail(t *terminal.Terminal, maxLines, maxChars int) (string, int) {
	if t == nil {
		return "", 0
	}
	raw := strings.ReplaceAll(t.Text(), "\r\n", "\n")
	lines := strings.Split(raw, "\n")
	var nonEmpty []string
	for _, l := range lines {
		trimmed := strings.TrimRight(l, " \t")
		if trimmed != "" {
			nonEmpty = append(nonEmpty, trimmed)
		}
	}
	if len(nonEmpty) == 0 {
		return "", 0
	}
	if len(nonEmpty) > maxLines {
		nonEmpty = nonEmpty[len(nonEmpty)-maxLines:]
	}
	joined := strings.Join(nonEmpty, "\n")
	if len(joined) > maxChars {
		joined = joined[len(joined)-maxChars:]
		if idx := strings.IndexByte(joined, '\n'); idx >= 0 && idx+1 < len(joined) {
			joined = joined[idx+1:]
		}
	}
	return joined, len(nonEmpty)
}

func buildFencedSnippet(header, body string) string {
	fence := "```"
	for strings.Contains(body, fence) {
		fence += "`"
	}
	return fmt.Sprintf("%s\n%s\n%s\n%s\n", header, fence, body, fence)
}
