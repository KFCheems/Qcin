# ⚡ Qcin GUI

**Pure-Go GPU-Accelerated Coding Agent Workspace** powered by [MyGo](https://mygo.run/zh) Native UI, Ghostty's `libghostty-vt` terminal emulator, and cross-platform Liquid Glass shaders — zero Electron, zero WebView, zero CGO.

The active successor to the original pure-Rust Qcin TUI. It shares the same `qcin/config.toml` and `~/QcinSpace` session metadata; the legacy TUI source is preserved on the `legacy/tui` branch and `legacy-tui-v0.5.28` tag of this repository.

## Highlights

- **GPU Native UI + Liquid Glass**: Built with `github.com/egoist/mygo` (`package ui` + `plugins/glass`), rendered on Vulkan (Linux), Metal (macOS), and Direct3D (Windows) with ~44 MB RAM and 0% idle CPU.
- **Ghostty `libghostty-vt` Terminal Core**: Full Kitty keyboard protocol, Kitty graphics protocol, OSC 7 cwd tracking, OSC 8 clickable links, OSC 133 live shell status (`RUN` / `OK` / `WAIT`), native scrollback search (`ui.FindBar`), and Ghostty themes (`Catppuccin Mocha`, `TokyoNight`, `Dracula`, `Rose Pine`, `Catppuccin Latte`).
- **100% Lossless CLI Key Passthrough**: All `Ctrl+*`, `Esc`, and `Tab` keys go directly to Pi / Claude / Codex / OpenCode; Qcin GUI uses `Alt+*` shortcuts and native mouse/menu controls.
- **Dual-Agent Split View & Relay**: Side-by-side split pane (`Alt+\`) with one-click cross-Agent output handoff (`Alt+.` / `⇄ 交接`).
- **Persistent Background Subshell**: Collapsible bottom scratch terminal (`Alt+T`) that stays alive in the background with a live `>_● 后台终端` indicator and one-click output injection (`⚡ 注入 Agent`).
- **Safe External Directory Mounting**: Removing an externally mounted project only unlinks it from the Qcin sidebar and never deletes files in the external directory.

## Development & Build

Requires Go `1.27.3+`.

```bash
go tool mygo vet .
CGO_ENABLED=0 go test ./...
go tool mygo dev        # live reload
go tool mygo build      # package native app
```

## 多系统支持

Qcin GUI 基于 MyGo 的纯 Go 原生 UI，无 CGO、无 Electron / WebView 运行时，可在 Linux、macOS 和 Windows 上编译与运行：

- **配置目录**：跟随各系统标准配置目录（Linux `$XDG_CONFIG_HOME` / `~/.config`，macOS `~/Library/Application Support`，Windows `%AppData%`），与 Qcin TUI 共用 `qcin/config.toml`。
- **图标适配**：Linux/Windows 使用 128px 窗口图标适配任务栏，macOS Dock 使用 512px 图标；浅色/深色主题自动切换。
- **快捷键**：Linux/Windows 使用 `Alt+*`；macOS 同时支持 `⌘` 和 `Alt`，并保留 `Ctrl/Esc/Tab` 向 CLI 透传。
- **文件与路径**：兼容 `~/` 与 `~\` 路径展开，Windows 路径比较不区分大小写；项目图标识别支持多平台目录结构。
- **构建与发布**：CI 在 Ubuntu / macOS / Windows 上执行 vet、测试和编译；推送 `v*` 标签后自动构建 Linux amd64/arm64、macOS 通用包和 Windows amd64 安装包并上传到 GitHub Release。

```bash
go tool mygo build -platform linux/amd64,linux/arm64
go tool mygo build -platform darwin/universal
go tool mygo build -platform windows/amd64
```
