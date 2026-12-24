# Qcin

**Qcin**（快速输入 / Quick Capture Input）是一个极轻量化、单二进制、无特定 Agent 绑定的双栏终端 TUI，把「建目录 → `cd` → 启动 Coding Agent CLI」的启动摩擦降为零。

打开 `qcin`，默认直接落焦新建任务输入框；输入第一句话回车，后台自动调用模型同时生成**语义会话标题**与**不冲突的英文目录名**，在 `~/QcinSpace/` 下建好目录并拉起你偏好的 CLI Harness（`pi`、`codex`、`claude`、`opencode` 等）。

## 核心特性

- **零依赖单二进制**：纯 Rust + 标准库多线程（零 `tokio` 运行时），Release 产物约 **3.1 MB**，毫秒级启动，本地与 SSH 通吃。
- **跨三端原生支持**：Linux、Windows（ConPTY + `.cmd` shim 适配）、macOS 原生运行，附 GitHub Actions 三端自动构建。
- **免选目录 + AI 自动取名**：首句触发旁路命名，一次返回左栏可读会话标题（支持中文宽字符对齐）与防冲突 `kebab-case` 目录名，超时自动降级本地命名。
- **模型自动复用 + 独立覆盖**：默认 `inherit` 模式自动复用当前 Harness 默认模型与端点（自动读取 Pi / Codex 本地配置），也可通过内置设置浮层（`Alt+,` 或点击 `[⚙ 设置]`）切到 `custom` 指定独立轻量模型。
- **完整鼠标与键盘双轨交互**：
  - 左栏支持点击切换、实时搜索（`Alt+/`）、置顶（`★`）、**右键菜单**（置顶 / 重命名 / OSC 52 复制路径 / 系统打开目录 / 重启会话 / 删除对话及全部内容）与鼠标可点击的确认弹窗。
  - 右侧草稿态支持多行编辑、粘贴、点击切换 Harness 与点击发送；会话态支持 **SGR 鼠标事件透传**（Pi/Codex 内部复制按钮与滚轮原生可用）、主屏幕 `vt100` 回滚缓冲以及 DEC 2026 Synchronized Output 防闪烁帧合并。
- **零项目污染**：会话元数据集中存在 `~/.local/state/qcin/sessions.json`，不往项目目录写入任何隐藏文件；删除会话时连带清理目录文件与 Pi 对应会话历史。

## 下载与安装

### 方式一：直接下载预编译二进制（推荐）

前往 **[GitHub Releases](https://github.com/KFCheems/qcin/releases/latest)** 下载对应平台的单二进制包（含 `SHA256SUMS.txt`）：

- **Linux x86_64**：`qcin-linux-x86_64.tar.gz`
- **Windows x86_64**：`qcin-windows-x86_64.zip`
- **macOS Apple Silicon (arm64)**：`qcin-macos-arm64.tar.gz`

Linux / macOS 解压即用：

```bash
tar -xzf qcin-*.tar.gz
chmod +x qcin
mv qcin ~/.local/bin/qcin
```

### 方式二：从源码编译

```bash
git clone https://github.com/KFCheems/qcin.git
cd qcin
cargo build --release
cp target/release/qcin ~/.local/bin/qcin
```

快速自检当前配置与自动解析的命名端点：

```bash
qcin --check
```

## 快捷键与鼠标

所有 `Ctrl+*`、`Esc`、`Tab` 无损透传给右侧 CLI，Qcin 仅使用 `Alt` 组合键与鼠标：

| 操作 | 功能 |
| --- | --- |
| `Enter` / 点击 `[发送启动]` | 草稿态自动命名建目录并拉起当前 Harness |
| `Shift+Enter` / `Alt+Enter` | 草稿态多行换行（支持 `↑/↓/←/→/Home/End` 与粘贴） |
| `Alt+N` / 点击 `+ New Session` | 新建草稿会话（旧会话在后台 PTY 继续运行） |
| `Alt+M` / 点击 `Harness ▾` | 草稿态切换 Harness（`pi` / `codex` / `claude` / `opencode`） |
| `Alt+J` / `Alt+K` 或点击左栏 | 切换/恢复会话（自动滚屏保持当前项可见） |
| `Alt+/` 或左栏 `/` | 实时搜索过滤会话（标题 / 目录名 / Harness） |
| `右键会话`（左栏） | 弹出菜单（支持悬停高亮与点击）：置顶 / 重命名 / 复制路径 / 打开目录 / 重启 / 删除 |
| `Alt+B` / 点击顶栏 `◀/▶` | 折叠/展开左侧会话栏 |
| `Alt+,` / 点击 `[⚙ 设置]` | 打开内置设置浮层（全字段鼠标可点、支持粘贴） |
| `Alt+Q` | 退出 Qcin |

## License

MIT
