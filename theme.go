package main

import (
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

// uiPalette holds semantic surface & accent tokens synchronized with the active theme.
type uiPalette struct {
	dark           bool
	canvas         s.Color
	sidebar        s.Color
	header         s.Color
	card           s.Color
	input          s.Color
	elevated       s.Color
	hover          s.Color
	pressed        s.Color
	border         s.Color
	borderStrong   s.Color
	text           s.Color
	textSecondary  s.Color
	textMuted      s.Color
	accent         s.Color
	accentHover    s.Color
	accentSoft     s.Color
	accentBorder   s.Color
	accentText     s.Color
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
}

func paletteForTheme(themeName string) uiPalette {
	if themeName == "Catppuccin Latte" {
		return uiPalette{
			dark:          false,
			canvas:        s.Hex("#EFF1F5"),
			sidebar:       s.Hex("#E6E9EF"),
			header:        s.Hex("#EFF1F5"),
			card:          s.Hex("#FFFFFF"),
			input:         s.Hex("#E6E9EF"),
			elevated:      s.Hex("#FFFFFF"),
			hover:         s.RGBA(15, 23, 42, 0.06),
			pressed:       s.RGBA(15, 23, 42, 0.10),
			border:        s.RGBA(15, 23, 42, 0.10),
			borderStrong:  s.RGBA(15, 23, 42, 0.18),
			text:          s.Hex("#1E293B"),
			textSecondary: s.Hex("#475569"),
			textMuted:     s.Hex("#64748B"),
			accent:        s.Hex("#4F46E5"),
			accentHover:   s.Hex("#4338CA"),
			accentSoft:    s.RGBA(79, 70, 229, 0.12),
			accentBorder:  s.RGBA(79, 70, 229, 0.35),
			accentText:    s.Hex("#FFFFFF"),
			cyan:          s.Hex("#0284C7"),
			cyanSoft:      s.RGBA(2, 132, 199, 0.12),
			green:         s.Hex("#059669"),
			greenSoft:     s.RGBA(5, 150, 105, 0.14),
			amber:         s.Hex("#D97706"),
			amberSoft:     s.RGBA(217, 119, 6, 0.14),
			danger:        s.Hex("#DC2626"),
			dangerSoft:    s.RGBA(220, 38, 38, 0.12),
			badgeBg:       s.RGBA(15, 23, 42, 0.07),
			badgeText:     s.Hex("#334155"),
		}
	}
	return uiPalette{
		dark:          true,
		canvas:        s.Hex("#0D1017"),
		sidebar:       s.Hex("#121620"),
		header:        s.Hex("#11151F"),
		card:          s.Hex("#161B26"),
		input:         s.Hex("#0E121A"),
		elevated:      s.Hex("#1F2636"),
		hover:         s.RGBA(255, 255, 255, 0.06),
		pressed:       s.RGBA(255, 255, 255, 0.10),
		border:        s.RGBA(255, 255, 255, 0.08),
		borderStrong:  s.RGBA(255, 255, 255, 0.14),
		text:          s.Hex("#EEF2F7"),
		textSecondary: s.Hex("#CBD5E1"),
		textMuted:     s.Hex("#8492A6"),
		accent:        s.Hex("#6366F1"),
		accentHover:   s.Hex("#7679F5"),
		accentSoft:    s.RGBA(99, 102, 241, 0.16),
		accentBorder:  s.RGBA(129, 140, 248, 0.45),
		accentText:    s.Hex("#FFFFFF"),
		cyan:          s.Hex("#38BDF8"),
		cyanSoft:      s.RGBA(56, 189, 248, 0.14),
		green:         s.Hex("#34D399"),
		greenSoft:     s.RGBA(52, 211, 153, 0.16),
		amber:         s.Hex("#FBBF24"),
		amberSoft:     s.RGBA(251, 191, 36, 0.16),
		danger:        s.Hex("#F87171"),
		dangerSoft:    s.RGBA(248, 113, 113, 0.14),
		badgeBg:       s.RGBA(255, 255, 255, 0.07),
		badgeText:     s.Hex("#94A3B8"),
	}
}

func mygoThemeFor(themeName string) *ui.Theme {
	p := paletteForTheme(themeName)
	var base ui.Theme
	if p.dark {
		base = *ui.DarkTheme()
	} else {
		base = *ui.LightTheme()
	}
	base.Dark = p.dark
	base.Background = p.canvas
	base.Surface = p.input
	base.SurfaceHover = p.hover
	base.SurfacePressed = p.pressed
	base.Border = p.border
	base.BorderStrong = p.borderStrong
	base.Text = p.text
	base.TextMuted = p.textMuted
	base.Accent = p.accent
	base.AccentHover = p.accentHover
	base.AccentText = p.accentText
	base.Focus = p.accentHover
	base.Success = p.green
	base.Warning = p.amber
	base.Danger = p.danger
	base.Radius = 8
	base.FontSize = 13
	return &base
}

var (
	cardShadow = s.Shadow(
		s.BoxShadow{Y: 1, Blur: 2, Color: s.RGBA(0, 0, 0, 0.28)},
		s.BoxShadow{Y: 12, Blur: 32, Color: s.RGBA(0, 0, 0, 0.36)},
	)
	modalShadow = s.Shadow(
		s.BoxShadow{Y: 2, Blur: 6, Color: s.RGBA(0, 0, 0, 0.35)},
		s.BoxShadow{Y: 20, Blur: 48, Color: s.RGBA(0, 0, 0, 0.55)},
	)
)
