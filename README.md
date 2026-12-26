<div align="center">

<img src="docs/icon-512.png" width="112" height="112" alt="Qcin Icon" />

# Qcin

**打开即输入，秒启你的 Coding Agent。**

极轻量化（~3.3 MB）、纯 Rust 零 `tokio`、无特定 Agent 绑定的跨平台双栏终端 TUI。<br/>
免去建目录与选路径的摩擦——敲下第一句话 **0ms 秒启 CLI**，后台异步 AI 自动热更新语义标题。

<p>
  <a href="https://kfcheems.github.io/Qcin/"><strong>🌐 官网与发布下载页</strong></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/KFCheems/Qcin/releases/latest"><strong>📦 v0.5.14 Release</strong></a>
  &nbsp;·&nbsp;
  <a href="#-安装与快速上手"><strong>⚡ 快速安装</strong></a>
  &nbsp;·&nbsp;
  <a href="#-快捷键与鼠标交互"><strong>⌨️ 快捷键</strong></a>
  &nbsp;·&nbsp;
  <a href="#-配置说明"><strong>⚙️ 配置</strong></a>
  &nbsp;·&nbsp;
  <a href="README.en.md"><strong>English</strong></a>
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

## ✨ 为什么用 Qcin？

日常高频使用 Coding Agent CLI 时，最打断心流的往往不是写代码本身，而是每次开新任务前都要 `mkdir`、`cd`、想目录名、切终端窗口。Qcin 把这个过程压缩为一次回车：

| 痛点 | 传统 CLI 工作流 | Qcin 工作流 |
| --- | --- | --- |
| **开启新任务** | `mkdir` → 绞尽脑汁起目录名 → `cd` → 启动 CLI | 运行 `qcin`，**打开即落焦输入框**，回车秒启 |
| **多任务切换** | 满屏 tmux / 终端标签页，分不清哪个在跑、哪个在等确认 | 左栏统一呈现**中文语义标题 + 三态状态点**（`●`/`◐`/`○`/`·`） |
| **工具绑定** | 换个 Agent 就要换一套桌面壳或插件 | **Harness 无关**，声明式通吃 `pi` / `codex` / `claude` / `opencode` |
| **资源与远程** | Electron 动辄数百 MB 内存，SSH 服务器上无法使用 | **3.3 MB 纯 Rust 单二进制**，零 `tokio`，事件驱动脏区渲染空闲近 0% CPU |
| **目录清理** | 临时目录散落各处，删目录还得手动清 Agent 历史 | 集中归档于 `~/QcinSpace`，**右键一键删除目录 + 联动清理 Pi 历史** |

---

## 🚀 核心特性

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>⚡ 0ms 秒启 PTY + 异步 AI 命名 + 草稿历史</strong><br/>
      草稿态首句回车<strong>零网络等待</strong>直接建防冲突目录并秒拉 CLI，后台异步热更新语义标题；内置 50 条持久化草稿历史（<code>Alt+↑/↓</code> 与可点按钮），未发送草稿无损暂存还原。
    </td>
    <td width="50%" valign="top">
      <strong>⌘ Harness 无关 + <code>Alt+T</code> 临时子 Shell</strong><br/>
      声明式通吃 <code>pi</code> / <code>codex</code> / <code>claude</code> / <code>opencode</code>；任意会话内按 <code>Alt+T</code> 或点顶栏 <code>[ >_Shell ]</code> 即可在当前目录弹出本机 Shell，不打断运行中的 Agent。
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>🦀 3.3 MB 纯 Rust · 脏区 60FPS 调度</strong><br/>
      标准库多线程、零 <code>tokio</code>、Panic 终端安全恢复；空闲跳过冗余重绘降 CPU，流式输出自动提速至 60 FPS + 32 KiB PTY 缓冲。原生支持 Linux / Windows ConPTY / macOS。
    </td>
    <td width="50%" valign="top">
      <strong>▣ 原生 PTY 透传 + <code>Alt+F</code> 回滚搜索</strong><br/>
      完整保留原版 CLI 主题与 <code>Ctrl+*</code> 快捷键（DEC 2026 防闪烁 + 内嵌终端查询应答 + SGR 1006 鼠标透传）；支持右侧鼠标左键拖选（或 <code>Shift+拖拽</code>）高亮并直写系统剪贴板 / OSC 52、<code>Alt+F</code> 秒搜 2000 行日志，以及 5 套内置配色主题（Vivid / Tokyo Night / Catppuccin / Gruvbox / Solarized）实时预览切换。
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>● Alt+P 全局命令面板 + 实时活跃计数</strong><br/>
      <code>Alt+P</code> 中英文模糊直达全部操作与会话；侧栏标题栏实时显示活跃计数（<code>●N ◐M</code>），支持 <code>Alt+/</code> 搜索、置顶（<code>★</code>）、右键悬停菜单与可点击弹窗。
    </td>
    <td width="50%" valign="top">
      <strong>✦ 零项目目录污染</strong><br/>
      所有会话元数据集中保存在 <code>~/.local/state/qcin/sessions.json</code>，绝不往工作目录写入隐藏文件；删除对话时干净回收目录与历史记录。
    </td>
  </tr>
</table>

---

## 📦 安装与快速上手

> **推荐**：直接访问 **[Qcin 发布与下载页](https://kfcheems.github.io/Qcin/)**，页面会自动识别你的操作系统并提供对应平台的预编译安装器直链。

### 方式一：下载预编译系统安装器（推荐）

前往 **[Latest Release (v0.5.14)](https://github.com/KFCheems/Qcin/releases/latest)** 直接下载对应系统的预编译安装器（均附带便携包与 `SHA256SUMS.txt` 校验）：

| 平台 | 架构 | 原生安装器（推荐） | 免安装便携包 |
| --- | --- | --- | --- |
| **Windows** | `x86_64` | `qcin-windows-x86_64-setup.exe`（图形安装向导，自动配置 PATH） | `qcin-windows-x86_64.zip` |
| **macOS** | `Apple Silicon (arm64)` | `qcin-macos-arm64.pkg`（双击安装至 `/usr/local/bin/qcin`） | `qcin-macos-arm64.tar.gz` |
| **Linux (Ubuntu/Debian)** | `x86_64` | `qcin-linux-x86_64.deb`（`sudo apt install ./qcin-linux-x86_64.deb`） | `qcin-linux-x86_64.tar.gz` |
| **Linux (Fedora/RHEL)** | `x86_64` | `qcin-linux-x86_64.rpm`（`sudo dnf install ./qcin-linux-x86_64.rpm`） | `qcin-linux-x86_64.tar.gz` |

或使用超短命令一键自动安装 / 更新最新版本（自动校验 SHA-256 与配置 PATH）：

```bash
# Linux / macOS
curl -fsSL https://kfcheems.github.io/Qcin/i | sh

# 短命令：自动更新 / DIY 主题 / 启动图 / 壁纸
qcin up           # 更新至最新版本（别名: qcin u）
qcin theme init   # 创建并启用 DIY 主题模板
qcin banner set preset:cat
qcin wp set preset:nebula --opacity 60
```

```powershell
# Windows (PowerShell)
irm https://kfcheems.github.io/Qcin/i.ps1 | iex
```

### 方式二：从源码编译

```bash
git clone https://github.com/KFCheems/Qcin.git
cd Qcin
cargo build --release
cp target/release/qcin ~/.local/bin/qcin
```

### 快速自检与启动

```bash
# 检查当前配置、已检测到的 Harness 以及自动解析的旁路命名端点
qcin --check

# 启动 Qcin（打开即落焦草稿输入框）
qcin

# 直接从命令行带着首句启动（自动命名并拉起）
qcin "帮我排查网关 504 超时并补纯 Rust 重试"

# 挂载并打开已有项目目录（外部目录在移除时绝不删原文件）
qcin .
qcin --dir ~/workspace/my-repo -H codex

# 导入指定的 Pi / Codex / Claude 历史对话（支持 .jsonl 路径或 Session ID）
qcin --import <path|session-id>

# 一键自更新到最新 Release（支持短命令 `qcin up` / `qcin u`，Windows 自动热替换）
qcin up

# 自动安装到系统用户 PATH 目录
qcin install

# 查看 / 切换 / 创建 DIY 主题（支持 ~/.config/qcin/themes/*.toml 实时热重载）
qcin theme list
qcin theme set cyberpunk
qcin theme init neon

# 设置自定义启动图（支持 PNG/JPG/BMP/TXT ASCII 或 preset:cat / preset:crab / preset:bolt）
qcin banner set preset:crab
qcin banner set ~/Pictures/logo.png
qcin banner clear
```

---

## ⌨️ 快捷键与鼠标交互

所有 `Ctrl+*`、`Esc`、`Tab` 均**无损透传**给右侧 Coding Agent CLI，Qcin 仅使用 `Alt` 组合键与鼠标操作，零键位冲突：

| 操作 | 作用 |
| --- | --- |
| `Enter` / 点击 `[发送启动]` | 草稿态 **0ms 秒启**防冲突目录与 Harness，后台异步 AI 热更新标题 |
| `Shift+Enter` / `Alt+Enter` | 草稿态多行换行（支持 `↑/↓/←/→/Home/End` 与粘贴） |
| `Alt+↑` / `Alt+↓` / `[◀ 历史]` | 草稿态翻阅最近 50 条持久化历史提示词（保留未发送草稿） |
| `Alt+P` | 打开全局模糊命令面板（中英文模糊搜索全部操作与会话，支持鼠键操作） |
| `Alt+T` / 点击 `[ >_Shell ]` | 在当前会话目录弹出 / 关闭临时本机子 Shell（不中断运行中的 Agent） |
| `Alt+\` / `Alt+[ ]` | 开启/关闭左右双栏实时分屏对比 · 调整分屏比例（支持拖拽分隔线） |
| `Alt+;` | 打开当前会话自动排队队列（空闲 1.2s 自动派发，待确认/报错自动暂停） |
| `Alt+Y` | 分叉新 Agent（可选 Git Worktree 隔离、`[c]` 携带上下文接力、`[s]` 右侧分屏打开） |
| `Alt+I` | 导入已有对话（自动扫描本地 Pi/Codex/Claude 历史会话，或粘贴 `.jsonl` / Session ID） |
| `Alt+F` | 搜索当前会话 2000 行终端回滚输出，支持一键跳转回滚与 OSC 52 复制命中行 |
| `Alt+N` / 点击 `+ New Session` | 新建草稿会话（旧会话在后台 PTY 继续运行，随时可切回） |
| `Alt+1` ~ `Alt+9` | 数字键一键直达左侧第 1~9 个会话 |
| `Alt+Tab` / `Alt+\`` | 在最近两个活跃会话间极速闪切（MRU） |
| `Alt+M` / 点击 `[Harness ▾]` | 草稿态切换 Harness（`pi` / `codex` / `claude` / `opencode`） |
| `Alt+J` / `Alt+K` 或点击左栏 | 切换 / 恢复会话（自动滚屏保持当前项可见） |
| `Alt+/` 或左栏 `/` | 实时搜索过滤会话（匹配标题、目录名与 Harness） |
| `Alt+C` | OSC 52 一键复制当前会话目录路径（本地与 SSH 通吃） |
| **右键会话**（左栏） | 置顶 / 重命名 / 复制路径 / **复制终端输出** / 打开目录 / 重启 / 删除（外部项目仅移除不删文件） |
| `Alt+B` / 拖拽侧栏边框 | 折叠侧栏 / 鼠标拖拽侧栏右边框实时调宽（20~52 列） |
| `Alt+,` / 点击 `[⚙ 设置]` | 打开内置设置浮层（全字段鼠标可点、支持粘贴） |
| `Alt+?` / `F1` / `[? 帮助]` | 打开交互式快捷键速查浮层 |
| `Alt+Q` | 退出 Qcin |

---

## ⚙️ 配置说明

配置文件位于 `~/.config/qcin/config.toml`（首次运行自动生成，也可在软件内按 `Alt+,` 或点击 `[⚙ 设置]` 直接可视化编辑）。

- **命名模式 (`[naming]`)**：默认 `mode = "inherit"`，自动复用当前 Harness 的本地模型与端点；如需指定独立超快小模型，切换为 `mode = "custom"` 并填写 `custom_base_url` / `custom_model` / `custom_api_key_env` 即可。

<details>
<summary><strong>点击展开完整 <code>config.toml</code> 示例</strong></summary>

```toml
workspace_dir = "~/QcinSpace"
default_harness = "pi"

[naming]
mode = "inherit"          # "inherit"（复用当前 Harness 模型）或 "custom"
timeout_ms = 8000
custom_base_url = ""
custom_model = ""
custom_api_key = ""
custom_api_key_env = ""

[harnesses.pi]
cmd = "pi"                # 也可设为 "pi-pure" 以跳过多余插件/技能
extra_args = []
resume_args = ["-c"]
prompt_mode = "arg"
config_source = "pi"

[harnesses.codex]
cmd = "codex"
extra_args = []
resume_args = ["resume", "--last"]
prompt_mode = "arg"
config_source = "codex"

[harnesses.claude]
cmd = "claude"
extra_args = []
resume_args = ["-c"]
prompt_mode = "arg"
config_source = "claude"

[harnesses.opencode]
cmd = "opencode"
extra_args = []
resume_args = []
prompt_mode = "paste"
config_source = "pi"
```

</details>

---

## 🏗️ 架构一览

纯标准库线程 + 极简 6 模块结构，无异步运行时开销，编译产物经 `LTO + strip` 极致裁剪：

```mermaid
flowchart LR
  Input["input.rs · 键盘 / SGR 鼠标"] --> Main["main.rs · 事件循环 & 状态机"]
  Config["config.rs · TOML & 端点解析"] --> Naming["naming.rs · 旁路 AI 命名 (ureq)"]
  Main --> Naming
  Naming -->|"slug + title"| Session["session.rs · portable-pty + vt100"]
  Main --> Session
  Session -->|"三态感知 + 终端缓冲"| UI["ui.rs · ratatui + DEC 2026 防闪烁"]
```

| 模块 | 职责 |
| --- | --- |
| `src/main.rs` | 主事件循环、窗口布局、右键菜单 / 设置浮层 / 删除确认弹窗状态机 |
| `src/ui.rs` | `ratatui` 双栏渲染、中文宽字符截断对齐、DEC 2026 同步帧输出 |
| `src/session.rs` | 跨平台 PTY（Linux/macOS PTY + Windows ConPTY）、`vt100` 缓冲、三态检测与持久化 |
| `src/naming.rs` | 非阻塞旁路 AI 命名（`ureq` 同步 HTTP），同时产出语义标题与防冲突目录名 |
| `src/input.rs` | 多行草稿编辑器（CJK 宽字符光标移动、粘贴）与键鼠事件分发 |
| `src/config.rs` | `config.toml` 读写、Harness 声明式定义与 Pi/Codex 本地配置自动继承 |

---

## 📄 License

MIT © KFCheems
