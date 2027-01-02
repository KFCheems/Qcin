package main

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/egoist/mygo/plugins/terminal"
	"github.com/egoist/mygo/ui"
)

func TestQcinConfigTOMLParser(t *testing.T) {
	raw := `
workspace_dir = "~/CustomSpace"
default_harness = "codex"
wallpaper_opacity = 85

[harnesses.pi]
cmd = "pi-pure"
resume_args = ["-c"]
prompt_mode = "arg"

[harnesses.codex]
cmd = "codex"
resume_args = [
    "resume",
    "--last",
]
prompt_mode = "arg"
`
	cfg := parseQcinConfigTOML(raw, defaultQcinConfig())
	if cfg.DefaultHarness != "codex" {
		t.Fatalf("expected default_harness codex, got %q", cfg.DefaultHarness)
	}
	if cfg.WallpaperOpacity != 85 {
		t.Fatalf("expected opacity 85, got %d", cfg.WallpaperOpacity)
	}
	if got := cfg.Harnesses["codex"].ResumeArgs; len(got) != 2 || got[0] != "resume" || got[1] != "--last" {
		t.Fatalf("unexpected codex resume_args: %#v", got)
	}
}

func TestAllThemesAreLightAndValidInGhostty(t *testing.T) {
	if len(ghosttyThemePresets) == 0 {
		t.Fatal("expected at least one light theme preset")
	}
	for _, name := range ghosttyThemePresets {
		p := paletteForTheme(name)
		if p.dark {
			t.Errorf("theme %q must be light, got dark=true", name)
		}
		th, err := terminal.GhosttyTheme(name)
		if err != nil || th == nil {
			t.Errorf("terminal.GhosttyTheme(%q) failed: %v", name, err)
		}
		mt := mygoThemeFor(name)
		if mt.Dark {
			t.Errorf("mygoThemeFor(%q).Dark must be false", name)
		}
	}

	// Legacy dark theme in config must fall back cleanly to light default.
	cfg := defaultQcinConfig()
	cfg.Theme = "Catppuccin Mocha"
	app := newQcinApp(cfg)
	if app.themeName.Peek() != defaultThemeName {
		t.Fatalf("expected legacy dark theme fallback to %q, got %q", defaultThemeName, app.themeName.Peek())
	}
}

func TestHarnessBrandLogosAndStyles(t *testing.T) {
	p := paletteForTheme(defaultThemeName)
	names := []string{"pi", "claude", "codex", "opencode"}
	seenIcons := make(map[*ui.SVG]bool)
	seenColors := make(map[[3]uint8]bool)
	for _, name := range names {
		ic := harnessIcon(name)
		if ic == nil {
			t.Fatalf("harnessIcon(%q) returned nil", name)
		}
		if seenIcons[ic] {
			t.Errorf("harnessIcon(%q) shares icon with another agent", name)
		}
		seenIcons[ic] = true

		brand := harnessBrandSVG(name)
		if brand == nil {
			t.Fatalf("harnessBrandSVG(%q) returned nil", name)
		}
		if u := brand.Unsupported(); len(u) != 0 {
			t.Errorf("harnessBrandSVG(%q) has unsupported SVG features: %v", name, u)
		}

		b := harnessStyle(p, name)
		if b.DisplayName == "" || !b.Primary.IsSet() || !b.SoftBg.IsSet() || !b.Border.IsSet() {
			t.Errorf("harnessStyle(%q) missing required tokens: %+v", name, b)
		}
		rgb := [3]uint8{b.Primary.R, b.Primary.G, b.Primary.B}
		if seenColors[rgb] {
			t.Errorf("harnessStyle(%q) shares primary color with another agent", name)
		}
		seenColors[rgb] = true
	}
	if fallback := harnessIcon("custom-agent"); fallback == nil {
		t.Error("harnessIcon fallback returned nil")
	}
}

func TestPromptStarters(t *testing.T) {
	if len(promptStarters) != 5 {
		t.Fatalf("expected 5 promptStarters, got %d", len(promptStarters))
	}
	seenTints := make(map[[3]uint8]bool)
	for i, st := range promptStarters {
		if st.Label == "" || st.Prompt == "" {
			t.Errorf("promptStarters[%d] missing label or prompt: %+v", i, st)
		}
		if st.Icon == nil {
			t.Errorf("promptStarters[%d] (%q) has nil Icon", i, st.Label)
		} else if u := st.Icon.Unsupported(); len(u) != 0 {
			t.Errorf("promptStarters[%d] (%q) has unsupported SVG features: %v", i, st.Label, u)
		}
		if !st.Tint.IsSet() {
			t.Errorf("promptStarters[%d] (%q) missing Tint", i, st.Label)
		}
		rgb := [3]uint8{st.Tint.R, st.Tint.G, st.Tint.B}
		if seenTints[rgb] {
			t.Errorf("promptStarters[%d] (%q) shares Tint RGB with another starter", i, st.Label)
		}
		seenTints[rgb] = true
	}
}

func TestGUIPrefsRoundTrip(t *testing.T) {
	path := filepath.Join(t.TempDir(), "qcin", "gui.json")
	want := GUIPrefs{Theme: "TokyoNight Day", FontSize: 15, SidebarWidth: 300}
	if err := saveGUIPrefs(path, want); err != nil {
		t.Fatalf("saveGUIPrefs failed: %v", err)
	}
	got := loadGUIPrefs(path)
	if got != want {
		t.Fatalf("round-trip mismatch: got %+v want %+v", got, want)
	}
	if empty := loadGUIPrefs(filepath.Join(t.TempDir(), "missing.json")); empty != (GUIPrefs{}) {
		t.Fatalf("expected zero GUIPrefs for missing file, got %+v", empty)
	}
}

func TestFormatRelativeTime(t *testing.T) {
	now := time.Unix(1_700_000_000, 0)
	cases := []struct {
		ts   int64
		want string
	}{
		{0, ""},
		{now.Unix() - 10, "刚刚"},
		{now.Unix() - 180, "3m"},
		{now.Unix() - 7200, "2h"},
		{now.Unix() - 86400*4, "4d"},
	}
	for _, tc := range cases {
		if got := formatRelativeTime(tc.ts, now); got != tc.want {
			t.Errorf("formatRelativeTime(%d) = %q, want %q", tc.ts, got, tc.want)
		}
	}
}

func TestRemoveExternalMountedSessionNeverDeletesExternalFiles(t *testing.T) {
	ws := t.TempDir()
	ext := t.TempDir()
	sentinel := filepath.Join(ext, "important.txt")
	if err := os.WriteFile(sentinel, []byte("keep me"), 0o644); err != nil {
		t.Fatal(err)
	}

	meta := SessionMeta{
		Name:       "ext-proj",
		Title:      "External Project",
		Harness:    "pi",
		CustomPath: ext,
	}
	if err := saveSessionMeta(ws, meta); err != nil {
		t.Fatal(err)
	}
	if err := removeSessionFromDisk(ws, meta); err != nil {
		t.Fatal(err)
	}

	if data, err := os.ReadFile(sentinel); err != nil || string(data) != "keep me" {
		t.Fatalf("external project file was damaged or deleted: err=%v data=%q", err, string(data))
	}
	if _, err := os.Stat(filepath.Join(ws, "ext-proj")); !os.IsNotExist(err) {
		t.Fatalf("expected metadata dir removed from workspace, err=%v", err)
	}
}

func TestQcinGUIViewHeadlessInteractionsAndSignals(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)

	now := time.Now().Unix()
	s1 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "alpha", Title: "Alpha Agent", Harness: "pi", LastActiveAt: now})
	s2 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "beta", Title: "Beta Agent", Harness: "claude", CustomPath: "/tmp/beta-proj", LastActiveAt: now - 10})
	app.sessions.Set([]*Session{s1, s2})

	tt := ui.NewTester(app.view, 1280, 820)

	if !tt.HasText("Qcin") {
		t.Fatalf("expected brand header, got texts: %q", tt.Texts())
	}
	if _, ok := tt.AccessNamed("启动会话"); !ok {
		t.Fatalf("expected accessible launch CTA 启动会话")
	}
	for _, label := range []string{"新建会话", "挂载目录", "切换分屏", "临时终端"} {
		if _, ok := tt.AccessNamed(label); !ok {
			t.Fatalf("expected accessible icon-only button %q", label)
		}
	}
	if !tt.HasText("beta-proj") {
		t.Fatalf("expected recent external dir quick chip beta-proj")
	}

	// 1-click prompt starter chip populates draftPrompt
	if err := tt.Click("极速轻量"); err != nil {
		t.Fatalf("click prompt starter chip failed: %v", err)
	}
	if app.draftPrompt.Peek() == "" {
		t.Fatalf("expected prompt starter to populate draftPrompt")
	}

	// Quick-pick recent directory chip and clear it
	if err := tt.Click("beta-proj"); err != nil {
		t.Fatalf("click recent dir chip failed: %v", err)
	}
	if app.draftDir.Peek() != "/tmp/beta-proj" {
		t.Fatalf("expected draftDir /tmp/beta-proj, got %q", app.draftDir.Peek())
	}
	if err := tt.Click("清除目录"); err != nil {
		t.Fatalf("click clear dir failed: %v", err)
	}
	if app.draftDir.Peek() != "" {
		t.Fatalf("expected cleared draftDir, got %q", app.draftDir.Peek())
	}

	// Toggle filter segments
	if err := tt.Click("运行中"); err != nil {
		t.Fatalf("click filter failed: %v", err)
	}
	if app.filter.Peek() != filterRunning {
		t.Fatalf("expected filterRunning, got %v", app.filter.Peek())
	}
	if err := tt.Click("全部"); err != nil {
		t.Fatalf("click filter all failed: %v", err)
	}

	// Select harness pill in draft launcher
	if err := tt.Click("CLI claude"); err != nil {
		t.Fatalf("click harness pill failed: %v", err)
	}
	if app.draftHarness.Peek() != "claude" {
		t.Fatalf("expected draftHarness claude, got %q", app.draftHarness.Peek())
	}

	// Rename flow via modal dialog click
	if err := tt.Click("重命名会话"); err != nil {
		t.Fatalf("click rename icon failed: %v", err)
	}
	if !app.renameOpen.Peek() {
		t.Fatalf("expected rename dialog open")
	}
	app.renameDraft.Set("Alpha Renamed")
	if err := tt.Click("保存名称"); err != nil {
		t.Fatalf("click save rename failed: %v", err)
	}
	if s1.Title.Peek() != "Alpha Renamed" {
		t.Fatalf("expected renamed title, got %q", s1.Title.Peek())
	}

	// Theme Picker Popover: switch across light themes and back to default
	for _, target := range []string{"Claude Light", "Rose Pine Dawn", "Apple System Colors Light", "Catppuccin Latte"} {
		if err := tt.Click("切换主题"); err != nil {
			t.Fatalf("open theme popover failed: %v", err)
		}
		if !app.themePopoverOpen.Peek() {
			t.Fatalf("expected theme popover open")
		}
		if err := tt.Click("主题 " + target); err != nil {
			t.Fatalf("select theme %s failed: %v", target, err)
		}
		if app.themeName.Peek() != target {
			t.Fatalf("expected theme %s, got %s", target, app.themeName.Peek())
		}
	}

	// Command Palette open, filter, close
	if err := tt.Click("打开命令面板"); err != nil {
		t.Fatalf("open command palette failed: %v", err)
	}
	if !app.cmdOpen.Peek() {
		t.Fatalf("expected command palette open")
	}
	app.cmdQuery.Set("Nord")
	tt.Frame()
	if !tt.HasText("切换主题：Nord Light") {
		t.Fatalf("expected Nord Light theme entry in command palette")
	}
	app.cmdOpen.Set(false)
	tt.Frame()

	// Terminal font zoom controls
	if err := tt.Click("放大终端字体"); err != nil {
		t.Fatalf("click zoom in failed: %v", err)
	}
	if app.fontSize.Peek() != defaultTermFontSize+1 {
		t.Fatalf("expected fontSize %v, got %v", defaultTermFontSize+1, app.fontSize.Peek())
	}
	if err := tt.Click("缩小终端字体"); err != nil {
		t.Fatalf("click zoom out failed: %v", err)
	}
	if err := tt.Click("重置终端字体"); err != nil {
		t.Fatalf("click reset zoom failed: %v", err)
	}
	if app.fontSize.Peek() != defaultTermFontSize {
		t.Fatalf("expected default fontSize %v, got %v", defaultTermFontSize, app.fontSize.Peek())
	}

	// Split & Swap Panes state test
	app.activeID.Set(s1.ID)
	app.splitID.Set(s2.ID)
	tt.Frame()
	if err := tt.Click("交换左右窗格"); err != nil {
		t.Fatalf("click swap split panes failed: %v", err)
	}
	if app.activeID.Peek() != s2.ID || app.splitID.Peek() != s1.ID {
		t.Fatalf("expected swapped panes (%s, %s), got (%s, %s)", s2.ID, s1.ID, app.activeID.Peek(), app.splitID.Peek())
	}
	app.splitID.Set("")
	app.activeID.Set("")
	tt.Frame()

	// Open and close help modal via accessible label
	if err := tt.Click("打开快捷键面板"); err != nil {
		t.Fatalf("click help failed: %v", err)
	}
	if !app.helpOpen.Peek() {
		t.Fatalf("expected help modal open")
	}
	if err := tt.Click("知道了"); err != nil {
		t.Fatalf("close help failed: %v", err)
	}
	if app.helpOpen.Peek() {
		t.Fatalf("expected help modal closed")
	}

	// Integrated frameless window controls are present and nil-safe when headless
	if _, ok := tt.AccessNamed("最小化窗口"); !ok {
		t.Fatalf("expected minimize control in header, texts: %q", tt.Texts())
	}
	if _, ok := tt.AccessNamed("最大化窗口"); !ok {
		t.Fatalf("expected maximize control in header, texts: %q", tt.Texts())
	}
	if _, ok := tt.AccessNamed("关闭窗口"); !ok {
		t.Fatalf("expected close control in header, texts: %q", tt.Texts())
	}
	if err := tt.Click("最小化窗口"); err != nil {
		t.Fatalf("click minimize failed: %v", err)
	}
	if err := tt.Click("最大化窗口"); err != nil {
		t.Fatalf("click maximize failed: %v", err)
	}
	if err := tt.Click("关闭窗口"); err != nil {
		t.Fatalf("click close failed: %v", err)
	}

	// Verify zero MyGo signal reactivity mistakes
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("untracked signal reads: %v", u)
	}
	if se := tt.StaticEffects(); len(se) > 0 {
		t.Errorf("static effects: %v", se)
	}
}
