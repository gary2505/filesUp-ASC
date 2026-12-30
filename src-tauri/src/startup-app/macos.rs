use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use plist::Value;
use url::Url;

use super::{Entry, EntryKey, FileStatus, Snapshot, Source};

pub(super) fn list() -> Snapshot {
    let uid = unsafe { libc::getuid() };
    let mut warnings = Vec::new();
    let output = Command::new("/usr/bin/sfltool").arg("dumpbtm").output();
    let mut entries = match output {
        Ok(output) if output.status.success() => {
            background_items(&String::from_utf8_lossy(&output.stdout), uid)
        }
        _ => {
            warnings.push("macOS login and background item data is unavailable.".to_owned());
            Vec::new()
        }
    };
    let known: HashSet<_> = entries
        .iter()
        .filter_map(|entry| entry.key.name.split_once('/').map(|(_, id)| id.to_owned()))
        .collect();
    let overrides = disabled_overrides(uid);
    let folders = dirs::home_dir()
        .into_iter()
        .map(|home| (Source::UserBackground, home.join("Library/LaunchAgents")))
        .chain([(
            Source::MachineBackground,
            PathBuf::from("/Library/LaunchAgents"),
        )]);

    for (source, folder) in folders {
        match fs::read_dir(&folder) {
            Ok(files) => {
                entries.extend(files.flatten().filter_map(|file| {
                    let path = file.path();
                    (path.extension()? == "plist").then_some(())?;
                    launch_agent(source, &path, &known, &overrides)
                }));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => warnings.push(format!("Could not read {}: {error}", folder.display())),
        }
    }
    Snapshot {
        entries,
        warnings,
        impact_requires_access: false,
    }
}

fn background_items(output: &str, user: u32) -> Vec<Entry> {
    let mut scope = None;
    let mut fields = BTreeMap::new();
    let mut items = BTreeMap::new();
    for line in output.lines().chain(std::iter::once("")) {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Records for UID ") || line.starts_with("UUID:") {
            if let Some(scope) = scope {
                if let Some(item) = background_entry(&fields, scope, user) {
                    items.insert(item.key.name.clone(), item);
                }
            }
            fields.clear();
        }
        if let Some(header) = line.strip_prefix("Records for UID ") {
            scope = header
                .split_whitespace()
                .next()
                .and_then(|uid| uid.trim_end_matches(':').parse::<i64>().ok())
                .filter(|uid| *uid == i64::from(user) || matches!(*uid, 0 | -2));
        } else if let Some((key, value)) = line.split_once(':') {
            fields.insert(key, value.trim());
        }
    }
    items.into_values().collect()
}

fn background_entry(fields: &BTreeMap<&str, &str>, scope: i64, user: u32) -> Option<Entry> {
    let kind = fields.get("Type")?.to_ascii_lowercase();
    let login = kind.contains("login item") || kind.contains("loginitem");
    let current_user = scope == i64::from(user);
    if (login && !current_user) || (!login && !kind.contains("agent") && !kind.contains("daemon")) {
        return None;
    }
    let identifier = fields
        .get("Identifier")
        .or_else(|| fields.get("Indentifier"))
        .or_else(|| fields.get("UUID"))?;
    let name = fields
        .get("Name")
        .copied()
        .filter(|name| !name.is_empty())
        .unwrap_or(identifier);
    let publisher = fields
        .get("Developer Name")
        .filter(|value| !value.is_empty())
        .map(|value| (*value).to_owned());
    let location = fields
        .get("URL")
        .and_then(|value| Url::parse(value).ok())
        .and_then(|url| url.to_file_path().ok());
    let path = fields
        .get("Executable Path")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            location
                .as_ref()
                .filter(|path| path.extension().is_some_and(|ext| ext == "app"))
                .cloned()
        });
    let disposition = fields
        .get("Disposition")
        .and_then(|value| value.strip_prefix('['))
        .and_then(|value| value.split_once(']'))
        .map(|(flags, _)| flags);
    let enabled = disposition.map(|flags| {
        let tokens: HashSet<_> = flags
            .split(|c: char| c.is_whitespace() || c == ',')
            .collect();
        tokens.contains("enabled") && tokens.contains("allowed")
    });
    let source = if login {
        Source::UserLogin
    } else if current_user {
        Source::UserBackground
    } else {
        Source::MachineBackground
    };
    let file_status = file_status(path.as_deref().or(location.as_deref()));
    Some(Entry {
        key: EntryKey {
            source,
            name: format!("{scope}/{identifier}"),
        },
        label: name.to_owned(),
        publisher,
        description: None,
        path: path.map(|path| path.to_string_lossy().into_owned()),
        file_status,
        location: location.map_or_else(
            || "macOS Background Task Management".to_owned(),
            |path| path.to_string_lossy().into_owned(),
        ),
        command: None,
        enabled,
        can_change: false,
        requires_administrator: false,
        measurement: None,
    })
}

fn disabled_overrides(uid: u32) -> BTreeMap<String, bool> {
    let Ok(output) = Command::new("/bin/launchctl")
        .args(["print-disabled", &format!("gui/{uid}")])
        .output()
    else {
        return BTreeMap::new();
    };
    if !output.status.success() {
        return BTreeMap::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let (label, state) = line.split_once("=>")?;
            let label = label
                .trim()
                .strip_prefix('"')?
                .strip_suffix('"')?
                .to_owned();
            let disabled = match state.trim().trim_end_matches(',') {
                "true" | "disabled" => true,
                "false" | "enabled" => false,
                _ => return None,
            };
            Some((label, disabled))
        })
        .collect()
}

fn launch_agent(
    source: Source,
    registration: &Path,
    known: &HashSet<String>,
    overrides: &BTreeMap<String, bool>,
) -> Option<Entry> {
    let plist = Value::from_file(registration).ok()?;
    let fields = plist.as_dictionary()?;
    let label = fields.get("Label")?.as_string()?;
    let flag = |name| {
        fields
            .get(name)
            .and_then(Value::as_boolean)
            .unwrap_or(false)
    };
    if known.contains(label) || (!flag("RunAtLoad") && !flag("KeepAlive")) {
        return None;
    }
    let arguments = fields.get("ProgramArguments").and_then(Value::as_array);
    let program = fields
        .get("Program")
        .and_then(Value::as_string)
        .or_else(|| arguments?.first()?.as_string());
    let path = program.map(PathBuf::from).filter(|path| path.is_absolute());
    let command = arguments.map(|args| {
        args.iter()
            .filter_map(Value::as_string)
            .collect::<Vec<_>>()
            .join(" ")
    });
    Some(Entry {
        key: EntryKey {
            source,
            name: registration.to_string_lossy().into_owned(),
        },
        label: label.to_owned(),
        publisher: None,
        description: None,
        file_status: file_status(path.as_deref()),
        path: path.map(|path| path.to_string_lossy().into_owned()),
        location: registration.to_string_lossy().into_owned(),
        command,
        enabled: Some(
            !overrides
                .get(label)
                .copied()
                .unwrap_or_else(|| flag("Disabled")),
        ),
        can_change: false,
        requires_administrator: false,
        measurement: None,
    })
}

fn file_status(path: Option<&Path>) -> FileStatus {
    let Some(path) = path else {
        return FileStatus::Unresolved;
    };
    match fs::metadata(path) {
        Ok(_) => FileStatus::Available,
        Err(error) if error.kind() == io::ErrorKind::NotFound => FileStatus::Missing,
        Err(_) => FileStatus::Unresolved,
    }
}
