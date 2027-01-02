package main

import (
	"path/filepath"
	"strings"
	"unicode"

	"github.com/egoist/mygo"
	"github.com/egoist/mygo/plugins/glass"
	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

type promptStarter struct {
	Label  string
	Prompt string
	Icon   *ui.SVG
	Tint   s.Color
}

var promptStarters = []promptStarter{
	{
		"极速轻量",
		"始终把极致性能、轻量设计与最少依赖置于便利之上：审计当前实现的热路径、内存占用与冷启动开销，移除冗余依赖与不必要的开销，给出可量化的轻量化方案并直接实施验证。",
		icoGauge,
		s.Hex("#D97706"),
	},
	{
		"原生重写",
		"不要默认使用 Python 实现守护进程、服务、CLI 工具或性能敏感组件；优先采用原生编译实现（C `gcc -O2 -s`、Rust、Go），保持极少或零外部依赖与极小内存占用，并尽可能按需激活（例如 `systemd .socket`，空闲 0 MB）。",
		icoCpu,
		s.Hex("#0284C7"),
	},
	{
		"精简去冗",
		"保持代码、架构、界面与输出简洁且高信噪比：避免臃肿抽象、不必要的框架与重复样板，裁剪冗余实现与说明，同时不破坏原有核心行为。",
		icoScissors,
		s.Hex("#7C3AED"),
	},
	{
		"视觉打磨",
		"优化界面呈现：凡是直观可辨之处，直接用自解释的图标或视觉元素替代文字标签与标题；文本确有必要时配合贴切的视觉元素而非解释性文案，并为不同窗口、容器与按钮使用有区分度的颜色来区分元素。",
		icoPalette,
		s.Hex("#E11D48"),
	},
	{
		"实测验收",
		"用真实构建与真实运行验证所有改动：直接编译、执行并测试关键路径与边界情况，以实测命令与客观结果为准暴露并修复问题，不做纸面推断或未经运行的假设。",
		icoShieldCheck,
		s.Hex("#059669"),
	},
}

// appendPromptTemplate appends tmpl to draft separated by a blank line and
// avoids duplicating a template that is already present.
func appendPromptTemplate(draft, tmpl string) string {
	if strings.Contains(draft, tmpl) {
		return draft
	}
	base := strings.TrimRightFunc(draft, unicode.IsSpace)
	if strings.TrimSpace(base) == "" {
		return tmpl
	}
	return base + "\n\n" + tmpl
}

// promptPreview returns a single-line truncated preview of a template prompt.
func promptPreview(text string, maxRunes int) string {
	line := strings.TrimSpace(text)
	if i := strings.IndexByte(line, '\n'); i >= 0 {
		line = strings.TrimSpace(line[:i])
	}
	if maxRunes <= 0 {
		return line
	}
	r := []rune(line)
	if len(r) > maxRunes {
		return string(r[:maxRunes]) + "…"
	}
	return line
}

func (a *qcinApp) draftLauncherView(ctx *ui.Context, recentDirs *ui.Memo[[]string]) {
	harnesses := a.cfg.HarnessNames()
	titleWidth := ui.NewMemo(func() float32 {
		text := a.draftTitle.Get()
		if text == "" {
			text = "名称…"
		}
		w := ui.ShapeText(text, s.FontSize(13), 0).Width
		return min(max(w+44, 112), 340)
	})

	ui.Box().Style(
		s.Width(s.Fill),
		s.Height(s.Fill),
		s.Overflow(s.Clip),
	).Children(func() {
		// Layer 1: Subtle ambient Oklab radial glow orbs (static, zero idle CPU)
		ui.Box().Style(
			s.Position(s.Absolute),
			s.Top(0),
			s.Left(0),
			s.Right(0),
			s.Bottom(0),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return ui.GradientFill(ui.RadialGradient{
					Center: ui.Point{X: 0.24, Y: 0.18},
					Radius: 560,
					Oklab:  true,
					Stops: []ui.GradientStop{
						{Color: p.glowPrimary, At: 0},
						{Color: s.Transparent, At: 1},
					},
				})
			}),
		).IgnoreInput(true)

		ui.Box().Style(
			s.Position(s.Absolute),
			s.Top(0),
			s.Left(0),
			s.Right(0),
			s.Bottom(0),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				return ui.GradientFill(ui.RadialGradient{
					Center: ui.Point{X: 0.80, Y: 0.82},
					Radius: 520,
					Oklab:  true,
					Stops: []ui.GradientStop{
						{Color: p.glowSecondary, At: 0},
						{Color: s.Transparent, At: 1},
					},
				})
			}),
		).IgnoreInput(true)

		// Layer 2: Centered responsive composer stage
		ui.ScrollView().Style(
			s.Width(s.Fill),
			s.Height(s.Fill),
		).Children(func() {
			ui.Column().Style(
				s.Width(s.Fill),
				s.MinHeight(s.Fill),
				s.Align(s.Center),
				s.Justify(s.Center),
				s.PaddingX(a.scaledF(24)),
				s.PaddingY(a.scaledF(28)),
				s.Gap(a.scaledF(16)),
			).Children(func() {
				// Liquid Glass Composer Card (plump concentric rounded shell)
				ui.Column().
					MaterialFunc(func() ui.Material {
						p := a.pal()
						return glass.Glass{
							Style:   glass.Regular,
							Clarity: 0.48,
							Tint:    p.cardGlassTint,
						}
					}).
					Style(
						s.Width(s.Fill),
						s.MaxWidth(640),
						s.Padding(a.scaledF(22)),
						s.Radius(22),
						s.Gap(a.scaledF(14)),
						s.BorderWidth(1),
						s.Dynamic(func() s.Attr {
							p := a.pal()
							return s.Of(
								cardShadowFor(p),
								ui.BorderGradient(ui.LinearGradient{
									From:  p.borderTopLight,
									To:    p.border,
									Angle: 180,
								}),
							)
						}),
					).
					Children(func() {
						// Compact agent selector track
						ui.Row().Style(
							s.Width(s.Fill),
							s.Padding(a.scaledF(3)),
							s.Radius(16),
							s.Gap(a.scaledF(3)),
							s.BorderWidth(1),
							s.Dynamic(func() s.Attr {
								p := a.pal()
								return s.Of(s.Background(p.inputWell), s.BorderColor(p.border))
							}),
						).Children(func() {
							for _, h := range harnesses {
								name := h
								hc := a.cfg.Harness(name)
								modeHint := "arg"
								if hc.PromptMode == "paste" {
									modeHint = "paste"
								}
								ui.ButtonBase().
									KeepFocus().
									Label("CLI "+name).
									Tooltip(hc.Cmd+" · "+modeHint).
									Style(
										s.Grow(1),
										s.MinWidth(0),
										s.Height(a.scaledF(38)),
										s.PaddingX(a.scaledF(8)),
										s.Radius(13),
										s.Align(s.Center),
										s.Justify(s.Center),
										s.Gap(a.scaledF(7)),
										s.BorderWidth(1),
										s.Cursor(s.CursorPointer),
										ui.Animate(trFast),
										s.Pressed(s.Scale(0.98)),
										s.Dynamic(func() s.Attr {
											p := a.pal()
											b := harnessStyle(p, name)
											if a.draftHarness.Get() == name {
												return s.Of(
													s.Background(p.card),
													s.BorderColor(b.Border),
													s.TextColor(b.Primary),
													s.Shadow(s.BoxShadow{Y: 1, Blur: 5, Color: p.shadowTint.Alpha(0.7)}),
												)
											}
											return s.Of(
												s.Background(s.Transparent),
												s.BorderColor(s.Transparent),
												s.TextColor(p.textSecondary),
												s.Hover(s.Of(s.Background(p.card.Alpha(0.55)), s.TextColor(p.text))),
											)
										}),
									).
									OnClick(func() { a.draftHarness.Set(name) }).
									Children(func() {
										ui.Image(func() ui.ImageSource { return harnessBrandSVGFor(name, a.pal().dark) }).
											Fit(ui.Contain).
											Style(s.Width(18), s.Height(18), s.NoShrink(true))
										ui.Text(func() string { return harnessStyle(a.pal(), name).DisplayName }).Style(
											s.FontSize(12),
											s.FontWeight(s.Semibold),
											s.NoWrap(true),
										)
									})
							}
						})

						// Session title pill + circular directory picker (zero text labels)
						ui.Column().Style(s.Width(s.Fill), s.Gap(a.scaledF(7))).Children(func() {
							ui.Row().Style(s.Width(s.Fill), s.Gap(a.scaledF(8)), s.Align(s.Center)).Children(func() {
								ui.TextInput(a.draftTitle).
									Placeholder("名称…").
									OnSubmit(func() { a.launchFromDraft(ctx) }).
									Style(
										s.Width(titleWidth),
										s.Height(a.scaledF(38)),
										s.PaddingX(a.scaledF(14)),
										s.Radius(999),
										s.FontSize(13),
										s.BorderWidth(1),
										ui.Animate(trFast),
										s.Dynamic(func() s.Attr {
											p := a.pal()
											return s.Of(
												s.Background(p.inputWell),
												s.BorderColor(p.border),
												s.TextColor(p.text),
												s.Focused(s.Of(s.Background(p.card), s.BorderColor(p.accent))),
											)
										}),
									)

								ui.ButtonBase().
									Label("选择目录").
									Tooltip("选择外部项目目录（留空创建在 ~/QcinSpace，也可直接拖入文件夹）").
									Style(
										s.NoShrink(true),
										s.Height(a.scaledF(38)),
										s.Radius(999),
										s.Align(s.Center),
										s.Justify(s.Center),
										s.BorderWidth(1),
										s.Cursor(s.CursorPointer),
										ui.Animate(trFast),
										s.Dynamic(func() s.Attr {
											p := a.pal()
											if a.draftDir.Get() != "" {
												return s.Of(
													s.Padding(0, a.scaled(14)),
													s.Background(p.cyanSoft),
													s.BorderColor(p.cyan.Alpha(0.55)),
													s.TextColor(p.cyan),
												)
											}
											return s.Of(
												s.Width(a.scaled(38)),
												s.Padding(0),
												s.Background(p.card.Alpha(0.88)),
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
												Title:     "选择工作目录（留空则在 ~/QcinSpace 创建独立会话目录）",
												Directory: true,
											})
											if err == nil && len(paths) > 0 && ctx != nil {
												p := paths[0]
												ctx.Post(func() { a.draftDir.Set(p) })
											}
										}()
									}).
									Children(func() {
										ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
											ui.Icon(icoFolder).Style(s.Width(15), s.Height(15), s.NoShrink(true))
											ui.Show(func() bool { return a.draftDir.Get() != "" }, func() {
												ui.Text(func() string {
													return filepath.Base(a.draftDir.Get())
												}).Style(s.FontSize(12), s.FontWeight(s.Medium), s.NoWrap(true))
											})
										})
									})

								ui.Show(func() bool { return a.draftDir.Get() != "" }, func() {
									a.iconButton(icoClose, "清除目录", "清除已选目录", false, s.Color{}, func() {
										a.draftDir.Set("")
									})
								})
							})

							// Quick-pick recent external project directories
							ui.Show(func() bool { return len(recentDirs.Get()) > 0 }, func() {
								ui.Row().Style(s.Width(s.Fill), s.Gap(a.scaledF(6)), s.Wrap(true), s.PaddingTop(a.scaledF(2))).Children(func() {
									ui.For(recentDirs, func(d string) string { return d }, func(dir string) {
										d := dir
										ui.ButtonBase().
											KeepFocus().
											Tooltip(shortPath(d)).
											Style(
												s.Height(a.scaledF(22)),
												s.PaddingX(a.scaledF(6)),
												s.Radius(999),
												s.Align(s.Center),
												s.Cursor(s.CursorPointer),
												ui.Animate(trFast),
												s.Dynamic(func() s.Attr {
													p := a.pal()
													if a.draftDir.Get() == d {
														return s.Of(s.Background(p.cyanSoft), s.TextColor(p.cyan))
													}
													return s.Of(
														s.Background(s.Transparent),
														s.TextColor(p.textMuted),
														s.Hover(s.Of(s.Background(p.hover), s.TextColor(p.textSecondary))),
													)
												}),
											).
											OnClick(func() { a.draftDir.Set(d) }).
											Children(func() {
												ui.Row().Style(s.Align(s.Center), s.Gap(4)).Children(func() {
													ui.Icon(icoFolder).Style(s.Width(10), s.Height(10), s.NoShrink(true))
													ui.Text(filepath.Base(d)).Style(s.FontSize(11), s.NoWrap(true))
												})
											})
									})
								})
							})
						})

						// Prompt composer + compact starter toolbar
						ui.Column().Style(s.Width(s.Fill), s.Gap(a.scaledF(7))).Children(func() {
							ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Gap(a.scaledF(5))).Children(func() {
								for _, st := range promptStarters {
									item := st
									ui.ButtonBase().
										KeepFocus().
										Label(item.Label).
										Tooltip(item.Prompt).
										Style(
											s.Width(a.scaledF(26)),
											s.Height(a.scaledF(26)),
											s.Radius(999),
											s.Align(s.Center),
											s.Justify(s.Center),
											s.Cursor(s.CursorPointer),
											ui.Animate(trFast),
											s.Pressed(s.Scale(0.94)),
											s.Dynamic(func() s.Attr {
												p := a.pal()
												tint := item.Tint
												if p.dark {
													tint = tint.Mix(s.Hex("#FFFFFF"), 0.30)
												}
												if strings.Contains(a.draftPrompt.Get(), item.Prompt) {
													return s.Of(
														s.Background(tint.Alpha(0.20)),
														s.TextColor(tint),
														s.BorderWidth(1),
														s.BorderColor(tint.Alpha(0.55)),
														s.Shadow(s.BoxShadow{Y: 1, Blur: 5, Color: tint.Alpha(0.18)}),
													)
												}
												return s.Of(
													s.Background(tint.Alpha(0.09)),
													s.TextColor(tint),
													s.Hover(s.Of(s.Background(tint.Alpha(0.16)), s.BorderWidth(1), s.BorderColor(tint.Alpha(0.35)))),
												)
											}),
										).
										OnClick(func() {
											a.draftPrompt.Set(appendPromptTemplate(a.draftPrompt.Peek(), item.Prompt))
										}).
										Children(func() {
											ui.Icon(item.Icon).Style(s.Width(12), s.Height(12), s.NoShrink(true))
										})
								}
							})

							ui.TextArea(a.draftPrompt).
								Placeholder("Prompt…").
								Lines(1, 9).
								OnSubmit(func() { a.launchFromDraft(ctx) }).
								Style(
									s.Width(s.Fill),
									s.MinHeight(0),
									s.Dynamic(func() s.Attr { return s.Padding(a.scaled(10), a.scaled(14)) }),
									s.Radius(14),
									s.FontSize(13),
									s.LineHeight(1.5),
									s.BorderWidth(1),
									ui.Animate(trFast),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(
											s.Background(p.inputWell),
											s.BorderColor(p.border),
											s.TextColor(p.text),
											s.Focused(s.Of(s.Background(p.card), s.BorderColor(p.accent))),
										)
									}),
								)
						})

						// Footer: Target directory preview + icon-first Launch CTA with keycap
						ui.Row().Style(
							s.Width(s.Fill),
							s.Align(s.Center),
							s.Justify(s.SpaceBetween),
							s.Gap(a.scaledF(12)),
							s.PaddingTop(a.scaledF(4)),
							s.BorderWidth(1, 0, 0, 0),
							s.Dynamic(func() s.Attr { return s.BorderColor(a.pal().border) }),
						).Children(func() {
							ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(a.scaledF(5))).Tooltip("外部目录仅挂载引用，移除时绝不改动本地文件").Children(func() {
								ui.Icon(icoFolder).Style(
									s.Width(12),
									s.Height(12),
									s.NoShrink(true),
									s.Dynamic(func() s.Attr {
										if a.draftDir.Get() != "" {
											return s.TextColor(a.pal().cyan)
										}
										return s.TextColor(a.pal().textMuted)
									}),
								)
								ui.Text(func() string {
									if d := a.draftDir.Get(); d != "" {
										return shortPath(d)
									}
									return shortPath(a.cfg.WorkspaceDir)
								}).Style(
									s.Grow(1),
									s.MinWidth(0),
									s.Overflow(s.Clip),
									s.MaxLines(1),
									s.Ellipsis("…"),
									s.FontSize(11),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
								)
							})

							ui.ButtonBase().
								Label("启动会话").
								Tooltip("启动 Coding Agent 会话 (Ctrl+Enter)").
								Style(
									s.Width(a.scaledF(40)),
									s.Height(a.scaledF(40)),
									s.NoShrink(true),
									s.Radius(999),
									s.Align(s.Center),
									s.Justify(s.Center),
									s.Cursor(s.CursorPointer),
									ui.Animate(trFast),
									s.Hover(s.Y(-1)),
									s.Pressed(s.Scale(0.95), s.Y(0)),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(
											ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
											s.TextColor(p.accentText),
											s.Shadow(s.BoxShadow{Y: 4, Blur: 14, Color: p.btnShadow}),
										)
									}),
								).
								OnClick(func() { a.launchFromDraft(ctx) }).
								Children(func() {
									ui.Icon(icoPlay).Style(s.Width(15), s.Height(15), s.NoShrink(true))
								})
						})
					})
			})
		})
	})
}

func (a *qcinApp) kbdCap(text string) {
	ui.Box().Style(
		s.Padding(2, 7),
		s.Radius(999),
		s.BorderWidth(1),
		s.Dynamic(func() s.Attr {
			p := a.pal()
			return s.Of(s.Background(p.kbdBg), s.BorderColor(p.kbdBorder), s.TextColor(p.kbdText), pillShadowFor(p))
		}),
	).Children(func() {
		ui.Text(text).Style(s.FontSize(10), s.FontWeight(s.Semibold), s.NoWrap(true))
	})
}

func (a *qcinApp) shortcutHint(key, label string) {
	ui.Row().Style(s.Align(s.Center), s.Gap(5)).Children(func() {
		a.kbdCap(key)
		ui.Text(label).Style(
			s.FontSize(11),
			s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
		)
	})
}

func (a *qcinApp) togglePromptMenu() {
	sess := a.focusedSession()
	if sess == nil || sess.Term.Peek() == nil {
		if a.promptMenuOpen.Peek() {
			a.promptMenuOpen.Set(false)
		}
		return
	}
	a.promptMenuOpen.Set(!a.promptMenuOpen.Peek())
}

func (a *qcinApp) insertPromptTemplate(item promptStarter) {
	a.promptMenuOpen.Set(false)
	sess := a.focusedSession()
	if sess == nil {
		a.notify("未找到聚焦的会话，无法插入模板「" + item.Label + "」")
		return
	}
	term := sess.Term.Peek()
	if term == nil {
		a.notify("当前会话终端未运行，无法插入模板「" + item.Label + "」")
		return
	}
	term.Paste(item.Prompt)
	a.notify("已插入模板「" + item.Label + "」到当前对话（未自动回车）")
}

func (a *qcinApp) promptMenuTrigger(anchor *ui.Element) {
	ui.ButtonBase().
		Ref(anchor).
		KeepFocus().
		Label("提示词模板").
		Tooltip("提示词模板快速插入 (Alt+J)").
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
			s.Hover(s.Y(-1)),
			s.Pressed(s.Scale(0.94), s.Y(0)),
			s.Dynamic(func() s.Attr {
				p := a.pal()
				if a.promptMenuOpen.Get() {
					return s.Of(
						s.Background(p.accentSoft),
						s.BorderColor(p.accentBorder),
						s.TextColor(p.accentHover),
						pillShadowFor(p),
					)
				}
				return s.Of(
					s.Background(p.card.Alpha(0.88)),
					s.BorderColor(p.border),
					s.TextColor(p.textSecondary),
					pillShadowFor(p),
					s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.accentBorder), s.TextColor(p.accentHover))),
				)
			}),
		).
		OnClick(func() { a.promptMenuOpen.Set(!a.promptMenuOpen.Peek()) }).
		Children(func() {
			ui.Icon(icoSparkles).Style(s.Width(15), s.Height(15), s.NoShrink(true))
		})
}

func (a *qcinApp) promptTemplatePopover(anchor ui.Element) {
	ui.PopoverBase(anchor, a.promptMenuOpen, func(panel ui.Element) {
		panel.
			Label("选择提示词模板").
			MaterialFunc(func() ui.Material {
				p := a.pal()
				return glass.Glass{Style: glass.Regular, Clarity: 0.28, Tint: p.modalGlassTint}
			}).
			Style(
				s.Width(340),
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
					ui.Row().Style(s.Align(s.Center), s.Gap(6)).Children(func() {
						ui.Icon(icoSparkles).Style(
							s.Width(12),
							s.Height(12),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().accentHover) }),
						)
						ui.Text("提示词模板").Style(
							s.FontSize(10),
							s.FontWeight(s.Bold),
							s.LetterSpacing(0.5),
							s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
						)
					})
					a.kbdCap("Alt+J")
				})

				ui.ScrollView().Style(
					s.Width(s.Fill),
					s.MinHeight(0),
					s.MaxHeight(288),
				).Children(func() {
					ui.Column().Style(s.Width(s.Fill), s.Gap(3)).Children(func() {
						for _, st := range promptStarters {
							item := st
							ui.ButtonBase().
								KeepFocus().
								Label("模板 "+item.Label).
								Tooltip(item.Prompt).
								Style(
									s.Width(s.Fill),
									s.Justify(s.Start),
									s.Padding(7, 8),
									s.Radius(14),
									s.Gap(9),
									s.BorderWidth(1),
									s.Cursor(s.CursorPointer),
									ui.Animate(trFast),
									s.Pressed(s.Scale(0.99)),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(
											s.Background(s.Transparent),
											s.BorderColor(s.Transparent),
											s.Hover(s.Of(s.Background(p.hover), s.BorderColor(p.border))),
										)
									}),
								).
								OnClick(func() { a.insertPromptTemplate(item) }).
								Children(func() {
									ui.Box().Style(
										s.Width(28),
										s.Height(28),
										s.NoShrink(true),
										s.Radius(999),
										s.Align(s.Center),
										s.Justify(s.Center),
										s.Dynamic(func() s.Attr {
											p := a.pal()
											tint := item.Tint
											if p.dark {
												tint = tint.Mix(s.Hex("#FFFFFF"), 0.30)
											}
											return s.Of(s.Background(tint.Alpha(0.16)), s.TextColor(tint))
										}),
									).Children(func() {
										ui.Icon(item.Icon).Style(s.Width(14), s.Height(14), s.NoShrink(true))
									})

									ui.Column().Style(s.Grow(1), s.MinWidth(0), s.Gap(2)).Children(func() {
										ui.Text(item.Label).Style(
											s.FontSize(12),
											s.FontWeight(s.Semibold),
											s.NoWrap(true),
											s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
										)
										ui.Text(promptPreview(item.Prompt, 26)).Style(
											s.FontSize(10),
											s.MaxLines(1),
											s.Ellipsis("…"),
											s.Overflow(s.Clip),
											s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
										)
									})

									ui.Icon(icoArrowRight).Style(
										s.Width(12),
										s.Height(12),
										s.NoShrink(true),
										s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
									)
								})
						}
					})
				})
			})
	}, ui.Placement{
		Side:   ui.SideTop,
		Align:  s.End,
		Offset: 8,
	})
}
