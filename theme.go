package main

import (
	"time"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

// ghosttyThemePresets holds the Ghostty themes Qcin GUI offers. Light and dark
// themes are paired by visual family so switching appearance keeps the look.
var ghosttyThemePresets = []string{
	"Catppuccin Latte",
	"Claude Light",
	"Rose Pine Dawn",
	"TokyoNight Day",
	"Apple System Colors Light",
	"Nord Light",
	"Catppuccin Mocha",
	"Claude Dark",
	"Rose Pine",
	"TokyoNight",
	"Apple System Colors",
	"Nord",
}

const defaultThemeName = "Catppuccin Latte"

// uiPalette holds semantic surface, glass, glow, typography, and accent tokens
// synchronized with the active light or dark Ghostty terminal theme.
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

	case "Catppuccin Mocha":
		return uiPalette{
			dark:           true,
			name:           "Catppuccin Mocha",
			tag:            "深夜",
			frameBg:        s.Hex("#11111B"),
			terminalBg:     s.Hex("#1E1E2E"),
			canvas:         s.Hex("#181825"),
			sidebar:        s.Hex("#181825"),
			header:         s.Hex("#1E1E2E"),
			card:           s.Hex("#2A2C3E"),
			input:          s.Hex("#252738"),
			inputWell:      s.Hex("#232533"),
			elevated:       s.Hex("#363A4F"),
			hover:          s.RGBA(205, 214, 244, 0.06),
			pressed:        s.RGBA(205, 214, 244, 0.12),
			border:         s.RGBA(205, 214, 244, 0.10),
			borderStrong:   s.RGBA(205, 214, 244, 0.18),
			borderTopLight: s.RGBA(255, 255, 255, 0.10),
			text:           s.Hex("#CDD6F4"),
			textSecondary:  s.Hex("#BAC2DE"),
			textMuted:      s.Hex("#9399B2"),
			accent:         s.Hex("#89B4FA"),
			accent2:        s.Hex("#CBA6F7"),
			accentHover:    s.Hex("#B4BEFE"),
			accentSoft:     s.RGBA(137, 180, 250, 0.16),
			accentBorder:   s.RGBA(137, 180, 250, 0.42),
			accentText:     s.Hex("#11111B"),
			btnFrom:        s.Hex("#89B4FA"),
			btnTo:          s.Hex("#A38BF0"),
			btnShadow:      s.RGBA(0, 0, 0, 0.35),
			cyan:           s.Hex("#94E2D5"),
			cyanSoft:       s.RGBA(148, 226, 213, 0.14),
			green:          s.Hex("#A6E3A1"),
			greenSoft:      s.RGBA(166, 227, 161, 0.14),
			amber:          s.Hex("#F9E2AF"),
			amberSoft:      s.RGBA(249, 226, 175, 0.15),
			danger:         s.Hex("#F38BA8"),
			dangerSoft:     s.RGBA(243, 139, 168, 0.14),
			badgeBg:        s.RGBA(205, 214, 244, 0.10),
			badgeText:      s.Hex("#BAC2DE"),
			kbdBg:          s.RGBA(49, 50, 68, 0.95),
			kbdBorder:      s.RGBA(205, 214, 244, 0.16),
			kbdText:        s.Hex("#BAC2DE"),
			cardGlassTint:  s.RGBA(36, 39, 58, 0.86),
			modalGlassTint: s.RGBA(30, 30, 46, 0.93),
			scrim:          s.RGBA(0, 0, 0, 0.48),
			glowPrimary:    s.RGBA(137, 180, 250, 0.15),
			glowSecondary:  s.RGBA(203, 166, 247, 0.11),
			shadowTint:     s.RGBA(0, 0, 0, 0.42),
		}
	case "Claude Dark":
		return uiPalette{
			dark:           true,
			name:           "Claude Dark",
			tag:            "暖炭",
			frameBg:        s.Hex("#1A1917"),
			terminalBg:     s.Hex("#262624"),
			canvas:         s.Hex("#20201E"),
			sidebar:        s.Hex("#1F1E1C"),
			header:         s.Hex("#262624"),
			card:           s.Hex("#30302D"),
			input:          s.Hex("#2B2A27"),
			inputWell:      s.Hex("#2F2E2B"),
			elevated:       s.Hex("#3A3935"),
			hover:          s.RGBA(229, 228, 225, 0.06),
			pressed:        s.RGBA(229, 228, 225, 0.12),
			border:         s.RGBA(229, 228, 225, 0.10),
			borderStrong:   s.RGBA(229, 228, 225, 0.19),
			borderTopLight: s.RGBA(255, 255, 255, 0.10),
			text:           s.Hex("#E5E4E1"),
			textSecondary:  s.Hex("#C2C0B6"),
			textMuted:      s.Hex("#9A978E"),
			accent:         s.Hex("#E08768"),
			accent2:        s.Hex("#D97757"),
			accentHover:    s.Hex("#F09D80"),
			accentSoft:     s.RGBA(224, 135, 104, 0.16),
			accentBorder:   s.RGBA(224, 135, 104, 0.44),
			accentText:     s.Hex("#1E1D1B"),
			btnFrom:        s.Hex("#E08768"),
			btnTo:          s.Hex("#C96445"),
			btnShadow:      s.RGBA(0, 0, 0, 0.35),
			cyan:           s.Hex("#6FB7A8"),
			cyanSoft:       s.RGBA(111, 183, 168, 0.14),
			green:          s.Hex("#9ACA86"),
			greenSoft:      s.RGBA(154, 202, 134, 0.14),
			amber:          s.Hex("#E8C96B"),
			amberSoft:      s.RGBA(232, 201, 107, 0.15),
			danger:         s.Hex("#E56B6F"),
			dangerSoft:     s.RGBA(229, 107, 111, 0.14),
			badgeBg:        s.RGBA(229, 228, 225, 0.09),
			badgeText:      s.Hex("#C2C0B6"),
			kbdBg:          s.RGBA(48, 48, 45, 0.95),
			kbdBorder:      s.RGBA(229, 228, 225, 0.16),
			kbdText:        s.Hex("#C2C0B6"),
			cardGlassTint:  s.RGBA(40, 40, 37, 0.88),
			modalGlassTint: s.RGBA(32, 32, 30, 0.94),
			scrim:          s.RGBA(0, 0, 0, 0.50),
			glowPrimary:    s.RGBA(224, 135, 104, 0.14),
			glowSecondary:  s.RGBA(154, 202, 134, 0.10),
			shadowTint:     s.RGBA(0, 0, 0, 0.40),
		}
	case "Rose Pine":
		return uiPalette{
			dark:           true,
			name:           "Rose Pine",
			tag:            "暗玫",
			frameBg:        s.Hex("#12101A"),
			terminalBg:     s.Hex("#191724"),
			canvas:         s.Hex("#1F1D2E"),
			sidebar:        s.Hex("#16141F"),
			header:         s.Hex("#1F1D2E"),
			card:           s.Hex("#26233A"),
			input:          s.Hex("#211F30"),
			inputWell:      s.Hex("#26233A"),
			elevated:       s.Hex("#2D2A42"),
			hover:          s.RGBA(224, 222, 244, 0.06),
			pressed:        s.RGBA(224, 222, 244, 0.12),
			border:         s.RGBA(224, 222, 244, 0.10),
			borderStrong:   s.RGBA(224, 222, 244, 0.19),
			borderTopLight: s.RGBA(255, 255, 255, 0.10),
			text:           s.Hex("#E0DEF4"),
			textSecondary:  s.Hex("#C5C2DD"),
			textMuted:      s.Hex("#908CAA"),
			accent:         s.Hex("#C4A7E7"),
			accent2:        s.Hex("#EBBCBA"),
			accentHover:    s.Hex("#D4BCF0"),
			accentSoft:     s.RGBA(196, 167, 231, 0.16),
			accentBorder:   s.RGBA(196, 167, 231, 0.44),
			accentText:     s.Hex("#191724"),
			btnFrom:        s.Hex("#C4A7E7"),
			btnTo:          s.Hex("#D782A0"),
			btnShadow:      s.RGBA(0, 0, 0, 0.34),
			cyan:           s.Hex("#9CCFD8"),
			cyanSoft:       s.RGBA(156, 207, 216, 0.14),
			green:          s.Hex("#8FD1B3"),
			greenSoft:      s.RGBA(143, 209, 179, 0.14),
			amber:          s.Hex("#F6C177"),
			amberSoft:      s.RGBA(246, 193, 119, 0.15),
			danger:         s.Hex("#EB6F92"),
			dangerSoft:     s.RGBA(235, 111, 146, 0.14),
			badgeBg:        s.RGBA(224, 222, 244, 0.09),
			badgeText:      s.Hex("#C5C2DD"),
			kbdBg:          s.RGBA(38, 35, 58, 0.96),
			kbdBorder:      s.RGBA(224, 222, 244, 0.16),
			kbdText:        s.Hex("#C5C2DD"),
			cardGlassTint:  s.RGBA(31, 29, 46, 0.88),
			modalGlassTint: s.RGBA(25, 23, 36, 0.94),
			scrim:          s.RGBA(0, 0, 0, 0.48),
			glowPrimary:    s.RGBA(196, 167, 231, 0.15),
			glowSecondary:  s.RGBA(235, 111, 146, 0.12),
			shadowTint:     s.RGBA(0, 0, 0, 0.42),
		}
	case "TokyoNight":
		return uiPalette{
			dark:           true,
			name:           "TokyoNight",
			tag:            "霓夜",
			frameBg:        s.Hex("#13141C"),
			terminalBg:     s.Hex("#1A1B26"),
			canvas:         s.Hex("#1E2030"),
			sidebar:        s.Hex("#16161E"),
			header:         s.Hex("#1E2030"),
			card:           s.Hex("#292E42"),
			input:          s.Hex("#22263A"),
			inputWell:      s.Hex("#262B40"),
			elevated:       s.Hex("#32384E"),
			hover:          s.RGBA(192, 202, 245, 0.06),
			pressed:        s.RGBA(192, 202, 245, 0.12),
			border:         s.RGBA(192, 202, 245, 0.10),
			borderStrong:   s.RGBA(192, 202, 245, 0.19),
			borderTopLight: s.RGBA(255, 255, 255, 0.10),
			text:           s.Hex("#C0CAF5"),
			textSecondary:  s.Hex("#A9B1D6"),
			textMuted:      s.Hex("#7A82A8"),
			accent:         s.Hex("#7AA2F7"),
			accent2:        s.Hex("#BB9AF7"),
			accentHover:    s.Hex("#9AB8FF"),
			accentSoft:     s.RGBA(122, 162, 247, 0.16),
			accentBorder:   s.RGBA(122, 162, 247, 0.44),
			accentText:     s.Hex("#0F111A"),
			btnFrom:        s.Hex("#7AA2F7"),
			btnTo:          s.Hex("#BB9AF7"),
			btnShadow:      s.RGBA(0, 0, 0, 0.35),
			cyan:           s.Hex("#7DCFFF"),
			cyanSoft:       s.RGBA(125, 207, 255, 0.14),
			green:          s.Hex("#9ECE6A"),
			greenSoft:      s.RGBA(158, 206, 106, 0.14),
			amber:          s.Hex("#E0AF68"),
			amberSoft:      s.RGBA(224, 175, 104, 0.15),
			danger:         s.Hex("#F7768E"),
			dangerSoft:     s.RGBA(247, 118, 142, 0.14),
			badgeBg:        s.RGBA(192, 202, 245, 0.09),
			badgeText:      s.Hex("#A9B1D6"),
			kbdBg:          s.RGBA(36, 40, 59, 0.96),
			kbdBorder:      s.RGBA(192, 202, 245, 0.16),
			kbdText:        s.Hex("#A9B1D6"),
			cardGlassTint:  s.RGBA(30, 32, 48, 0.88),
			modalGlassTint: s.RGBA(26, 27, 38, 0.94),
			scrim:          s.RGBA(0, 0, 0, 0.50),
			glowPrimary:    s.RGBA(122, 162, 247, 0.16),
			glowSecondary:  s.RGBA(187, 154, 247, 0.12),
			shadowTint:     s.RGBA(0, 0, 0, 0.44),
		}
	case "Apple System Colors":
		return uiPalette{
			dark:           true,
			name:           "Apple System Colors",
			tag:            "墨黑",
			frameBg:        s.Hex("#141414"),
			terminalBg:     s.Hex("#1E1E1E"),
			canvas:         s.Hex("#1C1C1E"),
			sidebar:        s.Hex("#18181A"),
			header:         s.Hex("#1C1C1E"),
			card:           s.Hex("#2C2C2E"),
			input:          s.Hex("#252527"),
			inputWell:      s.Hex("#2A2A2C"),
			elevated:       s.Hex("#3A3A3C"),
			hover:          s.RGBA(255, 255, 255, 0.06),
			pressed:        s.RGBA(255, 255, 255, 0.12),
			border:         s.RGBA(255, 255, 255, 0.10),
			borderStrong:   s.RGBA(255, 255, 255, 0.20),
			borderTopLight: s.RGBA(255, 255, 255, 0.12),
			text:           s.Hex("#F5F5F7"),
			textSecondary:  s.Hex("#D1D1D6"),
			textMuted:      s.Hex("#98989D"),
			accent:         s.Hex("#0A84FF"),
			accent2:        s.Hex("#BF5AF2"),
			accentHover:    s.Hex("#409CFF"),
			accentSoft:     s.RGBA(10, 132, 255, 0.18),
			accentBorder:   s.RGBA(10, 132, 255, 0.46),
			accentText:     s.Hex("#FFFFFF"),
			btnFrom:        s.Hex("#0A84FF"),
			btnTo:          s.Hex("#5E5CE6"),
			btnShadow:      s.RGBA(0, 0, 0, 0.38),
			cyan:           s.Hex("#64D2FF"),
			cyanSoft:       s.RGBA(100, 210, 255, 0.14),
			green:          s.Hex("#30D158"),
			greenSoft:      s.RGBA(48, 209, 88, 0.14),
			amber:          s.Hex("#FFD60A"),
			amberSoft:      s.RGBA(255, 214, 10, 0.15),
			danger:         s.Hex("#FF453A"),
			dangerSoft:     s.RGBA(255, 69, 58, 0.15),
			badgeBg:        s.RGBA(255, 255, 255, 0.09),
			badgeText:      s.Hex("#D1D1D6"),
			kbdBg:          s.RGBA(44, 44, 46, 0.96),
			kbdBorder:      s.RGBA(255, 255, 255, 0.16),
			kbdText:        s.Hex("#D1D1D6"),
			cardGlassTint:  s.RGBA(36, 36, 38, 0.88),
			modalGlassTint: s.RGBA(28, 28, 30, 0.94),
			scrim:          s.RGBA(0, 0, 0, 0.52),
			glowPrimary:    s.RGBA(10, 132, 255, 0.16),
			glowSecondary:  s.RGBA(191, 90, 242, 0.12),
			shadowTint:     s.RGBA(0, 0, 0, 0.46),
		}
	case "Nord":
		return uiPalette{
			dark:           true,
			name:           "Nord",
			tag:            "极夜",
			frameBg:        s.Hex("#242933"),
			terminalBg:     s.Hex("#2E3440"),
			canvas:         s.Hex("#2B313C"),
			sidebar:        s.Hex("#262C36"),
			header:         s.Hex("#2E3440"),
			card:           s.Hex("#3B4252"),
			input:          s.Hex("#333A46"),
			inputWell:      s.Hex("#3B4252"),
			elevated:       s.Hex("#434C5E"),
			hover:          s.RGBA(216, 222, 233, 0.07),
			pressed:        s.RGBA(216, 222, 233, 0.13),
			border:         s.RGBA(216, 222, 233, 0.11),
			borderStrong:   s.RGBA(216, 222, 233, 0.21),
			borderTopLight: s.RGBA(255, 255, 255, 0.11),
			text:           s.Hex("#ECEFF4"),
			textSecondary:  s.Hex("#D8DEE9"),
			textMuted:      s.Hex("#9CA7B8"),
			accent:         s.Hex("#88C0D0"),
			accent2:        s.Hex("#B48EAD"),
			accentHover:    s.Hex("#9FD0DF"),
			accentSoft:     s.RGBA(136, 192, 208, 0.16),
			accentBorder:   s.RGBA(136, 192, 208, 0.44),
			accentText:     s.Hex("#1F252E"),
			btnFrom:        s.Hex("#88C0D0"),
			btnTo:          s.Hex("#81A1C1"),
			btnShadow:      s.RGBA(0, 0, 0, 0.34),
			cyan:           s.Hex("#8FBCBB"),
			cyanSoft:       s.RGBA(143, 188, 187, 0.14),
			green:          s.Hex("#A3BE8C"),
			greenSoft:      s.RGBA(163, 190, 140, 0.14),
			amber:          s.Hex("#EBCB8B"),
			amberSoft:      s.RGBA(235, 203, 139, 0.15),
			danger:         s.Hex("#BF616A"),
			dangerSoft:     s.RGBA(191, 97, 106, 0.16),
			badgeBg:        s.RGBA(216, 222, 233, 0.09),
			badgeText:      s.Hex("#D8DEE9"),
			kbdBg:          s.RGBA(59, 66, 82, 0.96),
			kbdBorder:      s.RGBA(216, 222, 233, 0.16),
			kbdText:        s.Hex("#D8DEE9"),
			cardGlassTint:  s.RGBA(46, 52, 64, 0.88),
			modalGlassTint: s.RGBA(36, 41, 51, 0.94),
			scrim:          s.RGBA(0, 0, 0, 0.44),
			glowPrimary:    s.RGBA(136, 192, 208, 0.15),
			glowSecondary:  s.RGBA(180, 142, 173, 0.12),
			shadowTint:     s.RGBA(0, 0, 0, 0.38),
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
	p := paletteForTheme(themeName)
	if p.tag != "" {
		return p.tag
	}
	if p.dark {
		return "深色"
	}
	return "浅色"
}

// readableOn returns a dark or light text color with contrast against bg.
func readableOn(bg s.Color) s.Color {
	lum := 0.299*float32(bg.R) + 0.587*float32(bg.G) + 0.114*float32(bg.B)
	if lum > 150 {
		return s.Hex("#111111")
	}
	return s.Hex("#FFFFFF")
}

// themeIsDark reports whether the preset uses the dark appearance.
func themeIsDark(themeName string) bool {
	return paletteForTheme(themeName).dark
}

// themeAppearanceLabel returns the Chinese appearance label for a theme.
func themeAppearanceLabel(themeName string) string {
	if themeIsDark(themeName) {
		return "深色"
	}
	return "浅色"
}

// themePresetsForAppearance lists preset names for one appearance, in order.
func themePresetsForAppearance(dark bool) []string {
	out := make([]string, 0, len(ghosttyThemePresets)/2)
	for _, name := range ghosttyThemePresets {
		if themeIsDark(name) == dark {
			out = append(out, name)
		}
	}
	return out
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
		if p.dark {
			return harnessBrand{
				DisplayName: "Pi",
				Primary:     s.Hex("#7CC0DD"),
				Primary2:    s.Hex("#A7DBF0"),
				SoftBg:      s.RGBA(124, 192, 221, 0.16),
				IconBg:      s.RGBA(124, 192, 221, 0.22),
				Border:      s.RGBA(124, 192, 221, 0.50),
			}
		}
		return harnessBrand{
			DisplayName: "Pi",
			Primary:     s.Hex("#2B7A9E"),
			Primary2:    s.Hex("#4D9ABF"),
			SoftBg:      s.RGBA(77, 154, 191, 0.10),
			IconBg:      s.RGBA(77, 154, 191, 0.14),
			Border:      s.RGBA(77, 154, 191, 0.44),
		}
	case "claude":
		if p.dark {
			return harnessBrand{
				DisplayName: "Claude",
				Primary:     s.Hex("#F09272"),
				Primary2:    s.Hex("#FFB49A"),
				SoftBg:      s.RGBA(240, 146, 114, 0.16),
				IconBg:      s.RGBA(240, 146, 114, 0.22),
				Border:      s.RGBA(240, 146, 114, 0.50),
			}
		}
		return harnessBrand{
			DisplayName: "Claude",
			Primary:     s.Hex("#D97757"),
			Primary2:    s.Hex("#C25938"),
			SoftBg:      s.RGBA(217, 119, 87, 0.10),
			IconBg:      s.RGBA(217, 119, 87, 0.15),
			Border:      s.RGBA(217, 119, 87, 0.44),
		}
	case "codex":
		if p.dark {
			return harnessBrand{
				DisplayName: "Codex",
				Primary:     s.Hex("#8B9CFF"),
				Primary2:    s.Hex("#B4C2FF"),
				SoftBg:      s.RGBA(139, 156, 255, 0.16),
				IconBg:      s.RGBA(139, 156, 255, 0.22),
				Border:      s.RGBA(139, 156, 255, 0.48),
			}
		}
		return harnessBrand{
			DisplayName: "Codex",
			Primary:     s.Hex("#434DF5"),
			Primary2:    s.Hex("#7A9DFF"),
			SoftBg:      s.RGBA(74, 85, 245, 0.09),
			IconBg:      s.RGBA(74, 85, 245, 0.14),
			Border:      s.RGBA(74, 85, 245, 0.40),
		}
	case "opencode":
		if p.dark {
			return harnessBrand{
				DisplayName: "OpenCode",
				Primary:     s.Hex("#E4E4E7"),
				Primary2:    s.Hex("#A1A1AA"),
				SoftBg:      s.RGBA(228, 228, 231, 0.10),
				IconBg:      s.RGBA(228, 228, 231, 0.14),
				Border:      s.RGBA(228, 228, 231, 0.34),
			}
		}
		return harnessBrand{
			DisplayName: "OpenCode",
			Primary:     s.Hex("#27272A"),
			Primary2:    s.Hex("#52525B"),
			SoftBg:      s.RGBA(39, 39, 42, 0.075),
			IconBg:      s.RGBA(39, 39, 42, 0.11),
			Border:      s.RGBA(39, 39, 42, 0.30),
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
	if p.dark {
		base = *ui.DarkTheme()
	}
	base.Dark = p.dark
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
