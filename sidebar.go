package main

import (
	"fmt"
	"slices"
	"strconv"
	"time"

	"github.com/egoist/mygo"
	"github.com/egoist/mygo/plugins/glass"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

func (a *qcinApp) sidebarView(ctx *ui.Context, filtered *ui.Memo[[]*Session]) {
	var themeAnchor ui.Element

	// Live counts for filter segments
	counts := ui.NewMemo(func() [3]int {
		all := a.sessions.Get()
		var running, pinned int
		for _, sess := range all {
			if sess.Term.Get() != nil || sess.Status.Get() == StatusRunning {
				running++
			}
			if sess.Pinned.Get() {
				pinned++
			}
		}
		return [3]int{len(all), running, pinned}
	})

	ui.Column().
		Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Background(p.sidebar)
			}),
		).
		Children(func() {
			// Brand Header (50px fixed height, draggable frameless title area)
			ui.Row().DragWindow().Style(
				s.Width(s.Fill),
				s.Height(a.scaledF(50)),
				s.NoShrink(true),
				s.PaddingX(a.scaledF(14)),
				s.Align(s.Center),
				s.Justify(s.SpaceBetween),
			).Children(func() {
				ui.Box().
					Label("Qcin").
					Tooltip("Qcin v"+appVersion).
					Style(
						s.NoShrink(true),
						s.Align(s.Center),
						s.Justify(s.Center),
					).Children(func() {
					ui.Image(func() ui.ImageSource { return qcinWordmarkSource(a.pal().dark) }).
						Fit(ui.Contain).
						Style(
							s.Width(a.scaledF(28*wordmarkAspect)),
							s.Height(a.scaledF(28)),
							s.NoShrink(true),
						)
				})

				ui.Row().Style(s.Align(s.Center), s.Gap(3)).Children(func() {
					a.iconButton(icoCommand, "打开命令面板", "命令面板 (Alt+K)", false, s.Color{}, func() {
						a.openCommandPalette()
					})
					a.iconButton(icoKeyboard, "打开快捷键面板", "快捷键面板 (Alt+/)", false, s.Color{}, func() {
						a.helpOpen.Set(true)
					})
				})
			})

			// Controls block
			ui.Column().Style(
				s.Width(s.Fill),
				s.NoShrink(true),
				s.PaddingX(a.scaledF(12)),
				s.PaddingY(a.scaledF(8)),
				s.Gap(a.scaledF(8)),
			).Children(func() {
				// Unified action + search row: filter pill + circular New Session + circular Mount Directory
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Gap(a.scaledF(6))).Children(func() {
					ui.Row().Style(
						s.Grow(1),
						s.MinWidth(0),
						s.Height(a.scaledF(34)),
						s.PaddingX(a.scaledF(10)),
						s.Radius(999),
						s.Align(s.Center),
						s.Gap(a.scaledF(6)),
						s.BorderWidth(1),
						ui.Animate(trFast),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.card.Alpha(0.86)),
								s.BorderColor(p.border),
								s.Hover(s.Of(s.Background(p.card), s.BorderColor(p.borderStrong))),
							)
						}),
					).Children(func() {
						ui.Icon(icoSearch).Style(
							s.Width(13),
							s.Height(13),
							s.NoShrink(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
						ui.TextInputBase(a.searchQuery).
							Placeholder("筛选…").
							FocusRing(false).
							Style(
								s.Grow(1),
								s.MinWidth(0),
								s.Height(s.Fill),
								s.Padding(0, 4),
								s.FontSize(12),
								s.Background(s.Transparent),
								s.BorderWidth(0),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
							)
						ui.Show(func() bool { return a.searchQuery.Get() != "" }, func() {
							a.rowActionIcon(icoClose, "清除搜索", func(p uiPalette) s.Color { return p.text }, func() {
								a.searchQuery.Set("")
							})
						})
					})

					ui.ButtonBase().
						Label("新建会话").
						Tooltip("新建 Agent 会话 (Alt+N)").
						Style(
							s.Width(a.scaledF(34)),
							s.Height(a.scaledF(34)),
							s.NoShrink(true),
							s.Radius(999),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.Cursor(s.CursorPointer),
							ui.Animate(trFast),
							s.Hover(s.Y(-0.8)),
							s.Pressed(s.Scale(0.94), s.Y(0)),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
									s.TextColor(p.accentText),
									s.Shadow(s.BoxShadow{Y: 3, Blur: 12, Color: p.btnShadow}),
								)
							}),
						).
						OnClick(func() { a.activeID.Set("") }).
						Children(func() {
							ui.Icon(icoPlus).Style(s.Width(15), s.Height(15), s.NoShrink(true))
						})

					ui.ButtonBase().
						Label("挂载目录").
						Tooltip("挂载本地项目目录（也可直接拖入文件夹）").
						Style(
							s.Width(a.scaledF(34)),
							s.Height(a.scaledF(34)),
							s.NoShrink(true),
							s.Radius(999),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.BorderWidth(1),
							s.Cursor(s.CursorPointer),
							ui.Animate(trFast),
							s.Hover(s.Y(-0.5)),
							s.Pressed(s.Scale(0.94), s.Y(0)),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(p.card),
									s.BorderColor(p.border),
									s.TextColor(p.cyan),
									pillShadowFor(p),
									s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.cyan.Alpha(0.45)), s.Shadow(s.BoxShadow{Y: 2, Blur: 8, Color: p.cyan.Alpha(0.20)}))),
								)
							}),
						).
						OnClick(func() {
							go func() {
								paths, err := mygo.Dialog.Open(mygo.OpenDialogOptions{
									Title:     "选择要挂载的本地项目目录",
									Directory: true,
								})
								if err == nil && len(paths) > 0 && ctx != nil {
									p := paths[0]
									ctx.Post(func() { a.mountExternalFolder(ctx, p) })
								}
							}()
						}).
						Children(func() {
							ui.Icon(icoFolder).Style(s.Width(14), s.Height(14), s.NoShrink(true))
						})
				})

				// Iconic segmented pill filter track with live counts
				ui.Row().Style(
					s.Width(s.Fill),
					s.Padding(a.scaledF(3)),
					s.Radius(999),
					s.Gap(a.scaledF(2)),
					s.BorderWidth(1),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.inputWell), s.BorderColor(p.border))
					}),
				).Children(func() {
					a.filterSegment("全部", "全部会话", icoLayers, nil, filterAll, func() int { return counts.Get()[0] })
					a.filterSegment("运行中", "运行中的会话", nil, func(p uiPalette) s.Color { return p.green }, filterRunning, func() int { return counts.Get()[1] })
					a.filterSegment("已固定", "已固定的会话", icoPin, func(p uiPalette) s.Color { return p.amber }, filterPinned, func() int { return counts.Get()[2] })
				})
			})

			// Scrollable session list with Liquid Glass top/bottom scroll edges
			ui.Box().Style(
				s.Grow(1),
				s.MinHeight(0),
				s.Width(s.Fill),
				s.Overflow(s.Clip),
			).Children(func() {
				ui.ScrollView().Style(
					s.Width(s.Fill),
					s.Height(s.Fill),
					s.Dynamic(func() s.Attr { return s.Padding(a.scaled(6), a.scaled(10), a.scaled(16), a.scaled(10)) }),
				).Children(func() {
					ui.Column().Style(s.Width(s.Fill), s.Gap(a.scaledF(4))).Children(func() {
						ui.Show(func() bool { return len(filtered.Get()) == 0 }, func() {
							ui.Column().Style(
								s.Width(s.Fill),
								s.PaddingX(a.scaledF(14)),
								s.PaddingY(a.scaledF(20)),
								s.Radius(18),
								s.Align(s.Center),
								s.Gap(a.scaledF(7)),
								s.BorderWidth(1),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									return s.Of(s.Background(p.card.Alpha(0.75)), s.BorderColor(p.border))
								}),
							).Children(func() {
								ui.Box().Style(
									s.Width(42),
									s.Height(42),
									s.Radius(999),
									s.Align(s.Center),
									s.Justify(s.Center),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(s.Background(p.accentSoft), s.BorderWidth(1), s.BorderColor(p.accentBorder), s.TextColor(p.accentHover))
									}),
								).Children(func() {
									ui.Icon(icoLayers).Style(s.Width(18), s.Height(18))
								})
								a.kbdCap("Alt+N")
								ui.Show(func() bool {
									return a.searchQuery.Get() != "" || a.filter.Get() != filterAll
								}, func() {
									ui.ButtonBase().
										Label("清除筛选").
										Tooltip("清除搜索与筛选条件").
										Style(
											s.Width(28),
											s.Height(28),
											s.Radius(999),
											s.MarginTop(2),
											s.BorderWidth(1),
											s.Align(s.Center),
											s.Justify(s.Center),
											s.Cursor(s.CursorPointer),
											s.Dynamic(func() s.Attr {
												p := a.pal()
												return s.Of(
													s.Background(p.card),
													s.BorderColor(p.border),
													s.TextColor(p.accentHover),
													pillShadowFor(p),
													s.Hover(s.Background(p.elevated)),
												)
											}),
										).
										OnClick(func() {
											a.searchQuery.Set("")
											a.filter.Set(filterAll)
										}).
										Children(func() {
											ui.Icon(icoClose).Style(s.Width(12), s.Height(12), s.NoShrink(true))
										})
								})
							})
						})

						projectGroups := func() []projectSessionGroup {
							groups, _ := partitionSessions(filtered.Get(), func(sess *Session) string { return sess.GitRoot.Get() })
							return groups
						}
						chatSessions := func() []*Session {
							_, chats := partitionSessions(filtered.Get(), func(sess *Session) string { return sess.GitRoot.Get() })
							return chats
						}

						ui.Show(func() bool { return len(projectGroups()) > 0 }, func() {
							a.sidebarSectionLabel(icoFolderGit, "项目组", func() int { return len(projectGroups()) })
							ui.For(projectGroups, func(group projectSessionGroup) string { return group.Root }, func(group projectSessionGroup) {
								a.projectGroupCard(ctx, filtered, group)
							})
						})

						ui.Show(func() bool { return len(chatSessions()) > 0 }, func() {
							ui.Column().Style(
								s.Width(s.Fill),
								s.PaddingLeft(a.scaledF(4)),
								s.Gap(a.scaledF(4)),
							).Children(func() {
								a.sidebarSectionLabel(icoChat, "普通对话", func() int { return len(chatSessions()) })
								ui.For(chatSessions, func(item *Session) string { return item.ID }, func(item *Session) {
									a.sessionRow(ctx, filtered, item)
								})
							})
						})
					})
				})

				// Soft scroll edge fade at top & bottom (non-blocking)
				ui.Box().Style(
					s.Position(s.Absolute),
					s.Top(0),
					s.Left(0),
					s.Right(0),
					s.Height(14),
				).IgnoreInput(true).MaterialFunc(func() ui.Material {
					return glass.ScrollEdge{Background: a.pal().sidebar}
				})
				ui.Box().Style(
					s.Position(s.Absolute),
					s.Bottom(0),
					s.Left(0),
					s.Right(0),
					s.Height(16),
				).IgnoreInput(true).MaterialFunc(func() ui.Material {
					return glass.ScrollEdge{Bottom: true, Background: a.pal().sidebar}
				})
			})

			// Bottom footer (38px fixed height, airy pill controls)
			ui.Row().Style(
				s.Width(s.Fill),
				s.Height(a.scaledF(38)),
				s.NoShrink(true),
				s.PaddingX(a.scaledF(12)),
				s.Align(s.Center),
				s.Justify(s.SpaceBetween),
				s.Gap(a.scaledF(6)),
			).Children(func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(a.scaledF(4))).Children(func() {
					a.iconButton(icoSettings, "打开设置", "设置 (Alt+,)", false, s.Color{}, func() {
						a.openSettings()
					})
					a.themePickerButton(&themeAnchor)
				})

				ui.Row().Style(
					s.NoShrink(true),
					s.Align(s.Center),
					s.Gap(4),
					s.Padding(0, 9),
					s.Height(26),
					s.Radius(999),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.card.Alpha(0.72)), s.BorderWidth(1), s.BorderColor(p.border))
					}),
				).Tooltip("运行中 / 总会话数").Children(func() {
					ui.Show(func() bool { return counts.Get()[1] > 0 }, func() {
						ui.Box().Style(
							s.Width(6),
							s.Height(6),
							s.Radius(999),
							s.Dynamic(func() s.Attr { return s.Background(a.pal().green) }),
						)
					})
					ui.Show(func() bool { return counts.Get()[1] == 0 }, func() {
						ui.Icon(icoLayers).Style(
							s.Width(11),
							s.Height(11),
							s.NoShrink(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
					})
					ui.Text(func() string {
						c := counts.Get()
						if c[1] > 0 {
							return fmt.Sprintf("%d/%d", c[1], c[0])
						}
						return strconv.Itoa(c[0])
					}).Style(
						s.FontSize(11),
						s.FontWeight(s.Medium),
						s.NoWrap(true),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							if counts.Get()[1] > 0 {
								return s.TextColor(p.textSecondary)
							}
							return s.TextColor(p.textMuted)
						}),
					)
				})
			})
		})

	a.themePickerPopover(themeAnchor)
}

func (a *qcinApp) themePickerButton(anchor *ui.Element) {
	ui.ButtonBase().
		Ref(anchor).
		Label("切换主题").
		Tooltip("选择 Ghostty 配色主题（浅色 / 深色）").
		Style(
			s.Height(28),
			s.Padding(0, 10),
			s.Radius(999),
			s.Align(s.Center),
			s.Cursor(s.CursorPointer),
			s.BorderWidth(1),
			ui.Animate(trFast),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if a.themePopoverOpen.Get() {
					return s.Of(s.Background(p.card), s.BorderColor(p.accentBorder), s.TextColor(p.text), pillShadowFor(p))
				}
				return s.Of(
					s.Background(p.card.Alpha(0.72)),
					s.BorderColor(p.border),
					s.TextColor(p.textSecondary),
					s.Hover(s.Of(s.Background(p.card), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
				)
			}),
		).
		OnClick(func() {
			if !a.themePopoverOpen.Peek() {
				a.themeTabDark.Set(a.pal().dark)
			}
			a.themePopoverOpen.Set(!a.themePopoverOpen.Peek())
		}).
		Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Gap(5)).Children(func() {
				ui.Icon(icoPalette).Style(s.Width(12), s.Height(12), s.NoShrink(true))
				ui.Row().Style(s.Align(s.Center), s.Gap(2)).Children(func() {
					for i := 0; i < 4; i++ {
						idx := i
						ui.Box().Style(
							s.Width(7),
							s.Height(7),
							s.Radius(999),
							s.Dynamic(func() s.Attr {
								sw := paletteSwatches(a.themeName.Get())
								return s.Of(s.Background(sw[idx]), s.BorderWidth(0.5), s.BorderColor(s.RGBA(128, 128, 128, 0.24)))
							}),
						)
					}
				})
				ui.Icon(icoChevronUp).Style(s.Width(11), s.Height(11), s.NoShrink(true))
			})
		})
}

func (a *qcinApp) sidebarSectionLabel(svg *ui.SVG, label string, count func() int) {
	ui.Row().Style(
		s.Width(s.Fill),
		s.PaddingX(a.scaledF(8)),
		s.PaddingY(a.scaledF(4)),
		s.Align(s.Center),
		s.Gap(a.scaledF(6)),
	).Children(func() {
		ui.Icon(svg).Style(
			s.Width(11),
			s.Height(11),
			s.NoShrink(true),
			s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
		)
		ui.Text(label).Style(
			s.Grow(1),
			s.FontSize(10),
			s.FontWeight(s.Bold),
			s.LetterSpacing(0.4),
			s.NoWrap(true),
			s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
		)
		ui.Text(func() string { return strconv.Itoa(count()) }).Style(
			s.FontSize(10),
			s.FontWeight(s.Medium),
			s.NoWrap(true),
			s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted.Alpha(0.78)) }),
		)
	})
}

func (a *qcinApp) projectGroupCard(ctx *ui.Context, filtered *ui.Memo[[]*Session], group projectSessionGroup) {
	collapsed := func() bool {
		return slices.Contains(a.collapsedProject.Get(), group.Root)
	}
	iconSig := a.projectIconSignal(ctx, group.Root)

	ui.Column().Style(
		s.Width(s.Fill),
		s.Padding(a.scaledF(3)),
		s.Gap(a.scaledF(3)),
		s.Radius(16),
		s.BorderWidth(1),
		ui.Animate(trFast),
		s.Dynamic(func() s.Attr {
			p := a.pal()
			active, split := a.activeID.Get(), a.splitID.Get()
			for _, sess := range group.Sessions {
				if sess.ID == active || sess.ID == split {
					return s.Of(s.Background(p.card.Alpha(0.78)), s.BorderColor(p.accentBorder))
				}
			}
			return s.Of(s.Background(p.card.Alpha(0.42)), s.BorderColor(p.border))
		}),
	).Children(func() {
		ui.ButtonBase().
			Label("项目组 "+group.Name).
			Tooltip(group.Root+" · 折叠 / 展开项目组").
			Style(
				s.Width(s.Fill),
				s.Height(a.scaledF(32)),
				s.PaddingX(a.scaledF(6)),
				s.Radius(12),
				s.Align(s.Center),
				s.Gap(a.scaledF(6)),
				s.Cursor(s.CursorPointer),
				ui.Animate(trFast),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						s.Background(s.Transparent),
						s.Hover(s.Background(p.hover)),
					)
				}),
			).
			OnClick(func() { a.toggleProjectGroup(group.Root) }).
			Children(func() {
				ui.Icon(func() *ui.SVG {
					if collapsed() {
						return icoChevronRight
					}
					return icoChevronDown
				}).Style(
					s.Width(11),
					s.Height(11),
					s.NoShrink(true),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
				)
				ui.Show(func() bool { return iconSig.Get() != nil }, func() {
					ui.Box().Style(
						s.Width(22),
						s.Height(22),
						s.NoShrink(true),
						s.Radius(7),
						s.Overflow(s.Clip),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.card), s.BorderColor(p.border))
						}),
					).Children(func() {
						ui.Image(func() ui.ImageSource { return iconSig.Get() }).
							Fit(ui.Contain).
							Style(s.Width(20), s.Height(20), s.NoShrink(true))
					})
				})
				ui.Show(func() bool { return iconSig.Get() == nil }, func() {
					ui.Box().Style(
						s.Width(22),
						s.Height(22),
						s.NoShrink(true),
						s.Radius(7),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							_, bg, border := projectTileTone(p, group.Root)
							return s.Of(s.Background(bg), s.BorderColor(border))
						}),
					).Children(func() {
						ui.Text(projectInitial(group.Name)).Style(
							s.FontSize(11),
							s.FontWeight(s.Bold),
							s.NoWrap(true),
							s.Dynamic(func() s.Attr {
								fg, _, _ := projectTileTone(a.pal(), group.Root)
								return s.TextColor(fg)
							}),
						)
					})
				})
				ui.Text(group.Name).Style(
					s.Grow(1),
					s.MinWidth(0),
					s.Overflow(s.Clip),
					s.MaxLines(1),
					s.Ellipsis("…"),
					s.FontSize(12),
					s.FontWeight(s.Semibold),
					s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
				)
				ui.Box().Style(
					s.MinWidth(18),
					s.Height(18),
					s.Padding(0, 5),
					s.NoShrink(true),
					s.Radius(999),
					s.Align(s.Center),
					s.Justify(s.Center),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.inputWell), s.TextColor(p.textMuted))
					}),
				).Children(func() {
					ui.Text(strconv.Itoa(len(group.Sessions))).Style(
						s.FontSize(10),
						s.FontWeight(s.Medium),
						s.NoWrap(true),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
				})
			})

		ui.Show(func() bool { return !collapsed() }, func() {
			ui.Column().Style(s.Width(s.Fill), s.Gap(a.scaledF(3))).Children(func() {
				ui.For(func() []*Session { return group.Sessions }, func(sess *Session) string { return sess.ID }, func(sess *Session) {
					a.sessionRow(ctx, filtered, sess)
				})
			})
		})
	})
}

func (a *qcinApp) filterSegment(label, tooltip string, icon *ui.SVG, dotColor func(uiPalette) s.Color, mode filterMode, count func() int) {
	ui.ButtonBase().
		Label(label).
		Tooltip(tooltip).
		Style(
			s.Grow(1),
			s.Height(a.scaledF(26)),
			s.PaddingX(a.scaledF(6)),
			s.Radius(999),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Cursor(s.CursorPointer),
			s.BorderWidth(1),
			ui.Animate(trFast),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if a.filter.Get() == mode {
					return s.Of(
						s.Background(p.card),
						s.TextColor(p.text),
						s.BorderColor(p.border),
						pillShadowFor(p),
					)
				}
				return s.Of(
					s.Background(s.Transparent),
					s.BorderColor(s.Transparent),
					s.TextColor(p.textMuted),
					s.Hover(s.TextColor(p.textSecondary)),
				)
			}),
		).
		OnClick(func() { a.filter.Set(mode) }).
		Children(func() {
			ui.Row().Style(s.Align(s.Center), s.Justify(s.Center), s.Gap(4)).Children(func() {
				if icon != nil {
					ui.Icon(icon).Style(
						s.Width(12),
						s.Height(12),
						s.NoShrink(true),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							if a.filter.Get() == mode {
								if dotColor != nil {
									return s.TextColor(dotColor(p))
								}
								return s.TextColor(p.accentHover)
							}
							if dotColor != nil {
								return s.TextColor(dotColor(p).Alpha(0.65))
							}
							return s.TextColor(p.textMuted)
						}),
					)
				} else {
					ui.Box().Style(
						s.Width(7),
						s.Height(7),
						s.NoShrink(true),
						s.Radius(999),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							if a.filter.Get() == mode {
								if dotColor != nil {
									return s.Background(dotColor(p))
								}
								return s.Background(p.accentHover)
							}
							if dotColor != nil {
								return s.Background(dotColor(p).Alpha(0.65))
							}
							return s.Background(p.textMuted)
						}),
					)
				}
				ui.Show(func() bool { return count() > 0 }, func() {
					ui.Text(func() string { return strconv.Itoa(count()) }).Style(
						s.FontSize(10),
						s.NoWrap(true),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							if a.filter.Get() == mode {
								return s.TextColor(p.accentHover)
							}
							return s.TextColor(p.textMuted)
						}),
					)
				})
			})
		})
}

func (a *qcinApp) sessionRow(ctx *ui.Context, filtered *ui.Memo[[]*Session], item *Session) {
	ui.Row().
		Group().
		Style(
			s.Width(s.Fill),
			s.Padding(0),
			s.Radius(14),
			s.Align(s.Stretch),
			s.BorderWidth(1),
			s.Overflow(s.Clip),
			s.Cursor(s.CursorPointer),
			ui.Animate(trFast),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				isAct := a.activeID.Get() == item.ID
				isSplit := a.splitID.Get() == item.ID
				switch {
				case isAct:
					return s.Of(
						s.Background(p.card),
						s.BorderColor(p.accentBorder),
						pillShadowFor(p),
					)
				case isSplit:
					return s.Of(
						s.Background(p.card),
						s.BorderColor(p.cyan.Alpha(0.55)),
						pillShadowFor(p),
					)
				default:
					return s.Of(
						s.Background(s.Transparent),
						s.BorderColor(s.Transparent),
						s.Hover(s.Of(s.Background(p.card.Alpha(0.72)), s.BorderColor(p.border))),
					)
				}
			}),
		).
		OnClick(func() { a.selectSession(ctx, item.ID) }).
		ContextMenu(func(m *ui.Menu) {
			a.buildSessionMenu(ctx, item, m)
		}).
		Children(func() {
			// Floating rounded pill status/active rail
			ui.Box().Style(
				s.Width(4),
				s.NoShrink(true),
				s.Dynamic(func() s.Attr { return s.Margin(a.scaled(11), 0, a.scaled(11), a.scaled(5)) }),
				s.Radius(999),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					switch {
					case a.activeID.Get() == item.ID:
						return s.Background(p.accent)
					case a.splitID.Get() == item.ID:
						return s.Background(p.cyan)
					case item.Unread.Get():
						return s.Background(p.amber)
					default:
						return s.Background(s.Transparent)
					}
				}),
			)

			// Row content
			ui.Column().Style(
				s.Grow(1),
				s.MinWidth(0),
				s.Dynamic(func() s.Attr { return s.Padding(a.scaled(8), a.scaled(8), a.scaled(8), a.scaled(7)) }),
				s.Gap(a.scaledF(4)),
			).Children(func() {
				// Line 1: status halo dot + title + unread pip + index + harness badge
				ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Gap(a.scaledF(6))).Children(func() {
					// Status dot with subtle halo when active/attention
					ui.Box().Style(
						s.Width(10),
						s.Height(10),
						s.NoShrink(true),
						s.Radius(5),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Dynamic(func() s.Attr {
							st := item.Status.Get()
							p := a.pal()
							if st == StatusRunning || st == StatusAttention {
								return s.Background(statusColor(p, st).Alpha(0.24))
							}
							return s.Background(s.Transparent)
						}),
					).Children(func() {
						ui.Box().Style(
							s.Width(6),
							s.Height(6),
							s.Radius(3),
							s.Dynamic(func() s.Attr {
								return s.Background(statusColor(a.pal(), item.Status.Get()))
							}),
						)
					})

					ui.Text(func() string { return item.Title.Get() }).Style(
						s.Grow(1),
						s.MinWidth(0),
						s.Overflow(s.Clip),
						s.MaxLines(1),
						s.Ellipsis("…"),
						s.FontSize(13),
						s.FontWeight(s.Semibold),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							if a.activeID.Get() == item.ID {
								return s.TextColor(p.text)
							}
							return s.TextColor(p.textSecondary)
						}),
					)

					ui.Show(func() bool { return item.Unread.Get() }, func() {
						ui.Box().Style(
							s.Width(6),
							s.Height(6),
							s.NoShrink(true),
							s.Radius(3),
							s.Dynamic(func() s.Attr { return s.Background(a.pal().amber) }),
						)
					})

					// Shortcut index badge
					ui.Show(func() bool {
						idx := slices.Index(filtered.Get(), item)
						return idx >= 0 && idx < 9
					}, func() {
						ui.Text(func() string {
							idx := slices.Index(filtered.Get(), item)
							if idx < 0 || idx >= 9 {
								return ""
							}
							return strconv.Itoa(idx + 1)
						}).Style(
							s.FontSize(10),
							s.NoShrink(true),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted.Alpha(0.75)) }),
						)
					})

					// Pure circular official brand logo badge
					ui.Box().Style(
						s.Width(22),
						s.Height(22),
						s.NoShrink(true),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							b := harnessStyle(p, item.Harness.Get())
							return s.Of(s.Background(b.SoftBg), s.BorderColor(b.Primary.Alpha(0.28)))
						}),
					).Children(func() {
						ui.Image(func() ui.ImageSource { return harnessBrandSVGFor(item.Harness.Get(), a.pal().dark) }).Fit(ui.Contain).Style(s.Width(13), s.Height(13), s.NoShrink(true))
					})
				})

				// Line 2: visual metadata (dormant moon / folder mount / branch / relative time) & hover-reveal actions
				ui.Row().Style(s.Width(s.Fill), s.Height(a.scaledF(20)), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(a.scaledF(4))).Children(func() {
					ui.Row().Style(
						s.Grow(1),
						s.MinWidth(0),
						s.Overflow(s.Clip),
						s.Align(s.Center),
						s.Gap(a.scaledF(5)),
						s.PaddingLeft(a.scaledF(16)),
					).Children(func() {
						ui.Show(func() bool { return item.Status.Get() == StatusDormant }, func() {
							ui.Icon(icoMoon).Style(
								s.Width(10),
								s.Height(10),
								s.NoShrink(true),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
							)
						})

						ui.Show(func() bool { return item.GitBranch.Get() != "" }, func() {
							ui.Icon(icoGitBranch).Style(
								s.Width(10),
								s.Height(10),
								s.NoShrink(true),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
							)
							ui.Text(func() string { return item.GitBranch.Get() }).Style(
								s.Grow(1),
								s.MinWidth(0),
								s.Overflow(s.Clip),
								s.MaxLines(1),
								s.Ellipsis("…"),
								s.FontSize(11),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
							)
						}, func() {
							ui.Show(func() bool { return item.CustomPath != "" }, func() {
								ui.Icon(icoFolder).Style(
									s.Width(10),
									s.Height(10),
									s.NoShrink(true),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().cyan) }),
								)
							})
						})
					})

					// Right slot: resting pin + relative time, smoothly overlapped on hover by crisp action bar
					ui.ZStack().Style(s.NoShrink(true), s.Align(s.Center), s.Justify(s.End)).Children(func() {
						// Resting meta (visible when not hovered)
						ui.Row().Style(
							s.Align(s.Center),
							s.Gap(5),
							s.Opacity(1),
							s.GroupHover(s.Opacity(0)),
							ui.Animate(trFast),
						).Children(func() {
							ui.Text(func() string {
								return formatRelativeTime(item.LastActive.Get(), time.Now())
							}).Style(
								s.FontSize(10),
								s.NoWrap(true),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted.Alpha(0.80)) }),
							)
							ui.Show(func() bool { return item.Pinned.Get() }, func() {
								ui.Icon(icoPin).Style(
									s.Width(11),
									s.Height(11),
									s.NoShrink(true),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().amber) }),
								)
							})
						})

						// Hover-reveal action bar
						ui.Row().Style(
							s.Align(s.Center),
							s.Gap(1),
							s.Opacity(0),
							s.GroupHover(s.Opacity(1)),
							ui.Animate(trFast),
						).Children(func() {
							a.rowActionIcon(icoEdit, "重命名会话", func(p uiPalette) s.Color { return p.accentHover }, func() {
								a.openRenameDialog(item)
							})
							a.rowActionIcon(icoSplit, "分屏打开", func(p uiPalette) s.Color { return p.cyan }, func() {
								a.openInSplit(ctx, item.ID)
							})
							ui.ButtonBase().
								Label("固定会话").
								Tooltip("固定 / 取消固定").
								Style(
									s.Width(24),
									s.Height(24),
									s.NoShrink(true),
									s.Align(s.Center),
									s.Justify(s.Center),
									s.Radius(999),
									s.Cursor(s.CursorPointer),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										if item.Pinned.Get() {
											return s.Of(s.Background(p.amberSoft), s.TextColor(p.amber))
										}
										return s.Of(
											s.Background(s.Transparent),
											s.TextColor(p.textMuted),
											s.Hover(s.Of(s.Background(p.card), s.TextColor(p.amber), s.BorderWidth(1), s.BorderColor(p.border))),
										)
									}),
								).
								OnClick(func() { a.togglePin(item) }).
								Children(func() {
									ui.Icon(icoPin).Style(s.Width(11), s.Height(11), s.NoShrink(true))
								})
							a.rowActionIcon(icoClose, "删除会话", func(p uiPalette) s.Color { return p.danger }, func() {
								a.deleteTarget.Set(item)
								a.deleteOpen.Set(true)
							})
						})
					})
				})
			})
		})
}

func (a *qcinApp) buildSessionMenu(ctx *ui.Context, item *Session, m *ui.Menu) {
	if item == nil {
		return
	}
	m.Item("打开会话").Icon(mIcoPlay).OnClick(func() {
		a.selectSession(ctx, item.ID)
	})
	m.Item("在右侧分屏打开").Icon(mIcoSplit).Disabled(item.ID == a.activeID.Peek()).OnClick(func() {
		a.openInSplit(ctx, item.ID)
	})
	m.Item("重命名…").Icon(mIcoEdit).OnClick(func() {
		a.openRenameDialog(item)
	})
	pinLabel := "固定到顶部"
	if item.Pinned.Peek() {
		pinLabel = "取消固定"
	}
	m.Item(pinLabel).Icon(mIcoPin).Checked(item.Pinned.Peek()).OnClick(func() {
		a.togglePin(item)
	})
	m.Separator()
	m.Item("重启会话").Icon(mIcoRefresh).OnClick(func() {
		a.restartSession(ctx, item)
	})
	if item.Term.Peek() != nil {
		m.Item("休眠会话").Icon(mIcoMoon).OnClick(func() {
			item.Sleep()
			a.notify("会话「" + item.Title.Peek() + "」已休眠")
		})
	}
	cwd := item.Cwd.Peek()
	if cwd == "" {
		cwd = item.WorkDir
	}
	m.Item("复制工作目录").Icon(mIcoCopy).OnClick(func() {
		a.copyPath(ctx, cwd)
	})
	m.Separator()
	delLabel := "删除会话…"
	if item.CustomPath != "" {
		delLabel = "从侧栏移除…"
	}
	m.Item(delLabel).Icon(mIcoTrash).Danger().OnClick(func() {
		a.deleteTarget.Set(item)
		a.deleteOpen.Set(true)
	})
}
