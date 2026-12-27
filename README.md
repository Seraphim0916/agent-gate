# agent-gate

A small, synchronous policy check for coding-agent hooks. A single Rust executable reads one JSON object on stdin, evaluates local rules and writes the client's JSON reply. No daemon or network access is required.

## Quick start

```sh
cargo build --release --locked
gate=./target/release/agent-gate
printf '%s\n' '{"tool_name":"Bash","tool_input":{"command":"sudo make"}}' |
  "$gate" --client claude hook PreToolUse
"$gate" --client codex --config ./agent-gate.toml install
"$gate" --client codex status
"$gate" --client codex rollback
```

Keep the executable and policy in stable locations. Installation records their absolute paths. Start with `--home "$sandbox"` or `--target "$sandbox/hooks.json"` to inspect a disposable registration. Check the client’s own trust and activation settings after installing. Codex may require approval of hook hashes. Changing a file does not prove that a client runs it.

## Clients and events

| `--client` | Path under the selected home | Before a tool |
|---|---|---|
| claude | .claude/settings.json | PreToolUse |
| codex | .codex/hooks.json | PreToolUse |
| gemini | .gemini/settings.json | BeforeTool |
| antigravity | .gemini/config/hooks.json | PreToolUse |
| cursor | .cursor/hooks.json | preToolUse |
| grok | .grok/hooks/agent-gate.json | PreToolUse |

Each adapter maps the canonical events `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse` and `Stop` to client names. The event argument may be omitted when the input declares it. Gemini uses BeforeAgent, AfterTool and AfterAgent. Antigravity uses PreInvocation and PostInvocation. Availability and blocking semantics vary by client version. Post-event decisions cannot undo actions.

## Configure

Pass `--config FILE`, set `AGENT_GATE_CONFIG`, or use `$XDG_CONFIG_HOME/agent-gate/agent-gate.toml` (default base `~/.config`). Without a policy the built-in rules apply. An explicit unreadable or invalid policy produces a denial. `--home` changes client settings locations only. The example policy in this repository enables the macOS guard explicitly.

- `allow_tools` is an optional allowlist. `deny_tools` wins. Tool names are case-insensitive.
- `deny_paths` matches path components or prefixes. Defaults cover .ssh, .aws and .env.
- `deny_commands` defaults to sudo, mkfs, shutdown and reboot. Recursive removal is always blocked.
- `require_background` defaults on for macOS. `build_tools` defaults to cargo, rustc, make, cmake, xcodebuild and ninja. Prefix builds with `taskpolicy -b` or `taskpolicy -b nice -n 19`.
- `deny_prompts` matches literal substrings. `deny_events` names canonical events. Lists replace defaults.

## Design and limits

The adapter normalizes inputs and encodes replies. The evaluator checks tool, prompt, command and file fields. Shell parsing is conservative and can reject quoted separators. It cannot resolve shell expansion, indirect execution or symlink targets. Use OS isolation for untrusted programs. Malformed or oversized events (over 1 MiB) fail closed. The guard checks command text and never launches a build.

The installer locks a sibling file, saves the previous bytes and intended JSON in a private journal, then syncs and renames a temporary file on the same filesystem. Settings are merged per event. The lock file remains for reuse. Keep the journal private because it contains the original settings. After interruption, check status and repeat the interrupted operation. Rollback restores the original bytes or removes settings created by the installer. Drift stops both operations. Reconcile external edits before retrying. Use regular, single-link files and a real directory on Unix.

## Measurements

621 production Rust lines. In a local macOS debug build, 100 fresh processes reading a TOML policy and a rejected build event took 2.46 ms median and 2.80 ms p95 including launch. Measure on your own host. Run `cargo test --locked` for six tests covering all six client dialects, UTF-8 boundaries, recovery and drift.
