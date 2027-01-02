package main

import (
	"image/png"
	"os"
	"testing"
	"time"

	"github.com/egoist/mygo/ui"
)

func seedPreviewApp(t *testing.T, themeName string) (*qcinApp, *Session, *Session) {
	t.Helper()
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	cfg.Theme = themeName
	app := newQcinApp(cfg)
	now := time.Now().Unix()

	s1 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{
		Name:         "qcin-core",
		Title:        "Qcin 架构演进",
		Harness:      "pi",
		LastActiveAt: now - 45,
		Pinned:       true,
	})
	s1.Status.Set(StatusRunning)
	s1.GitBranch.Set("main")

	s2 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{
		Name:         "veora-dsp",
		Title:        "Veora 音频管线优化",
		Harness:      "claude",
		CustomPath:   "/home/kfcheems/workspace/Veora",
		LastActiveAt: now - 180,
	})
	s2.Status.Set(StatusIdle)
	s2.GitBranch.Set("v2-next")

	s3 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{
		Name:         "fault-desk",
		Title:        "青枢护工单联调",
		Harness:      "codex",
		CustomPath:   "/home/kfcheems/workspace/FaultDesk",
		LastActiveAt: now - 900,
	})
	s3.Status.Set(StatusAttention)
	s3.Unread.Set(true)
	s3.GitBranch.Set("feat/ws")

	s4 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{
		Name:         "open-docs",
		Title:        "协议文档补全",
		Harness:      "opencode",
		LastActiveAt: now - 7200,
	})
	s4.Status.Set(StatusDormant)

	app.sessions.Set([]*Session{s1, s2, s3, s4})
	return app, s1, s2
}

func savePreviewPNG(t *testing.T, tt *ui.Tester, path string) {
	t.Helper()
	tt.Frame()
	tt.Advance(250 * time.Millisecond)
	tt.Frame()
	img := tt.Image()
	f, err := os.Create(path)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	if err := png.Encode(f, img); err != nil {
		t.Fatal(err)
	}
}

func TestRenderPreviewPNG(t *testing.T) {
	if os.Getenv("QCIN_RENDER_PREVIEW") == "" {
		t.Skip("set QCIN_RENDER_PREVIEW=1 to render previews")
	}

	// 1. Catppuccin Latte (default light theme) Draft Launcher
	{
		app, _, _ := seedPreviewApp(t, "Catppuccin Latte")
		tt := ui.NewTester(app.view, 1280, 820)
		savePreviewPNG(t, tt, "/tmp/qcin_preview_light_latte.png")
	}

	// 2. Claude Light (warm editorial paper) Draft Launcher
	{
		app, _, _ := seedPreviewApp(t, "Claude Light")
		tt := ui.NewTester(app.view, 1280, 820)
		savePreviewPNG(t, tt, "/tmp/qcin_preview_light_claude.png")
	}

	// 3. Rose Pine Dawn + Command Palette open
	{
		app, _, _ := seedPreviewApp(t, "Rose Pine Dawn")
		tt := ui.NewTester(app.view, 1280, 820)
		app.openCommandPalette()
		savePreviewPNG(t, tt, "/tmp/qcin_preview_light_rose_palette.png")
	}

	// 4. Apple System Colors Light + Dual-Agent Split View + Theme Picker Popover open
	{
		app, s1, s2 := seedPreviewApp(t, "Apple System Colors Light")
		tt := ui.NewTester(app.view, 1280, 820)
		app.activeID.Set(s1.ID)
		app.splitID.Set(s2.ID)
		app.splitFocused.Set(false)
		app.themePopoverOpen.Set(true)
		savePreviewPNG(t, tt, "/tmp/qcin_preview_light_apple_split.png")
	}
}
