use crate::{Client, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Deserialize, Serialize)]
struct Record {
    before: Option<String>,
    after: String,
    phase: Phase,
}

#[derive(Deserialize, Serialize, PartialEq)]
enum Phase {
    Installing,
    Installed,
    Restoring,
}

fn sibling(path: &Path, kind: &str) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("invalid settings name")?;
    Ok(path.with_file_name(format!(".{name}.agent-gate.{kind}")))
}

fn read(path: &Path) -> Result<Option<String>> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.nlink() == 1 => Ok(Some(fs::read_to_string(path)?)),
        Ok(_) => Err("expected an unlinked regular file".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn sync_parent(path: &Path) -> Result<()> {
    File::open(path.parent().ok_or("missing parent")?)?.sync_all()?;
    Ok(())
}

fn replace(path: &Path, text: Option<&str>) -> Result<()> {
    if let Some(text) = text {
        let mut tmp = NamedTempFile::new_in(path.parent().ok_or("missing parent")?)?;
        tmp.write_all(text.as_bytes())?;
        if let Ok(metadata) = path.metadata() {
            tmp.as_file().set_permissions(metadata.permissions())?;
        }
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
    } else if path.try_exists()? {
        fs::remove_file(path)?;
    }
    sync_parent(path)
}

fn record(path: &Path) -> Result<Option<Record>> {
    read(&sibling(path, "json")?)?
        .map(|s| serde_json::from_str(&s).map_err(Into::into))
        .transpose()
}

fn state(old: &Record, current: &Option<String>) -> &'static str {
    let installed = current.as_ref() == Some(&old.after);
    if !installed && current != &old.before {
        return "drift";
    }
    match old.phase {
        Phase::Installing => "installing",
        Phase::Restoring => "restoring",
        Phase::Installed if installed => "installed",
        Phase::Installed => "drift",
    }
}

pub fn status(path: &Path) -> Result<&'static str> {
    match record(path)? {
        None => Ok("absent"),
        Some(old) => Ok(state(&old, &read(path)?)),
    }
}

pub fn change(path: &Path, install: Option<(Client, Option<&Path>)>) -> Result<&'static str> {
    let parent = path.parent().ok_or("invalid path")?;
    if install.is_none() && !parent.try_exists()? {
        return Ok("absent");
    }
    fs::create_dir_all(parent)?;
    let parent = parent.canonicalize()?;
    if path.parent() != Some(parent.as_path()) {
        return Err("symlinked settings directory".into());
    }
    let lock_path = sibling(path, "lock")?;
    read(&lock_path)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(lock_path)?;
    lock.lock()?;
    let journal = sibling(path, "json")?;
    let current = read(path)?;
    let saved = record(path)?;
    if let Some(old) = &saved {
        if state(old, &current) == "drift" {
            return Err("settings changed externally, refusing to overwrite".into());
        }
        if old.phase == Phase::Restoring && install.is_some() {
            return Err("finish rollback first".into());
        }
    }
    let before = saved
        .as_ref()
        .map_or_else(|| current.clone(), |old| old.before.clone());
    let Some((client, config)) = install else {
        if let Some(mut old) = saved {
            old.phase = Phase::Restoring;
            replace(&journal, Some(&serde_json::to_string(&old)?))?;
            if current != before {
                replace(path, before.as_deref())?;
            }
            replace(&journal, None)?;
        }
        return Ok("absent");
    };
    let mut doc = serde_json::from_str(before.as_deref().unwrap_or("{}"))?;
    client.merge(&mut doc, config)?;
    let after = serde_json::to_string_pretty(&doc)? + "\n";
    if let Some(old) = saved {
        if old.after != after {
            return Err("registration changed, roll back first".into());
        }
        if old.phase == Phase::Installed {
            return Ok("installed");
        }
    }
    let mut rec = Record {
        before,
        after,
        phase: Phase::Installing,
    };
    replace(&journal, Some(&serde_json::to_string(&rec)?))?;
    if read(path)? != current {
        return Err("settings changed during installation".into());
    }
    if current.as_ref() != Some(&rec.after) {
        replace(path, Some(&rec.after))?;
    }
    rec.phase = Phase::Installed;
    replace(&journal, Some(&serde_json::to_string(&rec)?))?;
    Ok("installed")
}
