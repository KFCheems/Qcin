<div align="center">

<img src="docs/icon-512.png" width="112" height="112" alt="Qcin Icon" />

# Qcin

**Open. Type. Launch your coding agent in milliseconds.**

An ultra-light (~3.1 MB), pure-Rust, zero-`tokio`, harness-agnostic dual-pane terminal TUI.<br/>
Zero directory-creation friction — type your first prompt, and Qcin auto-generates a readable title + collision-free workspace folder and launches `pi`, `codex`, `claude`, or `opencode`.

<p>
  <a href="https://kfcheems.github.io/qcin/"><strong>🌐 Landing & Download Page</strong></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/KFCheems/qcin/releases/tag/v0.2.0"><strong>📦 v0.2.0 Release</strong></a>
  &nbsp;·&nbsp;
  <a href="#-installation"><strong>⚡ Quick Install</strong></a>
  &nbsp;·&nbsp;
  <a href="#-keybindings--mouse"><strong>⌨️ Keybindings</strong></a>
  &nbsp;·&nbsp;
  <a href="README.md"><strong>简体中文</strong></a>
</p>

<p>
  <code>Rust 2021</code> &nbsp;·&nbsp;
  <code>~3.1 MB Single Binary</code> &nbsp;·&nbsp;
  <code>Zero tokio</code> &nbsp;·&nbsp;
  <code>Linux / Windows / macOS</code> &nbsp;·&nbsp;
  <code>MIT License</code>
</p>

<br/>

<img src="docs/preview.svg" width="100%" alt="Qcin Dual-Pane TUI Preview" />

</div>

## 🚀 Highlights

- **Instant Draft + Sidecar AI Naming**: Opens directly in a ready-to-type draft box. Pressing `Enter` asks a sidecar thread to generate both a human-readable session title and a collision-free `kebab-case` directory under `~/QcinSpace`, with graceful local fallback on timeout.
- **Harness-Agnostic**: Declarative `config.toml` support for `pi` / `pi-pure`, `codex`, `claude`, `opencode`, and any custom CLI agent. Switch harnesses in draft mode with one click or `Alt+M`.
- **~3.1 MB Pure Rust Single Binary**: Standard-library threads, zero `tokio`, zero runtime dependencies. Native Linux, Windows (ConPTY + `.cmd` shims), and macOS support — identical feel locally and over SSH.
- **Native PTY Passthrough + Anti-Flicker**: Preserves your CLI's original theme, streaming output, and all `Ctrl+*` shortcuts. Features **DEC 2026** synchronized output coalescing and **SGR 1006** mouse passthrough.
- **3-State Awareness + Full Mouse UX**: Live sidebar badges for running (`●`), waiting (`◐`), idle (`○`), and dormant (`·`); live search (`Alt+/`), pinning (`★`), right-click context menu (pin, rename, OSC 52 copy path, open dir, restart, delete with Pi history cleanup), and clickable modals.
- **Zero Workspace Pollution**: Session state lives centrally in `~/.local/state/qcin/sessions.json` — never drops dotfiles into your project folders.

## 📦 Installation

Visit the **[Qcin Download Page](https://kfcheems.github.io/qcin/)** for automatic OS detection, or download archives (`qcin-linux-x86_64.tar.gz`, `qcin-windows-x86_64.zip`, `qcin-macos-arm64.tar.gz`, `SHA256SUMS.txt`) from **[v0.2.0 Release](https://github.com/KFCheems/qcin/releases/tag/v0.2.0)**:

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
| `Enter` / Click `[Send]` | Name, create directory, and launch selected harness |
| `Shift+Enter` / `Alt+Enter` | Insert newline in multi-line draft editor |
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
