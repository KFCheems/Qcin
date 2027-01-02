package main

import (
	"time"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

// ghosttyThemePresets holds the light-only Ghostty themes Qcin GUI offers.
var ghosttyThemePresets = []string{
	"Catppuccin Latte",
	"Claude Light",
	"Rose Pine Dawn",
	"TokyoNight Day",
	"Apple System Colors Light",
	"Nord Light",
}

const defaultThemeName = "Catppuccin Latte"

// uiPalette holds semantic surface, glass, glow, typography, and accent tokens
// synchronized with the active light Ghostty terminal theme.
type uiPalette struct {
	dark           bool
	name           string
	tag            string
	frameBg        s.Color
	terminalBg     s.Color
	canvas         s.Color
	sidebar        s.Color
	header         s.Color
	card           s.Color
	input          s.Color
	inputWell      s.Color
	elevated       s.Color
	hover          s.Color
	pressed        s.Color
	border         s.Color
	borderStrong   s.Color
	borderTopLight s.Color
	text           s.Color
	textSecondary  s.Color
	textMuted      s.Color
	accent         s.Color
	accent2        s.Color
	accentHover    s.Color
	accentSoft     s.Color
	accentBorder   s.Color
	accentText     s.Color
	btnFrom        s.Color
	btnTo          s.Color
	btnShadow      s.Color
	cyan           s.Color
	cyanSoft       s.Color
	green          s.Color
	greenSoft      s.Color
	amber          s.Color
	amberSoft      s.Color
	danger         s.Color
	dangerSoft     s.Color
	badgeBg        s.Color
	badgeText      s.Color
	kbdBg          s.Color
	kbdBorder      s.Color
	kbdText        s.Color
	cardGlassTint  s.Color
	modalGlassTint s.Color
	scrim          s.Color
	glowPrimary    s.Color
	glowSecondary  s.Color
	shadowTint     s.Color
}

func paletteForTheme(themeName string) uiPalette {
	switch themeName {
	case "Claude Light":
		return uiPalette{
			dark:           false,
			name:           "Claude Light",
			tag:            "暖纸",
			frameBg:        s.Hex("#EFECE4"),
			terminalBg:     s.Hex("#FAF9F5"),
			canvas:         s.Hex("#FAF9F5"),
			sidebar:        s.Hex("#F1EEE7"),
			header:         s.Hex("#FCFBF8"),
			card:           s.Hex("#FFFFFF"),
			input:          s.Hex("#F3F0E9"),
			inputWell:      s.Hex("#ECE7DC"),
			elevated:       s.Hex("#FFFFFF"),
			hover:          s.RGBA(20, 20, 19, 0.05),
			pressed:        s.RGBA(20, 20, 19, 0.10),
			border:         s.RGBA(20, 20, 19, 0.10),
			borderStrong:   s.RGBA(20, 20, 19, 0.18),
			borderTopLight: s.RGBA(255, 255, 255, 0.95),
			text:           s.Hex("#1D1C1A"),
			textSecondary:  s.Hex("#42403C"),
			textMuted:      s.Hex("#767169"),
			accent:         s.Hex("#C9613F"),
			accent2:        s.Hex("#9B3E28"),
			accentHover:    s.Hex("#B04E2F"),
			accentSoft:     s.RGBA(217, 119, 87, 0.14),
			accentBorder:   s.RGBA(201, 97, 63, 0.38),
			accentText:     s.Hex("#FFFFFF"),
			btnFrom:        s.Hex("#D97757"),
			btnTo:          s.Hex("#B84F35"),
			btnShadow:      s.RGBA(185, 98, 66, 0.30),
			cyan:           s.Hex("#19806B"),
			cyanSoft:       s.RGBA(25, 128, 107, 0.12),
			green:          s.Hex("#2E7C4C"),
			greenSoft:      s.RGBA(46, 124, 76, 0.13),
			amber:          s.Hex("#96600A"),
			amberSoft:      s.RGBA(184, 119, 0, 0.14),
			danger:         s.Hex("#C0392B"),
			dangerSoft:     s.RGBA(192, 57, 43, 0.11),
			badgeBg:        s.RGBA(20, 20, 19, 0.07),
			badgeText:      s.Hex("#42403C"),
			kbdBg:          s.RGBA(255, 255, 255, 0.92),
			kbdBorder:      s.RGBA(20, 20, 19, 0.16),
			kbdText:        s.Hex("#42403C"),
			cardGlassTint:  s.RGBA(255, 255, 255, 0.82),
			modalGlassTint: s.RGBA(253, 252, 249, 0.90),
			scrim:          s.RGBA(48, 42, 34, 0.22),
			glowPrimary:    s.RGBA(217, 119, 87, 0.16),
			glowSecondary:  s.RGBA(25, 128, 107, 0.12),
			shadowTint:     s.RGBA(72, 54, 40, 0.10),
		}
	case "Rose Pine Dawn":
		return uiPalette{
			dark:           false,
			name:           "Rose Pine Dawn",
			tag:            "晨曦",
			frameBg:        s.Hex("#F0E8E0"),
			terminalBg:     s.Hex("#FAF4ED"),
			canvas:         s.Hex("#FAF4ED"),
			sidebar:        s.Hex("#F3ECE4"),
			header:         s.Hex("#FCF8F3"),
			card:           s.Hex("#FFFDFB"),
			input:          s.Hex("#F4ECE6"),
			inputWell:      s.Hex("#EDE3DB"),
			elevated:       s.Hex("#FFFDFB"),
			hover:          s.RGBA(87, 82, 121, 0.06),
			pressed:        s.RGBA(87, 82, 121, 0.11),
			border:         s.RGBA(87, 82, 121, 0.11),
			borderStrong:   s.RGBA(87, 82, 121, 0.19),
			borderTopLight: s.RGBA(255, 255, 255, 0.95),
			text:           s.Hex("#2B283E"),
			textSecondary:  s.Hex("#575279"),
			textMuted:      s.Hex("#7B7692"),
			accent:         s.Hex("#8A65A8"),
			accent2:        s.Hex("#B4637A"),
			accentHover:    s.Hex("#765490"),
			accentSoft:     s.RGBA(144, 122, 169, 0.14),
			accentBorder:   s.RGBA(144, 122, 169, 0.38),
			accentText:     s.Hex("#FFFFFF"),
			btnFrom:        s.Hex("#8A65A8"),
			btnTo:          s.Hex("#B45A76"),
			btnShadow:      s.RGBA(140, 100, 150, 0.28),
			cyan:           s.Hex("#3A7683"),
			cyanSoft:       s.RGBA(70, 136, 148, 0.13),
			green:          s.Hex("#3B7D6C"),
			greenSoft:      s.RGBA(59, 125, 108, 0.13),
			amber:          s.Hex("#A3670D"),
			amberSoft:      s.RGBA(201, 126, 24, 0.14),
			danger:         s.Hex("#B44B68"),
			dangerSoft:     s.RGBA(180, 75, 104, 0.11),
			badgeBg:        s.RGBA(87, 82, 121, 0.08),
			badgeText:      s.Hex("#575279"),
			kbdBg:          s.RGBA(255, 253, 251, 0.92),
			kbdBorder:      s.RGBA(87, 82, 121, 0.17),
			kbdText:        s.Hex("#575279"),
			cardGlassTint:  s.RGBA(255, 253, 251, 0.82),
			modalGlassTint: s.RGBA(253, 249, 245, 0.90),
			scrim:          s.RGBA(58, 50, 52, 0.22),
			glowPrimary:    s.RGBA(144, 122, 169, 0.17),
			glowSecondary:  s.RGBA(216, 130, 126, 0.14),
			shadowTint:     s.RGBA(76, 60, 66, 0.10),
		}
	case "TokyoNight Day":
		return uiPalette{
			dark:           false,
			name:           "TokyoNight Day",
			tag:            "晴空",
			frameBg:        s.Hex("#DCDFE8"),
			terminalBg:     s.Hex("#E1E2E7"),
			canvas:         s.Hex("#ECEEF3"),
			sidebar:        s.Hex("#DFE2EB"),
			header:         s.Hex("#F2F4F8"),
			card:           s.Hex("#F8F9FC"),
			input:          s.Hex("#E4E7EE"),
			inputWell:      s.Hex("#DCE1EC"),
			elevated:       s.Hex("#FFFFFF"),
			hover:          s.RGBA(55, 96, 191, 0.06),
			pressed:        s.RGBA(55, 96, 191, 0.11),
			border:         s.RGBA(55, 96, 191, 0.11),
			borderStrong:   s.RGBA(55, 96, 191, 0.19),
			borderTopLight: s.RGBA(255, 255, 255, 0.92),
			text:           s.Hex("#24283B"),
			textSecondary:  s.Hex("#3A4261"),
			textMuted:      s.Hex("#5E6889"),
			accent:         s.Hex("#2567C9"),
			accent2:        s.Hex("#6E4BD4"),
			accentHover:    s.Hex("#1D56B0"),
			accentSoft:     s.RGBA(46, 125, 233, 0.12),
			accentBorder:   s.RGBA(46, 125, 233, 0.36),
			accentText:     s.Hex("#FFFFFF"),
			btnFrom:        s.Hex("#2E7DE9"),
			btnTo:          s.Hex("#7849DF"),
			btnShadow:      s.RGBA(66, 104, 210, 0.28),
			cyan:           s.Hex("#00657F"),
			cyanSoft:       s.RGBA(0, 113, 151, 0.12),
			green:          s.Hex("#48752D"),
			greenSoft:      s.RGBA(72, 117, 45, 0.13),
			amber:          s.Hex("#8A5D14"),
			amberSoft:      s.RGBA(158, 108, 34, 0.14),
			danger:         s.Hex("#C21E4D"),
			dangerSoft:     s.RGBA(217, 38, 91, 0.11),
			badgeBg:        s.RGBA(55, 96, 191, 0.08),
			badgeText:      s.Hex("#3A4261"),
			kbdBg:          s.RGBA(255, 255, 255, 0.92),
			kbdBorder:      s.RGBA(55, 96, 191, 0.17),
			kbdText:        s.Hex("#3A4261"),
			cardGlassTint:  s.RGBA(255, 255, 255, 0.80),
			modalGlassTint: s.RGBA(248, 250, 253, 0.90),
			scrim:          s.RGBA(34, 40, 58, 0.22),
			glowPrimary:    s.RGBA(46, 125, 233, 0.16),
			glowSecondary:  s.RGBA(120, 73, 223, 0.13),
			shadowTint:     s.RGBA(38, 48, 76, 0.11),
		}
	case "Apple System Colors Light":
		return uiPalette{
			dark:           false,
			name:           "Apple System Colors Light",
			tag:            "纯白",
			frameBg:        s.Hex("#E9ECF2"),
			terminalBg:     s.Hex("#FEFFFF"),
			canvas:         s.Hex("#F8F9FC"),
			sidebar:        s.Hex("#ECEFF5"),
			header:         s.Hex("#FFFFFF"),
			card:           s.Hex("#FFFFFF"),
			input:          s.Hex("#EFF2F7"),
			inputWell:      s.Hex("#E6ECF5"),
			elevated:       s.Hex("#FFFFFF"),
			hover:          s.RGBA(0, 122, 255, 0.06),
			pressed:        s.RGBA(0, 122, 255, 0.11),
			border:         s.RGBA(28, 44, 72, 0.11),
			borderStrong:   s.RGBA(28, 44, 72, 0.20),
			borderTopLight: s.RGBA(255, 255, 255, 0.98),
			text:           s.Hex("#1C1C1E"),
			textSecondary:  s.Hex("#3C3C43"),
			textMuted:      s.Hex("#727278"),
			accent:         s.Hex("#0071E3"),
			accent2:        s.Hex("#5856D6"),
			accentHover:    s.Hex("#0060C0"),
			accentSoft:     s.RGBA(0, 122, 255, 0.12),
			accentBorder:   s.RGBA(0, 122, 255, 0.34),
			accentText:     s.Hex("#FFFFFF"),
			btnFrom:        s.Hex("#0A84FF"),
			btnTo:          s.Hex("#5856D6"),
			btnShadow:      s.RGBA(30, 110, 230, 0.26),
			cyan:           s.Hex("#0A6E8C"),
			cyanSoft:       s.RGBA(10, 132, 168, 0.12),
			green:          s.Hex("#1F7A30"),
			greenSoft:      s.RGBA(34, 148, 56, 0.12),
			amber:          s.Hex("#906100"),
			amberSoft:      s.RGBA(198, 138, 0, 0.14),
			danger:         s.Hex("#C4201C"),
			dangerSoft:     s.RGBA(217, 48, 37, 0.10),
			badgeBg:        s.RGBA(28, 44, 72, 0.07),
			badgeText:      s.Hex("#3C3C43"),
			kbdBg:          s.RGBA(255, 255, 255, 0.94),
			kbdBorder:      s.RGBA(28, 44, 72, 0.16),
			kbdText:        s.Hex("#3C3C43"),
			cardGlassTint:  s.RGBA(255, 255, 255, 0.84),
			modalGlassTint: s.RGBA(255, 255, 255, 0.92),
			scrim:          s.RGBA(36, 46, 64, 0.20),
			glowPrimary:    s.RGBA(10, 132, 255, 0.15),
			glowSecondary:  s.RGBA(88, 86, 214, 0.12),
			shadowTint:     s.RGBA(40, 56, 84, 0.11),
		}
	case "Nord Light":
		return uiPalette{
			dark:           false,
			name:           "Nord Light",
			tag:            "极光",
			frameBg:        s.Hex("#DFE4EE"),
			terminalBg:     s.Hex("#E5E9F0"),
			canvas:         s.Hex("#F0F3F8"),
			sidebar:        s.Hex("#E3E8F1"),
			header:         s.Hex("#F7F9FC"),
			card:           s.Hex("#FCFDFF"),
			input:          s.Hex("#E9EDF4"),
			inputWell:      s.Hex("#DFE6F0"),
			elevated:       s.Hex("#FFFFFF"),
			hover:          s.RGBA(59, 66, 82, 0.07),
			pressed:        s.RGBA(59, 66, 82, 0.12),
			border:         s.RGBA(59, 66, 82, 0.12),
			borderStrong:   s.RGBA(59, 66, 82, 0.21),
			borderTopLight: s.RGBA(255, 255, 255, 0.95),
			text:           s.Hex("#2A303C"),
			textSecondary:  s.Hex("#414858"),
			textMuted:      s.Hex("#677085"),
			accent:         s.Hex("#3F6693"),
			accent2:        s.Hex("#5F5490"),
			accentHover:    s.Hex("#32557D"),
			accentSoft:     s.RGBA(76, 117, 163, 0.14),
			accentBorder:   s.RGBA(76, 117, 163, 0.38),
			accentText:     s.Hex("#FFFFFF"),
			btnFrom:        s.Hex("#4C75A3"),
			btnTo:          s.Hex("#3E8398"),
			btnShadow:      s.RGBA(62, 100, 140, 0.28),
			cyan:           s.Hex("#2F7183"),
			cyanSoft:       s.RGBA(60, 135, 152, 0.13),
			green:          s.Hex("#4A7543"),
			greenSoft:      s.RGBA(82, 131, 74, 0.14),
			amber:          s.Hex("#87631F"),
			amberSoft:      s.RGBA(176, 132, 44, 0.15),
			danger:         s.Hex("#A83F49"),
			dangerSoft:     s.RGBA(184, 75, 85, 0.11),
			badgeBg:        s.RGBA(59, 66, 82, 0.08),
			badgeText:      s.Hex("#414858"),
			kbdBg:          s.RGBA(255, 255, 255, 0.93),
			kbdBorder:      s.RGBA(59, 66, 82, 0.17),
			kbdText:        s.Hex("#414858"),
			cardGlassTint:  s.RGBA(255, 255, 255, 0.82),
			modalGlassTint: s.RGBA(250, 252, 255, 0.90),
			scrim:          s.RGBA(42, 48, 60, 0.22),
			glowPrimary:    s.RGBA(76, 117, 163, 0.17),
			glowSecondary:  s.RGBA(110, 99, 155, 0.13),
			shadowTint:     s.RGBA(48, 56, 72, 0.11),
		}
	default: // Catppuccin Latte
		return uiPalette{
			dark:           false,
			name:           "Catppuccin Latte",
			tag:            "清透",
			frameBg:        s.Hex("#E4E8F1"),
			terminalBg:     s.Hex("#EFF1F5"),
			canvas:         s.Hex("#F4F6FA"),
			sidebar:        s.Hex("#E6E9F0"),
			header:         s.Hex("#FBFCFE"),
			card:           s.Hex("#FFFFFF"),
			input:          s.Hex("#EAEDF3"),
			inputWell:      s.Hex("#E1E7F2"),
			elevated:       s.Hex("#FFFFFF"),
			hover:          s.RGBA(76, 79, 105, 0.06),
			pressed:        s.RGBA(76, 79, 105, 0.11),
			border:         s.RGBA(76, 79, 105, 0.11),
			borderStrong:   s.RGBA(76, 79, 105, 0.19),
			borderTopLight: s.RGBA(255, 255, 255, 0.96),
			text:           s.Hex("#2E3144"),
			textSecondary:  s.Hex("#4C4F69"),
			textMuted:      s.Hex("#6C6F85"),
			accent:         s.Hex("#1E66F5"),
			accent2:        s.Hex("#7C3AED"),
			accentHover:    s.Hex("#1D56CE"),
			accentSoft:     s.RGBA(30, 102, 245, 0.11),
			accentBorder:   s.RGBA(30, 102, 245, 0.36),
			accentText:     s.Hex("#FFFFFF"),
			btnFrom:        s.Hex("#1E66F5"),
			btnTo:          s.Hex("#7C3AED"),
			btnShadow:      s.RGBA(60, 92, 230, 0.26),
			cyan:           s.Hex("#12757B"),
			cyanSoft:       s.RGBA(23, 146, 153, 0.12),
			green:          s.Hex("#2D8A21"),
			greenSoft:      s.RGBA(64, 160, 43, 0.13),
			amber:          s.Hex("#A3610A"),
			amberSoft:      s.RGBA(223, 142, 29, 0.14),
			danger:         s.Hex("#C41332"),
			dangerSoft:     s.RGBA(210, 15, 57, 0.11),
			badgeBg:        s.RGBA(76, 79, 105, 0.08),
			badgeText:      s.Hex("#4C4F69"),
			kbdBg:          s.RGBA(255, 255, 255, 0.94),
			kbdBorder:      s.RGBA(76, 79, 105, 0.18),
			kbdText:        s.Hex("#4C4F69"),
			cardGlassTint:  s.RGBA(255, 255, 255, 0.82),
			modalGlassTint: s.RGBA(252, 253, 255, 0.90),
			scrim:          s.RGBA(38, 44, 62, 0.22),
			glowPrimary:    s.RGBA(30, 102, 245, 0.15),
			glowSecondary:  s.RGBA(124, 58, 237, 0.12),
			shadowTint:     s.RGBA(44, 54, 82, 0.11),
		}
	}
}

// paletteSwatches returns [terminalBg, accent, cyan, green] for live theme previews.
func paletteSwatches(themeName string) [4]s.Color {
	p := paletteForTheme(themeName)
	return [4]s.Color{p.terminalBg, p.accent, p.cyan, p.green}
}

// paletteTag is the short Chinese mood label of a theme.
func paletteTag(themeName string) string {
	if tag := paletteForTheme(themeName).tag; tag != "" {
		return tag
	}
	return "浅色"
}

// harnessBrand defines the unmistakable color + emblem identity of each Agent CLI.
type harnessBrand struct {
	DisplayName string
	Primary     s.Color
	Primary2    s.Color
	SoftBg      s.Color
	IconBg      s.Color
	Border      s.Color
}

// harnessStyle returns the distinct brand identity tokens for a Coding Agent CLI.
func harnessStyle(p uiPalette, harness string) harnessBrand {
	switch harness {
	case "pi":
		return harnessBrand{
			DisplayName: "Pi",
			Primary:     s.Hex("#059669"),
			Primary2:    s.Hex("#10B981"),
			SoftBg:      s.RGBA(16, 185, 129, 0.11),
			IconBg:      s.RGBA(16, 185, 129, 0.16),
			Border:      s.RGBA(5, 150, 105, 0.40),
		}
	case "claude":
		return harnessBrand{
			DisplayName: "Claude",
			Primary:     s.Hex("#D97757"),
			Primary2:    s.Hex("#C25938"),
			SoftBg:      s.RGBA(217, 119, 87, 0.12),
			IconBg:      s.RGBA(217, 119, 87, 0.17),
			Border:      s.RGBA(217, 119, 87, 0.44),
		}
	case "codex":
		return harnessBrand{
			DisplayName: "Codex",
			Primary:     s.Hex("#0284C7"),
			Primary2:    s.Hex("#0D9488"),
			SoftBg:      s.RGBA(2, 132, 199, 0.11),
			IconBg:      s.RGBA(2, 132, 199, 0.15),
			Border:      s.RGBA(2, 132, 199, 0.40),
		}
	case "opencode":
		return harnessBrand{
			DisplayName: "OpenCode",
			Primary:     s.Hex("#7C3AED"),
			Primary2:    s.Hex("#6366F1"),
			SoftBg:      s.RGBA(124, 58, 237, 0.11),
			IconBg:      s.RGBA(124, 58, 237, 0.15),
			Border:      s.RGBA(124, 58, 237, 0.40),
		}
	default:
		return harnessBrand{
			DisplayName: harness,
			Primary:     p.accent,
			Primary2:    p.accent2,
			SoftBg:      p.accentSoft,
			IconBg:      p.accentSoft,
			Border:      p.accentBorder,
		}
	}
}

// harnessColor gives each Agent CLI a crisp, theme-harmonized (fg, bg) pair.
func harnessColor(p uiPalette, harness string) (fg, bg s.Color) {
	b := harnessStyle(p, harness)
	return b.Primary, b.SoftBg
}

func mygoThemeFor(themeName string) *ui.Theme {
	p := paletteForTheme(themeName)
	base := *ui.LightTheme()
	base.Dark = false
	base.Background = p.canvas
	base.Surface = p.card
	base.SurfaceHover = p.hover
	base.SurfacePressed = p.pressed
	base.Border = p.border
	base.BorderStrong = p.borderStrong
	base.Text = p.text
	base.TextMuted = p.textMuted
	base.Accent = p.btnFrom
	base.AccentHover = p.accentHover
	base.AccentPressed = p.btnTo
	base.AccentText = p.accentText
	base.Focus = p.accent
	base.Selection = p.accentSoft
	base.Success = p.green
	base.Warning = p.amber
	base.Danger = p.danger
	base.MenuHighlight = p.accentSoft
	base.MenuHighlightText = p.text
	base.Inverse = p.text
	base.InverseText = p.card
	base.Radius = 14
	base.FontSize = 13
	base.TooltipDelay = 350 * time.Millisecond
	base.TooltipWarm = 200 * time.Millisecond
	base.ScrollbarStyle = ui.ScrollbarStyle{
		TrackWidth: 9,
		ThumbWidth: 6,
		Radius:     999,
		MinLength:  30,
		Thumb:      p.textMuted.Alpha(0.28),
		Hover:      p.textMuted.Alpha(0.48),
		Active:     p.accent.Alpha(0.62),
	}
	return &base
}

// Reusable motion presets (allocated once, zero per-frame allocation).
var (
	trFast = &ui.Transition{
		Animation: ui.Animation{
			Duration: 120 * time.Millisecond,
			Ease:     ui.EaseOut,
			Oklab:    true,
		},
	}
	trSnappy = &ui.Transition{
		Animation: ui.Snappy,
	}
	trModal = &ui.Transition{
		Animation: ui.Animation{
			Duration: 180 * time.Millisecond,
			Ease:     ui.EaseOut,
		},
		ExitDuration: 110 * time.Millisecond,
		ExitEase:     ui.EaseIn,
	}
	trPopover = &ui.Transition{
		Animation: ui.Animation{
			Duration: 140 * time.Millisecond,
			Ease:     ui.EaseOut,
		},
		ExitDuration: 90 * time.Millisecond,
		Flip:         true,
	}
)

// Soft porcelain elevation, hue-tinted so floating surfaces feel ceramic.
func cardShadowFor(p uiPalette) s.Attr {
	return s.Shadow(
		s.BoxShadow{Y: 1, Blur: 3, Color: p.shadowTint.Alpha(0.55)},
		s.BoxShadow{Y: 10, Blur: 26, Color: p.shadowTint},
	)
}

func modalShadowFor(p uiPalette) s.Attr {
	return s.Shadow(
		s.BoxShadow{Y: 2, Blur: 8, Color: p.shadowTint.Alpha(0.70)},
		s.BoxShadow{Y: 26, Blur: 64, Color: p.shadowTint.Alpha(1.15)},
	)
}

func workspaceShadowFor(p uiPalette) s.Attr {
	return s.Shadow(
		s.BoxShadow{Y: 1, Blur: 2, Color: p.shadowTint.Alpha(0.50)},
		s.BoxShadow{Y: 12, Blur: 34, Color: p.shadowTint.Alpha(0.90)},
	)
}

func pillShadowFor(p uiPalette) s.Attr {
	return s.Shadow(s.BoxShadow{Y: 1, Blur: 4, Color: p.shadowTint.Alpha(0.75)})
}
