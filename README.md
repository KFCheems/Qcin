# ⚡ Qcin GUI

**Pure-Go GPU-Accelerated Coding Agent Workspace** powered by [MyGo](https://mygo.run/zh) Native UI, Ghostty's `libghostty-vt` terminal emulator, and cross-platform Liquid Glass shaders — zero Electron, zero WebView, zero CGO.

Companion native GUI to [KFCheems/Qcin](https://github.com/KFCheems/Qcin) (pure-Rust TUI), sharing the same `~/.config/qcin/config.toml` and `~/QcinSpace` session metadata.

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
