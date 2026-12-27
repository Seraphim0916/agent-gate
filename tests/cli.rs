#![forbid(unsafe_code)]

use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn cmd(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-gate"));
    cmd.env_remove("AGENT_GATE_CONFIG")
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir);
    cmd
}

fn hook(client: &str, event: &str, body: Value) -> Value {
    hook_bytes(client, event, body.to_string().as_bytes())
}

fn hook_bytes(client: &str, event: &str, body: &[u8]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("test.toml"),
        "require_background=true\ndeny_prompts=['hidden']\n",
    )
    .unwrap();
    let mut child = cmd(dir.path())
        .env("AGENT_GATE_CONFIG", dir.path().join("test.toml"))
        .args(["--client", client, "hook", event])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    let reply = child.wait_with_output().unwrap();
    assert!(reply.status.success());
    serde_json::from_slice(&reply.stdout).unwrap()
}

const CLIENTS: [&str; 6] = ["claude", "codex", "gemini", "antigravity", "cursor", "grok"];

fn check_reply(client: &str, reply: Value, denial: Option<&str>) {
    let expected = match (client, denial) {
        ("claude", Some(r)) => json!({"hookSpecificOutput":{
            "hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":r}}),
        ("cursor", Some(r)) => json!({"permission":"deny","user_message":r,"agent_message":r}),
        ("codex", Some(r)) => json!({"decision":"block","reason":r}),
        (_, Some(r)) => json!({"decision":"deny","reason":r}),
        ("antigravity" | "grok", None) => json!({"decision":"allow"}),
        ("cursor", None) => json!({"permission":"allow"}),
        (_, None) => json!({}),
    };
    assert_eq!(reply, expected, "{client}");
}

#[test]
fn utf8_shell_flags_and_paths() {
    let text = "中e\u{301}✈\u{fe0f}🧑\u{200d}💻🦀";
    for client in CLIENTS {
        for (command, denial) in [
            ("echo $((a中+1))".to_owned(), None),
            (format!("rm -中 -{text} file"), None),
            (
                format!("rm -{text}R中 file"),
                Some("Recursive deletion is disabled"),
            ),
            (
                format!("echo '{text}' | {text}/sudo"),
                Some("Restricted command or path"),
            ),
            (format!("echo '{text}"), Some("Unparseable shell command")),
            (
                format!("echo {text} && cargo test"),
                Some("Start builds with taskpolicy -b"),
            ),
            (format!("taskpolicy -b nice -n 19 {text}/cargo test"), None),
        ] {
            let body = match client {
                "claude" => json!({"tool_name":"Bash","tool_input":{"command":command}}),
                "codex" => json!({"toolName":"exec_command","toolInput":{"cmd":command}}),
                "gemini" => json!({"tool":"run_shell_command","input":{"command":command}}),
                "antigravity" => {
                    json!({"toolCall":{"name":"run_command","args":{"CommandLine":command}}})
                }
                "cursor" => json!({"command":command}),
                _ => json!({"tool":"Shell","arguments":{"script":command}}),
            };
            check_reply(client, hook(client, "PreToolUse", body), denial);
        }
        for (part, denial) in [(".ssh中", None), (".ssh", Some("Restricted path"))] {
            let path = format!("{text}/{part}/{text}");
            let body = json!({"tool_name":"Read","tool_input":{"file_path":path}});
            check_reply(client, hook(client, "PreToolUse", body), denial);
        }
    }
}

#[test]
fn utf8_input_limit_and_incomplete_scalars() {
    const LIMIT: usize = 1024 * 1024;
    let mut input = br#"{"command":"echo ok","note":""#.to_vec();
    input.resize(LIMIT - 6, b'x');
    input.extend_from_slice("🦀\"}".as_bytes());
    assert_eq!(input.len(), LIMIT);
    for client in CLIENTS {
        let check = |bytes: &[u8], denial| {
            check_reply(client, hook_bytes(client, "PreToolUse", bytes), denial);
        };
        check(&input, None);
        for n in 1..4 {
            let mut broken = input[..LIMIT - 6 + n].to_vec();
            broken.extend_from_slice(b"\"}");
            check(&broken, Some("Invalid event or policy"));
        }
        let mut oversized = input.clone();
        oversized.insert(0, b' ');
        check(&oversized, Some("Invalid event or policy"));
    }
}

#[test]
fn invalid_utf8_parent_is_rejected_before_install() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let parent = dir
        .path()
        .canonicalize()
        .unwrap()
        .join(std::ffi::OsStr::from_bytes(b"x\xff"));
    for action in ["status", "install", "rollback"] {
        let result = cmd(dir.path())
            .args([action, "--target"])
            .arg(parent.join("settings.json"))
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{action}");
        assert!(!parent.exists());
    }
}

#[test]
fn event_dialects() {
    for (client, key, denied) in [
        ("cursor", "permission", "deny"),
        ("codex", "decision", "block"),
        ("gemini", "decision", "deny"),
        ("antigravity", "decision", "deny"),
        ("grok", "decision", "deny"),
    ] {
        assert_eq!(
            hook(
                client,
                "PreToolUse",
                json!({"toolCall":{"name":"run_command","args":{"CommandLine":"cargo build"}}})
            )[key],
            denied
        );
    }
    let v = hook(
        "claude",
        "PreToolUse",
        json!({"tool_name":"Read","tool_input":{"path":"a/.ssh/key"}}),
    );
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    assert_eq!(
        hook("codex", "UserPromptSubmit", json!({"prompt":"hidden"}))["decision"],
        "block"
    );
    for e in ["SessionStart", "PostToolUse", "Stop"] {
        assert_eq!(hook("claude", e, json!({})), json!({}));
    }
}

#[test]
fn guard_and_malformed_events() {
    for cmd in [
        "cargo test",
        "echo taskpolicy -b cargo test",
        "true && cargo test",
        "sudo make",
        "rm -rf build",
    ] {
        assert_eq!(
            hook(
                "codex",
                "PreToolUse",
                json!({"toolName":"Shell","toolInput":{"command":cmd}})
            )["decision"],
            "block"
        );
    }
    assert_eq!(
        hook(
            "codex",
            "PreToolUse",
            json!({"command":"taskpolicy -b nice -n 19 cargo test"})
        ),
        json!({})
    );
    for v in [
        json!({}),
        json!({"tool_name":"Shell"}),
        json!({"event":"Stop","tool_name":"Read"}),
    ] {
        assert_eq!(hook("codex", "PreToolUse", v)["decision"], "block");
    }
}

#[test]
fn recover_and_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().canonicalize().unwrap();
    let target = dir.join("settings.json");
    let wal = dir.join(".settings.json.agent-gate.json");
    let run = |op: &str| {
        cmd(&dir)
            .arg(op)
            .arg("--target")
            .arg(&target)
            .output()
            .unwrap()
            .status
            .success()
    };
    let original = r#"{ "hooks":{"PreToolUse":[{"keep":true}]},"other":42 }"#;
    fs::write(&target, original).unwrap();
    assert!(run("install"));
    let installed = fs::read_to_string(&target).unwrap();
    let doc: Value = serde_json::from_str(&installed).unwrap();
    assert_eq!(doc["hooks"]["PreToolUse"].as_array().unwrap().len(), 2);
    let mut journal: Value = serde_json::from_slice(&fs::read(&wal).unwrap()).unwrap();
    for contents in [original, &installed] {
        journal["phase"] = json!("Installing");
        fs::write(&wal, journal.to_string()).unwrap();
        fs::write(&target, contents).unwrap();
        assert!(run("install") && run("install"));
        assert_eq!(fs::read_to_string(&target).unwrap(), installed);
    }
    fs::write(&target, "{}").unwrap();
    assert!(!run("rollback") && !run("install"));
    assert_eq!(fs::read_to_string(&target).unwrap(), "{}");
    fs::write(&target, &installed).unwrap();
    journal["phase"] = json!("Restoring");
    fs::write(&wal, journal.to_string()).unwrap();
    assert!(run("rollback"));
    assert_eq!(fs::read_to_string(&target).unwrap(), original);
    assert!(!wal.exists());
}
