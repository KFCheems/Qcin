package main

import (
	"os"
	"path/filepath"
	"testing"
	"time"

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
	if !tt.HasText("启动 Coding Agent") {
		t.Fatalf("expected draft launcher CTA, got texts: %q", tt.Texts())
	}
	if !tt.HasText("beta-proj") {
		t.Fatalf("expected recent external dir quick chip beta-proj")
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

	// Cycle through all themes (including Catppuccin Latte light theme) and back
	for range ghosttyThemePresets {
		if err := tt.Click("切换主题"); err != nil {
			t.Fatalf("click theme switcher failed: %v", err)
		}
	}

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

	// Verify zero MyGo signal reactivity mistakes
	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("untracked signal reads: %v", u)
	}
	if se := tt.StaticEffects(); len(se) > 0 {
		t.Errorf("static effects: %v", se)
	}
}
