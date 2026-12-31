# Qcin Evolution Backlog

高杠杆进化提案池（按 3:1 进化/剪枝机制推进，每轮认领 1 项并标记已消费）。

- [x] **[Render & Protocol] DEC Mode 2026 同步帧输出 + OSC 133 语义退出码感知**（Radar 2026-12-26）：在终端帧渲染首尾包裹 `\x1b[?2026h` / `\x1b[?2026l` 消除高频流式输出时的画面撕裂闪烁；解析子 PTY 中的 OSC 133（`A/B/C/D`）语义标记，零延迟精准捕获 Agent 命令完成与非零退出码并触发 `Alt+U` 紧急角标，替代脆弱的文本启发式猜测。
- [x] **[Multi-Agent Isolation] Alt+Y 同仓分叉支持可选 Git Worktree 物理隔离**（Radar 2026-12-26）：在 `ModalState::ForkSession` 新增 `w` 键切换「共享目录 / 独立 Git Worktree」，拉起并行 Coding Agent 时自动创建轻量隔离 worktree（`git worktree add`），避免多 Agent 并行改代码互相踩脏工作区，完成后通过 `Alt+D` 审阅合并并支持一键清理孤立 worktree。
- [x] **[Input Protocol] Kitty Keyboard Protocol 渐进式键位增强与失焦保护**（Radar 2026-12-27）：启动时按需协商 `CSI > 1 u`（disambiguate 模式），彻底消除 `Shift+Enter`、`Ctrl+Enter`、`Alt+*` 在多终端下的歧义与按键粘滞，并在 `FocusLost` / 退出 alt-screen 时自动发送 `CSI < u` 复位保护宿主终端。
- [x] **[Agent Output & Ergonomics] OSC 8 终端超链接与 file:line 堆栈锚点一键跳转**（Radar 2026-12-27）：在回滚搜索（`Alt+F`）、代码块提取（`Alt+R`）及 PTY 审阅中解析 OSC 8 超链接与 `path:line:col` 报错定位锚点，支持一键跳转到 `Alt+D` 对应文件上下文或注入 `@path:line` 至当前 Agent。
- [x] **[Protocol & Telemetry] OSC 9;4 原生构建/任务进度条解析与侧栏微进度指示**（Radar 2026-12-28）：在零分配 PTY OSC 扫描器中扩展 `OSC 9;4`（`ESC ] 9 ; 4 ; state ; progress ST`）解析，实时捕获 Cargo 与 Agent 子进程上报的 0–100% 进度、不定态与报错红条，在侧栏会话项渲染极简进度条并可选透传宿主终端标签栏。
- [x] **[Git Workflow] Alt+D 一键生成结构化暂存区摘要并注入 Agent 起草 Commit/PR 描述**（Radar 2026-12-28）：在 `Alt+D` 已有 Hunk 级审阅/暂存/丢弃基础上，增加只读暂存区变更统计与精简补丁打包快捷键，一键通过防逃逸 Bracketed Paste 注入当前 Agent 生成规范 Commit Message 或 PR 描述。
- [ ] **[VT Engine] 评估并原型接入 libghostty-vt 1.0 稳定 C ABI（Resize 文本重排 + 工业级高速 VT 状态机）**（Radar 2026-12-29）：通过可选 Cargo feature 封装 Ghostty 开源的 MIT 许可零依赖 C 库 `libghostty-vt 1.0`，获得原生 Resize 自动重排（Text Reflow）、完整 Unicode Grapheme/ZWJ、SIMD 级高速 VT 解析与内置搜索，大幅降低自研 VT 边界维护成本。
- [x] **[Session Persistence] 工作区多 Agent 布局命名快照（Workspace Profiles）**（Radar 2026-12-29）：支持将当前侧栏会话组、目录绑定、分屏配对与活跃 Harness 组合保存为命名快照（写入 `config.toml` / 本地 JSON），切换项目或重启后一键还原整套多 Agent 协作阵型。
