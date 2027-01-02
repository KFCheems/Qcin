package main

import (
	"fmt"

	"github.com/egoist/mygo/plugins/glass"
	"github.com/egoist/mygo/plugins/terminal"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

func (a *qcinApp) mainWorkspaceView(ctx *ui.Context, recentDirs *ui.Memo[[]string]) {
	// Arc-style floating rounded workspace card inset inside soft frameBg tray
	ui.Column().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Dynamic(func() s.Attr { return s.Padding(a.scaled(8), a.scaled(8), a.scaled(4), a.scaled(4)) }),
		s.Dynamic(func() s.Attr { return s.Background(a.pal().frameBg) }),
	).Children(func() {
		ui.Column().
			Style(
				s.Width(s.Fill),
				s.Height(s.Fill),
				s.Radius(22),
				s.Overflow(s.Clip),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						s.Background(p.canvas),
						s.BorderWidth(1),
						s.BorderColor(p.borderStrong.Alpha(0.65)),
						workspaceShadowFor(p),
					)
				}),
			).
			Children(func() {
				// Unified 48px Top Header Bar
				a.headerBarView(ctx)

				// Built-in Ghostty terminal search bar
				ui.FindBar(a.findOpen, a.findQuery, func() int { return a.findTotal.Get() }, a.findCurrent)

				// Main content + collapsible persistent bottom rounded subshell card
				ui.SplitVerticalPercent(a.subshellRatio, func() {
					ui.Show(func() bool { return a.activeID.Get() == "" }, func() {
						a.draftLauncherView(ctx, recentDirs)
					}, func() {
						a.terminalStageView(ctx)
					})
				}, func() {
					a.subshellDrawerView(ctx)
				}).
					Second().
					Reset(32).
					Collapsed(func() bool { return !a.subshellVisible.Get() }).
					Limits(ui.SplitLimits{FirstMin: 180, SecondMin: 140}).
					Gap(0).
					Style(s.Grow(1), s.MinHeight(0), s.Width(s.Fill))

				// Rounded bottom workspace status rail
				a.statusRailView()
			})
	})
}

func (a *qcinApp) headerBarView(ctx *ui.Context) {
	ui.Row().
		DragWindow().
		Style(
			s.Width(s.Fill),
			s.Height(a.scaledF(48)),
			s.NoShrink(true),
			s.PaddingX(a.scaledF(14)),
			s.Align(s.Center),
			s.Justify(s.SpaceBetween),
			s.Gap(a.scaledF(10)),
			s.BorderWidth(0, 0, 1, 0),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return s.Of(s.Background(p.header), s.BorderColor(p.border))
			}),
		).
		Children(func() {
			// Left: Sidebar toggle + Active session title + Harness / Branch / Cwd chips
			ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(a.scaledF(8))).Children(func() {
				a.iconButton(icoSidebar, "切换侧栏", "折叠 / 展开侧栏 (Alt+B)", false, s.Color{}, func() {
					a.sidebarOpen.Set(!a.sidebarOpen.Peek())
				})

				ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
					ui.Box().Style(
						s.Width(8),
						s.Height(8),
						s.NoShrink(true),
						s.Radius(999),
						s.Dynamic(func() s.Attr {
							if act := a.findSession(a.activeID.Get()); act != nil {
								return s.Background(statusColor(a.pal(), act.Status.Get()))
							}
							return s.Background(a.pal().textMuted)
						}),
					)
				})

				ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
					ui.Text(func() string {
						if act := a.findSession(a.activeID.Get()); act != nil {
							return act.Title.Get()
						}
						return ""
					}).Style(
						s.FontSize(14),
						s.FontWeight(s.Bold),
						s.MaxLines(1),
						s.Ellipsis("…"),
						s.Overflow(s.Clip),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
					)

					// Pure circular official brand logo badge for active session
					ui.Box().Style(
						s.Width(24),
						s.Height(24),
						s.NoShrink(true),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Dynamic(func() s.Attr {
							if act := a.findSession(a.activeID.Get()); act != nil {
								b := harnessStyle(a.pal(), act.Harness.Get())
								return s.Of(s.Background(b.SoftBg), s.BorderColor(b.Primary.Alpha(0.28)))
							}
							return s.Background(s.Transparent)
						}),
					).Children(func() {
						ui.Image(func() ui.ImageSource {
							if act := a.findSession(a.activeID.Get()); act != nil {
								return harnessBrandSVGFor(act.Harness.Get(), a.pal().dark)
							}
							return icoBolt
						}).Fit(ui.Contain).Style(s.Width(14), s.Height(14), s.NoShrink(true))
					})
				})

				// Git branch pill
				ui.Show(func() bool {
					act := a.findSession(a.activeID.Get())
					return act != nil && act.GitBranch.Get() != ""
				}, func() {
					ui.Row().Style(
						s.NoShrink(true),
						s.Align(s.Center),
						s.Gap(a.scaledF(4)),
						s.Dynamic(func() s.Attr { return s.Padding(a.scaled(2), a.scaled(8)) }),
						s.Radius(999),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(s.Background(p.badgeBg), s.TextColor(p.textSecondary))
						}),
					).Children(func() {
						ui.Icon(icoGitBranch).Style(s.Width(11), s.Height(11), s.NoShrink(true))
						ui.Text(func() string {
							if act := a.findSession(a.activeID.Get()); act != nil {
								return act.GitBranch.Get()
							}
							return ""
						}).Style(s.FontSize(11), s.FontWeight(s.Medium), s.NoWrap(true))
					})
				})

				// Clickable working directory path pill (click to copy)
				ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
					ui.ButtonBase().
						Label("复制工作目录").
						Tooltip("点击复制工作目录路径").
						Style(
							s.Height(a.scaledF(26)),
							s.PaddingX(a.scaledF(9)),
							s.Radius(999),
							s.Align(s.Center),
							s.Cursor(s.CursorPointer),
							s.MaxWidth(210),
							s.Overflow(s.Clip),
							ui.Animate(trFast),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(
									s.Background(s.Transparent),
									s.TextColor(p.textMuted),
									s.Hover(s.Of(s.Background(p.card), s.TextColor(p.textSecondary), s.BorderWidth(1), s.BorderColor(p.border))),
								)
							}),
						).
						OnClick(func() {
							if act := a.activeSession(); act != nil {
								cwd := act.Cwd.Peek()
								if cwd == "" {
									cwd = act.WorkDir
								}
								a.copyPath(ctx, cwd)
							}
						}).
						Children(func() {
							ui.Row().Style(s.Align(s.Center), s.Gap(4)).Children(func() {
								ui.Icon(icoCopy).Style(s.Width(11), s.Height(11), s.NoShrink(true))
								ui.Text(func() string {
									if act := a.findSession(a.activeID.Get()); act != nil {
										cwd := act.Cwd.Get()
										if cwd == "" {
											cwd = act.WorkDir
										}
										return shortPath(cwd)
									}
									return ""
								}).Style(s.FontSize(11), s.MaxLines(1), s.Ellipsis("…"), s.Overflow(s.Clip))
							})
						})
				})
			})

			// Right: Command palette trigger + crisp pill toolbar actions
			ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(a.scaledF(6))).Children(func() {
				// Compact Command Palette pill trigger (icon + Alt+K keycap)
				ui.ButtonBase().
					Label("命令面板").
					Tooltip("打开命令面板 (Alt+K / Alt+P)").
					Style(
						s.Height(30),
						s.NoShrink(true),
						s.Padding(0, 8),
						s.Radius(999),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.BorderWidth(1),
						s.Cursor(s.CursorPointer),
						ui.Animate(trFast),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.inputWell),
								s.BorderColor(p.border),
								s.TextColor(p.textSecondary),
								s.Hover(s.Of(s.Background(p.card), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
							)
						}),
					).
					OnClick(func() { a.openCommandPalette() }).
					Children(func() {
						ui.Row().Style(s.Align(s.Center), s.Gap(5)).Children(func() {
							ui.Icon(icoSearch).Style(
								s.Width(12),
								s.Height(12),
								s.NoShrink(true),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accent2) }),
							)
							a.kbdCap("Alt+K")
						})
					})

				ui.Show(func() bool { return a.splitID.Get() != "" }, func() {
					a.toolbarIconButton(
						icoRelay,
						"交接输出",
						"交接对侧终端输出 (Alt+.)",
						func(p uiPalette) s.Color { return p.accent },
						nil,
						nil,
						func() { a.relaySplitOutput() },
					)
				})

				a.toolbarIconButton(
					icoSplit,
					"切换分屏",
					"切换双 Agent 分屏 (Alt+\\)",
					func(p uiPalette) s.Color { return p.accent },
					func() bool { return a.splitID.Get() != "" },
					nil,
					func() { a.toggleSplit(ctx) },
				)

				a.toolbarIconButton(
					icoSearch,
					"搜索终端",
					"终端历史搜索 (Alt+F)",
					func(p uiPalette) s.Color { return p.accent2 },
					func() bool { return a.findOpen.Get() },
					nil,
					func() { a.findOpen.Set(!a.findOpen.Peek()) },
				)

				a.toolbarIconButton(
					icoTerminal,
					"临时终端",
					"唤出 / 保活临时终端 (Alt+T)",
					func(p uiPalette) s.Color { return p.cyan },
					func() bool { return a.subshellVisible.Get() },
					func() bool { return !a.subshellVisible.Get() && a.subshellTerm.Get() != nil },
					func() { a.toggleSubshell(ctx) },
				)

				ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
					a.toolbarIconButton(
						icoRefresh,
						"重启会话",
						"重启当前聚焦的 Agent 会话 (Alt+R)",
						func(p uiPalette) s.Color { return p.cyan },
						nil,
						nil,
						func() {
							if focused := a.focusedSession(); focused != nil {
								a.restartSession(ctx, focused)
							}
						},
					)
				})

				ui.Show(func() bool {
					if act := a.findSession(a.activeID.Get()); act != nil {
						return act.Term.Get() != nil
					}
					return false
				}, func() {
					a.toolbarIconButton(
						icoMoon,
						"休眠会话",
						"休眠当前会话以释放进程",
						func(p uiPalette) s.Color { return p.amber },
						nil,
						nil,
						func() {
							if act := a.activeSession(); act != nil {
								act.Sleep()
								a.notify("会话已休眠，随时点击即可恢复")
							}
						},
					)
				})

				// Circular integrated frameless window controls
				ui.Box().Style(
					s.Width(1),
					s.Height(16),
					s.NoShrink(true),
					s.Margin(0, 4),
					s.Dynamic(func() s.Attr { return s.Background(a.pal().borderStrong.Alpha(0.65)) }),
				)
				a.windowControlButton(icoMinus, "最小化窗口", "最小化", false, func() {
					a.minimizeWindow()
				})
				a.windowControlButton(
					icoMaximize,
					"最大化窗口",
					"最大化 / 还原窗口",
					true,
					func() { a.toggleMaximizeWindow() },
				)
				a.windowControlButton(icoClose, "关闭窗口", "关闭", false, func() {
					a.closeWindow()
				})
			})
		})
}

func (a *qcinApp) terminalStageView(ctx *ui.Context) {
	ui.Show(func() bool { return a.splitID.Get() == "" }, func() {
		a.terminalPane(ctx, a.activeID, false)
	}, func() {
		ui.Box().Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.Padding(8),
			s.Dynamic(func() s.Attr { return s.Background(a.pal().canvas) }),
		).Children(func() {
			ui.SplitPercent(a.splitRatio, func() {
				a.terminalPane(ctx, a.activeID, false)
			}, func() {
				a.terminalPane(ctx, a.splitID, true)
			}).
				Limits(ui.SplitLimits{FirstMin: 230, SecondMin: 230}).
				Reset(50).
				Handle(10).
				Gap(8).
				Style(s.Width(s.Fill), s.Height(s.Fill))
		})
	})
}

type terminalPromptScope struct {
	focused bool
	live    bool
}

func (a *qcinApp) terminalPane(ctx *ui.Context, idSig *ui.Signal[string], isSecondary bool) {
	var termEl ui.Element
	ui.Column().
		Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.Overflow(s.Clip),
			ui.Animate(trFast),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				base := s.Of(s.Background(p.terminalBg))
				if a.splitID.Get() == "" {
					return base
				}
				// Rounded floating split pane card
				borderCol := p.border
				if a.splitFocused.Get() == isSecondary {
					if isSecondary {
						borderCol = p.cyan.Alpha(0.80)
					} else {
						borderCol = p.accentBorder
					}
				}
				return s.Of(
					base,
					s.Radius(16),
					s.BorderWidth(1),
					s.BorderColor(borderCol),
					workspaceShadowFor(p),
				)
			}),
		).
		OnClick(func() { a.splitFocused.Set(isSecondary) }).
		Children(func() {
			// Top focus pill + rounded split header during Dual-Agent split mode
			ui.Show(func() bool { return a.splitID.Get() != "" }, func() {
				ui.Row().Style(
					s.Width(s.Fill),
					s.Padding(6, 0, 0, 0),
					s.Align(s.Center),
					s.Justify(s.Center),
				).Children(func() {
					ui.Box().Style(
						s.Width(48),
						s.Height(3),
						s.Radius(999),
						ui.Animate(trFast),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							if a.splitFocused.Get() == isSecondary {
								if isSecondary {
									return s.Background(p.cyan)
								}
								return s.Background(p.accent)
							}
							return s.Background(p.borderStrong.Alpha(0.45))
						}),
					)
				})

				// Plump 36px split pane header
				ui.Row().Style(
					s.Width(s.Fill),
					s.Height(a.scaledF(36)),
					s.NoShrink(true),
					s.PaddingX(a.scaledF(10)),
					s.Align(s.Center),
					s.Justify(s.SpaceBetween),
					s.Gap(a.scaledF(8)),
					s.BorderWidth(0, 0, 1, 0),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						focused := a.splitFocused.Get() == isSecondary
						bg := p.sidebar.Alpha(0.55)
						if focused {
							bg = p.header
						}
						return s.Of(s.Background(bg), s.BorderColor(p.border))
					}),
				).Children(func() {
					ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(6)).Children(func() {
						ui.Box().Style(
							s.Width(8),
							s.Height(8),
							s.NoShrink(true),
							s.Radius(999),
							s.Dynamic(func() s.Attr {
								if sess := a.findSession(idSig.Get()); sess != nil {
									return s.Background(statusColor(a.pal(), sess.Status.Get()))
								}
								return s.Background(a.pal().textMuted)
							}),
						)
						ui.Text(func() string {
							if sess := a.findSession(idSig.Get()); sess != nil {
								return sess.Title.Get()
							}
							return ""
						}).Style(
							s.FontSize(12),
							s.FontWeight(s.Semibold),
							s.MaxLines(1),
							s.Ellipsis("…"),
							s.Overflow(s.Clip),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								if a.splitFocused.Get() == isSecondary {
									return s.TextColor(p.text)
								}
								return s.TextColor(p.textSecondary)
							}),
						)

						ui.Box().Style(
							s.Width(22),
							s.Height(22),
							s.NoShrink(true),
							s.Radius(999),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.BorderWidth(1),
							s.Dynamic(func() s.Attr {
								if sess := a.findSession(idSig.Get()); sess != nil {
									b := harnessStyle(a.pal(), sess.Harness.Get())
									return s.Of(s.Background(b.SoftBg), s.BorderColor(b.Primary.Alpha(0.28)))
								}
								return s.Background(s.Transparent)
							}),
						).Children(func() {
							ui.Image(func() ui.ImageSource {
								if sess := a.findSession(idSig.Get()); sess != nil {
									return harnessBrandSVGFor(sess.Harness.Get(), a.pal().dark)
								}
								return icoBolt
							}).Fit(ui.Contain).Style(s.Width(13), s.Height(13), s.NoShrink(true))
						})

						ui.Show(func() bool {
							sess := a.findSession(idSig.Get())
							return sess != nil && sess.GitBranch.Get() != ""
						}, func() {
							ui.Row().Style(
								s.Align(s.Center),
								s.Gap(3),
								s.NoShrink(true),
								s.Padding(2, 7),
								s.Radius(999),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									return s.Of(s.Background(p.badgeBg), s.TextColor(p.textMuted))
								}),
							).Children(func() {
								ui.Icon(icoGitBranch).Style(
									s.Width(10),
									s.Height(10),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
								)
								ui.Text(func() string {
									if sess := a.findSession(idSig.Get()); sess != nil {
										return sess.GitBranch.Get()
									}
									return ""
								}).Style(
									s.FontSize(10),
									s.NoWrap(true),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
								)
							})
						})
					})

					ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(2)).Children(func() {
						a.rowActionIcon(icoSwap, "交换左右窗格", func(p uiPalette) s.Color { return p.accentHover }, func() {
							a.swapSplitPanes()
						})
						a.rowActionIcon(icoRelay, "交接至此窗格", func(p uiPalette) s.Color { return p.accentHover }, func() {
							a.splitFocused.Set(isSecondary)
							a.relaySplitOutput()
						})
						a.rowActionIcon(icoRefresh, "重启此窗格", func(p uiPalette) s.Color { return p.cyan }, func() {
							if sess := a.findSession(idSig.Get()); sess != nil {
								a.restartSession(ctx, sess)
							}
						})
						if isSecondary {
							a.rowActionIcon(icoClose, "关闭分屏", func(p uiPalette) s.Color { return p.danger }, func() {
								a.splitID.Set("")
								a.splitFocused.Set(false)
							})
						}
					})
				})
			})

			ui.DynamicOn(func() string { return idSig.Get() }, func(id string) {
				sess := a.findSession(id)
				if sess == nil {
					termEl = ui.Element{}
					return
				}
				ui.DynamicOn(func() *terminal.Terminal { return sess.Term.Get() }, func(t *terminal.Terminal) {
					if t == nil {
						termEl = ui.Element{}
						a.dormantSessionCard(ctx, sess)
						return
					}
					termEl = terminal.View(t).
						OnFocus(func(on bool) {
							if !on {
								return
							}
							if a.splitID.Peek() == "" || a.splitFocused.Peek() != isSecondary {
								if a.splitFocused.Peek() != isSecondary {
									a.splitFocused.Set(isSecondary)
								}
							}
						}).
						Style(s.Width(s.Fill), s.Height(s.Fill))
					if a.splitID.Peek() == "" || a.splitFocused.Peek() == isSecondary {
						termEl.Focus()
					}
				})
			})

			// Floating prompt-template trigger: only on the focused pane with a live terminal.
			ui.DynamicOn(func() terminalPromptScope {
				focused := a.splitID.Get() == "" || a.splitFocused.Get() == isSecondary
				live := false
				if sess := a.findSession(idSig.Get()); sess != nil {
					live = sess.Term.Get() != nil
				}
				return terminalPromptScope{focused: focused, live: live}
			}, func(scope terminalPromptScope) {
				if !scope.focused || !scope.live {
					return
				}
				var anchor ui.Element
				ui.Box().Style(
					s.Position(s.Absolute),
					s.Right(a.scaledF(14)),
					s.Bottom(a.scaledF(14)),
				).Children(func() {
					a.promptMenuTrigger(&anchor)
				})
				a.promptTemplatePopover(anchor)
			})
		})

	ui.Watch(func() bool {
		return a.splitID.Get() == "" || a.splitFocused.Get() == isSecondary
	}, func(focused, _ bool) {
		if !focused || !termEl.Valid() || termEl.Focused() {
			return
		}
		termEl.Focus()
	})
}

func (a *qcinApp) dormantSessionCard(ctx *ui.Context, sess *Session) {
	ui.Box().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Overflow(s.Clip),
	).Children(func() {
		// Soft ambient glow behind resume card
		ui.Box().Style(
			s.Position(s.Absolute),
			s.Top(0),
			s.Left(0),
			s.Right(0),
			s.Bottom(0),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				fg, _ := harnessColor(p, sess.Harness.Get())
				return ui.GradientFill(ui.RadialGradient{
					Center: ui.Point{X: 0.5, Y: 0.45},
					Radius: 340,
					Oklab:  true,
					Stops: []ui.GradientStop{
						{Color: fg.Alpha(0.14), At: 0},
						{Color: s.Transparent, At: 1},
					},
				})
			}),
		).IgnoreInput(true)

		ui.Column().Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
			s.Align(s.Center),
			s.Justify(s.Center),
			s.Padding(24),
		).Children(func() {
			ui.Column().
				MaterialFunc(func() ui.Material {
					p := a.pal()
					return glass.Glass{Style: glass.Regular, Clarity: 0.35, Tint: p.cardGlassTint}
				}).
				Style(
					s.Width(s.Fill),
					s.MaxWidth(420),
					s.Padding(26),
					s.Radius(24),
					s.Overflow(s.Clip),
					s.Gap(14),
					s.Align(s.Center),
					s.BorderWidth(1),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(
							cardShadowFor(p),
							ui.BorderGradient(ui.LinearGradient{From: p.borderTopLight, To: p.border, Angle: 180}),
						)
					}),
				).
				Children(func() {
					// Soft blended official brand logo watermark in bottom-right corner
					ui.Image(func() ui.ImageSource {
						return harnessBrandSVGFor(sess.Harness.Get(), a.pal().dark)
					}).Fit(ui.Contain).IgnoreInput(true).Style(
						s.Position(s.Absolute),
						s.Right(-20),
						s.Bottom(-24),
						s.Width(124),
						s.Height(124),
						s.Opacity(0.11),
					)

					ui.Box().Style(
						s.Width(64),
						s.Height(64),
						s.Radius(20),
						s.Align(s.Center),
						s.Justify(s.Center),
						s.Dynamic(func() s.Attr {
							b := harnessStyle(a.pal(), sess.Harness.Get())
							return s.Background(b.SoftBg)
						}),
					).Children(func() {
						ui.Image(func() ui.ImageSource {
							return harnessBrandSVGFor(sess.Harness.Get(), a.pal().dark)
						}).Fit(ui.Contain).Style(s.Width(38), s.Height(38), s.NoShrink(true))
					})

					ui.Column().Style(s.Align(s.Center), s.Gap(5), s.Width(s.Fill)).Children(func() {
						ui.Text(func() string { return sess.Title.Get() }).Style(
							s.FontSize(16),
							s.FontWeight(s.Bold),
							s.MaxLines(1),
							s.Ellipsis("…"),
							s.Overflow(s.Clip),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
						)
						ui.Row().Style(s.Align(s.Center), s.Gap(6), s.Wrap(true), s.Justify(s.Center)).Children(func() {
							ui.Box().Style(
								s.Width(22),
								s.Height(22),
								s.Radius(999),
								s.Align(s.Center),
								s.Justify(s.Center),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									return s.Of(s.Background(p.badgeBg), s.TextColor(p.textMuted))
								}),
							).Tooltip("会话休眠中").Children(func() {
								ui.Icon(icoMoon).Style(s.Width(11), s.Height(11))
							})
							ui.Show(func() bool { return sess.GitBranch.Get() != "" }, func() {
								ui.Row().Style(
									s.Align(s.Center),
									s.Gap(3),
									s.Padding(2, 8),
									s.Radius(999),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(s.Background(p.badgeBg), s.TextColor(p.textMuted))
									}),
								).Children(func() {
									ui.Icon(icoGitBranch).Style(
										s.Width(10),
										s.Height(10),
										s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
									)
									ui.Text(func() string { return sess.GitBranch.Get() }).Style(
										s.FontSize(11),
										s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
									)
								})
							})
						})
						ui.Text(shortPath(sess.WorkDir)).Style(
							s.FontSize(11),
							s.MaxLines(1),
							s.Ellipsis("…"),
							s.Overflow(s.Clip),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
					})

					ui.Row().Style(s.Align(s.Center), s.Justify(s.Center), s.Gap(8), s.PaddingTop(6), s.Wrap(true)).Children(func() {
						ui.ButtonBase().
							Label("继续会话").
							Tooltip("唤醒并继续会话").
							Style(
								s.Width(64),
								s.Height(38),
								s.Radius(999),
								s.Align(s.Center),
								s.Justify(s.Center),
								s.Cursor(s.CursorPointer),
								ui.Animate(trFast),
								s.Hover(s.Y(-0.8)),
								s.Pressed(s.Scale(0.96), s.Y(0)),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									return s.Of(
										ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
										s.TextColor(p.accentText),
										s.Shadow(s.BoxShadow{Y: 4, Blur: 14, Color: p.btnShadow}),
									)
								}),
							).
							OnClick(func() {
								if err := a.startSession(ctx, sess, "", true); err != nil {
									a.notify("唤醒失败: " + err.Error())
								}
							}).
							Children(func() {
								ui.Icon(icoPlay).Style(s.Width(14), s.Height(14), s.NoShrink(true))
							})

						ui.ButtonBase().
							Label("全新启动").
							Tooltip("不带 resume 参数启动全新 CLI 进程").
							Style(
								s.Width(38),
								s.Height(38),
								s.Radius(999),
								s.Align(s.Center),
								s.Justify(s.Center),
								s.BorderWidth(1),
								s.Cursor(s.CursorPointer),
								ui.Animate(trFast),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									return s.Of(
										s.Background(p.card.Alpha(0.90)),
										s.BorderColor(p.border),
										s.TextColor(p.textSecondary),
										pillShadowFor(p),
										s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
									)
								}),
							).
							OnClick(func() {
								if err := a.startSession(ctx, sess, "", false); err != nil {
									a.notify("启动失败: " + err.Error())
								}
							}).
							Children(func() {
								ui.Icon(icoRefresh).Style(s.Width(14), s.Height(14), s.NoShrink(true))
							})
					})
				})
		})
	})
}

func (a *qcinApp) subshellDrawerView(ctx *ui.Context) {
	ui.Box().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Padding(0, 8, 8, 0),
		s.Dynamic(func() s.Attr { return s.Background(a.pal().canvas) }),
	).Children(func() {
		ui.Column().
			Style(
				s.Width(s.Fill),
				s.Height(s.Fill),
				s.Radius(16),
				s.Overflow(s.Clip),
				s.Dynamic(func() s.Attr {
					p := a.pal()
					return s.Of(
						s.Background(p.terminalBg),
						s.BorderWidth(1),
						s.BorderColor(p.cyan.Alpha(0.40)),
					)
				}),
			).
			Children(func() {
				ui.Row().Style(
					s.Width(s.Fill),
					s.Height(a.scaledF(38)),
					s.NoShrink(true),
					s.PaddingX(a.scaledF(10)),
					s.Align(s.Center),
					s.Justify(s.SpaceBetween),
					s.BorderWidth(0, 0, 1, 0),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						return s.Of(s.Background(p.header), s.BorderColor(p.border))
					}),
				).Children(func() {
					ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
						ui.Box().Style(
							s.Width(24),
							s.Height(24),
							s.Radius(999),
							s.Align(s.Center),
							s.Justify(s.Center),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(s.Background(p.cyanSoft), s.TextColor(p.cyan))
							}),
						).Tooltip("后台临时终端").Children(func() {
							ui.Icon(icoTerminal).Style(s.Width(12), s.Height(12))
						})
						ui.ButtonBase().
							Tooltip("点击复制终端目录").
							Style(
								s.Height(24),
								s.Padding(0, 9),
								s.Radius(999),
								s.Align(s.Center),
								s.Cursor(s.CursorPointer),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									return s.Of(s.TextColor(p.textMuted), s.Hover(s.Of(s.Background(p.card), s.TextColor(p.textSecondary), s.BorderWidth(1), s.BorderColor(p.border))))
								}),
							).
							OnClick(func() { a.copyPath(ctx, a.subshellDir.Peek()) }).
							Children(func() {
								ui.Text(func() string {
									return shortPath(a.subshellDir.Get())
								}).Style(s.FontSize(11), s.FontWeight(s.Medium))
							})
					})

					ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
						a.toolbarIconButton(icoSend, "注入 Agent", "将最新终端输出粘贴至当前 Agent（不自动回车）", func(p uiPalette) s.Color { return p.accent }, func() bool { return true }, nil, func() {
							a.injectSubshellToAgent()
						})
						a.toolbarIconButton(icoChevronDown, "转后台", "隐藏终端但保持进程运行 (Alt+T)", nil, nil, nil, func() {
							a.toggleSubshell(ctx)
						})
						a.toolbarIconButton(icoClose, "结束终端", "终止临时终端进程", func(p uiPalette) s.Color { return p.danger }, nil, nil, func() {
							a.killSubshell()
						})
					})
				})

				ui.DynamicOn(func() *terminal.Terminal { return a.subshellTerm.Get() }, func(t *terminal.Terminal) {
					if t == nil {
						return
					}
					terminal.View(t).Style(s.Width(s.Fill), s.Height(s.Fill)).Focus()
				})
			})
	})
}

func (a *qcinApp) statusRailView() {
	ui.Row().Style(
		s.Width(s.Fill),
		s.Height(a.scaledF(38)),
		s.NoShrink(true),
		s.PaddingX(a.scaledF(14)),
		s.Align(s.Center),
		s.Justify(s.SpaceBetween),
		s.Gap(a.scaledF(10)),
		s.Dynamic(func() s.Attr {
			p := a.pal()
			return s.Of(s.Background(p.header), s.BorderColor(p.border))
		}),
	).Children(func() {
		// Left: Live OSC 7501 ProgramStatus telemetry or passive status hint
		ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(a.scaledF(8))).Children(func() {
			ui.Show(func() bool { return a.findSession(a.activeID.Get()) != nil }, func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(6), s.MinWidth(0)).Children(func() {
					ui.Box().Style(
						s.Width(7),
						s.Height(7),
						s.NoShrink(true),
						s.Radius(999),
						s.Dynamic(func() s.Attr {
							if sess := a.findSession(a.activeID.Get()); sess != nil {
								return s.Background(statusColor(a.pal(), sess.Status.Get()))
							}
							return s.Background(a.pal().textMuted)
						}),
					)
					ui.Text(func() string {
						sess := a.findSession(a.activeID.Get())
						if sess == nil {
							return ""
						}
						if sum := sess.ProgSummary.Get(); sum != "" {
							return sum
						}
						if tt := sess.TermTitle.Get(); tt != "" {
							return tt
						}
						return sess.Status.Get().Label() + " · " + shortPath(sess.WorkDir)
					}).Style(
						s.FontSize(11),
						s.MaxLines(1),
						s.Ellipsis("…"),
						s.Overflow(s.Clip),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)

					// Inline pill progress bar when OSC 7501 reports progress
					ui.Show(func() bool {
						sess := a.findSession(a.activeID.Get())
						return sess != nil && sess.ProgHasProgress.Get()
					}, func() {
						ui.Box().Style(
							s.Width(68),
							s.Height(6),
							s.NoShrink(true),
							s.Radius(999),
							s.Overflow(s.Clip),
							s.Dynamic(func() s.Attr { return s.Background(a.pal().badgeBg) }),
						).Children(func() {
							ui.Box().Style(
								s.Height(s.Fill),
								s.Radius(999),
								ui.Animate(trFast),
								s.Dynamic(func() s.Attr {
									sess := a.findSession(a.activeID.Get())
									pct := 0
									if sess != nil {
										pct = sess.ProgProgress.Get()
									}
									if pct < 0 {
										pct = 0
									}
									if pct > 100 {
										pct = 100
									}
									return s.Of(
										s.Width(s.Px(float32(pct)*0.68)),
										s.Background(a.pal().accent),
									)
								}),
							)
						})
					})
				})
			}, func() {
				ui.Row().Style(s.Align(s.Center), s.Gap(5), s.MinWidth(0)).Tooltip("Ctrl+* / Esc / Tab 全量透传 CLI · 拖入文件夹即可挂载").Children(func() {
					ui.Box().Style(
						s.Width(7),
						s.Height(7),
						s.NoShrink(true),
						s.Radius(999),
						s.Dynamic(func() s.Attr { return s.Background(a.pal().green) }),
					)
					a.kbdCap("Ctrl+*")
					a.kbdCap("Esc")
					a.kbdCap("Tab")
					ui.Icon(icoArrowRight).Style(
						s.Width(11),
						s.Height(11),
						s.NoShrink(true),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
					)
					ui.Icon(icoTerminal).Style(
						s.Width(12),
						s.Height(12),
						s.NoShrink(true),
						s.Dynamic(func() s.Attr { return s.TextColor(a.pal().cyan) }),
					)
				})
			})
		})

		// Right: Split focus pill + Terminal font zoom controls
		ui.Row().Style(s.NoShrink(true), s.Align(s.Center), s.Gap(8)).Children(func() {
			ui.Show(func() bool { return a.splitID.Get() != "" }, func() {
				ui.Box().Style(
					s.Height(24),
					s.Padding(0, 8),
					s.Radius(999),
					s.Align(s.Center),
					s.Justify(s.Center),
					s.Dynamic(func() s.Attr {
						p := a.pal()
						if a.splitFocused.Get() {
							return s.Of(s.Background(p.cyanSoft), s.BorderWidth(1), s.BorderColor(p.cyan.Alpha(0.35)))
						}
						return s.Of(s.Background(p.accentSoft), s.BorderWidth(1), s.BorderColor(p.accentBorder))
					}),
				).Tooltip(func() string {
					return "按 Alt+\\ 切换聚焦窗格"
				}()).Children(func() {
					ui.Row().Style(s.Align(s.Center), s.Gap(3)).Children(func() {
						// Left mini-pane
						ui.Box().Style(
							s.Width(11),
							s.Height(10),
							s.Radius(3),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								if !a.splitFocused.Get() {
									return s.Background(p.accent)
								}
								return s.Background(p.borderStrong.Alpha(0.40))
							}),
						)
						// Right mini-pane
						ui.Box().Style(
							s.Width(11),
							s.Height(10),
							s.Radius(3),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								if a.splitFocused.Get() {
									return s.Background(p.cyan)
								}
								return s.Background(p.borderStrong.Alpha(0.40))
							}),
						)
					})
				})
			})

			ui.Row().Style(s.Align(s.Center), s.Gap(2)).Children(func() {
				a.iconButton(icoZoomOut, "缩小终端字体", "缩小终端字体 (Alt+-)", false, s.Color{}, func() {
					a.adjustFontSize(-1)
				})
				ui.ButtonBase().
					Label("重置终端字体").
					Tooltip("点击重置为 13.5px (Alt+0)").
					Style(
						s.Height(26),
						s.Padding(0, 10),
						s.Radius(999),
						s.Align(s.Center),
						s.Cursor(s.CursorPointer),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								s.Background(p.card.Alpha(0.72)),
								s.BorderWidth(1),
								s.BorderColor(p.border),
								s.TextColor(p.textSecondary),
								s.Hover(s.Of(s.Background(p.card), s.TextColor(p.text))),
							)
						}),
					).
					OnClick(func() { a.setFontSize(defaultTermFontSize) }).
					Children(func() {
						ui.Text(func() string {
							return fmt.Sprintf("%.1fpx", a.fontSize.Get())
						}).Style(s.FontSize(11), s.FontWeight(s.Medium), s.NoWrap(true))
					})
				a.iconButton(icoZoomIn, "放大终端字体", "放大终端字体 (Alt+=)", false, s.Color{}, func() {
					a.adjustFontSize(1)
				})
			})
		})
	})
}
