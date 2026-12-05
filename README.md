# agy-title-rs

用于 **Antigravity CLI (`agy`)** 的终端标签标题渲染器。从标准输入读取 `agy` 传入的会话状态 JSON，向标准输出打印单行标题（`{icon} {label}`）。

## 特性

- 原生单二进制：静态打包 `serde_json` 与 `rusqlite`（`bundled`），不依赖外部脚本解释器或系统 SQLite 动态库；`release` 构建启用 `lto`、单 `codegen-units`、`panic = "abort"` 与 `strip`。
- 状态图标映射：根据 `agent_state` 输出对应状态 Emoji。
- 标题分级回退：按 `conversation_title` → 本地 `conversation_summaries.db` 自动生成标题 → 工作区目录名 → `agy` 依次回退。
- 安全容错：只读打开 `WAL` 模式数据库（含 50ms 忙等超时），库缺失、锁忙或无记录时平滑回退；自动将标题中的控制字符（如 `\t`、`\r`、`\n`）与连续空白折叠为单个空格；空输入或非法 JSON 安全降级为默认标题 `🤖 agy`。

## 输出规则

固定输出单行文本：`{icon} {label}\n`。

### 状态图标（`agent_state`）

| `agent_state` | 图标 |
| --- | --- |
| `idle` | `😴` |
| `working` / `thinking` | `🏃` |
| `tool_use` | `🛠️` |
| `reviewing` | `👀` |
| `initializing` | `🚀` |
| `authenticating` | `🔑` |
| `error` | `❌` |
| 其他值或缺失 | `🤖` |

### 标题文本（`label`）优先级

1. `conversation_title`：去除首尾空白，并将控制字符与连续空白折叠为单个空格；结果非空时直接采用（不查库）。
2. 本地摘要库回退：当 `conversation_title` 缺失或为空且存在非空 `conversation_id` 时，以只读模式查询 `conversation_summaries.db` 中对应 `conversation_id` 的 `title`（同样清洗空白与控制字符）。数据库路径按以下顺序查找：
   - 环境变量 `ANTIGRAVITY_APP_DATA_DIR` 所在目录
   - `transcript_path` 向上最多 6 级祖先目录
   - 用户主目录下的 `.gemini/antigravity-cli/`（`USERPROFILE` / `HOME`）
3. 目录名回退：依次读取 `workspace.current_dir` 与顶层 `cwd`，通过 `std::path::Path::file_name` 提取末级目录名（自动忽略末尾路径分隔符）；结果非空时采用。
4. 默认值：上述字段均缺失或为空时输出 `agy`。

## 构建与安装

需先安装支持 Rust `edition = "2024"` 的工具链（`cargo` / `rustc`，`rusqlite 0.43` 要求 `rustc 1.89+`）以及可用的 C 编译器（用于构建内置 `sqlite3`）。

### 1. 构建 Release 二进制

```bash
cargo build --release
```

产物路径：

- Windows：`target/release/agy-title-rs.exe`
- Linux / macOS：`target/release/agy-title-rs`

### 2. 复制到 Antigravity CLI 目录

Windows（PowerShell）：

```powershell
New-Item -ItemType Directory -Force "$HOME\.gemini\antigravity-cli" | Out-Null
Copy-Item target\release\agy-title-rs.exe "$HOME\.gemini\antigravity-cli\title.exe"
```

Linux / macOS：

```bash
mkdir -p ~/.gemini/antigravity-cli
cp target/release/agy-title-rs ~/.gemini/antigravity-cli/title
```

## 配置 Antigravity CLI

编辑 `~/.gemini/antigravity-cli/settings.json`（Windows 下为 `%USERPROFILE%\.gemini\antigravity-cli\settings.json`），添加 `title` 配置项（`~` 会由 `agy` 自动展开为用户主目录）：

```json
{
  "title": {
    "type": "command",
    "command": "~/.gemini/antigravity-cli/title.exe",
    "enabled": true
  }
}
```

Linux / macOS 请将 `command` 改为 `"~/.gemini/antigravity-cli/title"`。

在 `agy` 会话内也可使用斜杠命令控制标题刷新：

- `/title`：切换开启/关闭
- `/title on` / `/title off`：显式开启或关闭

## 测试与验证

运行单元测试：

```bash
cargo test
```

通过标准输入验证单行输出：

Windows（PowerShell）：

```powershell
'{"agent_state":"working","conversation_title":"fix terminal title"}' | .\target\release\agy-title-rs.exe
# 输出: 🏃 fix terminal title

'{"agent_state":"working","conversation_id":"<conversation-id>","workspace":{"current_dir":"D:\\code\\demo-project\\"}}' | .\target\release\agy-title-rs.exe
# 若本地摘要库已有该会话标题，输出: 🏃 <summary title>；否则回退为: 🏃 demo-project

'{"agent_state":"idle","workspace":{"current_dir":"D:\\code\\demo-project\\"}}' | .\target\release\agy-title-rs.exe
# 输出: 😴 demo-project

'' | .\target\release\agy-title-rs.exe
# 输出: 🤖 agy
```

Linux / macOS（Bash / Zsh）：

```bash
printf '{"agent_state":"tool_use","cwd":"/path/to/demo-project"}' | ./target/release/agy-title-rs
# 输出: 🛠️ demo-project
```

> 注：在 Windows PowerShell 5.1 中向原生进程管道传入非 ASCII 字符前，需确保 `$OutputEncoding` 为 UTF-8（如 `[Console]::OutputEncoding = $OutputEncoding = [System.Text.UTF8Encoding]::new($false)`）。

## 项目结构

```text
agy-title-rs/
├── Cargo.toml
├── Cargo.lock
├── README.md
└── src/
    └── main.rs
```
