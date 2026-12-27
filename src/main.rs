#![forbid(unsafe_code)]

mod client;
mod install;
mod policy;

use clap::{Parser, Subcommand};
use client::{Client, Event};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[arg(long, global = true, default_value = "claude")]
    client: Client,
    /// Use an explicit policy file. Missing explicit files are errors.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Base directory for client settings.
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// Override the client settings path.
    #[arg(long, global = true)]
    target: Option<PathBuf>,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Evaluate one JSON event from standard input.
    Hook { event: Option<Event> },
    /// Merge hook commands with existing client settings.
    Install,
    /// Inspect the transaction without changing any files.
    Status,
    /// Restore the exact previous settings, unless they have drifted.
    Rollback,
}

fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is unset".into())
}

fn policy_path(path: Option<PathBuf>) -> Result<Option<PathBuf>> {
    if let Some(path) = path.or_else(|| env::var_os("AGENT_GATE_CONFIG").map(Into::into)) {
        return Ok(Some(std::path::absolute(path)?));
    }
    let base = match env::var_os("XDG_CONFIG_HOME") {
        Some(root) => PathBuf::from(root),
        None => home()?.join(".config"),
    };
    let file = base.join("agent-gate/agent-gate.toml");
    Ok(file.try_exists()?.then_some(file))
}

fn load(path: Option<&Path>) -> Result<policy::Policy> {
    match path {
        Some(p) => Ok(toml::from_str(&fs::read_to_string(p)?)?),
        None => Ok(Default::default()),
    }
}

fn check(event: Option<Event>, config: Option<PathBuf>) -> Result<(Event, Option<&'static str>)> {
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    io::stdin().take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("oversized event".into());
    }
    let input: Value = serde_json::from_slice(&bytes)?;
    let event = Event::resolve(event, &input)?;
    let policy = load(policy_path(config)?.as_deref())?;
    Ok((event, policy.reason(event, &input)))
}

fn run(cli: Cli) -> Result<Value> {
    let client = cli.client;
    if let Action::Hook { event } = cli.action {
        let (event, reason) = check(event, cli.config).unwrap_or((
            event.unwrap_or(Event::PreToolUse),
            Some("Invalid event or policy"),
        ));
        return Ok(client.response(event, reason));
    }
    let path = match cli.target {
        Some(path) => path,
        None => cli.home.map_or_else(home, Ok)?.join(client.settings()),
    };
    let path = std::path::absolute(path)?;
    let target = path.to_str().ok_or("non-UTF8 settings path")?;
    let status = match cli.action {
        Action::Install => {
            let policy = policy_path(cli.config)?;
            load(policy.as_deref())?;
            install::change(&path, Some((client, policy.as_deref())))?
        }
        Action::Rollback => install::change(&path, None)?,
        Action::Status => install::status(&path)?,
        Action::Hook { .. } => unreachable!(),
    };
    Ok(json!({"status":status,"target":target}))
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("agent-gate: {e}");
            ExitCode::from(2)
        }
    }
}
