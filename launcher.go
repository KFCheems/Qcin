package main

import (
	"path/filepath"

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
		"按极致性能与极简依赖原则审计当前项目：排查热路径 CPU/内存开销、冗余依赖与冷启动瓶颈，给出可量化的轻量化改造方案并直接落地验证。",
		icoGauge,
		s.Hex("#D97706"),
	},
	{
		"原生重写",
		"使用原生编译实现（优先 C `gcc -O2 -s`、Rust 或 Go，不默认用 Python）构建或重写此 CLI/后台服务：保持极少或零外部依赖、极低内存占用，支持按需激活（如 systemd .socket，空闲 0 MB），并编译实测验证。",
		icoCpu,
		s.Hex("#0284C7"),
	},
	{
		"精简去冗",
		"精简当前代码与架构：裁剪过度抽象、冗余样板与非必要框架依赖，保持实现与输出高信噪比、结构直白紧凑，同时确保原有核心行为不回退。",
		icoScissors,
		s.Hex("#7C3AED"),
	},
	{
		"视觉打磨",
		"优化界面信息密度与视觉区分度：用贴切的图标/视觉元素配合关键短文案替代冗长说明，为窗口、容器与按钮建立清晰的色彩层级，并渲染截图实测效果。",
		icoPalette,
		s.Hex("#E11D48"),
	},
	{
		"实测验收",
		"对当前改动执行真实构建、端到端运行与边界测试验收：直接暴露并修复编译、运行、内存或交互缺陷，给出实测命令与客观结果，不做纸面假设。",
		icoShieldCheck,
		s.Hex("#059669"),
	},
}

func (a *qcinApp) draftLauncherView(ctx *ui.Context, recentDirs *ui.Memo[[]string]) {
	harnesses := a.cfg.HarnessNames()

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
				s.Padding(28, 24),
				s.Gap(16),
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
						s.MaxWidth(680),
						s.Padding(26),
						s.Radius(24),
						s.Gap(18),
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
						// Hero header + active CLI command badge
						ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(12)).Children(func() {
							ui.Row().Style(s.Grow(1), s.MinWidth(0), s.Align(s.Center), s.Gap(12)).Children(func() {
								ui.Box().Style(
									s.Width(44),
									s.Height(44),
									s.NoShrink(true),
									s.Radius(16),
									s.Align(s.Center),
									s.Justify(s.Center),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(
											ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
											s.TextColor(p.accentText),
											s.Shadow(s.BoxShadow{Y: 4, Blur: 14, Color: p.btnShadow}),
										)
									}),
								).Children(func() {
									ui.Icon(icoBolt).Style(s.Width(20), s.Height(20))
								})

								ui.Column().Style(s.Grow(1), s.MinWidth(0), s.Gap(3)).Children(func() {
									ui.Text("新建 Coding Agent 会话").Style(
										s.FontSize(18),
										s.FontWeight(s.Bold),
										s.LetterSpacing(-0.2),
										s.Dynamic(func() s.Attr { return s.TextColor(a.pal().text) }),
									)
									ui.Text("Ghostty GPU 终端 · 100% 快捷键透传 · 共享 ~/.config/qcin").Style(
										s.FontSize(12),
										s.MaxLines(1),
										s.Ellipsis("…"),
										s.Overflow(s.Clip),
										s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
									)
								})
							})

							// Live command preview pill with active agent's brand logo
							ui.Row().Style(
								s.NoShrink(true),
								s.Height(30),
								s.Padding(0, 11),
								s.Radius(999),
								s.Align(s.Center),
								s.Gap(6),
								s.BorderWidth(1),
								ui.Animate(trFast),
								s.Dynamic(func() s.Attr {
									p := a.pal()
									b := harnessStyle(p, a.draftHarness.Get())
									return s.Of(s.Background(b.SoftBg), s.BorderColor(b.Border), s.TextColor(b.Primary), pillShadowFor(p))
								}),
							).Children(func() {
								ui.Image(func() ui.ImageSource {
									return harnessBrandSVG(a.draftHarness.Get())
								}).Fit(ui.Contain).Style(s.Width(14), s.Height(14), s.NoShrink(true))
								ui.Text(func() string {
									hc := a.cfg.Harness(a.draftHarness.Get())
									return "$ " + hc.Cmd
								}).Style(s.FontSize(11), s.FontWeight(s.Bold), s.NoWrap(true))
							})
						})

						// Agent CLI selector cards with bespoke brand logos
						ui.Column().Style(s.Width(s.Fill), s.Gap(8)).Children(func() {
							ui.Text("AGENT CLI").Style(
								s.FontSize(11),
								s.FontWeight(s.Semibold),
								s.LetterSpacing(0.5),
								s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
							)
							ui.Row().Style(s.Width(s.Fill), s.Gap(9), s.Wrap(true)).Children(func() {
								for _, h := range harnesses {
									name := h
									hc := a.cfg.Harness(name)
									modeHint := "arg"
									if hc.PromptMode == "paste" {
										modeHint = "paste"
									}
									ui.ButtonBase().
										Label("CLI " + name).
										Style(
											s.Grow(1),
											s.MinWidth(134),
											s.Height(84),
											s.Padding(11, 13),
											s.Radius(18),
											s.Overflow(s.Clip),
											s.BorderWidth(1.5),
											s.Cursor(s.CursorPointer),
											ui.Animate(trFast),
											s.Hover(s.Y(-1.5)),
											s.Pressed(s.Scale(0.98), s.Y(0)),
											s.Dynamic(func() s.Attr {
												p := a.pal()
												b := harnessStyle(p, name)
												if a.draftHarness.Get() == name {
													return s.Of(
														s.Background(b.SoftBg),
														s.BorderColor(b.Border),
														s.Shadow(s.BoxShadow{Y: 5, Blur: 16, Color: b.Primary.Alpha(0.18)}),
													)
												}
												return s.Of(
													s.Background(p.card),
													s.BorderColor(p.border),
													pillShadowFor(p),
													s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(b.Border), s.Shadow(s.BoxShadow{Y: 4, Blur: 12, Color: b.Primary.Alpha(0.12)}))),
												)
											}),
										).
										OnClick(func() { a.draftHarness.Set(name) }).
										Children(func() {
											// 1. Soft radial brand aura wash
											ui.Box().IgnoreInput(true).Style(
												s.Position(s.Absolute),
												s.Insets(0),
												s.Dynamic(func() s.Attr {
													b := harnessStyle(a.pal(), name)
													alpha := float32(0.07)
													if a.draftHarness.Get() == name {
														alpha = 0.16
													}
													return ui.GradientFill(ui.RadialGradient{
														Center: ui.Point{X: 0.90, Y: 0.92},
														Radius: 120,
														Oklab:  true,
														Stops: []ui.GradientStop{
															{At: 0, Color: b.Primary.Alpha(alpha)},
															{At: 1, Color: b.Primary.Alpha(0)},
														},
													})
												}),
											)

											// 2. Oversized blended official brand logo watermark inside the card
											ui.Image(harnessBrandSVG(name)).
												Fit(ui.Contain).
												IgnoreInput(true).
												Style(
													s.Position(s.Absolute),
													s.Right(-10),
													s.Bottom(-12),
													s.Width(64),
													s.Height(64),
													ui.Animate(trFast),
													s.Dynamic(func() s.Attr {
														if a.draftHarness.Get() == name {
															return s.Of(s.Opacity(0.24), s.Scale(1.06))
														}
														return s.Of(s.Opacity(0.13), s.Scale(1.0))
													}),
												)

											// 3. Foreground: unboxed full-color official logo + title/subtitle
											ui.Column().Style(s.Width(s.Fill), s.Height(s.Fill), s.Justify(s.SpaceBetween)).Children(func() {
												ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(4)).Children(func() {
													ui.Image(harnessBrandSVG(name)).
														Fit(ui.Contain).
														Style(s.Width(24), s.Height(24), s.NoShrink(true))
													ui.Show(func() bool { return a.draftHarness.Get() == name }, func() {
														ui.Box().Style(
															s.Width(18),
															s.Height(18),
															s.NoShrink(true),
															s.Radius(999),
															s.Align(s.Center),
															s.Justify(s.Center),
															s.Dynamic(func() s.Attr {
																b := harnessStyle(a.pal(), name)
																return s.Of(s.Background(b.Primary), s.TextColor(s.Hex("#FFFFFF")))
															}),
														).Children(func() {
															ui.Icon(icoCheck).Style(s.Width(11), s.Height(11), s.NoShrink(true))
														})
													})
												})

												ui.Column().Style(s.Width(s.Fill), s.MinWidth(0), s.Gap(1)).Children(func() {
													ui.Text(func() string {
														return harnessStyle(a.pal(), name).DisplayName
													}).Style(
														s.FontSize(13),
														s.FontWeight(s.Bold),
														s.NoWrap(true),
														s.Dynamic(func() s.Attr {
															p := a.pal()
															b := harnessStyle(p, name)
															if a.draftHarness.Get() == name {
																return s.TextColor(b.Primary)
															}
															return s.TextColor(p.text)
														}),
													)
													ui.Text(hc.Cmd+" · "+modeHint).Style(
														s.FontSize(10),
														s.NoWrap(true),
														s.MaxLines(1),
														s.Ellipsis("…"),
														s.Overflow(s.Clip),
														s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
													)
												})
											})
										})
								}
							})
						})

						// Session title + Working directory picker
						ui.Column().Style(s.Width(s.Fill), s.Gap(7)).Children(func() {
							ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween)).Children(func() {
								ui.Text("会话名称与工作目录").Style(
									s.FontSize(11),
									s.FontWeight(s.Semibold),
									s.LetterSpacing(0.5),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
								)
								ui.Text("支持拖入文件夹直接挂载").Style(
									s.FontSize(10),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
								)
							})

							ui.Row().Style(s.Width(s.Fill), s.Gap(8), s.Align(s.Center)).Children(func() {
								ui.TextInput(a.draftTitle).
									Placeholder("会话标题（留空将自动生成）").
									OnSubmit(func() { a.launchFromDraft(ctx) }).
									Style(
										s.Grow(1),
										s.Height(38),
										s.Padding(0, 16),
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
									Tooltip("选择外部项目目录（留空则创建在 ~/QcinSpace）").
									Style(
										s.NoShrink(true),
										s.Height(38),
										s.Padding(0, 14),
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
													s.Background(p.cyanSoft),
													s.BorderColor(p.cyan.Alpha(0.55)),
													s.TextColor(p.cyan),
												)
											}
											return s.Of(
												s.Background(p.card.Alpha(0.88)),
												s.BorderColor(p.border),
												s.TextColor(p.textSecondary),
												pillShadowFor(p),
												s.Hover(s.Of(s.Background(p.elevated), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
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
											ui.Icon(icoFolder).Style(s.Width(14), s.Height(14), s.NoShrink(true))
											ui.Text(func() string {
												if d := a.draftDir.Get(); d != "" {
													return filepath.Base(d)
												}
												return "选择目录"
											}).Style(s.FontSize(12), s.FontWeight(s.Medium), s.NoWrap(true))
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
								ui.Row().Style(s.Width(s.Fill), s.Gap(6), s.Wrap(true), s.PaddingTop(2)).Children(func() {
									ui.For(recentDirs, func(d string) string { return d }, func(dir string) {
										d := dir
										ui.ButtonBase().
											Tooltip(shortPath(d)).
											Style(
												s.Height(26),
												s.Padding(0, 10),
												s.Radius(999),
												s.Align(s.Center),
												s.BorderWidth(1),
												s.Cursor(s.CursorPointer),
												ui.Animate(trFast),
												s.Dynamic(func() s.Attr {
													p := a.pal()
													if a.draftDir.Get() == d {
														return s.Of(s.Background(p.cyanSoft), s.BorderColor(p.cyan.Alpha(0.55)), s.TextColor(p.cyan))
													}
													return s.Of(
														s.Background(p.card.Alpha(0.65)),
														s.BorderColor(p.border),
														s.TextColor(p.textSecondary),
														s.Hover(s.Of(s.Background(p.card), s.BorderColor(p.borderStrong), s.TextColor(p.text))),
													)
												}),
											).
											OnClick(func() { a.draftDir.Set(d) }).
											Children(func() {
												ui.Row().Style(s.Align(s.Center), s.Gap(4)).Children(func() {
													ui.Icon(icoFolder).Style(s.Width(11), s.Height(11), s.NoShrink(true))
													ui.Text(filepath.Base(d)).Style(s.FontSize(11), s.NoWrap(true))
												})
											})
									})
								})
							})
						})

						// Prompt composer + 1-click starter template chips
						ui.Column().Style(s.Width(s.Fill), s.Gap(8)).Children(func() {
							ui.Row().Style(s.Width(s.Fill), s.Align(s.Center), s.Justify(s.SpaceBetween), s.Gap(8), s.Wrap(true)).Children(func() {
								ui.Text("初始任务 PROMPT（可选）").Style(
									s.FontSize(11),
									s.FontWeight(s.Semibold),
									s.LetterSpacing(0.5),
									s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textSecondary) }),
								)
								ui.Row().Style(s.Align(s.Center), s.Gap(5), s.Wrap(true)).Children(func() {
									for _, st := range promptStarters {
										item := st
										ui.ButtonBase().
											Tooltip(item.Prompt).
											Style(
												s.Height(26),
												s.Padding(0, 9),
												s.Radius(999),
												s.Align(s.Center),
												s.BorderWidth(1),
												s.Cursor(s.CursorPointer),
												ui.Animate(trFast),
												s.Hover(s.Y(-0.5)),
												s.Pressed(s.Scale(0.97), s.Y(0)),
												s.Dynamic(func() s.Attr {
													p := a.pal()
													if a.draftPrompt.Get() == item.Prompt {
														return s.Of(
															s.Background(item.Tint.Alpha(0.19)),
															s.BorderColor(item.Tint.Alpha(0.65)),
															s.TextColor(item.Tint),
															s.Shadow(s.BoxShadow{Y: 2, Blur: 8, Color: item.Tint.Alpha(0.20)}),
														)
													}
													return s.Of(
														s.Background(item.Tint.Alpha(0.10)),
														s.BorderColor(item.Tint.Alpha(0.28)),
														s.TextColor(item.Tint),
														pillShadowFor(p),
														s.Hover(s.Of(s.Background(p.card), s.BorderColor(item.Tint.Alpha(0.55)), s.Shadow(s.BoxShadow{Y: 2, Blur: 8, Color: item.Tint.Alpha(0.22)}))),
													)
												}),
											).
											OnClick(func() {
												a.draftPrompt.Set(item.Prompt)
											}).
											Children(func() {
												ui.Row().Style(s.Align(s.Center), s.Gap(4)).Children(func() {
													ui.Icon(item.Icon).Style(s.Width(11), s.Height(11), s.NoShrink(true))
													ui.Text(item.Label).Style(s.FontSize(11), s.FontWeight(s.Semibold), s.NoWrap(true))
												})
											})
									}
								})
							})

							ui.TextArea(a.draftPrompt).
								Placeholder("描述你想交办的任务，或留空直接进入交互式 Agent 终端…").
								Lines(4, 9).
								OnSubmit(func() { a.launchFromDraft(ctx) }).
								Style(
									s.Width(s.Fill),
									s.Padding(14, 16),
									s.Radius(18),
									s.FontSize(13),
									s.LineHeight(1.55),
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

						// Footer: Target directory preview + primary Launch CTA with keycap
						ui.Row().Style(
							s.Width(s.Fill),
							s.Align(s.Center),
							s.Justify(s.SpaceBetween),
							s.Gap(12),
							s.PaddingTop(4),
							s.BorderWidth(1, 0, 0, 0),
							s.Dynamic(func() s.Attr { return s.BorderColor(a.pal().border) }),
						).Children(func() {
							ui.Column().Style(s.Grow(1), s.MinWidth(0), s.Gap(2)).Children(func() {
								ui.Row().Style(s.Align(s.Center), s.Gap(5)).Children(func() {
									ui.Icon(icoFolder).Style(
										s.Width(12),
										s.Height(12),
										s.NoShrink(true),
										s.Dynamic(func() s.Attr { return s.TextColor(a.pal().textMuted) }),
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
								ui.Show(func() bool { return a.draftDir.Get() != "" }, func() {
									ui.Text("仅挂载引用 · 移除时绝不改动本地文件").Style(
										s.FontSize(10),
										s.Dynamic(func() s.Attr { return s.TextColor(a.pal().cyan) }),
									)
								})
							})

							ui.ButtonBase().
								Style(
									s.NoShrink(true),
									s.Height(42),
									s.Padding(0, 20),
									s.Radius(999),
									s.Align(s.Center),
									s.Justify(s.Center),
									s.Cursor(s.CursorPointer),
									ui.Animate(trFast),
									s.Hover(s.Y(-1)),
									s.Pressed(s.Scale(0.98), s.Y(0)),
									s.Dynamic(func() s.Attr {
										p := a.pal()
										return s.Of(
											ui.GradientFill(ui.LinearGradient{From: p.btnFrom, To: p.btnTo, Angle: 135, Oklab: true}),
											s.TextColor(p.accentText),
											s.Shadow(s.BoxShadow{Y: 5, Blur: 18, Color: p.btnShadow}),
										)
									}),
								).
								OnClick(func() { a.launchFromDraft(ctx) }).
								Children(func() {
									ui.Row().Style(s.Align(s.Center), s.Gap(8)).Children(func() {
										ui.Icon(icoPlay).Style(s.Width(13), s.Height(13), s.NoShrink(true))
										ui.Text("启动 Coding Agent").Style(s.FontSize(13), s.FontWeight(s.Bold), s.NoWrap(true))
										ui.Box().Style(
											s.Padding(2, 8),
											s.Radius(999),
											s.Background(s.RGBA(255, 255, 255, 0.22)),
										).Children(func() {
											ui.Text("Ctrl+↵").Style(s.FontSize(10), s.FontWeight(s.Semibold), s.NoWrap(true), s.TextColor(s.Hex("#FFFFFF")))
										})
									})
								})
						})
					})

				// Styled keyboard shortcut hint strip
				ui.Row().Style(s.Align(s.Center), s.Justify(s.Center), s.Gap(12), s.Wrap(true)).Children(func() {
					a.shortcutHint("Alt+K", "命令面板")
					a.shortcutHint("Alt+1~9", "切会话")
					a.shortcutHint("Alt+\\", "双屏")
					a.shortcutHint("Alt+T", "终端")
					a.shortcutHint("Alt+/", "快捷键")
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
