package main

import (
	"image/png"
	"os"
	"testing"
	"time"

	"github.com/egoist/mygo/ui"
)

func TestRenderPreviewPNG(t *testing.T) {
	if os.Getenv("QCIN_RENDER_PREVIEW") == "" {
		t.Skip("set QCIN_RENDER_PREVIEW=1 to render preview")
	}
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)
	now := time.Now().Unix()
	s1 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "qcin-core", Title: "Qcin 架构演进", Harness: "pi", LastActiveAt: now, Pinned: true})
	s1.Status.Set(StatusRunning)
	s1.GitBranch.Set("main")
	s2 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "veora-dsp", Title: "Veora 音频管线优化", Harness: "claude", CustomPath: "/home/kfcheems/workspace/Veora", LastActiveAt: now - 120})
	s2.Status.Set(StatusIdle)
	s2.GitBranch.Set("v2-next")
	s3 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "fault-desk", Title: "青枢护工单联调", Harness: "codex", LastActiveAt: now - 600})
	s3.Status.Set(StatusAttention)
	app.sessions.Set([]*Session{s1, s2, s3})

	img := ui.Render(app.view, 1280, 820, 1)
	f, err := os.Create("/tmp/qcin_gui_preview.png")
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	if err := png.Encode(f, img); err != nil {
		t.Fatal(err)
	}
}
