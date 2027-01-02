package main

import (
	"bufio"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"time"
)

// HarnessConfig mirrors Qcin TUI's [harnesses.<name>] section in ~/.config/qcin/config.toml.
type HarnessConfig struct {
	Name       string
	Cmd        string
	ExtraArgs  []string
	ResumeArgs []string
	PromptMode string // "arg" or "paste"
}

// QcinConfig shares ~/.config/qcin/config.toml with Qcin TUI.
type QcinConfig struct {
	WorkspaceDir     string
	DefaultHarness   string
	Theme            string
	WallpaperImage   string
	WallpaperOpacity int
	Harnesses        map[string]HarnessConfig
}

// SessionMeta mirrors Qcin TUI's .qcin-session.json schema so TUI & GUI share sessions cleanly.
type SessionMeta struct {
	Name         string `json:"name"`
	Title        string `json:"title"`
	Harness      string `json:"harness"`
	CustomPath   string `json:"custom_path,omitempty"`
	CreatedAt    int64  `json:"created_at"`
	LastActiveAt int64  `json:"last_active_at"`
	Pinned       bool   `json:"pinned,omitempty"`
}

func defaultHarnesses() map[string]HarnessConfig {
	return map[string]HarnessConfig{
		"pi": {
			Name:       "pi",
			Cmd:        "pi-pure",
			ResumeArgs: []string{"-c"},
			PromptMode: "arg",
		},
		"claude": {
			Name:       "claude",
			Cmd:        "claude",
			ResumeArgs: []string{"-c"},
			PromptMode: "arg",
		},
		"codex": {
			Name:       "codex",
			Cmd:        "codex",
			ResumeArgs: []string{"resume", "--last"},
			PromptMode: "arg",
		},
		"opencode": {
			Name:       "opencode",
			Cmd:        "opencode",
			PromptMode: "paste",
		},
	}
}

func defaultQcinConfig() QcinConfig {
	return QcinConfig{
		WorkspaceDir:     expandTilde("~/QcinSpace"),
		DefaultHarness:   "pi",
		Theme:            defaultThemeName,
		WallpaperOpacity: 90,
		Harnesses:        defaultHarnesses(),
	}
}

func expandTilde(p string) string {
	p = strings.TrimSpace(p)
	if p == "" {
		return ""
	}
	if p == "~" || strings.HasPrefix(p, "~/") || strings.HasPrefix(p, `~\`) {
		if home, err := os.UserHomeDir(); err == nil {
			if p == "~" {
				return home
			}
			return filepath.Join(home, p[2:])
		}
	}
	return p
}

func shortPath(p string) string {
	if home, err := os.UserHomeDir(); err == nil && home != "" {
		if p == home || (runtime.GOOS == "windows" && strings.EqualFold(p, home)) {
			return "~"
		}
		if samePathPrefix(p, home+string(os.PathSeparator)) {
			return "~" + p[len(home):]
		}
	}
	return p
}

// loadQcinConfig reads the shared Qcin config.toml from the platform config
// directory, with a legacy ~/.config fallback for migrated macOS/Windows users.
func loadQcinConfig() QcinConfig {
	cfg := defaultQcinConfig()
	dir := appConfigDir()
	if dir == "" {
		return cfg
	}
	primary := filepath.Join(dir, "config.toml")
	raw, err := os.ReadFile(primary)
	if err != nil {
		if legacy := legacyConfigDir(); legacy != "" && legacy != dir {
			raw, err = os.ReadFile(filepath.Join(legacy, "config.toml"))
		}
	}
	if err != nil {
		return cfg
	}
	return parseQcinConfigTOML(string(raw), cfg)
}

func parseQcinConfigTOML(src string, base QcinConfig) QcinConfig {
	cfg := base
	if cfg.Harnesses == nil {
		cfg.Harnesses = defaultHarnesses()
	}
	section := ""
	scanner := bufio.NewScanner(strings.NewReader(src))
	var multilineKey string
	var multilineBuf strings.Builder

	flushMultiline := func() {
		if multilineKey == "" {
			return
		}
		applyConfigKV(&cfg, section, multilineKey, multilineBuf.String())
		multilineKey = ""
		multilineBuf.Reset()
	}

	for scanner.Scan() {
		line := strings.TrimSpace(scanner.Text())
		if multilineKey != "" {
			multilineBuf.WriteString(" ")
			multilineBuf.WriteString(line)
			if strings.Contains(line, "]") {
				flushMultiline()
			}
			continue
		}
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		if strings.HasPrefix(line, "[") && strings.HasSuffix(line, "]") {
			section = strings.TrimSpace(line[1 : len(line)-1])
			continue
		}
		eq := strings.IndexByte(line, '=')
		if eq <= 0 {
			continue
		}
		k := strings.TrimSpace(line[:eq])
		v := strings.TrimSpace(line[eq+1:])
		if strings.HasPrefix(v, "[") && !strings.Contains(v, "]") {
			multilineKey = k
			multilineBuf.WriteString(v)
			continue
		}
		applyConfigKV(&cfg, section, k, v)
	}
	flushMultiline()
	return cfg
}

func applyConfigKV(cfg *QcinConfig, section, key, rawVal string) {
	switch {
	case section == "":
		switch key {
		case "workspace_dir":
			if s := unquoteTOMLString(rawVal); s != "" {
				cfg.WorkspaceDir = expandTilde(s)
			}
		case "default_harness":
			if s := unquoteTOMLString(rawVal); s != "" {
				cfg.DefaultHarness = s
			}
		case "wallpaper_image":
			cfg.WallpaperImage = expandTilde(unquoteTOMLString(rawVal))
		case "wallpaper_opacity":
			if n, err := strconv.Atoi(strings.TrimSpace(rawVal)); err == nil {
				cfg.WallpaperOpacity = n
			}
		}
	case strings.HasPrefix(section, "harnesses."):
		hName := strings.TrimSpace(strings.TrimPrefix(section, "harnesses."))
		if hName == "" {
			return
		}
		hc, ok := cfg.Harnesses[hName]
		if !ok {
			hc = HarnessConfig{Name: hName, Cmd: hName, PromptMode: "arg"}
		}
		switch key {
		case "cmd":
			if s := unquoteTOMLString(rawVal); s != "" {
				hc.Cmd = s
			}
		case "prompt_mode":
			if s := unquoteTOMLString(rawVal); s != "" {
				hc.PromptMode = s
			}
		case "extra_args":
			hc.ExtraArgs = parseTOMLStringArray(rawVal)
		case "resume_args":
			hc.ResumeArgs = parseTOMLStringArray(rawVal)
		}
		cfg.Harnesses[hName] = hc
	}
}

func unquoteTOMLString(v string) string {
	v = strings.TrimSpace(v)
	if len(v) >= 2 && ((v[0] == '"' && v[len(v)-1] == '"') || (v[0] == '\'' && v[len(v)-1] == '\'')) {
		if u, err := strconv.Unquote(v); err == nil {
			return u
		}
		return v[1 : len(v)-1]
	}
	return v
}

func parseTOMLStringArray(v string) []string {
	v = strings.TrimSpace(v)
	v = strings.TrimPrefix(v, "[")
	v = strings.TrimSuffix(v, "]")
	var out []string
	for _, part := range strings.Split(v, ",") {
		part = strings.TrimSpace(part)
		if part == "" {
			continue
		}
		if s := unquoteTOMLString(part); s != "" {
			out = append(out, s)
		}
	}
	return out
}

func (c QcinConfig) HarnessNames() []string {
	preferred := []string{"pi", "claude", "codex", "opencode"}
	seen := make(map[string]bool)
	var out []string
	for _, name := range preferred {
		if _, ok := c.Harnesses[name]; ok {
			out = append(out, name)
			seen[name] = true
		}
	}
	var extra []string
	for name := range c.Harnesses {
		if !seen[name] {
			extra = append(extra, name)
		}
	}
	sort.Strings(extra)
	return append(out, extra...)
}

func (c QcinConfig) Harness(name string) HarnessConfig {
	if hc, ok := c.Harnesses[name]; ok {
		return hc
	}
	if hc, ok := c.Harnesses[c.DefaultHarness]; ok {
		return hc
	}
	return HarnessConfig{Name: name, Cmd: name, PromptMode: "arg"}
}

func sessionMetaPath(workspaceDir, slug string) string {
	return filepath.Join(workspaceDir, slug, ".qcin-session.json")
}

// discoverSessionMetas scans ~/QcinSpace for existing Qcin session folders.
func discoverSessionMetas(workspaceDir string) []SessionMeta {
	_ = os.MkdirAll(workspaceDir, 0o755)
	entries, err := os.ReadDir(workspaceDir)
	if err != nil {
		return nil
	}
	var metas []SessionMeta
	for _, e := range entries {
		if !e.IsDir() || strings.HasPrefix(e.Name(), ".") {
			continue
		}
		slug := e.Name()
		metaFile := sessionMetaPath(workspaceDir, slug)
		var m SessionMeta
		if raw, err := os.ReadFile(metaFile); err == nil && json.Unmarshal(raw, &m) == nil && m.Name != "" {
			metas = append(metas, m)
			continue
		}
		info, _ := e.Info()
		ts := time.Now().Unix()
		if info != nil {
			ts = info.ModTime().Unix()
		}
		metas = append(metas, SessionMeta{
			Name:         slug,
			Title:        slug,
			Harness:      "pi",
			CreatedAt:    ts,
			LastActiveAt: ts,
		})
	}
	sort.Slice(metas, func(i, j int) bool {
		if metas[i].Pinned != metas[j].Pinned {
			return metas[i].Pinned
		}
		return metas[i].LastActiveAt > metas[j].LastActiveAt
	})
	return metas
}

func saveSessionMeta(workspaceDir string, m SessionMeta) error {
	dir := filepath.Join(workspaceDir, m.Name)
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	raw, err := json.MarshalIndent(m, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(sessionMetaPath(workspaceDir, m.Name), raw, 0o644)
}

// removeSessionFromDisk removes internal QcinSpace sessions; for external mounted
// projects (CustomPath != "") it ONLY removes the metadata pointer directory in
// workspaceDir and NEVER touches any file in the external project directory.
func removeSessionFromDisk(workspaceDir string, m SessionMeta) error {
	metaDir := filepath.Join(workspaceDir, m.Name)
	if m.CustomPath != "" {
		// External mounted project: ONLY remove our metadata folder inside workspaceDir,
		// strictly verifying it is a direct child of workspaceDir and never equals CustomPath.
		absWs, err1 := filepath.Abs(workspaceDir)
		absMeta, err2 := filepath.Abs(metaDir)
		absExt, err3 := filepath.Abs(m.CustomPath)
		if err1 == nil && err2 == nil && err3 == nil && absMeta != absExt && strings.HasPrefix(absMeta, absWs+string(os.PathSeparator)) {
			return os.RemoveAll(absMeta)
		}
		return nil
	}
	return os.RemoveAll(metaDir)
}

func makeSlug(title string, existing map[string]bool) string {
	var b strings.Builder
	for _, r := range strings.ToLower(strings.TrimSpace(title)) {
		if (r >= 'a' && r <= 'z') || (r >= '0' && r <= '9') {
			b.WriteRune(r)
		} else if r == ' ' || r == '-' || r == '_' || r == '/' {
			if b.Len() > 0 && b.String()[b.Len()-1] != '-' {
				b.WriteByte('-')
			}
		}
	}
	base := strings.Trim(b.String(), "-")
	if base == "" {
		base = "session-" + time.Now().Format("0102-150405")
	}
	if len(base) > 36 {
		base = strings.TrimRight(base[:36], "-")
	}
	slug := base
	for i := 2; existing[slug]; i++ {
		slug = base + "-" + strconv.Itoa(i)
	}
	return slug
}

// detectGitRoot walks up from dir to find the repository root (.git dir or
// worktree pointer file). It returns "" for ordinary non-git conversations.
func detectGitRoot(dir string) string {
	if strings.TrimSpace(dir) == "" {
		return ""
	}
	abs, err := filepath.Abs(dir)
	if err != nil {
		return ""
	}
	for {
		if _, err := os.Stat(filepath.Join(abs, ".git")); err == nil {
			return abs
		}
		parent := filepath.Dir(abs)
		if parent == abs {
			return ""
		}
		abs = parent
	}
}

func detectGitBranch(dir string) string {
	if detectGitRoot(dir) == "" {
		return ""
	}
	cmd := exec.Command("git", "-C", dir, "rev-parse", "--abbrev-ref", "HEAD")
	out, err := cmd.Output()
	if err != nil {
		return ""
	}
	return strings.TrimSpace(string(out))
}

// GUIPrefs stores GUI-only preferences in ~/.config/qcin/gui.json so we never
// mutate the shared ~/.config/qcin/config.toml owned by Qcin TUI.
type GUIPrefs struct {
	Theme        string  `json:"theme,omitempty"`
	FontSize     float32 `json:"font_size,omitempty"`
	SidebarWidth float32 `json:"sidebar_width,omitempty"`
	Density      float32 `json:"density,omitempty"`
}

func defaultGUIPrefsPath() string {
	dir := appConfigDir()
	if dir == "" {
		return ""
	}
	return filepath.Join(dir, "gui.json")
}

func loadGUIPrefs(path string) GUIPrefs {
	if path == "" {
		return GUIPrefs{}
	}
	raw, err := os.ReadFile(path)
	if err != nil {
		return GUIPrefs{}
	}
	var p GUIPrefs
	if err := json.Unmarshal(raw, &p); err != nil {
		return GUIPrefs{}
	}
	return p
}

func saveGUIPrefs(path string, p GUIPrefs) error {
	if path == "" {
		return nil
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	raw, err := json.MarshalIndent(p, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(path, raw, 0o644)
}
