# Qcin

**Qcin**（快速输入 / Quick Capture Input）是一个极轻量化、单二进制、无特定 Agent 绑定的双栏终端 TUI，用于把「建目录 → `cd` → 启动 Coding Agent CLI」的启动摩擦降为零。

打开 `qcin`，默认直接进入新建任务输入框；输入第一句话回车，后台自动调用模型生成**语义会话标题**与**不冲突的英文目录名**，在 `~/QcinSpace/` 下建好目录并拉起你偏好的 CLI Harness（`pi`、`codex`、`claude`、`opencode` 等）。

## 核心特性

- **零依赖单二进制**：纯 Rust + 标准库多线程（零 `tokio` 运行时），Release 编译产物约 **3.1 MB**，毫秒级启动，本地与 SSH 通吃。
- **跨三端原生支持**：Linux、Windows（ConPTY + `.cmd` shim 适配）、macOS 原生运行。
- **免选目录 + 自动命名**：首句触发旁路命名，一次生成可读会话标题（显示在左栏）与防冲突 `kebab-case` 目录名（自动落盘到 `~/QcinSpace/<slug>`），超时自动降级本地命名。
- **模型自动复用 + 独立覆盖**：默认 `inherit` 模式自动复用当前 Harness 的模型与端点（支持自动读取 Pi / Codex 配置），也可在内置设置浮层（`Alt+,`）切到 `custom` 指定独立轻量模型。
- **Harness 无关（Declarative）**：在 `~/.config/qcin/config.toml` 中声明任意 CLI 工具的启动命令、续聊参数与首句注入方式，内置 `pi`、`codex`、`claude`、`opencode`。
- **真实 PTY 透传 + 防闪烁 + 三态感知**：右侧直通原版 TUI（含 DEC 2026 Synchronized Output 防闪烁帧合并），左侧实时展示会话状态（`●` 运行中 / `◐` 等待确认 / `○` 空闲 / `·` 休眠），会话元数据集中存放在 `~/.local/state/qcin/sessions.json`，不污染项目目录。

## 安装与构建

需要 Rust 工具链（`rustc` / `cargo`）：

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

## 快捷键

所有 `Ctrl+*`、`Esc`、`Tab` 无损透传给右侧 CLI，Qcin 仅使用 `Alt` 组合键与鼠标交互：

| 快捷键 | 功能 |
| --- | --- |
| `Enter`（草稿态） | 自动命名建目录并拉起当前 Harness |
| `Shift+Enter` / `Alt+Enter`（草稿态） | 多行输入换行 |
| `Alt+N` | 新建草稿会话（旧会话在后台 PTY 继续运行） |
| `Alt+M` | 草稿态切换 Harness（`pi` / `codex` / `claude` / `opencode`） |
| `Alt+J` / `Alt+K` 或 `Alt+↑/↓` | 切换/恢复上下会话（亦支持鼠标直接点击） |
| `Alt+B` | 折叠/展开左侧会话栏 |
| `Alt+H` / `Alt+L` | 在左栏与右栏间切换焦点 |
| `右键会话`（左栏） | 弹出菜单：重命名标题 / 打开目录 / 删除对话及全部内容 |
| `r` / `d`（左栏聚焦时） | 修改会话标题 / 删除会话及对应目录（带二次确认） |
| `Alt+,` | 打开内置设置浮层 |
| `Alt+Q` | 退出 Qcin |

## 配置文件

首次运行自动生成 `~/.config/qcin/config.toml`（Windows 为 `%APPDATA%\qcin\config.toml`）：

```toml
workspace_dir = "~/QcinSpace"
default_harness = "pi"

[naming]
mode = "inherit"       # "inherit" 复用当前 Harness 默认模型，或改为 "custom"
timeout_ms = 8000
custom_base_url = ""
custom_model = ""
custom_api_key = ""
custom_api_key_env = ""

[harnesses.pi]
cmd = "pi"             # 若存在 ~/.local/bin/pi-pure 会自动优先使用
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
```

## License

MIT
