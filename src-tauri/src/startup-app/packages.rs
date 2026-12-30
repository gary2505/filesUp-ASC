use std::{
    collections::HashSet,
    path::{Component, Path, PathBuf},
};

use roxmltree::{Document, Node};
use windows::{core::HSTRING, ApplicationModel::Package, Win32::UI::Shell::SHLoadIndirectString};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

use super::{
    target, xml, Change, Entry, EntryKey, ExpectedStartupTarget, FileStatus, Snapshot, Source,
};
use crate::{
    packaged_startup_state::{self, Policy, TaskType},
    windows_packages::visit_user_packages,
};

const STATES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

struct Task {
    entry: Entry,
    state_path: String,
    kind: TaskType,
}

pub(super) fn append(snapshot: &mut Snapshot) {
    if let Err(error) = read_packages(snapshot) {
        snapshot.warnings.push(format!(
            "Could not read Windows packaged startup tasks: {error}"
        ));
    }
}

fn read_packages(snapshot: &mut Snapshot) -> windows::core::Result<()> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let policy = Policy::read();
    let mut seen = HashSet::new();
    visit_user_packages(|package| {
        if let Err(error) = read_package(&package, &root, &policy, None, |task| {
            if seen.insert(task.entry.key.name.to_ascii_lowercase()) {
                snapshot.entries.push(task.entry);
            }
        }) {
            let name = package.Id().and_then(|id| id.Name()).unwrap_or_default();
            snapshot
                .warnings
                .push(format!("Could not read startup tasks for {name}: {error}"));
        }
        true
    })
}

pub(super) fn set_enabled(
    key: EntryKey,
    enabled: bool,
    expected_target: Option<ExpectedStartupTarget>,
) -> Result<(Entry, Option<Change>), String> {
    let (family, id) = key
        .name
        .split_once('/')
        .ok_or("Invalid packaged startup task.")?;
    if !valid_component(family) || !valid_component(id) {
        return Err("Invalid packaged startup task.".into());
    }
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let policy = Policy::read();
    let mut task = None;
    let mut lookup_error = None;
    visit_user_packages(|package| {
        let matches = package
            .Id()
            .and_then(|identity| identity.FamilyName())
            .is_ok_and(|name| name.to_string().eq_ignore_ascii_case(family));
        if !matches {
            return true;
        }
        if let Err(error) = read_package(&package, &root, &policy, Some(id), |candidate| {
            task.get_or_insert(candidate);
        }) {
            lookup_error = Some(error.to_string());
        }
        task.is_none()
    })
    .map_err(|error| format!("Could not check the installed package: {error}"))?;
    let mut task = task.ok_or_else(|| {
        lookup_error.unwrap_or_else(|| "This packaged startup task is no longer registered.".into())
    })?;
    if expected_target.is_some_and(|expected| {
        expected.path != task.entry.path || expected.command != task.entry.command
    }) {
        return Err(
            "This startup entry changed. Review the refreshed entry before changing its setting."
                .into(),
        );
    }
    if !task.entry.can_change {
        return Err(
            "Windows does not expose a writable user setting for this packaged startup task."
                .into(),
        );
    }
    let changed = packaged_startup_state::write(&root, &task.state_path, task.kind, enabled)?;
    let (confirmed, can_change) =
        packaged_startup_state::inspect(&root, &task.state_path, Policy::read().allows(task.kind));
    if confirmed != Some(enabled) {
        return Err(
            "Windows did not confirm the packaged startup setting. Review the refreshed entry."
                .into(),
        );
    }
    task.entry.enabled = confirmed;
    task.entry.can_change = can_change;
    Ok((
        task.entry,
        changed.then_some(if enabled {
            Change::Enabled
        } else {
            Change::Disabled
        }),
    ))
}

fn valid_component(value: &str) -> bool {
    !matches!(value, "" | "." | "..") && !value.contains(['\\', '/', '\0'])
}

fn read_package(
    package: &Package,
    root: &RegKey,
    policy: &Policy,
    only_task: Option<&str>,
    mut append: impl FnMut(Task),
) -> Result<(), Box<dyn std::error::Error>> {
    if package.IsFramework().unwrap_or(false)
        || package.IsResourcePackage().unwrap_or(false)
        || package.IsBundle().unwrap_or(false)
    {
        return Ok(());
    }
    let identity = package.Id()?;
    let family = identity.FamilyName()?.to_string();
    if !valid_component(&family) {
        return Ok(());
    }
    let folder = PathBuf::from(package.InstalledPath()?.to_os_string());
    let manifest = xml::read(&folder.join("AppxManifest.xml"))?;
    let doc = Document::parse(&manifest)?;

    for extension in doc.descendants().filter(|node| is_startup_extension(*node)) {
        let application = extension
            .ancestors()
            .find(|node| node.has_tag_name("Application"));
        let kind = task_type(extension, application);
        let exe = extension
            .attribute("Executable")
            .or_else(|| application.and_then(|app| app.attribute("Executable")));
        let path = exe.and_then(|exe| installed_executable(&folder, exe));
        for task in extension
            .children()
            .filter(|node| node.has_tag_name("StartupTask"))
        {
            let Some(task_id) = task.attribute("TaskId") else {
                continue;
            };
            // Manifest identifiers are used as registry components, never as paths supplied by the UI.
            if !valid_component(task_id)
                || only_task.is_some_and(|id| !id.eq_ignore_ascii_case(task_id))
            {
                continue;
            }
            let state_path = format!(r"{STATES}\{family}\{task_id}");
            let (enabled, can_change) =
                packaged_startup_state::inspect(root, &state_path, policy.allows(kind));
            let path = path.as_deref();
            let file_status = if path.is_some() {
                target::status(path)
            } else {
                FileStatus::Available
            };
            let declared = task.attribute("DisplayName").unwrap_or_default();
            let label = resolved_name(declared, &identity.FullName()?.to_string())
                .or_else(|| {
                    package
                        .DisplayName()
                        .ok()
                        .map(|name| name.to_string())
                        .filter(|name| !name.is_empty())
                })
                .unwrap_or_else(|| task_id.to_owned());
            let parameters = task
                .attributes()
                .chain(extension.attributes())
                .find(|attribute| attribute.name() == "Parameters")
                .map_or("", |attribute| attribute.value());

            let entry = Entry {
                key: EntryKey {
                    source: Source::UserPackage,
                    name: format!("{family}/{task_id}"),
                },
                label,
                publisher: package
                    .PublisherDisplayName()
                    .ok()
                    .map(|name| name.to_string())
                    .filter(|name| !name.is_empty()),
                description: None,
                path: path.map(|path| path.to_string_lossy().into_owned()),
                file_status,
                location: format!(r"HKCU\{state_path}"),
                command: path.map(|path| {
                    format!("\"{}\" {parameters}", path.display())
                        .trim_end()
                        .to_owned()
                }),
                enabled,
                can_change,
                requires_administrator: false,
                measurement: None,
            };
            append(Task {
                entry,
                state_path,
                kind,
            });
        }
    }
    Ok(())
}

fn task_type(extension: Node<'_, '_>, application: Option<Node<'_, '_>>) -> TaskType {
    for node in std::iter::once(extension).chain(application) {
        for attribute in node.attributes() {
            match (attribute.name(), attribute.value()) {
                ("TrustLevel", "mediumIL")
                | ("EntryPoint", "Windows.FullTrustApplication")
                | ("RuntimeBehavior", "packagedClassicApp" | "win32App") => {
                    return TaskType::FullTrust
                }
                ("TrustLevel", "appContainer") | ("RuntimeBehavior", "windowsApp") => {
                    return TaskType::Uwp
                }
                _ => {}
            }
        }
        if node
            .tag_name()
            .namespace()
            .is_some_and(|uri| uri.contains("/desktop/"))
        {
            return TaskType::FullTrust;
        }
    }
    if extension
        .tag_name()
        .namespace()
        .is_some_and(|uri| uri.contains("/uap/"))
    {
        return TaskType::Uwp;
    }
    TaskType::Unknown
}

fn is_startup_extension(node: Node<'_, '_>) -> bool {
    node.has_tag_name("Extension")
        && node
            .attribute("Category")
            .is_some_and(|category| category.eq_ignore_ascii_case("windows.startupTask"))
}

fn installed_executable(folder: &Path, executable: &str) -> Option<PathBuf> {
    let relative = Path::new(executable);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    // Desktop bridge manifests can contain tokens such as $targetnametoken$.
    if !target::has_extension(relative, "exe") || executable.contains('$') {
        return None;
    }
    Some(folder.join(relative))
}

fn resolved_name(name: &str, package: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if !name.starts_with("ms-resource:") {
        return Some(name.to_owned());
    }
    let reference = HSTRING::from(format!("@{{{package}?{name}}}"));
    let mut buffer = [0u16; 512];
    unsafe { SHLoadIndirectString(&reference, &mut buffer, None).ok()? };
    let length = buffer.iter().position(|unit| *unit == 0)?;
    (length > 0).then(|| String::from_utf16_lossy(&buffer[..length]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::{
        enums::{KEY_QUERY_VALUE, KEY_SET_VALUE},
        transaction::Transaction,
    };

    #[test]
    #[ignore = "checks a live Windows packaged startup registration without changing it"]
    fn opens_a_live_user_editable_package_task() {
        let mut snapshot = Snapshot {
            entries: Vec::new(),
            warnings: Vec::new(),
            impact_requires_access: false,
        };
        read_packages(&mut snapshot).unwrap();
        let task = snapshot
            .entries
            .into_iter()
            .find(|entry| entry.can_change)
            .expect("an editable registered packaged startup task");
        assert!(task.enabled.is_some());
        let transaction = Transaction::new().unwrap();
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let path = task.location.strip_prefix(r"HKCU\").unwrap();
        let key = root
            .open_subkey_transacted_with_flags(path, &transaction, KEY_QUERY_VALUE | KEY_SET_VALUE)
            .unwrap();
        assert!(matches!(key.get_value::<u32, _>("State").unwrap(), 0..=2));
        drop(key);
        transaction.rollback().unwrap();
    }
}
