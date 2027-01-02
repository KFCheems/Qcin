<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="resources/wordmark-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="resources/wordmark-light.png">
    <img src="resources/wordmark-light.png" alt="Qcin" width="300">
  </picture>
</p>

<h3 align="center">打开即用 · GPU 原生 Coding Agent 工作区</h3>
<p align="center">
  <sub>Native GPU-accelerated workspace for Pi · Claude · Codex · OpenCode<br>Built with Go + <a href="https://mygo.run/zh">MyGo Native UI</a> + Ghostty <code>libghostty-vt</code></sub>
</p>

<p align="center">
  <a href="https://github.com/KFCheems/Qcin/actions/workflows/ci.yml"><img src="https://github.com/KFCheems/Qcin/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://kfcheems.github.io/Qcin/"><img src="https://img.shields.io/badge/Website-kfcheems.github.io%2FQcin-6d5dfc" alt="Website"></a>
  <img src="https://img.shields.io/badge/Go-1.27.3+-00ADD8?logo=go&logoColor=white" alt="Go">
  <img src="https://img.shields.io/badge/MyGo-1.0.0--beta.18-ff6b35" alt="MyGo">
  <img src="https://img.shields.io/badge/Platform-Linux%20%7C%20macOS%20%7C%20Windows-2ea44f" alt="Platforms">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green.svg" alt="License"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshot.png">
    <img src="docs/screenshot.png" alt="Qcin GUI screenshot" width="100%">
  </picture>
</p>

---

## ✨ 亮点

- **GPU 原生界面 + Liquid Glass**：基于 [MyGo](https://mygo.run/zh) 原生 UI 与跨平台玻璃材质，Linux 使用 Vulkan、macOS 使用 Metal、Windows 使用 Direct3D，**零 Electron、零 WebView、零 CGO**。
- **Ghostty 终端核心**：内嵌 `libghostty-vt`，支持 Kitty 键盘协议、Kitty 图形协议、OSC 7 工作目录追踪、OSC 8 可点击链接、OSC 133 实时 Shell 状态、原生历史搜索与完整配色主题。
- **一个工作区，四个 Coding Agent**：内置 Pi、Claude、Codex、OpenCode 官方 Logo 与 Harness 配置，可直接在 `config.toml` 扩展任意 CLI。
- **项目组与智能项目图标**：自动识别 Git 仓库并把同一项目的会话归组；参考 OpenCode 的图标发现顺序，支持 `resources/icon.png`、`favicon.*`、`apple-touch-icon.png`、`.icns`、`.ico`、`AppIcon.appiconset`、Icon Composer 及项目同名 Logo，缺失时生成主题色字母磁贴。
- **双 Agent 并排分屏**：`Alt+\` 开启左右分屏，`Alt+.` 一键把对侧最新终端输出交接给当前 Agent，支持多窗口焦点切换。
- **常驻后台临时终端**：`Alt+T` 唤出可折叠的底部 Shell 抽屉，隐藏后进程保持后台运行，随时唤回或注入 Agent。
- **提示词模板一键插入**：启动器模板会追加到草稿；活动会话右下角或 `Alt+J` 可打开模板浮层，点击即粘贴到当前 CLI 对话（不自动回车）。
- **浅色 / 深色主题**：12 套 Ghostty 配色成对切换（Catppuccin Latte/Mocha、Claude Light/Dark、Rose Pine Dawn/Rose Pine、TokyoNight Day/TokyoNight、Apple System Colors Light/Dark、Nord Light/Nord），窗口、任务栏、Dock、品牌艺术字与 OpenCode 图标同步适配。
- **壁纸、字体与紧凑度可调**：启动卡片按内容自适应；设置面板支持终端字号与「界面紧凑度」滑块（1%–100%），实时联动侧栏、项目组、会话行、启动卡片与工作区工具栏，并持久化保存。
- **100% 无损 CLI 按键透传**：`Ctrl+*`、`Esc`、`Tab` 全部直接送给 Pi / Claude / Codex / OpenCode；Qcin 自身使用 `Alt+*`（macOS 同时支持 `⌘`）与原生鼠标/菜单交互。
- **安全挂载外部目录**：外部项目只记录引用，删除会话时仅移除 `~/QcinSpace` 内的元数据指针，**绝不删除项目文件**。

## 🚀 快速开始

### 环境要求

- Go **1.27.3+**
- 建议安装 `git`（用于项目分组、分支显示与项目图标识别）
- 至少一个可用的 Coding Agent CLI：`pi-pure`（或 `pi`）、`claude`、`codex`、`opencode`
- 图形环境：Linux（X11 / Wayland + Vulkan）、macOS（Metal）或 Windows（Direct3D）

### 从源码运行

```bash
git clone https://github.com/KFCheems/Qcin.git
cd Qcin

go tool mygo vet .
CGO_ENABLED=0 go test ./...
go tool mygo dev        # 开发模式，热重载
go tool mygo build      # 打包当前平台原生应用
```

### 跨平台打包

```bash
go tool mygo build -platform linux/amd64,linux/arm64
go tool mygo build -platform darwin/universal
go tool mygo build -platform windows/amd64
```

推送 `v*` 标签会触发 GitHub Actions 自动构建 Linux amd64/arm64、macOS 通用包和 Windows amd64 安装包，并上传到 GitHub Release。

## 🖥 多系统适配

| 平台 | 渲染后端 | 配置目录 | 图标 | 产物 |
| --- | --- | --- | --- | --- |
| **Linux** | Vulkan | `$XDG_CONFIG_HOME/qcin` 或 `~/.config/qcin` | 128px 任务栏/窗口图标 | `tar.gz`、`.deb`、`.rpm`、`PKGBUILD` |
| **macOS** | Metal | `~/Library/Application Support/qcin` | 512px Dock 图标，随主题切换 | `.app`、`.dmg`（通用架构） |
| **Windows** | Direct3D | `%AppData%\qcin` | 任务栏/窗口图标，随主题切换 | `.exe`、NSIS 安装包 |

- 路径展开兼容 `~/` 与 `~\`，Windows 路径比较不区分大小写。
- macOS 同时支持 `⌘` 与 `Alt` 快捷键；Linux / Windows 保持 `Alt+*`。
- 所有平台共享同一套 `qcin/config.toml` 与 `~/QcinSpace` 会话元数据格式。

## ⌨️ 快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Alt+K` / `Alt+P` | 打开命令面板（会话、操作、主题直达） |
| `Alt+N` | 新建 Agent 会话（启动草稿） |
| `Alt+1~9` | 快速直达侧栏第 1~9 个会话 |
| `Alt+↑` / `Alt+↓` | 切换上一个 / 下一个会话 |
| `Alt+B` | 折叠 / 展开左侧边栏 |
| `Alt+\` | 开启 / 关闭双 Agent 并排分屏 |
| `Alt+[` / `Alt+]` | 切换分屏左右窗格焦点 |
| `Alt+.` | 将分屏对侧最新终端输出交接给当前 Agent |
| `Alt+T` | 唤出 / 后台保活临时终端 |
| `Alt+J` | 打开 / 关闭提示词模板快速插入 |
| `Alt+F` | 搜索当前终端历史 |
| `Alt+R` | 重启当前聚焦的 Agent 会话 |
| `Alt+=` / `Alt+-` / `Alt+0` | 放大 / 缩小 / 重置终端字号 |
| `Alt+/` | 打开快捷键面板 |
| `Alt+,` | 打开设置面板 |

> macOS 会同时注册 `⌘` 对应组合键；`Ctrl+*`、`Esc`、`Tab` 永远透传给终端内的 CLI。

## ⚙️ 配置

Qcin 与原 Qcin TUI 共用 `config.toml`：

| 平台 | 配置文件 |
| --- | --- |
| Linux | `~/.config/qcin/config.toml`（遵循 `XDG_CONFIG_HOME`） |
| macOS | `~/Library/Application Support/qcin/config.toml` |
| Windows | `%AppData%\qcin\config.toml` |

```toml
workspace_dir = "~/QcinSpace"
default_harness = "pi"
theme = "Catppuccin Latte"

[harnesses.pi]
cmd = "pi-pure"
resume_args = ["-c"]
prompt_mode = "arg"

[harnesses.claude]
cmd = "claude"
resume_args = ["-c"]
prompt_mode = "arg"

[harnesses.codex]
cmd = "codex"
resume_args = ["resume", "--last"]
prompt_mode = "arg"

[harnesses.opencode]
cmd = "opencode"
prompt_mode = "paste"
```

GUI 偏好保存在同目录下的 `gui.json`：

```json
{
  "theme": "Catppuccin Latte",
  "font_size": 13.5,
  "sidebar_width": 280,
  "density": 50
}
```

- `workspace_dir`：`~/QcinSpace`，每个会话包含一个兼容原 Qcin TUI 的 `.qcin-session.json`。
- `density`：1–100，50 为标准密度，数值越小界面越紧凑。

## 🗂 项目结构

| 文件 | 职责 |
| --- | --- |
| `main.go` | 应用入口、窗口创建、会话生命周期、菜单与快捷键 |
| `sidebar.go` | 侧栏品牌、筛选、项目组、会话行与紧凑度联动 |
| `launcher.go` | 启动卡片、Agent 选择器、目录挂载与自适应输入框 |
| `workspace.go` | 顶栏、终端舞台、分屏、临时终端抽屉与状态栏 |
| `palette.go` | 命令面板、主题选择、设置面板与快捷键面板 |
| `theme.go` | 12 套浅/深 Ghostty 配色与 UI token |
| `layout.go` | 界面紧凑度缩放与持久化映射 |
| `project_icon.go` | 项目图标发现、格式解码、缓存与字母磁贴回退 |
| `platform.go` | 跨平台配置目录、路径比较与快捷键适配 |
| `icons.go` | 内嵌艺术字、应用图标与 Agent 品牌 Logo |
| `session.go` | 会话状态、Git 信息、终端启动与项目分组 |
| `config.go` | `config.toml` / `gui.json` 解析与安全磁盘操作 |
| `resources/` | 深浅色应用图标、任务栏图标与 Qcin 艺术字 |
| `assets/logos/` | Pi / Claude / Codex / OpenCode 官方 SVG Logo |
| `docs/` | README 预览截图 |

## 🧬 从旧版 Qcin TUI 演进

早期的 Qcin 是一个约 3.3 MB 的纯 Rust 两栏终端 TUI。新的 Qcin 将它升级为跨平台原生 GPU 图形工作区，同时保留：

- 同一份 `qcin/config.toml`
- 同一套 `~/QcinSpace` 会话目录与 `.qcin-session.json` 元数据
- 同一组 Pi / Claude / Codex / OpenCode Harness 配置

旧版 TUI 源码完整保存在：

- 分支： [`legacy/tui`](https://github.com/KFCheems/Qcin/tree/legacy/tui)
- 标签： [`legacy-tui-v0.5.28`](https://github.com/KFCheems/Qcin/tree/legacy-tui-v0.5.28)

## 🛠 开发与验证

```bash
go tool mygo vet .
CGO_ENABLED=0 go test ./...
go tool mygo build
```

- `.github/workflows/ci.yml`：Ubuntu / macOS / Windows 三平台执行 Vet、测试与编译。
- `.github/workflows/release.yml`：`v*` 标签自动构建并发布多平台安装包。

---

<p align="center">
  <sub>Powered by <a href="https://github.com/egoist/mygo">MyGo</a> · Terminal core by <a href="https://ghostty.org/">Ghostty</a> · Made by KFCheems</sub>
</p>
