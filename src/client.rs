use crate::Result;
use clap::ValueEnum;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Client {
    Claude,
    Codex,
    Gemini,
    Antigravity,
    Cursor,
    Grok,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum, serde::Deserialize)]
#[value(rename_all = "PascalCase")]
pub enum Event {
    PreToolUse,
    SessionStart,
    UserPromptSubmit,
    PostToolUse,
    Stop,
}

use Event::*;
const EVENTS: [Event; 5] = [
    PreToolUse,
    SessionStart,
    UserPromptSubmit,
    PostToolUse,
    Stop,
];

impl Event {
    pub fn resolve(selected: Option<Self>, input: &Value) -> Result<Self> {
        let obj = input.as_object().ok_or("expected JSON object")?;
        let mut event = selected;
        for name in ["hook_event_name", "hookEventName", "event"]
            .iter()
            .filter_map(|k| obj.get(*k))
        {
            let parsed = match name.as_str().ok_or("invalid event")? {
                "PreToolUse" | "preToolUse" | "BeforeTool" | "beforeShellExecution" => PreToolUse,
                "SessionStart" | "sessionStart" => SessionStart,
                "UserPromptSubmit" | "beforeSubmitPrompt" | "BeforeAgent" | "PreInvocation" => {
                    UserPromptSubmit
                }
                "PostToolUse" | "postToolUse" | "AfterTool" | "PostInvocation" => PostToolUse,
                "Stop" | "stop" | "AfterAgent" => Stop,
                _ => return Err("unknown event".into()),
            };
            if event.replace(parsed).is_some_and(|e| e != parsed) {
                return Err("event mismatch".into());
            }
        }
        event.ok_or_else(|| "missing event".into())
    }
}

impl Client {
    pub fn settings(self) -> &'static str {
        match self {
            Self::Claude => ".claude/settings.json",
            Self::Codex => ".codex/hooks.json",
            Self::Gemini => ".gemini/settings.json",
            Self::Antigravity => ".gemini/config/hooks.json",
            Self::Cursor => ".cursor/hooks.json",
            Self::Grok => ".grok/hooks/agent-gate.json",
        }
    }

    pub fn response(self, event: Event, deny: Option<&str>) -> Value {
        let Some(reason) = deny else {
            return match self {
                Self::Antigravity | Self::Grok if event == PreToolUse => {
                    json!({"decision":"allow"})
                }
                Self::Cursor if event == PreToolUse => json!({"permission":"allow"}),
                Self::Cursor if event == UserPromptSubmit => json!({"continue":true}),
                _ => json!({}),
            };
        };
        match self {
            Self::Claude if event == PreToolUse => json!({"hookSpecificOutput":{
                "hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":reason}}),
            Self::Cursor if event == PreToolUse => {
                json!({"permission":"deny","user_message":reason,"agent_message":reason})
            }
            Self::Cursor => json!({"continue":false,"user_message":reason}),
            Self::Gemini | Self::Antigravity | Self::Grok => {
                json!({"decision":"deny","reason":reason})
            }
            _ => json!({"decision":"block","reason":reason}),
        }
    }

    pub fn merge(self, doc: &mut Value, config: Option<&Path>) -> Result<()> {
        let quote = |s: &Path| -> Result<String> {
            let path = s.to_str().ok_or("non-UTF8 path")?;
            Ok(format!("'{}'", path.replace('\'', "'\\''")))
        };
        let mut cmd = format!(
            "{} --client {}",
            quote(&std::env::current_exe()?)?,
            self.to_possible_value().ok_or("invalid client")?.get_name()
        );
        if let Some(file) = config {
            cmd.push_str(&format!(" --config {}", quote(file)?));
        }
        let keys = match self {
            Self::Cursor => [
                "preToolUse",
                "sessionStart",
                "beforeSubmitPrompt",
                "postToolUse",
                "stop",
            ],
            Self::Gemini => [
                "BeforeTool",
                "SessionStart",
                "BeforeAgent",
                "AfterTool",
                "AfterAgent",
            ],
            Self::Antigravity => [
                "PreToolUse",
                "SessionStart",
                "PreInvocation",
                "PostInvocation",
                "Stop",
            ],
            _ => [
                "PreToolUse",
                "SessionStart",
                "UserPromptSubmit",
                "PostToolUse",
                "Stop",
            ],
        };
        let root = doc.as_object_mut().ok_or("invalid settings")?;
        if self == Self::Cursor {
            root.entry("version").or_insert(json!(1));
        }
        let hooks = root
            .entry("hooks")
            .or_insert(json!({}))
            .as_object_mut()
            .ok_or("invalid hooks")?;
        for (event, key) in EVENTS.into_iter().zip(keys) {
            let name = event.to_possible_value().ok_or("invalid event")?;
            let command = format!("{cmd} hook {}", name.get_name());
            let item = json!({"type":"command","command":command});
            let entry = match self {
                Self::Cursor => json!({"command":command}),
                Self::Antigravity if event != PreToolUse => item,
                Self::Antigravity => json!({"matcher":"*","hooks":[item]}),
                _ => json!({"hooks":[item]}),
            };
            let groups = hooks
                .entry(key)
                .or_insert(json!([]))
                .as_array_mut()
                .ok_or("invalid hook group")?;
            if !groups.contains(&entry) {
                groups.push(entry);
            }
        }
        Ok(())
    }
}
