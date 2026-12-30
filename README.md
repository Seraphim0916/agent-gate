<div align="center">

# agent-gate

<img src="docs/hero.png" alt="agent-gate reads one hook event on stdin and answers in the JSON dialect of Claude Code, Codex, Gemini, Antigravity, Cursor or Grok" width="820"/>

[![license](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![version](https://img.shields.io/badge/version-0.1.0-informational)](Cargo.toml)
[![rust](https://img.shields.io/badge/rust-edition%202024-orange)](Cargo.toml)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](src/main.rs)

**English** · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

</div>

## What is agent-gate?

agent-gate is a small, synchronous policy check for coding-agent hooks. A single Rust executable reads one JSON object on stdin, evaluates local rules, and writes the reply in the JSON shape the calling client expects. No daemon or network access is required.

It also installs itself: `install` merges the hook commands into a client's settings file as a journaled transaction, `status` inspects that transaction, and `rollback` restores the exact previous bytes.

## Quick start

```sh
cargo build --release --locked
gate=./target/release/agent-gate

# 1. Evaluate one event. The built-in rules deny sudo.
printf '%s\n' '{"tool_name":"Bash","tool_input":{"command":"sudo make"}}' |
  "$gate" --client claude hook PreToolUse

# 2. Register the hooks for a client, then inspect and undo the registration.
"$gate" --client codex --config ./agent-gate.toml install
"$gate" --client codex status
"$gate" --client codex rollback
```

Step 1 prints the denial in Claude Code's own format:

```json
{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"Restricted command or path"}}
```

`install`, `status` and `rollback` print one line such as `{"status":"installed","target":"/path/to/.codex/hooks.json"}`.

- **Keep the executable and the policy in stable locations.** Installation records their absolute paths in the hook commands.
- **Try it on a disposable target first.** Use `--home "$sandbox"` or `--target "$sandbox/hooks.json"` to inspect a registration without touching your real settings.
- **Check the client's own trust and activation settings after installing.** Codex may require approval of hook hashes. Changing a file does not prove that a client runs it.

## Commands and flags

| Command | What it does |
|---|---|
| `hook [EVENT]` | Evaluate one JSON event from standard input and print the client's reply. |
| `install` | Merge hook commands with the existing client settings. |
| `status` | Inspect the transaction without changing any files. |
| `rollback` | Restore the exact previous settings, unless they have drifted. |

| Global flag | Meaning |
|---|---|
| `--client <CLIENT>` | `claude` (default), `codex`, `gemini`, `antigravity`, `cursor` or `grok`. |
| `--config <FILE>` | Use an explicit policy file. A missing explicit file is an error. |
| `--home <DIR>` | Base directory for client settings. It changes client settings locations only. |
| `--target <FILE>` | Override the client settings path. |

`EVENT` is one of `PreToolUse`, `SessionStart`, `UserPromptSubmit`, `PostToolUse` or `Stop`. It may be omitted when the input declares it (`hook_event_name`, `hookEventName` or `event`); if both are present they must agree.

`hook` always answers with JSON and exits 0: an invalid event or policy becomes a denial with the reason `Invalid event or policy`. `install`, `status` and `rollback` exit 2 and print `agent-gate: <error>` on stderr when they fail. `status` reports `absent`, `installing`, `installed`, `restoring` or `drift`.

## Clients and events

| `--client` | Path under the selected home | Before a tool |
|---|---|---|
| claude | .claude/settings.json | PreToolUse |
| codex | .codex/hooks.json | PreToolUse |
| gemini | .gemini/settings.json | BeforeTool |
| antigravity | .gemini/config/hooks.json | PreToolUse |
| cursor | .cursor/hooks.json | preToolUse |
| grok | .grok/hooks/agent-gate.json | PreToolUse |

Each adapter maps the canonical events `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse` and `Stop` to the client's names. Gemini uses BeforeAgent, AfterTool and AfterAgent. Antigravity uses PreInvocation and PostInvocation. Cursor uses sessionStart, beforeSubmitPrompt, postToolUse and stop. Availability and blocking semantics vary by client version. Post-event decisions cannot undo actions.

A denial is encoded per client:

| Client | Denial reply |
|---|---|
| claude, before a tool | `hookSpecificOutput` with `permissionDecision: "deny"` and `permissionDecisionReason` |
| claude (other events), codex | `{"decision":"block","reason":…}` |
| gemini, antigravity, grok | `{"decision":"deny","reason":…}` |
| cursor, before a tool | `{"permission":"deny","user_message":…,"agent_message":…}` |
| cursor, other events | `{"continue":false,"user_message":…}` |

When nothing is denied the reply is `{}`, except that antigravity and grok answer `{"decision":"allow"}` before a tool, and cursor answers `{"permission":"allow"}` before a tool and `{"continue":true}` on prompt submission.

## Configure

Pass `--config FILE`, set `AGENT_GATE_CONFIG`, or use `$XDG_CONFIG_HOME/agent-gate/agent-gate.toml` (default base `~/.config`). Without a policy the built-in rules apply. An explicit unreadable or invalid policy produces a denial. The example policy in this repository enables the macOS guard explicitly:

```toml
# Example for macOS. Omitted options keep their built-in defaults.
require_background = true
deny_tools = ["UntrustedTool"]
deny_prompts = ["[private]"]
deny_paths = [".env", ".ssh", ".aws", "secrets"]
```

| Option | Default | Effect |
|---|---|---|
| `allow_tools` | unset | Optional allowlist. `deny_tools` wins. Tool names are case-insensitive. |
| `deny_tools` | empty | Tools that are always refused. |
| `deny_paths` | `.ssh`, `.aws`, `.env` | Matches path components or prefixes. |
| `deny_commands` | `sudo`, `mkfs`, `shutdown`, `reboot` | Commands refused by name. Recursive removal is always blocked. |
| `require_background` | on for macOS | Builds must start with `taskpolicy -b` or `taskpolicy -b nice -n 19`. |
| `build_tools` | `cargo`, `rustc`, `make`, `cmake`, `xcodebuild`, `ninja` | Commands that count as builds. |
| `deny_prompts` | empty | Literal substrings refused in a submitted prompt. |
| `deny_events` | empty | Canonical events refused outright. |

Lists replace their defaults; they are not merged with them. Unknown keys are rejected.

## Design and limits

The adapter normalizes inputs and encodes replies. The evaluator checks tool, prompt, command and file fields. Shell parsing is conservative and can reject quoted separators. It cannot resolve shell expansion, indirect execution or symlink targets. Use OS isolation for untrusted programs. Malformed or oversized events (over 1 MiB) fail closed. The guard checks command text and never launches a build.

The installer locks a sibling file, saves the previous bytes and the intended JSON in a private journal, then syncs and renames a temporary file on the same filesystem. Settings are merged per event. The lock file remains for reuse. Keep the journal private because it contains the original settings. After an interruption, check `status` and repeat the interrupted operation. `rollback` restores the original bytes or removes settings created by the installer. Drift stops both operations; reconcile external edits before retrying. Use regular, single-link files and a real directory on Unix.

## Measurements

621 production Rust lines. In a local macOS debug build, 100 fresh processes reading a TOML policy and a rejected build event took 2.46 ms median and 2.80 ms p95 including launch. Measure on your own host. Run `cargo test --locked` for six tests covering all six client dialects, UTF-8 boundaries, recovery and drift.

## License

[MIT](LICENSE)
