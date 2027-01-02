package main

import (
	"fmt"
	"slices"
	"strings"

	"github.com/egoist/mygo/plugins/glass"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

type cmdEntry struct {
	ID          string
	Group       string
	Title       string
	Subtitle    string
	Shortcut    string
	Icon        *ui.SVG
	Harness     string
	Swatches    [4]s.Color
	HasSwatches bool
	DotColor    s.Color
	HasDot      bool
	Run         func()
}

func (a *qcinApp) openCommandPalette() {
	if a.cmdOpen.Peek() {
		a.cmdOpen.Set(false)
		return
	}
	a.cmdQuery.Set("")
	a.cmdIndex.Set(0)
	a.cmdOpen.Set(true)
}

func (a *qcinApp) buildCommandEntries(ctx *ui.Context, query string) []cmdEntry {
	q := strings.ToLower(strings.TrimSpace(query))
	p := a.pal()
	match := func(fields ...string) bool {
		if q == "" {
			return true
		}
		for _, f := range fields {
			if strings.Contains(strings.ToLower(f), q) {
				return true
			}
		}
		return false
	}

	var entries []cmdEntry

	// Sessions
	for _, sess := range a.sessions.Get() {
		sItem := sess
		title := sItem.Title.Get()
		harness := sItem.Harness.Get()
		sub := harness + " · " + shortPath(sItem.WorkDir)
		if br := sItem.GitBranch.Get(); br != "" {
			sub = harness + " · " + br + " · " + shortPath(sItem.WorkDir)
		}
		if match(title, harness, sItem.WorkDir, "session", "会话") {
			entries = append(entries, cmdEntry{
				ID:       "sess:" + sItem.ID,
				Group:    "会话",
				Title:    title,
				Subtitle: sub,
				Harness:  harness,
				DotColor: statusColor(p, sItem.Status.Get()),
				HasDot:   true,
				Run: func() {
					a.selectSession(ctx, sItem.ID)
				},
			})
		}
	}

	// Actions
	actions := []cmdEntry{
		{
			ID:       "act:new",
			Group:    "操作",
			Title:    "新建 Agent 会话",
			Subtitle: "打开草稿启动器选择 CLI 与 Prompt",
			Shortcut: "Alt+N",
			Icon:     icoPlus,
			Run:      func() { a.activeID.Set("") },
		},
		{
			ID:       "act:split",
			Group:    "操作",
			Title:    "切换双 Agent 并排分屏",
			Subtitle: "同时运行两个 Agent 并支持输出交接",
			Shortcut: "Alt+\\",
			Icon:     icoSplit,
			Run:      func() { a.toggleSplit(ctx) },
		},
		{
			ID:       "act:swap",
			Group:    "操作",
			Title:    "交换分屏左右窗格",
			Subtitle: "互换主窗格与副窗格显示位置",
			Icon:     icoSwap,
			Run:      func() { a.swapSplitPanes() },
		},
		{
			ID:       "act:relay",
			Group:    "操作",
			Title:    "交接对侧 Agent 输出",
			Subtitle: "将对侧终端末尾输出粘贴至当前聚焦窗格",
			Shortcut: "Alt+.",
			Icon:     icoRelay,
			Run:      func() { a.relaySplitOutput() },
		},
		{
			ID:       "act:shell",
			Group:    "操作",
			Title:    "唤出 / 隐藏后台临时终端",
			Subtitle: "保持进程后台运行，随时一键注入输出",
			Shortcut: "Alt+T",
			Icon:     icoTerminal,
			Run:      func() { a.toggleSubshell(ctx) },
		},
		{
			ID:       "act:find",
			Group:    "操作",
			Title:    "在终端历史中搜索",
			Subtitle: "使用 Ghostty 内置高速搜索引擎",
			Shortcut: "Alt+F",
			Icon:     icoSearch,
			Run:      func() { a.findOpen.Set(true) },
		},
		{
			ID:       "act:prompts",
			Group:    "操作",
			Title:    "打开 / 关闭提示词模板",
			Subtitle: "快速插入中文工程约束模板到当前对话",
			Shortcut: "Alt+J",
			Icon:     icoSparkles,
			Run:      func() { a.togglePromptMenu() },
		},
		{
			ID:       "act:sidebar",
			Group:    "操作",
			Title:    "折叠 / 展开左侧边栏",
			Subtitle: "最大化终端工作区视野",
			Shortcut: "Alt+B",
			Icon:     icoSidebar,
			Run:      func() { a.sidebarOpen.Set(!a.sidebarOpen.Peek()) },
		},
		{
			ID:       "act:restart",
			Group:    "操作",
			Title:    "重启当前聚焦的 Agent 会话",
			Subtitle: "保留上下文并重新连接 CLI 进程",
			Shortcut: "Alt+R",
			Icon:     icoRefresh,
			Run: func() {
				if focused := a.focusedSession(); focused != nil {
					a.restartSession(ctx, focused)
				}
			},
		},
		{
			ID:       "act:zoomin",
			Group:    "操作",
			Title:    "放大终端字体",
			Subtitle: "增大所有实时终端字号 (+1px)",
			Shortcut: "Alt+=",
			Icon:     icoZoomIn,
			Run:      func() { a.adjustFontSize(1) },
		},
		{
			ID:       "act:zoomout",
			Group:    "操作",
			Title:    "缩小终端字体",
			Subtitle: "减小所有实时终端字号 (-1px)",
			Shortcut: "Alt+-",
			Icon:     icoZoomOut,
			Run:      func() { a.adjustFontSize(-1) },
		},
		{
			ID:       "act:zoomreset",
			Group:    "操作",
			Title:    "重置终端字体大小",
			Subtitle: "恢复默认 13.5px 字号",
			Shortcut: "Alt+0",
			Icon:     icoRefresh,
			Run:      func() { a.setFontSize(defaultTermFontSize) },
		},
		{
			ID:       "act:help",
			Group:    "操作",
			Title:    "查看全部快捷键",
			Subtitle: "打开 Qcin GUI 快捷键参考面板",
			Shortcut: "Alt+/",
			Icon:     icoKeyboard,
			Run:      func() { a.helpOpen.Set(true) },
		},
		{
			ID:       "act:settings",
			Group:    "操作",
			Title:    "打开设置",
			Subtitle: "主题配色与终端字体",
			Shortcut: "Alt+,",
			Icon:     icoSettings,
			Run:      func() { a.openSettings() },
		},
	}
	for _, act := range actions {
		if match(act.Title, act.Subtitle, act.Shortcut, "action", "操作") {
			entries = append(entries, act)
		}
	}

	// Themes (light & dark families, with mood tags)
	for _, name := range ghosttyThemePresets {
		thName := name
		tag := paletteTag(thName)
		appearance := themeAppearanceLabel(thName)
		appearanceEn := "light"
		group := "浅色主题"
		if themeIsDark(thName) {
			appearanceEn = "dark"
			group = "深色主题"
		}
		if match(thName, tag, "theme", "主题", "浅色", "深色", appearance, appearanceEn, "color", "配色") {
			entries = append(entries, cmdEntry{
				ID:          "theme:" + thName,
				Group:       group,
				Title:       "切换主题：" + thName,
				Subtitle:    tag + " · " + appearance + " · 同步 Ghostty 终端色彩",
				Swatches:    paletteSwatches(thName),
				HasSwatches: true,
				Run: func() {
					a.applyTheme(thName)
				},
			})
		}
	}

	return entries
}

func (a *qcinApp) commandPaletteView(ctx *ui.Context) {
	ui.DialogBase(a.cmdOpen, func(backdrop, panel ui.Element) {
		items := ui.NewMemoFunc(func() []cmdEntry {
			return a.buildCommandEntries(ctx, a.cmdQuery.Get())
		}, func(x, y []cmdEntry) bool {
			if len(x) != len(y) {
				return false
			}
			for i := range x {
				if x[i].ID != y[i].ID || x[i].Title != y[i].Title || x[i].Subtitle != y[i].Subtitle {
					return false
				}
			}
			return true
		})

		ui.Watch(func() int { return len(items.Get()) }, func(n, _ int) {
			if n == 0 {
				a.cmdIndex.Set(0)
				return
			}
			if cur := a.cmdIndex.Peek(); cur >= n {
				a.cmdIndex.Set(0)
			}
		})

		runSelected := func(idx int) {
			list := items.Peek()
			if idx < 0 || idx >= len(list) {
				return
			}
			fn := list[idx].Run
			a.cmdOpen.Set(false)
			if fn != nil {
				fn()
			}
		}

		backdrop.Style(
			s.Align(s.Center),
			s.Justify(s.Start),
			s.PaddingTop(80),
			s.PaddingX(20),
			ui.Animate(trModal),
			s.Enter(s.Opacity(0)),
			s.Exit(s.Opacity(0)),
			s.Dynamic(func() s.Attr { return s.Background(a.pal().scrim) }),
		).Material(glass.Blur{Radius: 5})

		panel.
			Label("命令面板").
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.22, Tint: p.modalGlassTint}
			}).
			Style(
				s.Width(s.Fill),
				s.MaxWidth(560),
				s.MaxHeight(480),
				s.Radius(22),
				s.BorderWidth(1),
				s.Overflow(s.Clip),
				ui.Animate(trModal),
				s.Enter(s.Opacity(0), s.Scale(0.96), s.Y(-8)),
				s.Exit(s.Opacity(0), s.Scale(0.97), s.Y(-4)),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						modalShadowFor(p),
						ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.borderStrong, Angle: 180}),
					)
				}),
			).
			Children(func() {
				// Spotlight search input bar
				ui.Row().Style(
					s.Width(s.Fill),
					s.Height(50),
					s.NoShrink(true),
					s.Padding(0, 14),
					s.Align(s.Center),
					s.Gap(10),
					s.BorderWidth(0, 0, 1, 0),
					s.Dynamic(func() s.Attr { return s.BorderColor(a.pal().border) }),
				).Children(func() {
					ui.Icon(icoSearch).Style(
						s.Width(16),
						s.Height(16),
						s.NoShrink(true),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accentHover) }),
					)
					ui.TextInputBase(a.cmdQuery).
						Placeholder("输入命令、会话名、目录或主题…").
						OnTextKey(func(tk ui.TextKey) bool {
							list := items.Peek()
							switch tk.Key {
							case ui.KeyDown:
								if len(list) > 0 {
									a.cmdIndex.Set((a.cmdIndex.Peek() + 1) % len(list))
								}
								return true
							case ui.KeyUp:
								if len(list) > 0 {
									a.cmdIndex.Set((a.cmdIndex.Peek() - 1 + len(list)) % len(list))
								}
								return true
							case ui.KeyEnter:
								runSelected(a.cmdIndex.Peek())
								return true
							}
							return false
						}).
						AutoFocus().
						FocusRing(false).
						Style(
							s.Grow(1),
							s.MinWidth(0),
							s.Height(s.Fill),
							s.FontSize(14),
							s.Background(s.Transparent),
							s.BorderWidth(0),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
						)
					a.kbdCap("ESC")
				})

				// Results list
				ui.ScrollView().Style(
					s.Grow(1),
					s.MinHeight(0),
					s.MaxHeight(396),
					s.Width(s.Fill),
					s.Padding(6),
				).Children(func() {
					ui.Column().Style(s.Width(s.Fill), s.Gap(2)).Children(func() {
						ui.Show(func() bool { return len(items.Get()) == 0 }, func() {
							ui.Column().Style(s.Width(s.Fill), s.Padding(28, 12), s.Align(s.Center), s.Gap(4)).Children(func() {
								ui.Text("未找到匹配项").Style(
									s.FontSize(13),
									s.FontWeight(s.Semibold),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
								)
								ui.Text("尝试搜索会话名、分屏、终端或主题名称").Style(
									s.FontSize(11),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
								)
							})
						})

						ui.For(items, func(it cmdEntry) string { return it.ID }, func(it cmdEntry) {
							entry := it
							idxOf := func() int {
								return slices.IndexFunc(items.Get(), func(e cmdEntry) bool { return e.ID == entry.ID })
							}
							ui.ButtonBase().
								Style(
									s.Width(s.Fill),
									s.Padding(8, 10),
									s.Radius(14),
									s.BorderWidth(1),
									s.Cursor(s.CursorPointer),
									ui.Animate(trFast),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										selected := idxOf() == a.cmdIndex.Get()
										if selected {
											return s.Of(s.Background(p.accentSoft), s.BorderColor(p.accentBorder))
										}
										return s.Of(
											s.Background(s.Transparent),
											s.BorderColor(s.Transparent),
											s.Hover(s.Background(p.hover)),
										)
									}),
								).
								OnClick(func() {
									if fn := entry.Run; fn != nil {
										a.cmdOpen.Set(false)
										fn()
									}
								}).
								Children(func() {
									ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(10)).Children(func() {
										ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(10)).Children(func() {
											if entry.HasSwatches {
												ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(2)).Children(func() {
													for _, sw := range entry.Swatches {
														col := sw
														ui.Box().Style(
															s.Width(9),
															s.Height(9),
															s.Radius(5),
															s.Background(col),
															s.BorderWidth(1),
															s.BorderColor(s.RGBA(128, 128, 128, 0.28)),
														)
													}
												})
											} else if entry.Harness != "" {
												ui.Box().Style(
													s.Width(26),
													s.Height(26),
													s.NoShrink(true),
													s.Radius(9),
													s.Align(s.Center),
													s.Justify(s.Center),
													s.Dynamic(func() s.Attr {
														b := harnessStyle(a.pal(), entry.Harness)
														return s.Background(b.SoftBg)
													}),
												).Children(func() {
													ui.Image(func() ui.ImageSource { return harnessBrandSVGFor(entry.Harness, a.pal().dark) }).Fit(ui.Contain).Style(s.Width(16), s.Height(16), s.NoShrink(true))
												})
											} else if entry.HasDot {
												ui.Box().Style(
													s.Width(18),
													s.Height(18),
													s.NoShrink(true),
													s.Align(s.Center),
													s.Justify(s.Center),
												).Children(func() {
													ui.Box().Style(s.Width(8), s.Height(8), s.Radius(4), s.Background(entry.DotColor))
												})
											} else if entry.Icon != nil {
												ui.Box().Style(
													s.Width(24),
													s.Height(24),
													s.NoShrink(true),
													s.Radius(999),
													s.Align(s.Center),
													s.Justify(s.Center),
													s.Dynamic(func() s.Attr {
														p := a.pal()
														return s.Of(s.Background(p.badgeBg), s.TextColor(p.textSecondary))
													}),
												).Children(func() {
													ui.Icon(entry.Icon).Style(s.Width(12), s.Height(12))
												})
											}

											ui.Column().Style(s.Grow(1), s.MinWidth(0), s.Gap(1)).Children(func() {
												ui.Text(entry.Title).Style(
													s.FontSize(13),
													s.FontWeight(s.Semibold),
													s.MaxLines(1),
													s.Ellipsis("…"),
													s.Overflow(s.Clip),
													s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
												)
												ui.Text(entry.Subtitle).Style(
													s.FontSize(11),
													s.MaxLines(1),
													s.Ellipsis("…"),
													s.Overflow(s.Clip),
													s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
												)
											})
										})

										ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(6)).Children(func() {
											ui.Text(entry.Group).Style(
												s.FontSize(10),
												s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted.Alpha(0.75)) }),
											)
											if entry.Shortcut != "" {
												a.kbdCap(entry.Shortcut)
											}
										})
									})
								})
						})
					})
				})

				// Footer hints
				ui.Row().Style(
					s.Width(s.Fill),
					s.Height(34),
					s.NoShrink(true),
					s.Padding(0, 14),
					s.Align(s.Center),
					s.Justify(s.SpaceBetween),
					s.BorderWidth(1, 0, 0, 0),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.input.Alpha(0.5)), s.BorderColor(p.border))
					}),
				).Children(func() {
					ui.Row().Style(s.Align(s.Center), s.Gap(10)).Children(func() {
						a.shortcutHint("↑↓", "选择")
						a.shortcutHint("Enter", "执行")
						a.shortcutHint("Esc", "关闭")
					})
					ui.Text(func() string {
						return a.themeName.Get()
					}).Style(
						s.FontSize(10),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
				})
			})
	})
}

func (a *qcinApp) openSettings() {
	a.themeTabDark.Set(a.pal().dark)
	a.settingsOpen.Set(true)
}

func (a *qcinApp) toggleSettings() {
	if a.settingsOpen.Peek() {
		a.settingsOpen.Set(false)
		return
	}
	a.openSettings()
}

func (a *qcinApp) themeAppearanceTabs() {
	tabs := []struct {
		label string
		dark  bool
		icon  *ui.SVG
	}{
		{"浅色", false, icoSun},
		{"深色", true, icoMoon},
	}
	ui.Row().Style(
		s.Width(s.Fill),
		s.Padding(3),
		s.Radius(999),
		s.Gap(2),
		s.BorderWidth(1),
		s.Dynamic(func() s.Attr {
			p := a.pal()
			return s.Of(s.Background(p.inputWell), s.BorderColor(p.border))
		}),
	).Children(func() {
		for _, tab := range tabs {
			dark := tab.dark
			ui.ButtonBase().
				Label("主题分组 "+tab.label).
				Tooltip(tab.label+"主题").
				Style(
					s.Grow(1),
					s.Height(26),
					s.Radius(999),
					s.Align(s.Center),
					s.Justify(s.Center),
					s.BorderWidth(1),
					s.Cursor(s.CursorPointer),
					ui.Animate(trFast),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						if a.themeTabDark.Get() == dark {
							return s.Of(
								s.Background(p.card),
								s.BorderColor(p.accentBorder),
								s.TextColor(p.text),
								pillShadowFor(p),
							)
						}
						return s.Of(
							s.Background(s.Transparent),
							s.BorderColor(s.Transparent),
							s.TextColor(p.textMuted),
							s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.textSecondary))),
						)
					}),
				).
				OnClick(func() { a.themeTabDark.Set(dark) }).
				Children(func() {
					ui.Row().Style(s.Align(s.Center), s.Justify(s.Center), s.Gap(4)).Children(func() {
						ui.Icon(tab.icon).Style(s.Width(11), s.Height(11), s.NoShrink(true))
						ui.Text(tab.label).Style(s.FontSize(11), s.FontWeight(s.Medium), s.NoWrap(true))
					})
				})
		}
	})
}

func (a *qcinApp) themePickerList(labelPrefix string, closePopover bool) {
	a.themeAppearanceTabs()
	ui.Column().Style(s.Width(s.Fill), s.Gap(3)).Children(func() {
		ui.For(func() []string {
			return themePresetsForAppearance(a.themeTabDark.Get())
		}, func(name string) string { return name }, func(name string) {
			a.themeChoiceRow(labelPrefix+name, name, closePopover)
		})
	})
}

func (a *qcinApp) themeChoiceRow(accessibleLabel, thName string, closePopover bool) {
	sw := paletteSwatches(thName)
	tag := paletteTag(thName)
	ui.ButtonBase().
		Label(accessibleLabel).
		Style(
			s.Width(s.Fill),
			s.Height(36),
			s.Padding(0, 9),
			s.Radius(12),
			s.Align(s.Center),
			s.BorderWidth(1),
			s.Cursor(s.CursorPointer),
			ui.Animate(trFast),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if a.themeName.Get() == thName {
					return s.Of(s.Background(p.accentSoft), s.BorderColor(p.accentBorder))
				}
				return s.Of(
					s.Background(s.Transparent),
					s.BorderColor(s.Transparent),
					s.Hover(s.Background(p.hover)),
				)
			}),
		).
		OnClick(func() {
			a.applyTheme(thName)
			if closePopover {
				a.themePopoverOpen.Set(false)
			}
		}).
		Children(func() {
			ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(8)).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(8), s.MinWidth(0)).Children(func() {
					ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(2)).Children(func() {
						for _, col := range sw {
							c := col
							ui.Box().Style(
								s.Width(8),
								s.Height(8),
								s.Radius(999),
								s.Background(c),
								s.BorderWidth(1),
								s.BorderColor(s.RGBA(128, 128, 128, 0.25)),
							)
						}
					})
					ui.Text(thName).Style(
						s.FontSize(12),
						s.FontWeight(s.Medium),
						s.MaxLines(1),
						s.Ellipsis("…"),
						s.Overflow(s.Clip),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							if a.themeName.Get() == thName {
								return s.TextColor(p.text)
							}
							return s.TextColor(p.textSecondary)
						}),
					)
				})

				ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(5)).Children(func() {
					ui.Box().Style(
						s.Padding(1, 6),
						s.Radius(999),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.badgeBg), s.TextColor(p.textMuted))
						}),
					).Children(func() {
						ui.Text(tag).Style(s.FontSize(9), s.FontWeight(s.Semibold), s.NoWrap(true))
					})
					ui.Show(func() bool { return a.themeName.Get() == thName }, func() {
						ui.Icon(icoCheck).Style(
							s.Width(13),
							s.Height(13),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accentHover) }),
						)
					})
				})
			})
		})
}

func (a *qcinApp) themePickerPopover(anchor ui.Element) {
	ui.PopoverBase(anchor, a.themePopoverOpen, func(panel ui.Element) {
		panel.
			Label("选择主题").
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.28, Tint: p.modalGlassTint}
			}).
			Style(
				s.Width(296),
				s.Padding(8),
				s.Radius(20),
				s.Gap(3),
				s.BorderWidth(1),
				ui.Animate(trPopover),
				s.Enter(s.Opacity(0), s.Scale(0.95), s.Y(6)),
				s.Exit(s.Opacity(0), s.Scale(0.96), s.Y(4)),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						modalShadowFor(p),
						ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.borderStrong, Angle: 180}),
					)
				}),
			).
			Children(func() {
				ui.Row().Style(s.Width(s.Fill), s.Padding(4, 8, 5, 8), s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
					ui.Text("Ghostty 配色主题").Style(
						s.FontSize(10),
						s.FontWeight(s.Bold),
						s.LetterSpacing(0.5),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
					ui.Icon(icoPalette).Style(
						s.Width(12),
						s.Height(12),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
				})

				a.themePickerList("主题 ", true)
			})
	}, ui.Placement{
		Side:           ui.SideTop,
		Align:          s.Start,
		Offset:         8,
		SwallowOutside: true,
	})
}

func (a *qcinApp) toastViewportView() {
	ui.ToastViewportBase(func(v ui.Element) {
		v.Style(s.AlignSelf(s.End), s.Margin(s.AutoMargin, 16, 44, 0), s.Gap(8))
	}, func(t ui.ToastParts) {
		t.Root.
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.25, Tint: p.modalGlassTint}
			}).
			Style(
				s.MinWidth(230),
				s.MaxWidth(380),
				s.Padding(10, 14),
				s.Radius(999),
				s.BorderWidth(1),
				s.Align(s.Center),
				s.Gap(10),
				s.Direction(s.Horizontal),
				ui.Animate(trSnappy),
				s.Enter(s.Opacity(0), s.Y(12), s.Scale(0.96)),
				s.Exit(s.Opacity(0), s.Y(8), s.Scale(0.96)),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						cardShadowFor(p),
						ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.borderStrong, Angle: 180}),
					)
				}),
			).
			Children(func() {
				dotColor := func() s.Color {
					p := a.pal()
					if t.Type == "error" {
						return p.danger
					}
					if t.Type == "warning" {
						return p.amber
					}
					return p.accent
				}
				ui.Box().Style(
					s.Width(8),
					s.Height(8),
					s.NoShrink(true),
					s.Radius(999),
					s.Dynamic(func() s.Attr { return s.Background(dotColor()) }),
				)
				ui.Text(t.Title).Style(
					s.Grow(1),
					s.MinWidth(0),
					s.FontSize(12),
					s.FontWeight(s.Medium),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
				)
				if t.Action != "" {
					t.ActionButton().
						Style(
							s.NoShrink(true),
							s.Height(26),
							s.Padding(0, 11),
							s.Radius(999),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.Cursor(s.CursorPointer),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(p.accentSoft),
									s.TextColor(p.accentHover),
									s.Hover(s.Background(p.accentBorder)),
								)
							}),
						).
						Children(func() {
							ui.Text(t.Action).Style(s.FontSize(11), s.FontWeight(s.Bold), s.NoWrap(true))
						})
				}
				t.CloseButton().
					Label("关闭通知").
					Style(
						s.Width(22),
						s.Height(22),
						s.NoShrink(true),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(s.Transparent),
								s.TextColor(p.textMuted),
								s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.text))),
							)
						}),
					).
					Children(func() {
						ui.Icon(icoClose).Style(s.Width(11), s.Height(11))
					})
			})
	})
}

func (a *qcinApp) fileDropOverlayView() {
	ui.Show(a.fileDragHover, func() {
		ui.Box().
			Style(
				s.Position(s.Absolute),
				s.Insets(0),
				s.Align(s.Center),
				s.Justify(s.Center),
				ui.Animate(trFast),
				s.Enter(s.Opacity(0)),
				s.Exit(s.Opacity(0)),
				s.Dynamic(func() s.Attr { return s.Background(a.pal().scrim) }),
			).
			Material(glass.Blur{Radius: 6}).
			IgnoreInput(true).
			Children(func() {
				ui.Column().
					MaterialFunc(func() ui.Material {
						p := a.pal()
						return glass.Glass{Style: glass.Regular, Clarity: 0.28, Tint: p.modalGlassTint}
					}).
					Style(
						s.Padding(28, 38),
						s.Radius(24),
						s.Gap(10),
						s.Align(s.Center),
						s.BorderWidth(2),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								modalShadowFor(p),
								s.BorderColor(p.cyan),
							)
						}),
					).
					Children(func() {
						ui.Icon(icoFolderOpen).Style(
							s.Width(32),
							s.Height(32),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().cyan) }),
						)
						ui.Text("松开鼠标即可挂载项目目录").Style(
							s.FontSize(16),
							s.FontWeight(s.Bold),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
						)
						ui.Text("仅建立侧栏挂载引用，绝不会改动原目录中的任何文件").Style(
							s.FontSize(12),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
					})
			})
	})
}

func (a *qcinApp) renameDialogView() {
	ui.DialogBase(a.renameOpen, func(backdrop, panel ui.Element) {
		backdrop.Style(
			s.Align(s.Center),
			s.Justify(s.Center),
			ui.Animate(trModal),
			s.Enter(s.Opacity(0)),
			s.Exit(s.Opacity(0)),
			s.Dynamic(func() s.Attr { return s.Background(a.pal().scrim) }),
		).Material(glass.Blur{Radius: 5})

		panel.
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.24, Tint: p.modalGlassTint}
			}).
			Style(
				s.Width(404),
				s.Padding(24),
				s.Radius(22),
				s.BorderWidth(1),
				s.Gap(14),
				ui.Animate(trModal),
				s.Enter(s.Opacity(0), s.Scale(0.96), s.Y(6)),
				s.Exit(s.Opacity(0), s.Scale(0.96), s.Y(4)),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						modalShadowFor(p),
						ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.borderStrong, Angle: 180}),
					)
				}),
			).Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
				ui.Icon(icoEdit).Style(
					s.Width(16),
					s.Height(16),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accentHover) }),
				)
				ui.Text("重命名会话").Style(
					s.FontSize(15),
					s.FontWeight(s.Bold),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
				)
			})

			ui.TextInput(a.renameDraft).
				Placeholder("输入新的会话标题…").
				OnSubmit(func() { a.commitRename() }).
				AutoFocus().
				Style(
					s.Width(s.Fill),
					s.Height(38),
					s.Padding(0, 16),
					s.Radius(999),
					s.FontSize(13),
					s.BorderWidth(1),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(
							s.Background(p.card.Alpha(0.92)),
							s.BorderColor(p.borderStrong),
							s.TextColor(p.text),
							s.Focused(s.BorderColor(p.accent)),
						)
					}),
				)

			ui.Row().Style(s.Justify(s.End), s.Gap(8), s.PaddingTop(2)).Children(func() {
				ui.ButtonBase().
					Style(
						s.Height(36),
						s.Padding(0, 16),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.card.Alpha(0.85)),
								s.BorderColor(p.border),
								s.TextColor(p.textSecondary),
								s.Hover(s.Background(p.hover)),
							)
						}),
					).
					OnClick(func() {
						a.renameOpen.Set(false)
						a.renameTarget.Set(nil)
					}).
					Children(func() {
						ui.Text("取消").Style(s.FontSize(12), s.FontWeight(s.Medium))
					})

				ui.ButtonBase().
					Style(
						s.Height(36),
						s.Padding(0, 18),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
								s.TextColor(p.accentText),
								s.Shadow(s.BoxShadow{Y: 3, Blur: 12, Color: p.btnShadow}),
							)
						}),
					).
					OnClick(func() { a.commitRename() }).
					Children(func() {
						ui.Text("保存名称").Style(s.FontSize(12), s.FontWeight(s.Bold))
					})
			})
		})
	})
}

func (a *qcinApp) deleteDialogView() {
	ui.DialogBase(a.deleteOpen, func(backdrop, panel ui.Element) {
		backdrop.Style(
			s.Align(s.Center),
			s.Justify(s.Center),
			ui.Animate(trModal),
			s.Enter(s.Opacity(0)),
			s.Exit(s.Opacity(0)),
			s.Dynamic(func() s.Attr { return s.Background(a.pal().scrim) }),
		).Material(glass.Blur{Radius: 5})

		panel.
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.24, Tint: p.modalGlassTint}
			}).
			Style(
				s.Width(424),
				s.Padding(24),
				s.Radius(22),
				s.BorderWidth(1),
				s.Gap(14),
				ui.Animate(trModal),
				s.Enter(s.Opacity(0), s.Scale(0.96), s.Y(6)),
				s.Exit(s.Opacity(0), s.Scale(0.96), s.Y(4)),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						modalShadowFor(p),
						ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.borderStrong, Angle: 180}),
					)
				}),
			).Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Gap(10)).Children(func() {
				ui.Box().Style(
					s.Width(36),
					s.Height(36),
					s.NoShrink(true),
					s.Radius(999),
					s.Align(s.Center),
					s.Justify(s.Center),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.dangerSoft), s.TextColor(p.danger))
					}),
				).Children(func() {
					ui.Icon(icoAlert).Style(s.Width(17), s.Height(17))
				})
				ui.Text(func() string {
					if t := a.deleteTarget.Get(); t != nil {
						if t.CustomPath != "" {
							return "从侧栏移除外部项目？"
						}
						return "确认删除会话「" + t.Title.Get() + "」？"
					}
					return "确认删除会话？"
				}).Style(
					s.FontSize(15),
					s.FontWeight(s.Bold),
					s.Grow(1),
					s.MinWidth(0),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
				)
			})

			ui.Text(func() string {
				if t := a.deleteTarget.Get(); t != nil {
					if t.CustomPath != "" {
						return "外部挂载目录 " + shortPath(t.CustomPath) + " 的任何文件都不会被删除，仅从 Qcin 侧栏移除。"
					}
					return "将停止该会话终端并删除 ~/QcinSpace 内的对应会话目录。"
				}
				return ""
			}).Style(
				s.FontSize(13),
				s.LineHeight(1.5),
				s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
			)

			ui.Row().Style(s.Justify(s.End), s.Gap(8), s.PaddingTop(4)).Children(func() {
				ui.ButtonBase().
					Style(
						s.Height(36),
						s.Padding(0, 16),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.card.Alpha(0.85)),
								s.BorderColor(p.border),
								s.TextColor(p.textSecondary),
								s.Hover(s.Background(p.hover)),
							)
						}),
					).
					OnClick(func() {
						a.deleteOpen.Set(false)
						a.deleteTarget.Set(nil)
					}).
					Children(func() {
						ui.Text("取消").Style(s.FontSize(12), s.FontWeight(s.Medium))
					})

				ui.ButtonBase().
					Style(
						s.Height(36),
						s.Padding(0, 18),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.danger),
								s.TextColor(readableOn(p.danger)),
								s.Hover(s.Opacity(0.9)),
							)
						}),
					).
					OnClick(func() {
						target := a.deleteTarget.Peek()
						a.deleteOpen.Set(false)
						a.deleteTarget.Set(nil)
						a.confirmDeleteSession(target)
					}).
					Children(func() {
						ui.Text("确认移除").Style(s.FontSize(12), s.FontWeight(s.Bold))
					})
			})
		})
	})
}

func (a *qcinApp) helpDialogView() {
	ui.DialogBase(a.helpOpen, func(backdrop, panel ui.Element) {
		backdrop.Style(
			s.Align(s.Center),
			s.Justify(s.Center),
			ui.Animate(trModal),
			s.Enter(s.Opacity(0)),
			s.Exit(s.Opacity(0)),
			s.Dynamic(func() s.Attr { return s.Background(a.pal().scrim) }),
		).Material(glass.Blur{Radius: 5})

		panel.
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.24, Tint: p.modalGlassTint}
			}).
			Style(
				s.Width(524),
				s.Padding(24),
				s.Radius(22),
				s.BorderWidth(1),
				s.Gap(12),
				ui.Animate(trModal),
				s.Enter(s.Opacity(0), s.Scale(0.96), s.Y(6)),
				s.Exit(s.Opacity(0), s.Scale(0.96), s.Y(4)),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						modalShadowFor(p),
						ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.borderStrong, Angle: 180}),
					)
				}),
			).Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
					ui.Icon(icoKeyboard).Style(
						s.Width(16),
						s.Height(16),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accentHover) }),
					)
					ui.Text("Qcin GUI 快捷键").Style(
						s.FontSize(15),
						s.FontWeight(s.Bold),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
					)
				})
				ui.Box().Style(
					s.Padding(3, 9),
					s.Radius(999),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.greenSoft), s.TextColor(p.green))
					}),
				).Children(func() {
					ui.Text("Ctrl+* / Esc / Tab 全量透传 CLI").Style(s.FontSize(10), s.FontWeight(s.Semibold))
				})
			})

			ui.Box().Style(
				s.Width(s.Fill),
				s.Height(1),
				s.Dynamic(func() s.Attr { return s.Background(a.pal().border) }),
			)

			rows := [][2]string{
				{"Alt+K / P", "打开命令面板（会话、操作、主题直达）"},
				{"Alt+N", "新建 Agent 会话（草稿启动器）"},
				{"Alt+1~9", "快速直达第 1~9 个侧栏会话"},
				{"Alt+↑ / ↓", "切换上一个 / 下一个会话"},
				{"Alt+B", "折叠 / 展开左侧工作区侧栏"},
				{"Alt+\\", "开启 / 关闭双 Agent 并排分屏"},
				{"Alt+[ / ]", "在分屏左右窗格间切换焦点"},
				{"Alt+.", "分屏一键交接对侧 Agent 最新输出"},
				{"Alt+T", "唤出 / 后台保活临时终端抽屉"},
				{"Alt+J", "打开 / 关闭提示词模板快速插入"},
				{"Alt+F", "在当前终端历史中搜索（Ghostty 引擎）"},
				{"Alt+R", "重启当前聚焦的 Agent 会话"},
				{"Alt+= / - / 0", "放大 / 缩小 / 重置终端字体大小"},
				{"Alt+/", "打开 / 关闭此快捷键面板"},
				{"Alt+,", "打开 / 关闭设置面板"},
			}
			ui.Column().Style(s.Width(s.Fill), s.Gap(5)).Children(func() {
				for _, r := range rows {
					row := r
					ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Padding(2, 0)).Children(func() {
						ui.Text(row[1]).Style(
							s.FontSize(12),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
						)
						a.kbdCap(row[0])
					})
				}
			})

			ui.Row().Style(s.Justify(s.End), s.PaddingTop(6)).Children(func() {
				ui.ButtonBase().
					Style(
						s.Height(36),
						s.Padding(0, 20),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
								s.TextColor(p.accentText),
								s.Shadow(s.BoxShadow{Y: 3, Blur: 12, Color: p.btnShadow}),
							)
						}),
					).
					OnClick(func() { a.helpOpen.Set(false) }).
					Children(func() {
						ui.Text("知道了").Style(s.FontSize(12), s.FontWeight(s.Bold))
					})
			})
		})
	})
}

func (a *qcinApp) settingsDialogView() {
	ui.DialogBase(a.settingsOpen, func(backdrop, panel ui.Element) {
		backdrop.Style(
			s.Align(s.Center),
			s.Justify(s.Center),
			ui.Animate(trModal),
			s.Enter(s.Opacity(0)),
			s.Exit(s.Opacity(0)),
			s.Dynamic(func() s.Attr { return s.Background(a.pal().scrim) }),
		).Material(glass.Blur{Radius: 5})

		panel.
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.24, Tint: p.modalGlassTint}
			}).
			Style(
				s.Width(452),
				s.Padding(22),
				s.Radius(22),
				s.BorderWidth(1),
				s.Gap(14),
				ui.Animate(trModal),
				s.Enter(s.Opacity(0), s.Scale(0.96), s.Y(6)),
				s.Exit(s.Opacity(0), s.Scale(0.96), s.Y(4)),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						modalShadowFor(p),
						ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.borderStrong, Angle: 180}),
					)
				}),
			).Children(func() {
			// Header
			ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(9)).Children(func() {
					ui.Box().Style(
						s.Width(30),
						s.Height(30),
						s.Radius(10),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.accentSoft), s.TextColor(p.accentHover))
						}),
					).Children(func() {
						ui.Icon(icoSettings).Style(s.Width(15), s.Height(15), s.NoShrink(true))
					})
					ui.Text("设置").Style(
						s.FontSize(15),
						s.FontWeight(s.Bold),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
					)
				})
				ui.ButtonBase().
					Label("关闭设置").
					Tooltip("关闭设置 (Esc)").
					Style(
						s.Width(28),
						s.Height(28),
						s.NoShrink(true),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(s.Transparent),
								s.TextColor(p.textMuted),
								s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.text))),
							)
						}),
					).
					OnClick(func() { a.settingsOpen.Set(false) }).
					Children(func() {
						ui.Icon(icoClose).Style(s.Width(13), s.Height(13), s.NoShrink(true))
					})
			})

			// Theme picker
			ui.Column().Style(s.Width(s.Fill), s.Gap(6)).Children(func() {
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
					ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
						ui.Icon(icoPalette).Style(
							s.Width(13),
							s.Height(13),
							s.NoShrink(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
						ui.Text("主题配色").Style(
							s.FontSize(11),
							s.FontWeight(s.Semibold),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
						)
					})
					ui.Text(func() string { return a.themeName.Get() }).Style(
						s.FontSize(10),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
				})

				a.themePickerList("设置主题 ", false)
			})

			// Layout density
			ui.Column().Style(s.Width(s.Fill), s.Gap(7)).Children(func() {
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
					ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
						ui.Icon(icoGauge).Style(
							s.Width(13),
							s.Height(13),
							s.NoShrink(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
						ui.Text("界面紧凑度").Style(
							s.FontSize(11),
							s.FontWeight(s.Semibold),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
						)
					})
					ui.Text(func() string {
						v := a.density.Get()
						return fmt.Sprintf("%s · %d%%", densityLabel(v), int(v+0.5))
					}).Style(
						s.FontSize(10),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
				})
				ui.Slider(a.density, 1, 100).
					Label("界面紧凑度").
					OnChange(func() { a.persistPrefs() }).
					Style(s.Width(s.Fill))
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.PaddingX(a.scaledF(2))).Children(func() {
					ui.Text("紧凑").Style(s.FontSize(9), s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted.Alpha(0.8)) }))
					ui.Text("标准").Style(s.FontSize(9), s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted.Alpha(0.8)) }))
					ui.Text("宽松").Style(s.FontSize(9), s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted.Alpha(0.8)) }))
				})
			})

			ui.Box().Style(
				s.Width(s.Fill),
				s.Height(1),
				s.Dynamic(func() s.Attr { return s.Background(a.pal().border) }),
			)

			// Terminal font size
			ui.Column().Style(s.Width(s.Fill), s.Gap(8)).Children(func() {
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Gap(6)).Children(func() {
					ui.Icon(icoTerminal).Style(
						s.Width(13),
						s.Height(13),
						s.NoShrink(true),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
					ui.Text("终端字体").Style(
						s.FontSize(11),
						s.FontWeight(s.Semibold),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
					)
				})
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Gap(8)).Children(func() {
					a.iconButton(icoMinus, "设置减小字体", "减小终端字体", false, s.Color{}, func() {
						a.adjustFontSize(-1)
					})
					ui.Box().Style(
						s.Grow(1),
						s.Height(32),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.inputWell), s.BorderWidth(1), s.BorderColor(p.border))
						}),
					).Children(func() {
						ui.Text(func() string {
							return fmt.Sprintf("%.1fpx", a.fontSize.Get())
						}).Style(
							s.FontSize(12),
							s.FontWeight(s.Semibold),
							s.NoWrap(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
						)
					})
					a.iconButton(icoPlus, "设置增大字体", "放大终端字体", false, s.Color{}, func() {
						a.adjustFontSize(1)
					})
					a.iconButton(icoRefresh, "设置重置字体", "恢复默认 13.5px 字号", false, s.Color{}, func() {
						a.setFontSize(defaultTermFontSize)
					})
				})
			})

			// Footer actions
			ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.PaddingTop(2)).Children(func() {
				ui.ButtonBase().
					Label("恢复默认设置").
					Style(
						s.Height(34),
						s.Padding(0, 11),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(s.Transparent),
								s.BorderColor(p.border),
								s.TextColor(p.textMuted),
								s.Hover(s.Of(s.Background(p.card), s.TextColor(p.text), s.BorderColor(p.borderStrong))),
							)
						}),
					).
					OnClick(func() { a.resetPreferences() }).
					Children(func() {
						ui.Row().Style(s.Align(s.Center), s.Gap(5)).Children(func() {
							ui.Icon(icoRefresh).Style(s.Width(12), s.Height(12), s.NoShrink(true))
							ui.Text("恢复默认").Style(s.FontSize(11), s.FontWeight(s.Medium), s.NoWrap(true))
						})
					})

				ui.ButtonBase().
					Label("完成设置").
					Style(
						s.Height(34),
						s.Padding(0, 16),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
								s.TextColor(p.accentText),
								s.Shadow(s.BoxShadow{Y: 3, Blur: 12, Color: p.btnShadow}),
							)
						}),
					).
					OnClick(func() { a.settingsOpen.Set(false) }).
					Children(func() {
						ui.Text("完成").Style(s.FontSize(12), s.FontWeight(s.Bold), s.NoWrap(true))
					})
			})
		})
	})
}
