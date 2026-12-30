use std::{collections::HashMap, path::Path};

use parking_lot::Mutex;
use roxmltree::{Document, Node};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{LocalFree, HLOCAL},
        UI::Shell::CommandLineToArgvW,
    },
};

use super::{impact_reader, reports::Reports, target, Entry, Measurement, Snapshot};

static ELEVATED_REPORTS: Mutex<Option<Reports>> = Mutex::new(None);

pub(super) fn read_elevated() -> Result<(), String> {
    let reports = match Reports::current_user() {
        Ok(reports) if !reports.restricted && !reports.documents.is_empty() => reports,
        _ => impact_reader::request()?,
    };
    if reports.restricted && reports.documents.is_empty() {
        return Err("Windows denied the startup reader access to its reports.".into());
    }
    if reports.documents.is_empty() {
        return Err("Windows has no readable startup reports for this account.".into());
    }
    *ELEVATED_REPORTS.lock() = Some(reports);
    Ok(())
}

pub(super) fn apply(snapshot: &mut Snapshot) {
    {
        let cache = ELEVATED_REPORTS.lock();
        if let Some(reports) = cache.as_ref() {
            apply_reports(&mut snapshot.entries, reports);
            snapshot.impact_requires_access = reports.restricted;
            return;
        }
    }
    match Reports::current_user() {
        Ok(reports) => {
            snapshot.impact_requires_access = reports.restricted;
            apply_reports(&mut snapshot.entries, &reports);
        }
        Err(error) => {
            snapshot.impact_requires_access = error.kind() == std::io::ErrorKind::PermissionDenied;
        }
    }
}

#[derive(Eq, Hash, PartialEq)]
struct Command {
    image: String,
    arguments: Vec<String>,
}

#[derive(Default)]
struct Launches {
    unique: Option<Measurement>,
    shell: Option<Measurement>,
    count: usize,
    shell_count: usize,
}

impl Launches {
    fn record(&mut self, value: Measurement, shell_started: bool) {
        self.count += 1;
        self.unique = (self.count == 1).then_some(value);
        if shell_started {
            self.shell_count += 1;
            self.shell = (self.shell_count == 1).then_some(value);
        }
    }

    fn best(&self) -> Option<Measurement> {
        self.shell.or(self.unique)
    }
}

fn apply_reports(entries: &mut [Entry], reports: &Reports) {
    let signatures = entries
        .iter()
        .map(|entry| {
            command_identity(
                entry.command.as_deref()?,
                entry.path.as_deref().map(Path::new),
            )
        })
        .collect::<Vec<_>>();
    let images = entries
        .iter()
        .zip(&signatures)
        .map(|(entry, signature)| {
            entry
                .path
                .as_deref()
                .map(|path| normalize_path(Path::new(path)))
                .or_else(|| signature.as_ref().map(|command| command.image.clone()))
        })
        .collect::<Vec<_>>();
    let image_counts = count_keys(&images);
    let command_counts = count_keys(&signatures);
    let files = images
        .iter()
        .map(|image| image.as_deref().map(file_name))
        .collect::<Vec<_>>();
    let file_counts = count_keys(&files);

    for text in &reports.documents {
        let Ok(document) = Document::parse(text) else {
            continue;
        };
        let mut by_command = HashMap::<Command, Launches>::new();
        let mut by_image = HashMap::<String, Launches>::new();
        let mut by_unmapped_file = HashMap::<String, Launches>::new();
        for process in document
            .descendants()
            .filter(|node| node.has_tag_name("Process"))
        {
            let Some(sample) = read_sample(process) else {
                continue;
            };
            let recorded_name = process.attribute("Name").filter(|name| !name.is_empty());
            let recorded_image = recorded_name
                .map(Path::new)
                .filter(|path| target::local_path(path));
            let command = child_text(process, "CommandLine")
                .and_then(|command| command_identity(command, None));
            let image = command
                .as_ref()
                .map(|command| command.image.clone())
                .or_else(|| recorded_image.map(normalize_path));
            let Some(name) = image.as_deref().or(recorded_name).map(file_name) else {
                continue;
            };
            let parent = child_text(process, "ParentName")
                .map(file_name)
                .unwrap_or_default();
            // A child copy of the same executable is not a separate startup launch.
            if parent.eq_ignore_ascii_case(name) {
                continue;
            }
            let shell_started = parent.eq_ignore_ascii_case("explorer.exe")
                || parent.eq_ignore_ascii_case("userinit.exe");
            if let Some(image) = image {
                by_image
                    .entry(image)
                    .or_default()
                    .record(sample, shell_started);
            } else if let Some(file) = recorded_name.map(file_name) {
                by_unmapped_file
                    .entry(file.to_lowercase())
                    .or_default()
                    .record(sample, shell_started);
            }
            if let Some(command) = command {
                by_command
                    .entry(command)
                    .or_default()
                    .record(sample, shell_started);
            }
        }
        for (index, entry) in entries.iter_mut().enumerate() {
            if entry.measurement.is_some() {
                continue;
            }
            entry.measurement = signatures[index]
                .as_ref()
                .filter(|command| command_counts.get(*command) == Some(&1))
                .and_then(|command| by_command.get(command)?.best())
                .or_else(|| {
                    let image = images[index].as_ref()?;
                    if image_counts.get(image) != Some(&1) {
                        return None;
                    }
                    by_image.get(image)?.best()
                })
                .or_else(|| {
                    let file = files[index]?;
                    if file_counts.get(&file) != Some(&1) {
                        return None;
                    }
                    by_unmapped_file.get(file)?.best()
                });
        }
    }
}

fn count_keys<T: Eq + std::hash::Hash>(keys: &[Option<T>]) -> HashMap<&T, usize> {
    let mut counts = HashMap::new();
    for key in keys.iter().flatten() {
        *counts.entry(key).or_insert(0) += 1;
    }
    counts
}

fn child_text<'text>(node: Node<'text, '_>, field: &str) -> Option<&'text str> {
    node.children()
        .find(|node| node.has_tag_name(field))?
        .text()
        .map(str::trim)
}

fn read_sample(node: Node<'_, '_>) -> Option<Measurement> {
    Some(Measurement {
        cpu_us: read_counter(node, "CpuUsage", "us")?,
        disk_bytes: read_counter(node, "DiskUsage", "bytes")?,
    })
}

fn read_counter(node: Node<'_, '_>, field: &str, unit: &str) -> Option<u64> {
    let counter = node.children().find(|node| node.has_tag_name(field))?;
    if counter.attribute("Units")?.eq_ignore_ascii_case(unit) {
        counter.text()?.trim().parse().ok()
    } else {
        None
    }
}

fn command_identity(line: &str, hint: Option<&Path>) -> Option<Command> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let target = target::command_path(line, false);
    let path = hint
        .or(target.as_deref())
        .filter(|path| target::local_path(path))?;
    // Add quotes around a resolved unquoted executable before parsing Windows arguments.
    let quoted = target
        .as_ref()
        .and_then(|path| path.to_str())
        .and_then(|path| {
            let prefix = line.get(..path.len())?;
            prefix
                .eq_ignore_ascii_case(path)
                .then(|| format!("\"{path}\"{}", &line[path.len()..]))
        });
    let arguments = split_arguments(quoted.as_deref().unwrap_or(line))?;
    Some(Command {
        image: normalize_path(path),
        arguments,
    })
}

fn split_arguments(line: &str) -> Option<Vec<String>> {
    let input = HSTRING::from(line);
    let mut argc = 0;
    // CommandLineToArgvW returns a single allocation for the array and strings.
    unsafe {
        let raw = CommandLineToArgvW(&input, &mut argc);
        if raw.is_null() {
            return None;
        }
        let strings = std::slice::from_raw_parts(raw, argc as usize);
        let result = strings
            .iter()
            .skip(1)
            .map(|word| word.to_string().ok())
            .collect();
        let _ = LocalFree(Some(HLOCAL(raw.cast())));
        result
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn normalize_path(path: &Path) -> String {
    let path = path.to_string_lossy().replace('/', "\\");
    path.strip_prefix(r"\\?\")
        .or_else(|| path.strip_prefix(r"\??\"))
        .unwrap_or(&path)
        .to_lowercase()
}
