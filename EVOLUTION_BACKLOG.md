# Qcin Evolution Backlog

高杠杆进化提案池（按 3:1 进化/剪枝机制推进，每轮认领 1 项并标记已消费）。

- [x] **[Render & Protocol] DEC Mode 2026 同步帧输出 + OSC 133 语义退出码感知**（Radar 2026-12-26）：在终端帧渲染首尾包裹 `\x1b[?2026h` / `\x1b[?2026l` 消除高频流式输出时的画面撕裂闪烁；解析子 PTY 中的 OSC 133（`A/B/C/D`）语义标记，零延迟精准捕获 Agent 命令完成与非零退出码并触发 `Alt+U` 紧急角标，替代脆弱的文本启发式猜测。
- [ ] **[Multi-Agent Isolation] Alt+Y 同仓分叉支持可选 Git Worktree 物理隔离**（Radar 2026-12-26）：在 `ModalState::ForkSession` 新增 `w` 键切换「共享目录 / 独立 Git Worktree」，拉起并行 Coding Agent 时自动创建轻量隔离 worktree（`git worktree add`），避免多 Agent 并行改代码互相踩脏工作区，完成后通过 `Alt+D` 审阅合并并支持一键清理孤立 worktree。
