use std::{
    ffi::OsString,
    fs, io,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};
use winreg::{
    enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY, REG_EXPAND_SZ, REG_SZ,
    },
    RegKey, RegValue,
};

use super::{
    machine_change, target, Change, Entry, EntryKey, ExpectedStartupTarget, Snapshot, Source,
};
use crate::startup_approval::{self, marker as approval_marker, optional};
use crate::{cancel::OpHandle, windows_scan::check_cancel};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

impl Source {
    fn machine(self) -> bool {
        matches!(
            self,
            Self::MachineRun | Self::MachineRun32 | Self::MachineFolder
        )
    }

    fn user(self) -> bool {
        matches!(self, Self::UserRun | Self::UserFolder)
    }

    fn folder(self) -> bool {
        matches!(self, Self::UserFolder | Self::MachineFolder)
    }

    fn root(self) -> RegKey {
        RegKey::predef(if self.user() {
            HKEY_CURRENT_USER
        } else {
            HKEY_LOCAL_MACHINE
        })
    }

    fn run_view(self) -> u32 {
        if matches!(self, Self::MachineRun32) {
            KEY_WOW64_32KEY
        } else {
            KEY_WOW64_64KEY
        }
    }

    fn approval_path(self) -> String {
        let subkey = match self {
            Self::MachineRun32 => "Run32",
            Self::UserFolder | Self::MachineFolder => "StartupFolder",
            _ => "Run",
        };
        format!(r"{APPROVED}\{subkey}")
    }

    fn approval_key(self) -> io::Result<Option<RegKey>> {
        optional(
            self.root()
                .open_subkey_with_flags(self.approval_path(), KEY_READ | KEY_WOW64_64KEY),
        )
    }

    fn startup_folder(self) -> windows::core::Result<PathBuf> {
        target::known_folder(if self.user() {
            &FOLDERID_Startup
        } else {
            &FOLDERID_CommonStartup
        })
    }

    fn scope(self) -> &'static str {
        match self {
            Self::UserRun => "Current user registry",
            Self::MachineRun => "All users registry",
            Self::MachineRun32 => "All users 32-bit registry",
            Self::UserFolder => "Current user Startup folder",
            Self::MachineFolder => "All users Startup folder",
            _ => "startup source",
        }
    }

    fn registry_location(self) -> String {
        match self {
            Self::UserRun => format!(r"HKCU\{RUN}"),
            Self::MachineRun32 => {
                r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run".into()
            }
            _ => format!(r"HKLM\{RUN}"),
        }
    }
}

fn run_entry(
    source: Source,
    name: String,
    value: &RegValue,
    enabled: Option<bool>,
) -> Option<Entry> {
    if !matches!(value.vtype, REG_SZ | REG_EXPAND_SZ) {
        return None;
    }
    let command = String::from_utf16_lossy(
        &value
            .bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|&unit| unit != 0)
            .collect::<Vec<_>>(),
    );
    let path = target::command_path(&command, value.vtype == REG_EXPAND_SZ);
    Some(make_entry(
        EntryKey { source, name },
        enabled,
        path,
        source.registry_location(),
        Some(command),
    ))
}

fn folder_entry(source: Source, file: PathBuf, name: String, enabled: Option<bool>) -> Entry {
    let path = if target::has_extension(&file, "lnk") {
        target::shortcut_path(&file)
    } else {
        Some(file.clone())
    };
    make_entry(
        EntryKey { source, name },
        enabled,
        path,
        file.to_string_lossy().into_owned(),
        None,
    )
}

fn make_entry(
    key: EntryKey,
    enabled: Option<bool>,
    path: Option<PathBuf>,
    location: String,
    command: Option<String>,
) -> Entry {
    let file_status = target::status(path.as_deref());
    let (publisher, description) = match (&file_status, path.as_deref()) {
        (super::FileStatus::Available, Some(path)) => target::version_strings(path),
        _ => (None, None),
    };
    let label = if key.source.folder() && target::has_extension(Path::new(&key.name), "lnk") {
        key.name[..key.name.len() - 4].to_owned()
    } else if key.name.trim().is_empty() {
        description
            .clone()
            .unwrap_or_else(|| "Unnamed startup entry".to_owned())
    } else if !key.source.folder()
        && key.name.rsplit_once(['-', '_']).is_some_and(|(_, suffix)| {
            suffix.len() >= 8 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    {
        // Some apps append a generated identifier to the Run value name.
        description.clone().unwrap_or_else(|| key.name.clone())
    } else {
        key.name.clone()
    };
    Entry {
        key,
        label,
        publisher,
        description,
        path: path.map(|path| path.to_string_lossy().into_owned()),
        file_status,
        location,
        command,
        enabled,
        can_change: enabled.is_some(),
        requires_administrator: false,
        measurement: None,
    }
}

pub(super) fn list() -> Snapshot {
    let mut snapshot = Snapshot {
        entries: Vec::new(),
        warnings: Vec::new(),
        impact_requires_access: false,
    };
    for source in [
        Source::UserRun,
        Source::MachineRun,
        Source::MachineRun32,
        Source::UserFolder,
        Source::MachineFolder,
    ] {
        if matches!(source, Source::MachineRun32) && !target::has_32_bit_registry() {
            continue;
        }
        if let Err(error) = list_source(source, &mut snapshot) {
            snapshot
                .warnings
                .push(format!("Could not read {}: {error}", source.scope()));
        }
    }
    snapshot
}

fn list_source(source: Source, snapshot: &mut Snapshot) -> Result<(), String> {
    let approval = source.approval_key();
    let access = startup_approval::write_access(&source.root(), &source.approval_path());
    if let Err(error) = &approval {
        snapshot.warnings.push(format!(
            "Could not read sign-in settings for {}: {error}",
            source.scope()
        ));
    }
    let enabled_for = |name: &str| {
        approval
            .as_ref()
            .ok()
            .and_then(|key| approval_marker(key.as_ref(), name).ok().flatten())
            .map(|marker| marker % 2 == 0)
    };
    let mut append = |mut entry: Entry| {
        entry.requires_administrator = entry.can_change
            && source.machine()
            && access
                .as_ref()
                .is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied);
        entry.can_change &= access.is_ok() || entry.requires_administrator;
        snapshot.entries.push(entry);
    };

    if source.folder() {
        let folder = source.startup_folder().map_err(|error| error.to_string())?;
        if let Some(files) = optional(fs::read_dir(&folder)).map_err(|error| error.to_string())? {
            for file in files {
                let file = file.map_err(|error| error.to_string())?;
                let name = file.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("desktop.ini") || file.path().is_dir() {
                    continue;
                }
                let enabled = enabled_for(&name);
                append(folder_entry(source, file.path(), name, enabled));
            }
        }
    } else if let Some(key) = optional(
        source
            .root()
            .open_subkey_with_flags(RUN, KEY_READ | source.run_view()),
    )
    .map_err(|error| error.to_string())?
    {
        for value in key.enum_values() {
            let (name, value) = value.map_err(|error| error.to_string())?;
            let enabled = enabled_for(&name);
            if let Some(entry) = run_entry(source, name, &value, enabled) {
                append(entry);
            }
        }
    }
    Ok(())
}

fn check_folder_name(name: &str) -> bool {
    matches!(
        Path::new(name).components().next(),
        Some(std::path::Component::Normal(value)) if value == name
    ) && !name.eq_ignore_ascii_case("desktop.ini")
        && !name.contains([':', '\0'])
}

pub(super) fn set_enabled(
    key: EntryKey,
    enabled: bool,
    expected_target: Option<ExpectedStartupTarget>,
    handle: &OpHandle,
) -> Result<(Entry, Option<Change>), String> {
    let EntryKey { source, name } = key;
    validate_source(source, &name)?;
    let marker = read_marker(source, &name)?;
    let before = Some(marker % 2 == 0);
    let (mut entry, fingerprint) = if source.folder() {
        let file = source
            .startup_folder()
            .map_err(|error| error.to_string())?
            .join(&name);
        if !file.is_file() {
            return Err("This startup item is no longer in the Startup folder.".into());
        }
        let fingerprint = source
            .machine()
            .then(|| folder_fingerprint(&file))
            .transpose()?;
        (folder_entry(source, file, name, before), fingerprint)
    } else {
        let value = run_value(source, &name)?;
        let fingerprint = source.machine().then(|| run_fingerprint(&value));
        let entry = run_entry(source, name, &value, before)
            .ok_or("This startup entry is no longer supported.")?;
        (entry, fingerprint)
    };
    if expected_target
        .is_some_and(|expected| expected.path != entry.path || expected.command != entry.command)
    {
        return Err(
            "This startup entry changed. Review the refreshed entry before changing its setting."
                .into(),
        );
    }
    if before == Some(enabled) {
        let access = startup_approval::write_access(&source.root(), &source.approval_path());
        entry.requires_administrator = source.machine()
            && access
                .as_ref()
                .is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied);
        entry.can_change = access.is_ok() || entry.requires_administrator;
        return Ok((entry, None));
    }
    check_cancel(handle)?;
    let update = startup_approval::write(
        &source.root(),
        &source.approval_path(),
        &entry.key.name,
        enabled,
        Some(marker),
    );
    let changed = match (update, fingerprint) {
        (Ok(changed), _) => changed,
        (Err(error), Some(fingerprint)) if error.access_denied => {
            let changed =
                machine_change::request(&entry.key, fingerprint, marker, enabled, handle)?;
            if (read_marker(source, &entry.key.name)? % 2 == 0) != enabled {
                return Err("Windows did not confirm the all-users startup setting. Refresh the startup list.".into());
            }
            entry.requires_administrator = true;
            changed
        }
        (Err(error), _) => {
            return Err(format!(
                "Windows could not update the sign-in setting: {}",
                error.message
            ))
        }
    };
    entry.enabled = Some(enabled);
    Ok((
        entry,
        changed.then_some(if enabled {
            Change::Enabled
        } else {
            Change::Disabled
        }),
    ))
}

fn validate_source(source: Source, name: &str) -> Result<(), String> {
    if !matches!(
        source,
        Source::UserRun
            | Source::MachineRun
            | Source::MachineRun32
            | Source::UserFolder
            | Source::MachineFolder
    ) {
        return Err("This startup source is read-only in FilesUp.".into());
    }
    if name.contains('\0') || (source.folder() && !check_folder_name(name)) {
        return Err("Invalid startup entry name.".into());
    }
    if matches!(source, Source::MachineRun32) && !target::has_32_bit_registry() {
        return Err("The 32-bit startup registry is unavailable.".into());
    }
    Ok(())
}

fn read_marker(source: Source, name: &str) -> Result<u8, String> {
    let approval = source.approval_key().map_err(|error| error.to_string())?;
    approval_marker(approval.as_ref(), name)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Windows reported an unrecognized sign-in setting for this entry.".into())
}

fn run_value(source: Source, name: &str) -> Result<RegValue, String> {
    let key = source
        .root()
        .open_subkey_with_flags(RUN, KEY_READ | source.run_view())
        .map_err(|error| format!("Could not open the startup entry: {error}"))?;
    key.get_raw_value(name)
        .map_err(|error| format!("Could not read the startup entry: {error}"))
}

fn run_fingerprint(value: &RegValue) -> [u8; 32] {
    let mut digest = blake3::Hasher::new();
    digest.update(&(value.vtype.clone() as u32).to_le_bytes());
    digest.update(&value.bytes);
    *digest.finalize().as_bytes()
}

fn folder_fingerprint(file: &Path) -> Result<[u8; 32], String> {
    let metadata = fs::symlink_metadata(file)
        .map_err(|error| format!("Could not inspect the Startup folder entry: {error}"))?;
    if metadata.is_dir() {
        return Err("This startup item is no longer a file.".into());
    }
    let mut digest = blake3::Hasher::new();
    for unit in file.as_os_str().encode_wide() {
        digest.update(&unit.to_le_bytes());
    }
    for property in [
        metadata.creation_time(),
        metadata.last_write_time(),
        metadata.file_size(),
    ] {
        digest.update(&property.to_le_bytes());
    }
    Ok(*digest.finalize().as_bytes())
}

pub(super) fn apply_machine_change(
    key: &EntryKey,
    fingerprint: [u8; 32],
    marker: u8,
    enabled: bool,
) -> Result<bool, String> {
    let source = key.source;
    if !source.machine() {
        return Err("Administrator approval only applies to all-users startup entries.".into());
    }
    validate_source(source, &key.name)?;
    // Check only the startup registration. The elevated helper never resolves
    // shortcuts, expands commands, loads app metadata, or launches the app.
    let current = if source.folder() {
        let file = source
            .startup_folder()
            .map_err(|error| error.to_string())?
            .join(&key.name);
        folder_fingerprint(&file)?
    } else {
        let value = run_value(source, &key.name)?;
        if !matches!(value.vtype, REG_SZ | REG_EXPAND_SZ) {
            return Err("This startup entry is no longer supported.".into());
        }
        run_fingerprint(&value)
    };
    if current != fingerprint {
        return Err(
            "This startup entry changed while Windows requested approval. Refresh and try again."
                .into(),
        );
    }
    startup_approval::write(
        &source.root(),
        &source.approval_path(),
        &key.name,
        enabled,
        Some(marker),
    )
    .map_err(|error| {
        format!(
            "Windows could not update the all-users sign-in setting: {}",
            error.message
        )
    })
}

pub(super) fn add(path: String, name: String) -> Result<Entry, String> {
    let name = name.trim();
    if name.is_empty() || name.encode_utf16().count() > 120 || name.chars().any(char::is_control) {
        return Err("Enter an app name between 1 and 120 characters.".into());
    }
    let executable = Path::new(&path);
    if path.contains(['"', '\0'])
        || !target::local_path(executable)
        || !target::has_extension(executable, "exe")
        || !executable.is_file()
    {
        return Err("Choose an existing local Windows executable (.exe).".into());
    }
    let command = format!("\"{path}\"");
    if command.encode_utf16().count() > 260 {
        return Err("The executable path is too long for a Windows Run entry.".into());
    }

    let source = Source::UserRun;
    let approval = source.approval_key().map_err(|error| error.to_string())?;
    if approval_marker(approval.as_ref(), name).map_err(|error| error.to_string())? != Some(2) {
        return Err(
            "A Windows sign-in setting already uses this name. Choose a different name.".into(),
        );
    }
    let (run, _) = source
        .root()
        .create_subkey_with_flags(RUN, KEY_READ | KEY_SET_VALUE | source.run_view())
        .map_err(|error| error.to_string())?;
    if optional(run.get_raw_value(name))
        .map_err(|error| error.to_string())?
        .is_some()
    {
        return Err("A startup entry already uses this name. Choose a different name.".into());
    }
    run.set_value(name, &OsString::from(&command))
        .map_err(|error| format!("Could not add the startup entry: {error}"))?;
    let mut entry = make_entry(
        EntryKey {
            source,
            name: name.to_owned(),
        },
        Some(true),
        Some(executable.to_path_buf()),
        source.registry_location(),
        Some(command),
    );
    entry.can_change = startup_approval::can_write(&source.root(), &source.approval_path());
    Ok(entry)
}
