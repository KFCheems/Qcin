<div align="center">

<img src="docs/icon-512.png" width="112" height="112" alt="Qcin Icon" />

# Qcin

**Open. Type. Launch your coding agent in milliseconds.**

An ultra-light (~3.2 MB), pure-Rust, zero-`tokio`, harness-agnostic dual-pane terminal TUI.<br/>
Zero directory-creation friction — type your first prompt for **0ms instant PTY launch** with background async AI title refinement for `pi`, `codex`, `claude`, or `opencode`.

<p>
  <a href="https://kfcheems.github.io/qcin/"><strong>🌐 Landing & Download Page</strong></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/KFCheems/qcin/releases/tag/v0.4.0"><strong>📦 v0.4.0 Release</strong></a>
  &nbsp;·&nbsp;
  <a href="#-installation"><strong>⚡ Quick Install</strong></a>
  &nbsp;·&nbsp;
  <a href="#-keybindings--mouse"><strong>⌨️ Keybindings</strong></a>
  &nbsp;·&nbsp;
  <a href="README.md"><strong>简体中文</strong></a>
</p>

<p>
  <code>Rust 2021</code> &nbsp;·&nbsp;
  <code>~3.2 MB Single Binary</code> &nbsp;·&nbsp;
  <code>Zero tokio</code> &nbsp;·&nbsp;
  <code>Linux / Windows / macOS</code> &nbsp;·&nbsp;
  <code>MIT License</code>
</p>

<br/>

<img src="docs/preview.svg" width="100%" alt="Qcin Dual-Pane TUI Preview" />

</div>

## 🚀 Highlights

- **0ms Instant PTY Launch + Async AI Title Hot-Update**: Opens directly in a ready-to-type draft box. Pressing `Enter` creates a collision-free folder and spawns your CLI in <1ms while a background thread asynchronously refines the session title without overwriting manual renames.
- **Harness-Agnostic**: Declarative `config.toml` support for `pi` / `pi-pure`, `codex`, `claude`, `opencode`, and any custom CLI agent. Switch harnesses in draft mode with one click or `Alt+M`.
- **~3.2 MB Pure Rust · 60 FPS Dirty-Tracked Rendering**: Standard-library threads, zero `tokio`, panic-safe terminal recovery, 32 KiB PTY burst buffer, 60 FPS streaming when active, and adaptive low-CPU idle sleep. Native Linux, Windows (ConPTY + `.cmd` shims), and macOS support.
- **Native PTY Passthrough + Anti-Flicker**: Preserves your CLI's original theme, streaming output, and all `Ctrl+*` shortcuts. Features **DEC 2026** synchronized output coalescing and **SGR 1006** mouse passthrough.
- **Alt+P Fuzzy Command Palette + Live Counters**: Press `Alt+P` for instant fuzzy search across all actions and sessions with full mouse/keyboard support; live sidebar working/waiting badges (`●N ◐M`), `Alt+/` filter, pinning (`★`), right-click context menu, and clickable modals.
- **Zero Workspace Pollution**: Session state lives centrally in `~/.local/state/qcin/sessions.json` — never drops dotfiles into your project folders.

## 📦 Installation

Visit the **[Qcin Download Page](https://kfcheems.github.io/qcin/)** for automatic OS detection, or download archives (`qcin-linux-x86_64.tar.gz`, `qcin-windows-x86_64.zip`, `qcin-macos-arm64.tar.gz`, `SHA256SUMS.txt`) from **[v0.4.0 Release](https://github.com/KFCheems/qcin/releases/tag/v0.4.0)**:

```bash
tar -xzf qcin-*.tar.gz
chmod +x qcin && mkdir -p ~/.local/bin && mv qcin ~/.local/bin/qcin

# Verify config & auto-detected naming endpoint
qcin --check
```

## ⌨️ Keybindings & Mouse

All `Ctrl+*`, `Esc`, and `Tab` keys pass straight through to the active agent CLI. Qcin only uses `Alt+*` and mouse:

| Action | Description |
| --- | --- |
| `Enter` / Click `[Send]` | 0ms instant PTY launch + background async AI title refinement |
| `Shift+Enter` / `Alt+Enter` | Insert newline in multi-line draft editor |
| `Alt+P` | Open global fuzzy Command Palette (all actions & sessions, keyboard + mouse) |
| `Alt+N` / Click `+ New Session` | Open a new draft (existing sessions keep running in background PTYs) |
| `Alt+1` ~ `Alt+9` | Jump directly to sidebar sessions 1–9 |
| `Alt+Tab` / `Alt+\`` | Instant MRU bounce between the last two active sessions |
| `Alt+M` / Click `[Harness ▾]` | Cycle active harness in draft mode |
| `Alt+J` / `Alt+K` or Click | Switch / resume session |
| `Alt+/` or `/` | Live filter sessions by title, directory, or harness |
| `Alt+C` | Copy active session directory path via OSC 52 |
| **Right-click session** | Pin / Rename / Copy Path / Copy Output / Open Dir / Restart / Delete (external dirs safely unlink) |
| `Alt+B` / Drag border | Toggle sidebar / drag right border to resize width live |
| `Alt+,` / Click `[⚙ Settings]` | Open interactive settings overlay |
| `Alt+?` / `F1` | Open interactive keybinding help modal |
| `Alt+Q` | Quit Qcin |

## 📄 License

MIT © KFCheems
