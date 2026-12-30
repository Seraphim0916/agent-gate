<div align="center">

# agent-gate

<img src="docs/hero.zh-CN.png" alt="agent-gate 从标准输入读取一个 hook 事件，并以 Claude Code、Codex、Gemini、Antigravity、Cursor 或 Grok 各自的 JSON 格式回复" width="820"/>

[![license](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![version](https://img.shields.io/badge/version-0.1.0-informational)](Cargo.toml)
[![rust](https://img.shields.io/badge/rust-edition%202024-orange)](Cargo.toml)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](src/main.rs)

[English](README.md) · [繁體中文](README.zh-TW.md) · **简体中文** · [日本語](README.ja.md) · [한국어](README.ko.md)

</div>

## agent-gate 是什么？

agent-gate 是面向编程智能体 hook 的小型同步策略检查。单个 Rust 可执行文件从标准输入读取一个 JSON 对象，按本地规则判定，再以调用方客户端期望的 JSON 格式写出回复。不需要守护进程，也不需要访问网络。

它还能自己完成安装：`install` 以带日志的事务方式，把 hook 命令合并进客户端的配置文件；`status` 查看这次事务；`rollback` 则把配置文件恢复为原来的字节内容。

## 快速上手

```sh
cargo build --release --locked
gate=./target/release/agent-gate

# 1. 判定一个事件。内置规则会拒绝 sudo。
printf '%s\n' '{"tool_name":"Bash","tool_input":{"command":"sudo make"}}' |
  "$gate" --client claude hook PreToolUse

# 2. 为某个客户端注册 hook，然后查看并撤销这次注册。
"$gate" --client codex --config ./agent-gate.toml install
"$gate" --client codex status
"$gate" --client codex rollback
```

第 1 步会以 Claude Code 自己的格式打印拒绝结果：

```json
{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"Restricted command or path"}}
```

`install`、`status` 和 `rollback` 各打印一行，例如 `{"status":"installed","target":"/path/to/.codex/hooks.json"}`。

- **可执行文件和策略文件请放在固定位置。**安装时会把两者的绝对路径写进 hook 命令。
- **先在一次性的目标上试。**加上 `--home "$sandbox"` 或 `--target "$sandbox/hooks.json"`，就能查看注册结果而不碰真正的配置。
- **安装后请检查客户端自身的信任与启用设置。**Codex 可能要求你批准 hook 的哈希值。文件改了，不代表客户端真的会执行它。

## 命令与参数

| 命令 | 作用 |
|---|---|
| `hook [EVENT]` | 判定标准输入送来的一个 JSON 事件，并打印该客户端的回复。 |
| `install` | 把 hook 命令合并进已有的客户端配置。 |
| `status` | 查看事务状态，不修改任何文件。 |
| `rollback` | 恢复为之前的配置内容；配置若已被外部改动则拒绝执行。 |

| 全局参数 | 含义 |
|---|---|
| `--client <CLIENT>` | `claude`（默认）、`codex`、`gemini`、`antigravity`、`cursor` 或 `grok`。 |
| `--config <FILE>` | 使用指定的策略文件。显式指定的文件若不存在，视为错误。 |
| `--home <DIR>` | 客户端配置的基础目录。只影响客户端配置文件的位置。 |
| `--target <FILE>` | 直接指定客户端配置文件路径。 |

`EVENT` 是 `PreToolUse`、`SessionStart`、`UserPromptSubmit`、`PostToolUse`、`Stop` 之一。输入本身已声明事件时（`hook_event_name`、`hookEventName` 或 `event`）可以省略；两边都有时必须一致。

`hook` 始终以 JSON 回复并以退出码 0 结束：事件或策略无效时，会变成一条理由为 `Invalid event or policy` 的拒绝。`install`、`status`、`rollback` 失败时以退出码 2 结束，并在标准错误输出打印 `agent-gate: <错误>`。`status` 报告的状态有 `absent`、`installing`、`installed`、`restoring`、`drift`。

## 客户端与事件

| `--client` | 所选 home 下的路径 | 工具执行前 |
|---|---|---|
| claude | .claude/settings.json | PreToolUse |
| codex | .codex/hooks.json | PreToolUse |
| gemini | .gemini/settings.json | BeforeTool |
| antigravity | .gemini/config/hooks.json | PreToolUse |
| cursor | .cursor/hooks.json | preToolUse |
| grok | .grok/hooks/agent-gate.json | PreToolUse |

每个适配器都会把规范事件 `SessionStart`、`UserPromptSubmit`、`PreToolUse`、`PostToolUse`、`Stop` 映射为该客户端的名称。Gemini 使用 BeforeAgent、AfterTool 和 AfterAgent；Antigravity 使用 PreInvocation 和 PostInvocation；Cursor 使用 sessionStart、beforeSubmitPrompt、postToolUse 和 stop。各事件是否可用、能否阻断，会随客户端版本而变化。事后事件的判定无法撤销已经发生的操作。

拒绝结果按客户端编码：

| 客户端 | 拒绝时的回复 |
|---|---|
| claude，工具执行前 | `hookSpecificOutput`，内含 `permissionDecision: "deny"` 和 `permissionDecisionReason` |
| claude（其他事件）、codex | `{"decision":"block","reason":…}` |
| gemini、antigravity、grok | `{"decision":"deny","reason":…}` |
| cursor，工具执行前 | `{"permission":"deny","user_message":…,"agent_message":…}` |
| cursor，其他事件 | `{"continue":false,"user_message":…}` |

没有任何规则拒绝时，回复是 `{}`。例外：antigravity 和 grok 在工具执行前回复 `{"decision":"allow"}`；cursor 在工具执行前回复 `{"permission":"allow"}`，在提交提示词时回复 `{"continue":true}`。

## 配置

可以传入 `--config FILE`、设置 `AGENT_GATE_CONFIG`，或使用 `$XDG_CONFIG_HOME/agent-gate/agent-gate.toml`（基础目录默认为 `~/.config`）。没有策略文件时应用内置规则。显式指定的策略文件若无法读取或内容无效，结果就是拒绝。本仓库附带的示例策略显式开启了 macOS 防护：

```toml
# Example for macOS. Omitted options keep their built-in defaults.
require_background = true
deny_tools = ["UntrustedTool"]
deny_prompts = ["[private]"]
deny_paths = [".env", ".ssh", ".aws", "secrets"]
```

| 选项 | 默认值 | 效果 |
|---|---|---|
| `allow_tools` | 未设置 | 可选的允许列表。`deny_tools` 优先。工具名称不区分大小写。 |
| `deny_tools` | 空 | 一律拒绝的工具。 |
| `deny_paths` | `.ssh`、`.aws`、`.env` | 匹配路径中的任一段或路径前缀。 |
| `deny_commands` | `sudo`、`mkfs`、`shutdown`、`reboot` | 按名称拒绝的命令。递归删除一律拦截。 |
| `require_background` | macOS 上默认开启 | 构建命令必须以 `taskpolicy -b` 或 `taskpolicy -b nice -n 19` 开头。 |
| `build_tools` | `cargo`、`rustc`、`make`、`cmake`、`xcodebuild`、`ninja` | 视为构建的命令。 |
| `deny_prompts` | 空 | 提交的提示词中不得出现的字面子串。 |
| `deny_events` | 空 | 直接拒绝的规范事件。 |

列表会替换默认值，不会与默认值合并。未知的键会被拒绝。

## 设计与限制

适配器负责规范化输入并编码回复；判定器检查工具、提示词、命令和文件字段。Shell 解析采取保守做法，可能拒绝带引号的分隔符。它无法解析 shell 展开、间接执行或符号链接的实际目标；不受信任的程序请使用操作系统级的隔离。格式错误或过大（超过 1 MiB）的事件一律拒绝。防护只检查命令文本，绝不会自己启动构建。

安装程序会先锁定同目录下的锁文件，把原来的字节内容和准备写入的 JSON 存进私有日志，再在同一个文件系统上同步并重命名临时文件。配置按事件逐一合并。锁文件会保留下来重复使用。日志包含原始配置，请保持私有。操作若被中断，先看 `status`，再重做被中断的那个操作。`rollback` 会恢复原始字节内容；配置文件若是安装程序创建的，则将其删除。检测到配置被外部改动（drift）时，两种操作都会停止，请先处理外部修改再重试。在 Unix 上，请使用只有单个链接的普通文件和真正的目录。

## 实测数据

生产代码共 621 行 Rust。在本地 macOS 的 debug 构建下，启动 100 个全新进程、各自读取一份 TOML 策略并判定一个被拒绝的构建事件，含启动时间的中位数为 2.46 ms、p95 为 2.80 ms。请在你自己的机器上实测。运行 `cargo test --locked` 会执行六个测试，覆盖六种客户端格式、UTF-8 边界、恢复与外部改动。

## 许可证

[MIT](LICENSE)
