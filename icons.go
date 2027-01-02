package main

import (
	"github.com/egoist/mygo"
	"github.com/egoist/mygo/ui"
)

func parseIcon(body string) *ui.SVG {
	return ui.MustParseSVG([]byte(
		`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">` + body + `</svg>`,
	))
}

func parseRawSVG(doc string) *ui.SVG {
	return ui.MustParseSVG([]byte(
		`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">` + doc + `</svg>`,
	))
}

func menuIcon(svg *ui.SVG) *mygo.MenuIcon {
	ic, err := mygo.NewMenuIconSVG(svg, true)
	if err != nil {
		return nil
	}
	return ic
}

var (
	icoBolt        = parseIcon(`<path d="M13 2 3 14h9l-1 8 10-12h-9l1-8z"/>`)
	icoPlus        = parseIcon(`<path d="M12 5v14M5 12h14"/>`)
	icoFolder      = parseIcon(`<path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>`)
	icoFolderOpen  = parseIcon(`<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>`)
	icoSearch      = parseIcon(`<circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/>`)
	icoSidebar     = parseIcon(`<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>`)
	icoSplit       = parseIcon(`<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/>`)
	icoRelay       = parseIcon(`<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>`)
	icoSwap        = parseIcon(`<path d="m16 3 4 4-4 4"/><path d="M20 7H4"/><path d="m8 21-4-4 4-4"/><path d="M4 17h16"/>`)
	icoTerminal    = parseIcon(`<polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/>`)
	icoMoon        = parseIcon(`<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>`)
	icoSun         = parseIcon(`<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2m-7.07-17.07 1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2m-17.07 7.07 1.41-1.41M17.66 6.34l1.41-1.41"/>`)
	icoPin         = parseIcon(`<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16h14v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>`)
	icoClose       = parseIcon(`<path d="M18 6 6 18M6 6l12 12"/>`)
	icoPalette     = parseIcon(`<circle cx="13.5" cy="6.5" r=".5" fill="currentColor"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.93 0 1.65-.75 1.65-1.69 0-.43-.18-.83-.44-1.12-.29-.29-.44-.65-.44-1.12a1.64 1.64 0 0 1 1.67-1.67h2a5 5 0 0 0 5-5c0-4.96-4.5-8.3-9.44-8.3Z"/>`)
	icoKeyboard    = parseIcon(`<rect width="20" height="14" x="2" y="5" rx="2"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M8 13h8"/>`)
	icoPlay        = parseIcon(`<polygon points="6 3 20 12 6 21 6 3"/>`)
	icoGitBranch   = parseIcon(`<line x1="6" x2="6" y1="3" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>`)
	icoChevronDown = parseIcon(`<path d="m6 9 6 6 6-6"/>`)
	icoChevronUp   = parseIcon(`<path d="m18 15-6-6-6 6"/>`)
	icoSend        = parseIcon(`<path d="M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11z"/><path d="m21.854 2.147-10.94 10.939"/>`)
	icoAlert       = parseIcon(`<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z"/><path d="M12 9v4M12 17h.01"/>`)
	icoRefresh     = parseIcon(`<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>`)
	icoEdit        = parseIcon(`<path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/>`)
	icoCopy        = parseIcon(`<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>`)
	icoCommand     = parseIcon(`<path d="M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3"/>`)
	icoCheck       = parseIcon(`<path d="M20 6 9 17l-5-5"/>`)
	icoSparkles    = parseIcon(`<path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/>`)
	icoZoomIn      = parseIcon(`<circle cx="11" cy="11" r="8"/><line x1="21" x2="16.65" y1="21" y2="16.65"/><line x1="11" x2="11" y1="8" y2="14"/><line x1="8" x2="14" y1="11" y2="11"/>`)
	icoZoomOut     = parseIcon(`<circle cx="11" cy="11" r="8"/><line x1="21" x2="16.65" y1="21" y2="16.65"/><line x1="8" x2="14" y1="11" y2="11"/>`)
	icoTrash       = parseIcon(`<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>`)
	icoBell        = parseIcon(`<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>`)
	icoLayers      = parseIcon(`<path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/>`)
	icoMinus       = parseIcon(`<path d="M5 12h14"/>`)
	icoMaximize    = parseIcon(`<rect x="5" y="5" width="14" height="14" rx="3"/>`)
	icoRestore     = parseIcon(`<rect x="7" y="7" width="12" height="12" rx="2.5"/><path d="M5 14V7a2 2 0 0 1 2-2h7"/>`)
	icoBug         = parseIcon(`<rect width="8" height="14" x="8" y="6" rx="4"/><path d="m19 7-3 2"/><path d="m5 7 3 2"/><path d="m19 19-3-2"/><path d="m5 19 3-2"/><path d="M20 13h-4"/><path d="M4 13h4"/><path d="m10 4 1 2"/><path d="m14 4-1 2"/>`)
	icoGauge       = parseIcon(`<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>`)
	icoShieldCheck = parseIcon(`<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>`)

	// Custom Agent CLI Brand Logos
	// 1. Pi — geometric rounded π emblem
	icoLogoPi = parseIcon(`<path d="M5.5 9.2c1.6-2.2 4.3-3.2 6.9-3.2 2.9 0 5.1 1.2 6.1 3.1"/><path d="M9.2 7.2 8.2 18.2"/><path d="M14.6 7.1 13.9 15.6c-.25 2 1.15 2.9 3.4 2.4"/>`)

	// 2. Claude — 12-spoke organic Anthropic starburst
	icoLogoClaude = parseRawSVG(
		`<g fill="currentColor">` +
			`<circle cx="12" cy="12" r="2.9"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(30 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(60 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(90 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(120 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(150 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(180 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(210 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(240 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(270 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(300 12 12)"/>` +
			`<rect x="10.85" y="2.1" width="2.3" height="6.5" rx="1.15" transform="rotate(330 12 12)"/>` +
			`</g>`,
	)

	// 3. Codex (OpenAI) — 6-petal interlocking blossom knot with hollow hexagonal core
	icoLogoCodex = parseIcon(
		`<g stroke-width="1.75">` +
			`<path d="M12 5.2 14.6 9.7 12 14.2 9.4 9.7Z"/>` +
			`<g transform="rotate(60 12 12)"><path d="M12 5.2 14.6 9.7 12 14.2 9.4 9.7Z"/></g>` +
			`<g transform="rotate(120 12 12)"><path d="M12 5.2 14.6 9.7 12 14.2 9.4 9.7Z"/></g>` +
			`<g transform="rotate(180 12 12)"><path d="M12 5.2 14.6 9.7 12 14.2 9.4 9.7Z"/></g>` +
			`<g transform="rotate(240 12 12)"><path d="M12 5.2 14.6 9.7 12 14.2 9.4 9.7Z"/></g>` +
			`<g transform="rotate(300 12 12)"><path d="M12 5.2 14.6 9.7 12 14.2 9.4 9.7Z"/></g>` +
			`</g>`,
	)

	// 4. OpenCode — geometric nested rounded frame + top bar + inner solid block
	icoLogoOpenCode = parseRawSVG(
		`<rect x="3.5" y="3.5" width="17" height="17" rx="4.8" fill="none" stroke="currentColor" stroke-width="2.1"/>` +
			`<path d="M8.6 8h6.8" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"/>` +
			`<rect x="8.6" y="11" width="6.8" height="5.4" rx="1.5" fill="currentColor"/>`,
	)
)

// harnessIcon returns the bespoke brand logo SVG for each Coding Agent CLI.
func harnessIcon(name string) *ui.SVG {
	switch name {
	case "pi":
		return icoLogoPi
	case "claude":
		return icoLogoClaude
	case "codex":
		return icoLogoCodex
	case "opencode":
		return icoLogoOpenCode
	default:
		return icoBolt
	}
}

// Pre-built template menu icons created once at startup (never on menu open).
var (
	mIcoEdit    = menuIcon(icoEdit)
	mIcoSplit   = menuIcon(icoSplit)
	mIcoPin     = menuIcon(icoPin)
	mIcoRefresh = menuIcon(icoRefresh)
	mIcoMoon    = menuIcon(icoMoon)
	mIcoCopy    = menuIcon(icoCopy)
	mIcoTrash   = menuIcon(icoTrash)
	mIcoRelay   = menuIcon(icoRelay)
	mIcoPlay    = menuIcon(icoPlay)
	mIcoSwap    = menuIcon(icoSwap)
	mIcoFolder  = menuIcon(icoFolderOpen)
)
