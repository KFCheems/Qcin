package main

import (
	"bytes"
	"encoding/binary"
	"image"
	"image/color"
	"image/png"
	"os"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/egoist/mygo/plugins/terminal"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

func TestEmbeddedAppIcon(t *testing.T) {
	for name, data := range map[string][]byte{
		"dark":  appIconDarkPNG,
		"light": appIconLightPNG,
	} {
		img, err := png.Decode(bytes.NewReader(data))
		if err != nil {
			t.Fatalf("embedded %s app icon is not a valid PNG: %v", name, err)
		}
		if b := img.Bounds(); b.Dx() != 128 || b.Dy() != 128 {
			t.Fatalf("embedded %s app icon = %dx%d, want 128x128", name, b.Dx(), b.Dy())
		}
	}
	if bytes.Equal(appIconDarkPNG, appIconLightPNG) {
		t.Fatal("dark and light app icons must differ")
	}
	if !bytes.Equal(qcinIconPNG(false), appIconLightPNG) || !bytes.Equal(qcinIconPNG(true), appIconDarkPNG) {
		t.Fatal("qcinIconPNG did not select by theme appearance")
	}
	for _, theme := range ghosttyThemePresets {
		dark := paletteForTheme(theme).dark
		want := appIconLightPNG
		if dark {
			want = appIconDarkPNG
		}
		if !bytes.Equal(qcinIconPNG(dark), want) {
			t.Fatalf("theme %q did not select matching icon", theme)
		}
	}
	if qcinLogoSource(false) == nil || qcinLogoSource(true) == nil {
		t.Fatal("qcinLogoSource returned nil")
	}
}

func TestEmbeddedWordmark(t *testing.T) {
	if bytes.Equal(appWordmarkLightPNG, appWordmarkDarkPNG) {
		t.Fatal("light and dark wordmarks must differ")
	}
	for name, data := range map[string][]byte{"light": appWordmarkLightPNG, "dark": appWordmarkDarkPNG} {
		img, err := png.Decode(bytes.NewReader(data))
		if err != nil {
			t.Fatalf("%s wordmark is not a valid PNG: %v", name, err)
		}
		b := img.Bounds()
		if b.Dx() != 728 || b.Dy() != 330 {
			t.Fatalf("%s wordmark = %dx%d, want 728x330", name, b.Dx(), b.Dy())
		}
	}
	if qcinWordmarkSource(false) == nil || qcinWordmarkSource(true) == nil {
		t.Fatal("qcinWordmarkSource returned nil")
	}
	if qcinWordmarkSource(false) == qcinWordmarkSource(true) {
		t.Fatal("wordmark should switch with theme appearance")
	}
}

func TestPlatformPathsAndDockIcon(t *testing.T) {
	if base, err := os.UserConfigDir(); err == nil && base != "" {
		if got, want := appConfigDir(), filepath.Join(base, "qcin"); got != want {
			t.Fatalf("appConfigDir() = %q, want %q", got, want)
		}
		if got, want := defaultGUIPrefsPath(), filepath.Join(base, "qcin", "gui.json"); got != want {
			t.Fatalf("defaultGUIPrefsPath() = %q, want %q", got, want)
		}
	}
	if home, err := os.UserHomeDir(); err == nil && home != "" {
		want := filepath.Join(home, "Space")
		for _, in := range []string{"~/Space", `~\Space`} {
			if got := expandTilde(in); got != want {
				t.Fatalf("expandTilde(%q) = %q, want %q", in, got, want)
			}
		}
		if got := shortPath(home); got != "~" {
			t.Fatalf("shortPath(home) = %q, want ~", got)
		}
	}
	for name, data := range map[string][]byte{"light": qcinDockIconPNG(false), "dark": qcinDockIconPNG(true)} {
		cfg, err := png.DecodeConfig(bytes.NewReader(data))
		if err != nil || cfg.Width != 512 || cfg.Height != 512 {
			t.Fatalf("%s dock icon invalid: %dx%d err=%v", name, cfg.Width, cfg.Height, err)
		}
	}
	if appMenuAccelerator("Alt+K") == "" {
		t.Fatal("menu accelerator should not be empty")
	}
}

func TestDensityScalingAndLabels(t *testing.T) {
	if densityFactor(50) != 1 {
		t.Fatalf("default density factor = %v, want 1", densityFactor(50))
	}
	if densityFactor(1) >= 1 || densityFactor(100) <= 1 {
		t.Fatalf("unexpected density range: %v .. %v", densityFactor(1), densityFactor(100))
	}
	if densityLabel(10) != "紧凑" || densityLabel(50) != "标准" || densityLabel(90) != "宽松" {
		t.Fatal("unexpected density labels")
	}
	app := newQcinApp(defaultQcinConfig())
	if got := app.scaled(100); got != 100 {
		t.Fatalf("default scaled(100)=%v, want 100", got)
	}
	app.density.Set(100)
	if got := app.scaled(100); got < 119.9 || got > 120.1 {
		t.Fatalf("spacious scaled(100)=%v, want 120", got)
	}
	app.resetPreferences()
	if app.density.Peek() != defaultDensity {
		t.Fatalf("density after reset = %v, want %v", app.density.Peek(), defaultDensity)
	}
}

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

func TestThemesIncludeLightAndDarkAndMatchGhostty(t *testing.T) {
	if len(ghosttyThemePresets) == 0 {
		t.Fatal("expected theme presets")
	}
	var lightCount, darkCount int
	for _, name := range ghosttyThemePresets {
		p := paletteForTheme(name)
		if p.dark {
			darkCount++
		} else {
			lightCount++
		}
		th, err := terminal.GhosttyTheme(name)
		if err != nil || th == nil {
			t.Errorf("terminal.GhosttyTheme(%q) failed: %v", name, err)
			continue
		}
		// Palette appearance must agree with the Ghostty background brightness.
		bg := th.Background
		lum := 0.299*float32(bg.R) + 0.587*float32(bg.G) + 0.114*float32(bg.B)
		if p.dark != (lum < 128) {
			t.Errorf("theme %q palette.dark=%v, background luminance=%.1f", name, p.dark, lum)
		}
		mt := mygoThemeFor(name)
		if mt.Dark != p.dark {
			t.Errorf("mygoThemeFor(%q).Dark=%v, want %v", name, mt.Dark, p.dark)
		}
		if got := themeAppearanceLabel(name); got != map[bool]string{true: "深色", false: "浅色"}[p.dark] {
			t.Errorf("themeAppearanceLabel(%q) = %q", name, got)
		}
		if paletteTag(name) == "" {
			t.Errorf("theme %q has no tag", name)
		}
	}
	if lightCount == 0 || darkCount == 0 {
		t.Fatalf("expected both light and dark themes, got %d light and %d dark", lightCount, darkCount)
	}
	if len(themePresetsForAppearance(false)) != lightCount || len(themePresetsForAppearance(true)) != darkCount {
		t.Fatal("themePresetsForAppearance counts do not match presets")
	}

	// Dark themes from config are accepted; unknown names fall back safely.
	cfg := defaultQcinConfig()
	cfg.Theme = "Catppuccin Mocha"
	app := newQcinApp(cfg)
	if app.themeName.Peek() != "Catppuccin Mocha" {
		t.Fatalf("expected dark theme Catppuccin Mocha, got %q", app.themeName.Peek())
	}
	if !app.themeTabDark.Peek() {
		t.Fatal("expected dark theme to open dark appearance tab")
	}
	cfg.Theme = "Not A Theme"
	app = newQcinApp(cfg)
	if app.themeName.Peek() != defaultThemeName {
		t.Fatalf("expected invalid theme fallback to %q, got %q", defaultThemeName, app.themeName.Peek())
	}
}

func TestPiThemeAndTerminalEnvFollowAppearance(t *testing.T) {
	cfg := defaultQcinConfig()
	pi := cfg.Harness("pi")
	if got := piThemeArgs("pi", pi); len(got) != 2 || got[0] != "--use-theme" || got[1] != "system" {
		t.Fatalf("pi launch args = %#v, want --use-theme system", got)
	}
	if got := piThemeArgs("custom", HarnessConfig{Cmd: "pi"}); len(got) != 2 {
		t.Fatalf("pi command without harness name should adapt, got %#v", got)
	}
	explicit := pi
	explicit.ExtraArgs = []string{"--use-theme", "codex-vivid"}
	if got := piThemeArgs("pi", explicit); got != nil {
		t.Fatalf("explicit --use-theme should win, got %#v", got)
	}
	explicit.ExtraArgs = []string{"--use-theme=dark"}
	if got := piThemeArgs("pi", explicit); got != nil {
		t.Fatalf("explicit --use-theme= should win, got %#v", got)
	}
	if got := piThemeArgs("claude", cfg.Harness("claude")); got != nil {
		t.Fatalf("non-pi harness should not receive pi theme args, got %#v", got)
	}
	if env := terminalEnvForTheme(defaultThemeName); len(env) != 1 || env[0] != "COLORFGBG=0;15" {
		t.Fatalf("light terminal env = %#v", env)
	}
	if env := terminalEnvForTheme("Catppuccin Mocha"); len(env) != 1 || env[0] != "COLORFGBG=15;0" {
		t.Fatalf("dark terminal env = %#v", env)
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
	// Dark themes use the light OpenCode mark and brighter brand tokens.
	if harnessBrandSVGFor("opencode", true) == harnessBrandSVGFor("opencode", false) {
		t.Fatal("OpenCode dark-theme logo should differ from light-theme logo")
	}
	dark := paletteForTheme("Catppuccin Mocha")
	if !dark.dark {
		t.Fatal("Catppuccin Mocha palette must be dark")
	}
	b := harnessStyle(dark, "opencode")
	if b.Primary == harnessStyle(p, "opencode").Primary {
		t.Fatal("dark harness style should brighten brand primary")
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

func TestPromptTemplateLauncherAppendAndFocus(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)
	ext := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{
		Name: "beta", Title: "Beta Agent", Harness: "claude",
		CustomPath: "/tmp/beta-proj", LastActiveAt: time.Now().Unix() - 10,
	})
	app.sessions.Set([]*Session{ext})

	tt := ui.NewTester(app.view, 1280, 820)

	if err := tt.Focus("启动会话"); err != nil {
		t.Fatalf("focus launch button failed: %v", err)
	}

	// Harness selector and recent directory chips keep keyboard focus too.
	if err := tt.Click("CLI claude"); err != nil {
		t.Fatalf("click harness selector failed: %v", err)
	}
	if !tt.Focused("启动会话") {
		t.Fatal("harness selector click stole keyboard focus")
	}
	if err := tt.Click("beta-proj"); err != nil {
		t.Fatalf("click recent directory chip failed: %v", err)
	}
	if app.draftDir.Peek() != "/tmp/beta-proj" {
		t.Fatalf("expected recent directory selected, got %q", app.draftDir.Peek())
	}
	if !tt.Focused("启动会话") {
		t.Fatal("recent directory chip click stole keyboard focus")
	}

	// One click populates an empty draft.
	if err := tt.Click("极速轻量"); err != nil {
		t.Fatalf("click first prompt starter failed: %v", err)
	}
	if got := app.draftPrompt.Peek(); got != promptStarters[0].Prompt {
		t.Fatalf("expected first template in empty draft, got %q", got)
	}
	if !tt.Focused("启动会话") {
		t.Fatal("prompt starter click stole keyboard focus")
	}

	// Another click appends with a blank line instead of replacing.
	if err := tt.Click("原生重写"); err != nil {
		t.Fatalf("click second prompt starter failed: %v", err)
	}
	want := promptStarters[0].Prompt + "\n\n" + promptStarters[1].Prompt
	if got := app.draftPrompt.Peek(); got != want {
		t.Fatalf("expected appended prompt, got %q want %q", got, want)
	}

	// Clicking an already-inserted template does not duplicate it.
	if err := tt.Click("极速轻量"); err != nil {
		t.Fatalf("click duplicate prompt starter failed: %v", err)
	}
	if got := app.draftPrompt.Peek(); got != want {
		t.Fatalf("duplicate template changed draft: got %q want %q", got, want)
	}

	// Existing user draft text is preserved and extended.
	app.draftPrompt.Set("保留草稿")
	tt.Frame()
	if err := tt.Click("精简去冗"); err != nil {
		t.Fatalf("click prompt starter with existing draft failed: %v", err)
	}
	want = "保留草稿\n\n" + promptStarters[2].Prompt
	if got := app.draftPrompt.Peek(); got != want {
		t.Fatalf("expected appended custom draft, got %q want %q", got, want)
	}
	if !tt.Focused("启动会话") {
		t.Fatal("prompt starter click moved keyboard focus")
	}

	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("untracked signal reads: %v", u)
	}
	if se := tt.StaticEffects(); len(se) > 0 {
		t.Errorf("static effects: %v", se)
	}
}

func TestPromptTemplatePopoverHeadlessNilSafe(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)

	s1 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "alpha", Title: "Alpha Agent", Harness: "pi", LastActiveAt: time.Now().Unix()})
	app.sessions.Set([]*Session{s1})
	app.activeID.Set(s1.ID)
	app.promptMenuOpen.Set(true)

	tt := ui.NewTester(func() {
		var anchor ui.Element
		ui.Column().Style(s.Width(200), s.Height(120), s.Gap(8)).Children(func() {
			ui.ButtonBase().Label("焦点锚点").OnClick(func() {}).Children(func() {
				ui.Text("…")
			})
			app.promptMenuTrigger(&anchor)
		})
		app.promptTemplatePopover(anchor)
	}, 800, 600)

	if err := tt.Focus("焦点锚点"); err != nil {
		t.Fatalf("focus anchor button failed: %v", err)
	}
	for _, st := range promptStarters {
		if _, ok := tt.AccessNamed("模板 " + st.Label); !ok {
			t.Fatalf("expected prompt template row %q", "模板 "+st.Label)
		}
	}
	if !tt.HasText(promptPreview(promptStarters[0].Prompt, 26)) {
		t.Fatalf("expected truncated prompt preview in popover")
	}

	// No live terminal: click is nil-safe, closes the popover and does not panic.
	if err := tt.Click("模板 原生重写"); err != nil {
		t.Fatalf("click prompt template row failed: %v", err)
	}
	if app.promptMenuOpen.Peek() {
		t.Fatal("expected prompt template popover to close after row click")
	}
	if !tt.Focused("焦点锚点") {
		t.Fatal("template row click stole keyboard focus from the previous control")
	}

	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("untracked signal reads: %v", u)
	}
	if se := tt.StaticEffects(); len(se) > 0 {
		t.Errorf("static effects: %v", se)
	}
}

func TestPromptMenuClosesOnScopeChange(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)

	now := time.Now().Unix()
	s1 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "alpha", Title: "Alpha Agent", Harness: "pi", LastActiveAt: now})
	s2 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "beta", Title: "Beta Agent", Harness: "claude", LastActiveAt: now - 10})
	app.sessions.Set([]*Session{s1, s2})
	app.activeID.Set(s1.ID)

	tt := ui.NewTester(app.view, 1280, 820)

	// Dormant session (no live terminal) must not show the floating trigger.
	if _, ok := tt.AccessNamed("提示词模板"); ok {
		t.Fatal("dormant session should not expose prompt template trigger")
	}

	// Alt+J must leave the menu closed for a dormant session without a terminal.
	tt.Key(ui.Alt, ui.KeyJ)
	if app.promptMenuOpen.Peek() {
		t.Fatal("Alt+J should not open prompt menu for a dormant session")
	}

	app.promptMenuOpen.Set(true)
	tt.Frame()
	app.activeID.Set("")
	tt.Frame()
	if app.promptMenuOpen.Peek() {
		t.Fatal("prompt menu should close when active session goes to launcher")
	}

	app.activeID.Set(s1.ID)
	app.promptMenuOpen.Set(true)
	tt.Frame()
	app.activeID.Set(s2.ID)
	tt.Frame()
	if app.promptMenuOpen.Peek() {
		t.Fatal("prompt menu should close when active session switches")
	}

	app.activeID.Set(s1.ID)
	app.splitID.Set(s2.ID)
	app.promptMenuOpen.Set(true)
	tt.Frame()
	app.splitFocused.Set(true)
	tt.Frame()
	if app.promptMenuOpen.Peek() {
		t.Fatal("prompt menu should close when split focus changes")
	}

	app.promptMenuOpen.Set(true)
	tt.Frame()
	app.splitID.Set("")
	tt.Frame()
	if app.promptMenuOpen.Peek() {
		t.Fatal("prompt menu should close when split closes")
	}

	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("untracked signal reads: %v", u)
	}
	if se := tt.StaticEffects(); len(se) > 0 {
		t.Errorf("static effects: %v", se)
	}
}

func TestPromptMenuClosesWhenTerminalGoesDormant(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)

	s1 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "alpha", Title: "Alpha Agent", Harness: "pi", LastActiveAt: time.Now().Unix()})
	s1.Term.Set(&terminal.Terminal{})
	app.sessions.Set([]*Session{s1})
	app.activeID.Set(s1.ID)

	tt := ui.NewTester(func() {
		app.watchPromptMenuScope()
	}, 100, 100)

	app.promptMenuOpen.Set(true)
	tt.Frame()
	if !app.promptMenuOpen.Peek() {
		t.Fatal("prompt menu should stay open while focused terminal stays live")
	}

	s1.Term.Set(nil)
	tt.Frame()
	if app.promptMenuOpen.Peek() {
		t.Fatal("prompt menu should close when focused terminal goes dormant")
	}

	s1.Term.Set(&terminal.Terminal{})
	app.promptMenuOpen.Set(true)
	tt.Frame()
	s1.Term.Set(&terminal.Terminal{})
	tt.Frame()
	if app.promptMenuOpen.Peek() {
		t.Fatal("prompt menu should close when focused terminal target changes")
	}

	if u := tt.Untracked(); len(u) > 0 {
		t.Errorf("untracked signal reads: %v", u)
	}
	if se := tt.StaticEffects(); len(se) > 0 {
		t.Errorf("static effects: %v", se)
	}
}

func TestAppShortcutDispatcher(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)

	s1 := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "alpha", Title: "Alpha Agent", Harness: "pi", LastActiveAt: time.Now().Unix()})
	s1.Term.Set(&terminal.Terminal{})
	app.sessions.Set([]*Session{s1})
	app.activeID.Set(s1.ID)

	if app.handleAppShortcut(ui.Ctrl, ui.KeyJ) {
		t.Fatal("Ctrl+J must pass through to the CLI")
	}
	if app.handleAppShortcut(ui.Alt, ui.KeyZ) {
		t.Fatal("unrelated Alt+Z must pass through to the CLI")
	}
	if app.handleAppShortcut(ui.Alt|ui.Shift, ui.KeyJ) {
		t.Fatal("Alt+Shift+J must not trigger reserved app shortcut")
	}
	if app.handleAppShortcut(0, ui.KeyEscape) {
		t.Fatal("Escape must pass through when prompt menu is closed")
	}
	if app.handleAppShortcut(ui.Ctrl, ui.KeyEscape) {
		t.Fatal("Ctrl+Escape must pass through to the CLI")
	}
	if !app.handleAppShortcut(ui.Alt, ui.KeyJ) {
		t.Fatal("Alt+J should be handled")
	}
	if !app.promptMenuOpen.Peek() {
		t.Fatal("Alt+J dispatcher should toggle prompt menu")
	}
	if app.handleAppShortcut(ui.Ctrl, ui.KeyEscape) {
		t.Fatal("Ctrl+Escape must not be consumed while prompt menu is open")
	}
	if !app.promptMenuOpen.Peek() {
		t.Fatal("Ctrl+Escape should not close prompt menu")
	}
	if !app.handleAppShortcut(0, ui.KeyEscape) {
		t.Fatal("plain Escape should be consumed while prompt menu is open")
	}
	if app.promptMenuOpen.Peek() {
		t.Fatal("plain Escape should close prompt menu")
	}
	if app.handleAppShortcut(0, ui.KeyEscape) {
		t.Fatal("plain Escape must pass through after prompt menu closes")
	}
	if !app.handleAppShortcut(ui.Alt, ui.KeyB) {
		t.Fatal("Alt+B should be handled")
	}
	if app.sidebarOpen.Peek() {
		t.Fatal("Alt+B dispatcher should toggle sidebar")
	}
	if !app.handleAppShortcut(ui.Alt, ui.KeyK) {
		t.Fatal("Alt+K should be handled")
	}
	if !app.cmdOpen.Peek() {
		t.Fatal("Alt+K dispatcher should open command palette")
	}

	app.activeID.Set("")
	app.promptMenuOpen.Set(false)
	if !app.handleAppShortcut(ui.Alt, ui.KeyJ) {
		t.Fatal("Alt+J should still be consumed as a reserved shortcut")
	}
	if app.promptMenuOpen.Peek() {
		t.Fatal("Alt+J should be a no-op without an active session")
	}
}

func TestAppendPromptTemplate(t *testing.T) {
	tmpl := promptStarters[0].Prompt
	other := promptStarters[1].Prompt
	cases := []struct {
		name  string
		draft string
		tmpl  string
		want  string
	}{
		{"empty", "", tmpl, tmpl},
		{"whitespace only", " \n\t\n", tmpl, tmpl},
		{"normal append", "现有草稿", tmpl, "现有草稿\n\n" + tmpl},
		{"trailing newline trimmed", "保留草稿\n\n", tmpl, "保留草稿\n\n" + tmpl},
		{"duplicate unchanged", "前缀\n\n" + tmpl + "\n\n", tmpl, "前缀\n\n" + tmpl + "\n\n"},
		{"different template appended", tmpl, other, tmpl + "\n\n" + other},
	}
	for _, tc := range cases {
		if got := appendPromptTemplate(tc.draft, tc.tmpl); got != tc.want {
			t.Errorf("%s: appendPromptTemplate(%q, %q) = %q, want %q", tc.name, tc.draft, tc.tmpl, got, tc.want)
		}
	}
}

func TestPromptPreview(t *testing.T) {
	cases := []struct {
		name     string
		text     string
		maxRunes int
		want     string
	}{
		{"first line", "第一行\n第二行", 20, "第一行"},
		{"leading newlines", "\n\n  实际内容\n后续", 20, "实际内容"},
		{"cjk emoji boundary", "你好世界😀abc", 5, "你好世界😀…"},
		{"max zero returns full line", "第一行\n第二行", 0, "第一行"},
		{"negative max returns full line", "第一行\n第二行", -1, "第一行"},
		{"trim empty", " \n\t", 20, ""},
	}
	for _, tc := range cases {
		if got := promptPreview(tc.text, tc.maxRunes); got != tc.want {
			t.Errorf("%s: promptPreview(%q, %d) = %q, want %q", tc.name, tc.text, tc.maxRunes, got, tc.want)
		}
	}
}

func TestGUIPrefsRoundTrip(t *testing.T) {
	path := filepath.Join(t.TempDir(), "qcin", "gui.json")
	want := GUIPrefs{Theme: "TokyoNight Day", FontSize: 15, SidebarWidth: 300, Density: 72}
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

	// Settings dialog: discoverable header button, theme/font controls, defaults, close
	if err := tt.Click("打开设置"); err != nil {
		t.Fatalf("open settings failed: %v", err)
	}
	if !app.settingsOpen.Peek() {
		t.Fatalf("expected settings dialog open")
	}
	if err := tt.Click("设置主题 Nord Light"); err != nil {
		t.Fatalf("select theme in settings failed: %v", err)
	}
	if app.themeName.Peek() != "Nord Light" {
		t.Fatalf("expected Nord Light from settings, got %s", app.themeName.Peek())
	}
	if err := tt.Click("设置增大字体"); err != nil {
		t.Fatalf("settings font zoom in failed: %v", err)
	}
	if app.fontSize.Peek() != defaultTermFontSize+1 {
		t.Fatalf("expected settings font size %v, got %v", defaultTermFontSize+1, app.fontSize.Peek())
	}
	if err := tt.Click("设置重置字体"); err != nil {
		t.Fatalf("settings font reset failed: %v", err)
	}
	if app.fontSize.Peek() != defaultTermFontSize {
		t.Fatalf("expected settings reset font %v, got %v", defaultTermFontSize, app.fontSize.Peek())
	}
	app.density.Set(85)
	if err := tt.Click("恢复默认设置"); err != nil {
		t.Fatalf("reset defaults failed: %v", err)
	}
	if app.themeName.Peek() != defaultThemeName || app.fontSize.Peek() != defaultTermFontSize || app.density.Peek() != defaultDensity {
		t.Fatalf("expected defaults after reset, got theme=%s font=%v density=%v", app.themeName.Peek(), app.fontSize.Peek(), app.density.Peek())
	}
	if err := tt.Click("完成设置"); err != nil {
		t.Fatalf("close settings failed: %v", err)
	}
	if app.settingsOpen.Peek() {
		t.Fatalf("expected settings dialog closed")
	}

	// Dark theme flow: appearance tab switches the visible preset list; selection
	// updates UI palette, window icon and persists across settings.
	if err := tt.Click("切换主题"); err != nil {
		t.Fatalf("open theme popover for dark theme failed: %v", err)
	}
	if err := tt.Click("主题分组 深色"); err != nil {
		t.Fatalf("switch to dark theme tab failed: %v", err)
	}
	if !app.themeTabDark.Peek() {
		t.Fatal("expected dark appearance tab active")
	}
	if err := tt.Click("主题 Catppuccin Mocha"); err != nil {
		t.Fatalf("select dark theme failed: %v", err)
	}
	if app.themeName.Peek() != "Catppuccin Mocha" {
		t.Fatalf("expected Catppuccin Mocha, got %q", app.themeName.Peek())
	}
	if p := app.pal(); !p.dark {
		t.Fatal("expected dark palette after selecting dark theme")
	}
	if mt := mygoThemeFor("Catppuccin Mocha"); !mt.Dark {
		t.Fatal("expected dark mygo theme")
	}
	if err := tt.Click("打开设置"); err != nil {
		t.Fatalf("open settings for dark theme failed: %v", err)
	}
	if err := tt.Click("设置主题 TokyoNight"); err != nil {
		t.Fatalf("select another dark theme in settings failed: %v", err)
	}
	if app.themeName.Peek() != "TokyoNight" {
		t.Fatalf("expected TokyoNight, got %q", app.themeName.Peek())
	}
	if err := tt.Click("恢复默认设置"); err != nil {
		t.Fatalf("reset from dark theme failed: %v", err)
	}
	if app.themeName.Peek() != defaultThemeName || app.themeTabDark.Peek() {
		t.Fatalf("expected light default after reset, got %q tabDark=%v", app.themeName.Peek(), app.themeTabDark.Peek())
	}
	if err := tt.Click("完成设置"); err != nil {
		t.Fatalf("close settings after dark flow failed: %v", err)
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
	if !tt.HasText("切换主题：Nord Light") || !tt.HasText("切换主题：Nord") {
		t.Fatalf("expected Nord light and dark theme entries in command palette")
	}
	app.cmdQuery.Set("深色")
	tt.Frame()
	if !tt.HasText("切换主题：Catppuccin Mocha") {
		t.Fatalf("expected dark theme entries when searching 深色, texts: %q", tt.Texts())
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

func TestDetectGitRoot(t *testing.T) {
	base := t.TempDir()
	repo := filepath.Join(base, "repo")
	if err := os.MkdirAll(filepath.Join(repo, ".git"), 0o755); err != nil {
		t.Fatal(err)
	}
	nested := filepath.Join(repo, "src", "pkg")
	if err := os.MkdirAll(nested, 0o755); err != nil {
		t.Fatal(err)
	}
	if got := detectGitRoot(nested); got != repo {
		t.Fatalf("detectGitRoot(nested) = %q, want %q", got, repo)
	}
	plain := filepath.Join(base, "plain")
	if err := os.MkdirAll(plain, 0o755); err != nil {
		t.Fatal(err)
	}
	if got := detectGitRoot(plain); got != "" {
		t.Fatalf("detectGitRoot(plain) = %q, want empty", got)
	}
	if got := detectGitRoot(""); got != "" {
		t.Fatalf("detectGitRoot(empty) = %q, want empty", got)
	}
	worktree := filepath.Join(base, "worktree")
	if err := os.MkdirAll(worktree, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(worktree, ".git"), []byte("gitdir: /tmp/elsewhere\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if got := detectGitRoot(worktree); got != worktree {
		t.Fatalf("detectGitRoot(worktree) = %q, want %q", got, worktree)
	}
}

func TestProjectGroupsSeparateGitReposFromChats(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)

	repoA := filepath.Join(t.TempDir(), "repo-a")
	repoB := filepath.Join(t.TempDir(), "repo-b")
	for _, dir := range []string{filepath.Join(repoA, ".git"), filepath.Join(repoA, "sub"), filepath.Join(repoB, ".git")} {
		if err := os.MkdirAll(dir, 0o755); err != nil {
			t.Fatal(err)
		}
	}
	plain := t.TempDir()
	sessions := []*Session{
		newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "a1", Title: "A1", CustomPath: repoA}),
		newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "chat1", Title: "Chat 1", CustomPath: plain}),
		newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "a2", Title: "A2", CustomPath: filepath.Join(repoA, "sub")}),
		newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "b1", Title: "B1", CustomPath: repoB}),
		newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "chat2", Title: "Chat 2", CustomPath: t.TempDir()}),
	}
	app.sessions.Set(sessions)

	rootOf := func(s *Session) string { return s.GitRoot.Peek() }
	// Detect GitRoot is computed at session creation; nested path must map to repoA.
	if sessions[2].GitRoot.Peek() != repoA {
		t.Fatalf("nested session root = %q, want %q", sessions[2].GitRoot.Peek(), repoA)
	}
	groups, chats := partitionSessions(sessions, rootOf)
	if len(groups) != 2 {
		t.Fatalf("project groups = %d, want 2: %#v", len(groups), groups)
	}
	if groups[0].Root != repoA || groups[0].Name != "repo-a" || len(groups[0].Sessions) != 2 {
		t.Fatalf("unexpected group 0: %#v", groups[0])
	}
	if groups[1].Root != repoB || len(groups[1].Sessions) != 1 {
		t.Fatalf("unexpected group 1: %#v", groups[1])
	}
	if len(chats) != 2 || chats[0].ID != "chat1" || chats[1].ID != "chat2" {
		t.Fatalf("unexpected chats: %#v", chats)
	}
	ordered := orderSessionsForDisplay(sessions, rootOf)
	var ids []string
	for _, s := range ordered {
		ids = append(ids, s.ID)
	}
	want := []string{"a1", "a2", "b1", "chat1", "chat2"}
	if len(ids) != len(want) {
		t.Fatalf("ordered ids = %v, want %v", ids, want)
	}
	for i := range want {
		if ids[i] != want[i] {
			t.Fatalf("ordered ids = %v, want %v", ids, want)
		}
	}
}

func TestProjectGroupCollapseInSidebar(t *testing.T) {
	cfg := defaultQcinConfig()
	cfg.WorkspaceDir = t.TempDir()
	app := newQcinApp(cfg)

	repo := filepath.Join(t.TempDir(), "qcin-repo")
	if err := os.MkdirAll(filepath.Join(repo, ".git"), 0o755); err != nil {
		t.Fatal(err)
	}
	proj := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "proj-sess", Title: "Alpha Project Session", CustomPath: repo, Harness: "pi"})
	chat := newSessionFromMeta(cfg.WorkspaceDir, SessionMeta{Name: "chat-sess", Title: "Beta Chat", CustomPath: t.TempDir(), Harness: "pi"})
	app.sessions.Set([]*Session{proj, chat})

	tt := ui.NewTester(app.view, 1280, 820)
	if !tt.HasText("项目组") || !tt.HasText("普通对话") {
		t.Fatalf("expected project/chat sections, got %q", tt.Texts())
	}
	if !tt.HasText("Alpha Project Session") || !tt.HasText("Beta Chat") {
		t.Fatalf("expected both session rows, got %q", tt.Texts())
	}

	if err := tt.Click("项目组 qcin-repo"); err != nil {
		t.Fatalf("click project group header failed: %v", err)
	}
	tt.Frame()
	if !slices.Contains(app.collapsedProject.Peek(), repo) {
		t.Fatalf("expected project collapsed, got %v", app.collapsedProject.Peek())
	}
	if tt.HasText("Alpha Project Session") {
		t.Fatalf("collapsed project should hide its session; texts=%q", tt.Texts())
	}
	if !tt.HasText("Beta Chat") {
		t.Fatalf("ordinary chat should remain visible; texts=%q", tt.Texts())
	}

	// Expanding the group restores its session rows.
	app.toggleProjectGroup(repo)
	tt.Frame()
	if !tt.HasText("Alpha Project Session") {
		t.Fatalf("expanded project should show session; texts=%q", tt.Texts())
	}
}

func makeTestPNG(t *testing.T, w, h int) []byte {
	t.Helper()
	img := image.NewRGBA(image.Rect(0, 0, w, h))
	for y := 0; y < h; y++ {
		for x := 0; x < w; x++ {
			img.SetRGBA(x, y, color.RGBA{R: uint8(x * 7), G: uint8(y * 5), B: 120, A: 255})
		}
	}
	var buf bytes.Buffer
	if err := png.Encode(&buf, img); err != nil {
		t.Fatal(err)
	}
	return buf.Bytes()
}

func writeTestProjectFile(t *testing.T, path string, data []byte) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, data, 0o644); err != nil {
		t.Fatal(err)
	}
}

func makeTestICO(pngData []byte) []byte {
	var buf bytes.Buffer
	buf.Write([]byte{0, 0, 1, 0})
	_ = binary.Write(&buf, binary.LittleEndian, uint16(1))
	entry := make([]byte, 16)
	// 64x64, 32-bit, one image at offset 22.
	entry[0], entry[1] = 64, 64
	binary.LittleEndian.PutUint16(entry[4:6], 1)
	binary.LittleEndian.PutUint16(entry[6:8], 32)
	binary.LittleEndian.PutUint32(entry[8:12], uint32(len(pngData)))
	binary.LittleEndian.PutUint32(entry[12:16], 22)
	buf.Write(entry)
	buf.Write(pngData)
	return buf.Bytes()
}

func makeTestICNS(pngData []byte) []byte {
	var buf bytes.Buffer
	buf.WriteString("icns")
	_ = binary.Write(&buf, binary.BigEndian, uint32(16+len(pngData)))
	buf.WriteString("ic07")
	_ = binary.Write(&buf, binary.BigEndian, uint32(8+len(pngData)))
	buf.Write(pngData)
	return buf.Bytes()
}

func TestProjectIconDiscoveryMatchesProjectConventions(t *testing.T) {
	pngData := makeTestPNG(t, 64, 64)
	svgData := []byte(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="#123456"/></svg>`)

	t.Run("resources icon", func(t *testing.T) {
		root := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root, "resources/icon.png"), pngData)
		res := discoverProjectIcon(root)
		if res == nil || res.Path != filepath.Join(root, "resources/icon.png") || res.Source == nil {
			t.Fatalf("unexpected resources icon result: %#v", res)
		}
	})
	t.Run("apple touch beats nested favicon", func(t *testing.T) {
		root := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root, "docs/apple-touch-icon.png"), pngData)
		writeTestProjectFile(t, filepath.Join(root, "docs/favicon.ico"), makeTestICO(pngData))
		res := discoverProjectIcon(root)
		want := filepath.Join(root, "docs/apple-touch-icon.png")
		if res == nil || res.Path != want {
			t.Fatalf("unexpected icon: %#v, want %s", res, want)
		}
	})
	t.Run("root favicon beats deeper web icon", func(t *testing.T) {
		root := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root, "favicon.svg"), svgData)
		writeTestProjectFile(t, filepath.Join(root, "site/public/apple-touch-icon.png"), pngData)
		res := discoverProjectIcon(root)
		if res == nil || res.Path != filepath.Join(root, "favicon.svg") {
			t.Fatalf("unexpected icon: %#v", res)
		}
	})
	t.Run("tier zero app dir beats root web icon", func(t *testing.T) {
		root := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root, "favicon.svg"), svgData)
		writeTestProjectFile(t, filepath.Join(root, "src-tauri/icons/icon.svg"), svgData)
		res := discoverProjectIcon(root)
		if res == nil || res.Path != filepath.Join(root, "src-tauri/icons/icon.svg") {
			t.Fatalf("unexpected icon: %#v", res)
		}
	})
	t.Run("favicon ico and icns decode", func(t *testing.T) {
		root := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root, "docs/favicon.ico"), makeTestICO(pngData))
		res := discoverProjectIcon(root)
		if res == nil || res.Path != filepath.Join(root, "docs/favicon.ico") || res.Source == nil {
			t.Fatalf("unexpected ico icon: %#v", res)
		}
		root2 := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root2, "packaging/icon.icns"), makeTestICNS(pngData))
		res = discoverProjectIcon(root2)
		if res == nil || res.Path != filepath.Join(root2, "packaging/icon.icns") || res.Source == nil {
			t.Fatalf("unexpected icns icon: %#v", res)
		}
	})
	t.Run("appiconset picks smallest at least 256", func(t *testing.T) {
		root := t.TempDir()
		dir := filepath.Join(root, "Assets.xcassets/AppIcon.appiconset")
		writeTestProjectFile(t, filepath.Join(dir, "small.png"), makeTestPNG(t, 64, 64))
		writeTestProjectFile(t, filepath.Join(dir, "mid.png"), makeTestPNG(t, 256, 256))
		writeTestProjectFile(t, filepath.Join(dir, "big.png"), makeTestPNG(t, 512, 512))
		res := discoverProjectIcon(root)
		if res == nil || res.Path != filepath.Join(dir, "mid.png") {
			t.Fatalf("unexpected appiconset icon: %#v", res)
		}
	})
	t.Run("windows folder picks nearest 128", func(t *testing.T) {
		root := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root, "resources/windows/icon-32.png"), pngData)
		writeTestProjectFile(t, filepath.Join(root, "resources/windows/icon-96.png"), pngData)
		res := discoverProjectIcon(root)
		if res == nil || res.Path != filepath.Join(root, "resources/windows/icon-96.png") {
			t.Fatalf("unexpected windows icon: %#v", res)
		}
	})
	t.Run("icon composer bundle", func(t *testing.T) {
		root := t.TempDir()
		writeTestProjectFile(t, filepath.Join(root, "AppIcon.icon/icon.json"), []byte(`{"groups":[{"layers":[{"image-name":"logo.svg"}]}]}`))
		writeTestProjectFile(t, filepath.Join(root, "AppIcon.icon/Assets/logo.svg"), svgData)
		res := discoverProjectIcon(root)
		want := filepath.Join(root, "AppIcon.icon/Assets/logo.svg")
		if res == nil || res.Path != want || res.Source == nil {
			t.Fatalf("unexpected composer icon: %#v", res)
		}
	})
	t.Run("project name matched logo fallback", func(t *testing.T) {
		root := filepath.Join(t.TempDir(), "Sholuna")
		writeTestProjectFile(t, filepath.Join(root, "assets/sholuna.svg"), svgData)
		res := discoverProjectIcon(root)
		want := filepath.Join(root, "assets/sholuna.svg")
		if res == nil || res.Path != want || res.Source == nil {
			t.Fatalf("unexpected name-matched logo: %#v, want %s", res, want)
		}
	})
	t.Run("repo name match wins tie", func(t *testing.T) {
		root := filepath.Join(t.TempDir(), "acme")
		writeTestProjectFile(t, filepath.Join(root, "apps/desktop/assets/icon.icns"), makeTestICNS(pngData))
		writeTestProjectFile(t, filepath.Join(root, "apps/sketch/assets/Acme.icon/icon.json"), []byte(`{"groups":[{"layers":[{"image-name":"m.svg"}]}]}`))
		writeTestProjectFile(t, filepath.Join(root, "apps/sketch/assets/Acme.icon/Assets/m.svg"), svgData)
		res := discoverProjectIcon(root)
		want := filepath.Join(root, "apps/sketch/assets/Acme.icon/Assets/m.svg")
		if res == nil || res.Path != want {
			t.Fatalf("unexpected named icon: %#v, want %s", res, want)
		}
	})
	t.Run("ignored dirs and nested repos", func(t *testing.T) {
		root := t.TempDir()
		for _, rel := range []string{
			"tools/sub/favicon.svg",
			"research/exp/favicon.svg",
			"node_modules/pkg/favicon.svg",
			"src/components/icon.svg",
			".hidden/favicon.svg",
			"a/b/c/d/icon.icns",
		} {
			writeTestProjectFile(t, filepath.Join(root, rel), svgData)
		}
		if res := discoverProjectIcon(root); res != nil {
			t.Fatalf("expected ignored project to have no icon, got %s", res.Path)
		}
		nested := t.TempDir()
		writeTestProjectFile(t, filepath.Join(nested, "app/.git/HEAD"), []byte("ref: refs/heads/main\n"))
		writeTestProjectFile(t, filepath.Join(nested, "app/public/favicon.svg"), svgData)
		if res := discoverProjectIcon(nested); res != nil {
			t.Fatalf("nested repo icon should be ignored, got %s", res.Path)
		}
		if err := os.MkdirAll(filepath.Join(nested, ".git"), 0o755); err != nil {
			t.Fatal(err)
		}
		writeTestProjectFile(t, filepath.Join(nested, "site/favicon.svg"), svgData)
		res := discoverProjectIcon(nested)
		if res == nil || res.Path != filepath.Join(nested, "site/favicon.svg") {
			t.Fatalf("root repo should allow its own icon, got %#v", res)
		}
	})
}

func TestProjectIconStoreCachesAndRefreshes(t *testing.T) {
	root := t.TempDir()
	writeTestProjectFile(t, filepath.Join(root, "resources/icon.png"), makeTestPNG(t, 64, 64))
	store := newProjectIconStore()
	sig, start := store.request(root)
	if !start || sig == nil {
		t.Fatal("first request should start a load")
	}
	if _, start := store.request(root); start {
		t.Fatal("second request while loading should not start another load")
	}
	result := discoverProjectIcon(root)
	if result == nil {
		t.Fatal("expected discovered icon")
	}
	store.complete(root, sig, result)
	if sig.Peek() == nil {
		t.Fatal("expected icon signal to hold discovered source")
	}
	if _, start := store.request(root); start {
		t.Fatal("recently checked icon should not reload immediately")
	}
}

func TestProjectLetterFallback(t *testing.T) {
	if got := projectInitial("wps-ai-kit"); got != "W" {
		t.Fatalf("projectInitial(wps-ai-kit) = %q, want W", got)
	}
	if got := projectInitial("fault-desk"); got != "F" {
		t.Fatalf("projectInitial(fault-desk) = %q, want F", got)
	}
	if got := projectInitial("---"); got != "•" {
		t.Fatalf("projectInitial(---) = %q, want bullet", got)
	}
	p := paletteForTheme(defaultThemeName)
	fg1, bg1, border1 := projectTileTone(p, "/tmp/alpha")
	fg2, bg2, border2 := projectTileTone(p, "/tmp/alpha")
	if fg1 != fg2 || bg1 != bg2 || border1 != border2 {
		t.Fatal("project tile tone should be deterministic")
	}
}
