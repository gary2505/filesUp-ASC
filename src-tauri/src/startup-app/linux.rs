use std::{
    collections::{BTreeMap, HashMap},
    env, fs, io,
    path::{Path, PathBuf},
};

use super::{Entry, EntryKey, FileStatus, Snapshot, Source};

type Fields = HashMap<String, String>;

pub(super) fn list() -> Snapshot {
    let mut warnings = Vec::new();
    let mut registrations = BTreeMap::<String, Vec<(Source, PathBuf)>>::new();
    let user_directory = dirs::config_dir().map(|path| path.join("autostart"));
    let system_directories = env::var_os("XDG_CONFIG_DIRS")
        .filter(|value| !value.is_empty())
        .map(|value| {
            env::split_paths(&value)
                .filter(|path| path.is_absolute())
                .collect()
        })
        .unwrap_or_else(|| vec![PathBuf::from("/etc/xdg")]);
    let search_dirs = user_directory
        .into_iter()
        .map(|path| (Source::UserAutostart, path))
        .chain(
            system_directories
                .into_iter()
                .map(|path| (Source::MachineAutostart, path.join("autostart"))),
        );

    for (source, directory) in search_dirs {
        match fs::read_dir(&directory) {
            Ok(files) => {
                for file in files.flatten() {
                    let path = file.path();
                    if path
                        .extension()
                        .is_some_and(|extension| extension == "desktop")
                    {
                        let name = file.file_name().to_string_lossy().into_owned();
                        registrations.entry(name).or_default().push((source, path));
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => warnings.push(format!("Could not read {}: {error}", directory.display())),
        }
    }

    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let locales = locale_keys();
    let entries = registrations
        .into_iter()
        .filter_map(|(name, candidates)| {
            let (source, path) = candidates.first()?;
            let fields = match read_fields(path) {
                Ok(fields) => fields,
                Err(error) => {
                    warnings.push(format!("Could not read {}: {error}", path.display()));
                    return None;
                }
            };
            let hidden = fields.get("Hidden").is_some_and(|value| value == "true");
            // A user override can consist solely of Hidden=true. Use the shadowed
            // desktop file for its display metadata while retaining the override state.
            let fallback = (hidden && !fields.contains_key("Exec"))
                .then(|| {
                    candidates
                        .iter()
                        .skip(1)
                        .filter_map(|(_, path)| read_fields(path).ok())
                        .find(|fields| fields.contains_key("Exec"))
                })
                .flatten();
            let metadata = fallback.as_ref().unwrap_or(&fields);
            if metadata
                .get("Type")
                .is_some_and(|value| value != "Application")
            {
                return None;
            }
            let command = metadata
                .get("Exec")
                .cloned()
                .filter(|value| !value.is_empty());
            let dbus = metadata
                .get("DBusActivatable")
                .is_some_and(|value| value == "true");
            if command.is_none() && !hidden && !dbus {
                return None;
            }
            let executable = command
                .as_deref()
                .and_then(|command| shlex::Shlex::new(command).next());
            let resolved = executable.as_deref().and_then(resolve_executable);
            let file_status = if resolved.is_some() || (dbus && command.is_none()) {
                FileStatus::Available
            } else if executable.is_some() {
                FileStatus::Missing
            } else {
                FileStatus::Unresolved
            };
            let path_hint = resolved.or_else(|| {
                executable
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
            });
            let defined_for = |key: &str| {
                metadata.get(key).is_some_and(|list| {
                    desktops
                        .split(':')
                        .filter(|desktop| !desktop.is_empty())
                        .any(|desktop| list.split(';').any(|allowed| allowed == desktop))
                })
            };
            let configured = !hidden
                && fields
                    .get("X-GNOME-Autostart-enabled")
                    .is_none_or(|value| value != "false")
                && metadata
                    .get("TryExec")
                    .filter(|value| !value.is_empty())
                    .is_none_or(|condition| resolve_executable(condition).is_some());
            let only_show_in = fields.contains_key("OnlyShowIn");
            let desktop_known = !desktops.is_empty();
            let condition = ["AutostartCondition", "X-KDE-autostart-condition"]
                .iter()
                .any(|key| fields.get(*key).is_some_and(|value| !value.is_empty()));
            let enabled = if !configured
                || (desktop_known
                    && ((only_show_in && !defined_for("OnlyShowIn")) || defined_for("NotShowIn")))
            {
                Some(false)
            } else if condition
                || (!desktop_known && (only_show_in || fields.contains_key("NotShowIn")))
            {
                None
            } else {
                Some(true)
            };
            let label = localized(metadata, "Name", &locales)
                .unwrap_or_else(|| name.trim_end_matches(".desktop").to_owned());
            Some(Entry {
                key: EntryKey {
                    source: *source,
                    name,
                },
                label,
                publisher: None,
                description: localized(metadata, "Comment", &locales),
                path: path_hint.map(|path| path.to_string_lossy().into_owned()),
                file_status,
                location: path.to_string_lossy().into_owned(),
                command,
                enabled,
                can_change: false,
                requires_administrator: false,
                measurement: None,
            })
        })
        .collect();
    Snapshot {
        entries,
        warnings,
        impact_requires_access: false,
    }
}

fn read_fields(path: &Path) -> io::Result<Fields> {
    let content = fs::read_to_string(path)?;
    let mut fields = Fields::new();
    let mut desktop_group = false;
    for line in content
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
    {
        if line.starts_with('[') {
            desktop_group = line == "[Desktop Entry]";
        } else if desktop_group && !line.starts_with('#') {
            if let Some((key, value)) = line.split_once('=') {
                fields.insert(key.trim().to_owned(), unescape(value.trim()));
            }
        }
    }
    Ok(fields)
}

fn unescape(value: &str) -> String {
    let mut decoded = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\\' {
            let escaped = match chars.peek() {
                Some('s') => Some(' '),
                Some('n') => Some('\n'),
                Some('r') => Some('\r'),
                Some('t') => Some('\t'),
                Some('\\') => Some('\\'),
                _ => None,
            };
            if let Some(escaped) = escaped {
                chars.next();
                decoded.push(escaped);
                continue;
            }
        }
        decoded.push(character);
    }
    decoded
}

fn resolve_executable(command: &str) -> Option<PathBuf> {
    if command.is_empty() || (!Path::new(command).is_absolute() && command.contains('/')) {
        return None;
    }
    which::which(command).ok()
}

fn locale_keys() -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| env::var(key).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    let (base, modifier) = locale.split_once('@').unwrap_or((&locale, ""));
    let base = base.split('.').next().unwrap_or(base);
    let language = base.split('_').next().unwrap_or(base);
    let mut keys = Vec::new();
    if !modifier.is_empty() {
        keys.push(format!("{base}@{modifier}"));
    }
    keys.push(base.to_owned());
    if base != language && !modifier.is_empty() {
        keys.push(format!("{language}@{modifier}"));
    }
    keys.push(language.to_owned());
    keys
}

fn localized(fields: &Fields, key: &str, locales: &[String]) -> Option<String> {
    locales
        .iter()
        .find_map(|locale| fields.get(&format!("{key}[{locale}]")))
        .or_else(|| fields.get(key))
        .filter(|value| !value.is_empty())
        .cloned()
}
