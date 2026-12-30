package main

import (
	"os"
	"path/filepath"
	"testing"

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

	tt := ui.NewTester(app.view, 1280, 820)

	if !tt.HasText("Qcin") {
		t.Fatalf("expected brand header, got texts: %q", tt.Texts())
	}
	if !tt.HasText("启动 Coding Agent") {
		t.Fatalf("expected draft launcher CTA, got texts: %q", tt.Texts())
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
	if err := tt.Click("claude"); err != nil {
		t.Fatalf("click harness pill failed: %v", err)
	}
	if app.draftHarness.Peek() != "claude" {
		t.Fatalf("expected draftHarness claude, got %q", app.draftHarness.Peek())
	}

	// Open and close help modal via accessible label
	if err := tt.Click("快捷键"); err != nil {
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
