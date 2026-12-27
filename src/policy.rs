use crate::Event;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    allow_tools: Option<Vec<String>>,
    deny_tools: Vec<String>,
    deny_commands: Vec<String>,
    deny_paths: Vec<String>,
    deny_prompts: Vec<String>,
    deny_events: Vec<Event>,
    require_background: bool,
    build_tools: Vec<String>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            allow_tools: None,
            deny_tools: vec![],
            deny_prompts: vec![],
            deny_events: vec![],
            deny_commands: ["sudo", "mkfs", "shutdown", "reboot"]
                .map(String::from)
                .into(),
            deny_paths: [".ssh", ".aws", ".env"].map(String::from).into(),
            require_background: cfg!(target_os = "macos"),
            build_tools: ["cargo", "rustc", "make", "cmake", "xcodebuild", "ninja"]
                .map(String::from)
                .into(),
        }
    }
}

fn listed(items: &[String], name: &str) -> bool {
    items.iter().any(|s| s.eq_ignore_ascii_case(name))
}

fn basename(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

impl Policy {
    fn protected(&self, text: &str) -> bool {
        self.deny_paths.iter().any(|p| {
            Path::new(text).starts_with(p) || Path::new(text).iter().any(|part| part == p.as_str())
        })
    }

    fn shell(&self, command: &str) -> Option<&'static str> {
        if command.trim().is_empty() {
            return Some("Missing command");
        }
        for segment in command.split([';', '\n', '&', '|']) {
            let Ok(words) = shell_words::split(segment) else {
                return Some("Unparseable shell command");
            };
            for (i, word) in words.iter().enumerate() {
                let tool = basename(word);
                if listed(&self.deny_commands, tool) || self.protected(word) {
                    return Some("Restricted command or path");
                }
                if tool == "rm"
                    && words[i + 1..].iter().any(|w| {
                        w == "--recursive"
                            || w.strip_prefix('-')
                                .is_some_and(|flags| flags.contains(['r', 'R']))
                    })
                {
                    return Some("Recursive deletion is disabled");
                }
                if self.require_background && listed(&self.build_tools, tool) {
                    let prefix = &words[..i];
                    let guarded = matches!(prefix, [p,b] if basename(p)=="taskpolicy" && b=="-b")
                        || matches!(prefix, [p,b,n,flag,priority] if basename(p)=="taskpolicy" &&
                            b=="-b" && basename(n)=="nice" && flag=="-n" && priority=="19");
                    if !guarded {
                        return Some("Start builds with taskpolicy -b");
                    }
                }
            }
        }
        None
    }

    pub fn reason(&self, event: Event, v: &Value) -> Option<&'static str> {
        if self.deny_events.contains(&event) {
            return Some("Event disabled by policy");
        }
        if event == Event::UserPromptSubmit {
            let text = v["prompt"]
                .as_str()
                .or(v["userPrompt"].as_str())
                .unwrap_or("");
            return self
                .deny_prompts
                .iter()
                .any(|s| text.contains(s))
                .then_some("Restricted prompt");
        }
        if event != Event::PreToolUse {
            return None;
        }
        let call = &v["toolCall"];
        let args = [
            &v["tool_input"],
            &v["toolInput"],
            &call["args"],
            &v["input"],
            &v["arguments"],
        ]
        .into_iter()
        .find(|a| a.is_object())
        .unwrap_or(v);
        let command = ["command", "CommandLine", "cmd", "commandLine", "script"]
            .iter()
            .find_map(|key| args[*key].as_str());
        let name = [&v["tool_name"], &v["toolName"], &v["tool"], &call["name"]]
            .into_iter()
            .find_map(Value::as_str)
            .unwrap_or(if command.is_some() { "Shell" } else { "" });
        if name.is_empty()
            || listed(&self.deny_tools, name)
            || self
                .allow_tools
                .as_ref()
                .is_some_and(|set| !listed(set, name))
        {
            return Some("Tool not permitted");
        }
        if [
            "path",
            "file_path",
            "filePath",
            "FilePath",
            "target_file",
            "TargetFile",
        ]
        .iter()
        .filter_map(|k| args[*k].as_str())
        .any(|p| self.protected(p))
        {
            return Some("Restricted path");
        }
        if let Some(cmd) = command {
            return self.shell(cmd);
        }
        if matches!(
            name.to_ascii_lowercase().as_str(),
            "bash"
                | "shell"
                | "shell_command"
                | "local_shell"
                | "exec_command"
                | "run_command"
                | "run_terminal_cmd"
                | "run_shell_command"
        ) {
            return Some("Missing command");
        }
        None
    }
}
