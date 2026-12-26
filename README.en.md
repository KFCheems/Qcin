<div align="center">

<img src="docs/icon-512.png" width="112" height="112" alt="Qcin Icon" />

# Qcin

**Open. Type. Launch your coding agent in milliseconds.**

An ultra-light (~3.3 MB), pure-Rust, zero-`tokio`, harness-agnostic dual-pane terminal TUI.<br/>
Zero directory-creation friction — type your first prompt for **0ms instant PTY launch** with background async AI title refinement for `pi`, `codex`, `claude`, or `opencode`.

<p>
  <a href="https://kfcheems.github.io/Qcin/"><strong>🌐 Landing & Download Page</strong></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/KFCheems/Qcin/releases/latest"><strong>📦 v0.5.12 Release</strong></a>
  &nbsp;·&nbsp;
  <a href="#-installation"><strong>⚡ Quick Install</strong></a>
  &nbsp;·&nbsp;
  <a href="#-keybindings--mouse"><strong>⌨️ Keybindings</strong></a>
  &nbsp;·&nbsp;
  <a href="README.md"><strong>简体中文</strong></a>
</p>

<p>
  <code>Rust 2021</code> &nbsp;·&nbsp;
  <code>~3.3 MB Single Binary</code> &nbsp;·&nbsp;
  <code>Zero tokio</code> &nbsp;·&nbsp;
  <code>Linux / Windows / macOS</code> &nbsp;·&nbsp;
  <code>MIT License</code>
</p>

<br/>

<img src="docs/preview.svg" width="100%" alt="Qcin Dual-Pane TUI Preview" />

</div>

## 🚀 Highlights

- **0ms Instant PTY Launch + Async AI Title + Prompt History**: Opens directly in a ready-to-type draft box with 50-entry persistent prompt history (`Alt+↑/↓` & mouse buttons). Pressing `Enter` spawns your CLI in <1ms while a background thread refines the session title asynchronously.
- **Harness-Agnostic + `Alt+T` Popup Scratch Shell**: Declaratively configure `pi` / `pi-pure`, `codex`, `claude`, `opencode`, or any custom CLI. Press `Alt+T` (or click `[ >_Shell ]`) to pop open an interactive local shell in the active session directory without interrupting your running agent.
- **~3.3 MB Pure Rust · 60 FPS Dirty-Tracked Rendering**: Standard-library threads, zero `tokio`, panic-safe terminal recovery, 32 KiB PTY burst buffer, 60 FPS streaming when active, and adaptive low-CPU idle sleep. Native Linux, Windows (ConPTY + `.cmd` shims), and macOS support.
- **Native PTY Passthrough, Drag-to-Copy & 5 Color Themes**: Preserves your CLI's original theme, streaming output, and all `Ctrl+*` shortcuts (DEC 2026 sync, embedded DSR/DA/OSC query responder, SGR 1006 mouse). Drag-select right-pane text (or `Shift+Drag`) to copy directly to your OS clipboard & OSC 52, press `Alt+F` to search 2,000 lines of scrollback, and live-switch 5 built-in themes (Vivid, Tokyo Night, Catppuccin Mocha, Gruvbox, Solarized Light) in `Alt+,` or `Alt+P`.
- **Alt+P Fuzzy Command Palette + Live Counters**: Press `Alt+P` for instant fuzzy search across all actions and sessions with full mouse/keyboard support; live sidebar working/waiting badges (`●N ◐M`), `Alt+/` filter, pinning (`★`), right-click context menu, and clickable modals.
- **Zero Workspace Pollution**: Session state lives centrally in `~/.local/state/qcin/sessions.json` — never drops dotfiles into your project folders.

## 📦 Installation

Visit the **[Qcin Download Page](https://kfcheems.github.io/Qcin/)** for automatic OS detection, or grab the prebuilt native installer for your OS from **[Latest Release (v0.5.12)](https://github.com/KFCheems/Qcin/releases/latest)**:

- **Windows (`x86_64`)**: `qcin-windows-x86_64-setup.exe` (GUI installer with automatic PATH setup) or portable `qcin-windows-x86_64.zip`
- **macOS (`arm64`)**: `qcin-macos-arm64.pkg` (native installer to `/usr/local/bin/qcin`) or portable `qcin-macos-arm64.tar.gz`
- **Linux (`x86_64`)**: `qcin-linux-x86_64.deb` (Ubuntu/Debian), `qcin-linux-x86_64.rpm` (Fedora/RHEL), or portable `qcin-linux-x86_64.tar.gz`

Or install / auto-update via ultra-short one-liner (SHA-256 verified + PATH setup):

```bash
# Linux / macOS
curl -fsSL https://kfcheems.github.io/Qcin/i | sh

# Built-in short CLI commands
qcin up           # update to latest release (alias: qcin u)
qcin install      # install current binary to PATH
qcin theme list   # list built-in + DIY themes (or: set <id> / init [name])
qcin banner set preset:cat  # DIY start-screen banner (path | preset:* | clear)
qcin wp set preset:nebula --opacity 60  # DIY terminal-blended wallpaper
qcin --check      # verify config, theme, banner, wallpaper & naming endpoint
```

```powershell
# Windows (PowerShell)
irm https://kfcheems.github.io/Qcin/i.ps1 | iex
```

## ⌨️ Keybindings & Mouse

All `Ctrl+*`, `Esc`, and `Tab` keys pass straight through to the active agent CLI. Qcin only uses `Alt+*` and mouse:

| Action | Description |
| --- | --- |
| `Enter` / Click `[Send]` | 0ms instant PTY launch + background async AI title refinement |
| `Shift+Enter` / `Alt+Enter` | Insert newline in multi-line draft editor |
| `Alt+↑` / `Alt+↓` / `[◀ History]` | Browse 50-entry persistent draft prompt history (preserves unsaved text) |
| `Alt+P` | Open global fuzzy Command Palette (all actions & sessions, keyboard + mouse) |
| `Alt+T` / Click `[ >_Shell ]` | Toggle popup scratch shell in the active session directory |
| `Alt+\` / `Alt+[ ]` | Toggle side-by-side dual-agent split view · adjust split ratio (or drag divider) |
| `Alt+;` | Open per-session auto-dispatch prompt queue (fires after 1.2s idle; auto-pauses on block) |
| `Alt+Y` | Fork agent (Git Worktree isolation, `[c]` carry context handoff, `[s]` open in split) |
| `Alt+I` | Import an existing Pi/Codex/Claude conversation (auto-discovered list or paste `.jsonl`/UUID) |
| `Alt+F` | Search 2,000-line session scrollback output with jump & OSC 52 copy |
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
