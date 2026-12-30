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

// Session represents one Coding Agent workspace slot with fine-grained MyGo signals
// and an on-demand libghostty-vt GPU terminal instance.
type Session struct {
	ID         string
	WorkDir    string
	CustomPath string
	CreatedAt  int64

	Title      *ui.Signal[string]
	Harness    *ui.Signal[string]
	Status     *ui.Signal[SessionStatus]
	GitBranch  *ui.Signal[string]
	Cwd        *ui.Signal[string]
	Pinned     *ui.Signal[bool]
	Unread     *ui.Signal[bool]
	LastActive *ui.Signal[int64]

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
		ID:         m.Name,
		WorkDir:    workDir,
		CustomPath: m.CustomPath,
		CreatedAt:  m.CreatedAt,
		Title:      ui.NewSignal(title),
		Harness:    ui.NewSignal(harness),
		Status:     ui.NewSignal(StatusDormant),
		GitBranch:  ui.NewSignal(""),
		Cwd:        ui.NewSignal(workDir),
		Pinned:     ui.NewSignal(m.Pinned),
		Unread:     ui.NewSignal(false),
		LastActive: ui.NewSignal(m.LastActiveAt),
		Term:       ui.NewSignal[*terminal.Terminal](nil),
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
		br := detectGitBranch(dir)
		if ctx != nil {
			ctx.Post(func() {
				s.GitBranch.Set(br)
			})
		}
	}()
}

// Start launches the configured Coding Agent CLI inside a real libghostty-vt PTY.
func (s *Session) Start(
	ctx *ui.Context,
	cfg QcinConfig,
	themeName string,
	initialPrompt string,
	resume bool,
	onNotify func(msg string),
) error {
	s.mu.Lock()
	defer s.mu.Unlock()

	if existing := s.Term.Peek(); existing != nil {
		return nil
	}
	_ = os.MkdirAll(s.WorkDir, 0o755)
	hc := cfg.Harness(s.Harness.Peek())
	cmdArgs := []string{hc.Cmd}
	cmdArgs = append(cmdArgs, hc.ExtraArgs...)
	if resume && len(hc.ResumeArgs) > 0 {
		cmdArgs = append(cmdArgs, hc.ResumeArgs...)
	}
	pastePrompt := ""
	if p := strings.TrimSpace(initialPrompt); p != "" {
		if hc.PromptMode == "paste" {
			pastePrompt = p
		} else {
			cmdArgs = append(cmdArgs, p)
		}
	}

	th, err := terminal.GhosttyTheme(themeName)
	if err != nil {
		th = terminal.DarkTheme()
	}

	term, err := terminal.New(terminal.Options{
		Command:          cmdArgs,
		Dir:              s.WorkDir,
		Theme:            th,
		DarkTheme:        th,
		Transparent:      true,
		ShellIntegration: true,
		Font:             terminal.Font{Size: 13.5},
		Padding:          terminal.Padding{X: 12, Y: 10},
		MinimumContrast:  1.2,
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
		OnExit: func(code int) {
			if ctx == nil {
				return
			}
			ctx.Post(func() {
				s.Status.Set(StatusExited)
				if onNotify != nil {
					onNotify(fmt.Sprintf("会话「%s」已退出 (code=%d)", s.Title.Peek(), code))
				}
			})
		},
		OnCopy: func(_ string, _ terminal.CopySource) {
			if onNotify != nil {
				onNotify("已复制到剪贴板")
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
}

func (s *Session) ApplyTheme(themeName string) {
	if t := s.Term.Peek(); t != nil {
		if th, err := terminal.GhosttyTheme(themeName); err == nil {
			t.SetTheme(th, th)
		}
	}
}

// TailOutput returns the last non-empty lines of the terminal screen/scrollback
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
