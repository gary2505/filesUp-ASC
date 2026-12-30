use crate::{
    cancel::OpHandle, cleanup_files::local_path, windows_packages::visit_user_packages,
    windows_scan::check_cancel,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use windows::{
    core::HSTRING,
    ApplicationModel::{Package, PackageSignatureKind},
    Win32::System::Environment::ExpandEnvironmentStringsW,
};
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
    RegKey,
};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const APP_INSTALLER: &str = "Microsoft.DesktopAppInstaller_8wekyb3d8bbwe";

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum AppKind {
    Desktop,
    Packaged,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InstalledApp {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
    pub estimated_bytes: Option<u64>,
    pub location: Option<String>,
    pub icon_path: Option<String>,
    pub website: Option<String>,
    pub kind: AppKind,
    #[serde(skip)]
    pub local_identifiers: Vec<String>,
    #[serde(skip)]
    pub family: Option<String>,
    #[serde(skip)]
    pub uninstall_blocked: bool,
}

#[derive(Default)]
pub(super) struct Inventory {
    pub apps: Vec<InstalledApp>,
    pub winget: Option<PathBuf>,
    pub warnings: Vec<String>,
}

fn text(value: String) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn reg_text(key: &RegKey, value: &str) -> Option<String> {
    text(key.get_value(value).ok()?)
}

fn expand_path(value: &str) -> Option<PathBuf> {
    if !value.contains('%') {
        return Some(PathBuf::from(value));
    }
    let input = HSTRING::from(value);
    let length = unsafe { ExpandEnvironmentStringsW(&input, None) };
    if length == 0 || length > 32768 {
        return None;
    }
    let mut output = vec![0u16; length as usize];
    let written = unsafe { ExpandEnvironmentStringsW(&input, Some(&mut output)) };
    (written > 0 && written <= length)
        .then(|| PathBuf::from(String::from_utf16_lossy(&output[..written as usize - 1])))
}

fn display_path(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    Some(path.strip_prefix(r"\\?\").unwrap_or(path).to_owned())
}

fn icon_file(value: &str) -> Option<PathBuf> {
    let raw = if let Some(quoted) = value.strip_prefix('"') {
        quoted.split_once('"')?.0
    } else {
        value
            .rsplit_once(',')
            .filter(|(_, suffix)| suffix.trim().parse::<i32>().is_ok())
            .map_or(value, |(path, _)| path)
    };
    let path = expand_path(raw.trim())?;
    let extension = path.extension()?.to_str()?;
    if !["exe", "dll", "ico"]
        .iter()
        .any(|kind| extension.eq_ignore_ascii_case(kind))
    {
        return None;
    }
    let found = local_path(&path).ok()?;
    found.is_file().then_some(found)
}

fn website(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.into())
}

fn desktop_app(key: &RegKey, name: &str, scope: &str, architecture: &str) -> Option<InstalledApp> {
    if key
        .get_value::<u32, _>("SystemComponent")
        .unwrap_or_default()
        != 0
        || reg_text(key, "ParentKeyName").is_some()
        || reg_text(key, "ReleaseType").is_some_and(|kind| {
            ["Update", "Hotfix", "Security Update"]
                .iter()
                .any(|update| kind.eq_ignore_ascii_case(update))
        })
    {
        return None;
    }
    let label = reg_text(key, "DisplayName")?;
    let icon = reg_text(key, "DisplayIcon").and_then(|value| icon_file(&value));
    let location = reg_text(key, "InstallLocation")
        .and_then(|value| expand_path(value.trim_matches('"')))
        .and_then(|path| local_path(&path).ok())
        .filter(|path| path.is_dir());
    let identifier = format!(r"ARP\{scope}\{architecture}\{name}");
    let mut local_identifiers = vec![identifier.to_ascii_lowercase()];
    // WinGet calls the same native registry view either X64 or ARM64 on Windows on Arm.
    if architecture == "X64" {
        local_identifiers.push(format!(r"ARP\{scope}\ARM64\{name}").to_ascii_lowercase());
    }
    Some(InstalledApp {
        id: identifier.to_ascii_lowercase(),
        name: label,
        version: reg_text(key, "DisplayVersion"),
        publisher: reg_text(key, "Publisher"),
        description: reg_text(key, "Comments"),
        estimated_bytes: key
            .get_value::<u32, _>("EstimatedSize")
            .ok()
            .map(u64::from)
            .or_else(|| key.get_value::<u64, _>("EstimatedSize").ok())
            .filter(|size| *size > 0)
            .map(|size| size.saturating_mul(1024)),
        location: location.as_deref().and_then(display_path),
        icon_path: icon.as_deref().and_then(display_path),
        website: reg_text(key, "URLInfoAbout").and_then(|url| website(&url)),
        kind: AppKind::Desktop,
        local_identifiers,
        family: None,
        uninstall_blocked: key.get_value::<u32, _>("NoRemove").unwrap_or_default() != 0,
    })
}

fn package_app(package: &Package) -> Option<InstalledApp> {
    if package.IsFramework().unwrap_or(false)
        || package.IsResourcePackage().unwrap_or(false)
        || package.IsBundle().unwrap_or(false)
    {
        return None;
    }
    // An app-list entry distinguishes runnable packages from runtimes and dependencies.
    let entries = package.GetAppListEntries().ok()?;
    let info = entries.GetAt(0).ok()?.DisplayInfo().ok()?;
    let id = package.Id().ok()?;
    let family = id.FamilyName().ok()?.to_string();
    let full_name = id.FullName().ok()?.to_string();
    let version = id.Version().ok()?;
    let identifier = format!(r"MSIX\{full_name}").to_ascii_lowercase();
    let name = info
        .DisplayName()
        .ok()
        .and_then(|display| text(display.to_string()))
        .or_else(|| {
            package
                .DisplayName()
                .ok()
                .and_then(|display| text(display.to_string()))
        })?;
    let location = package
        .InstalledPath()
        .ok()
        .map(|path| PathBuf::from(path.to_os_string()));
    Some(InstalledApp {
        id: identifier.clone(),
        name,
        version: Some(format!(
            "{}.{}.{}.{}",
            version.Major, version.Minor, version.Build, version.Revision
        )),
        publisher: package
            .PublisherDisplayName()
            .ok()
            .and_then(|publisher| text(publisher.to_string())),
        description: info
            .Description()
            .ok()
            .and_then(|description| text(description.to_string())),
        estimated_bytes: None,
        location: location.as_deref().and_then(display_path),
        icon_path: None,
        website: None,
        kind: AppKind::Packaged,
        local_identifiers: vec![identifier],
        family: Some(family),
        uninstall_blocked: package
            .SignatureKind()
            .is_ok_and(|kind| kind == PackageSignatureKind::System),
    })
}

pub(super) fn collect(handle: &OpHandle) -> Result<Inventory, String> {
    let mut inventory = Inventory::default();
    for (root, scope) in [(HKEY_LOCAL_MACHINE, "Machine"), (HKEY_CURRENT_USER, "User")] {
        for (view, architecture) in [(KEY_WOW64_64KEY, "X64"), (KEY_WOW64_32KEY, "X86")] {
            let parent =
                match RegKey::predef(root).open_subkey_with_flags(UNINSTALL, KEY_READ | view) {
                    Ok(key) => key,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(_) => {
                        inventory.warnings.push(format!(
                            "Could not read the {scope} {architecture} application registry."
                        ));
                        continue;
                    }
                };
            for name in parent.enum_keys().flatten() {
                check_cancel(handle)?;
                let Ok(key) = parent.open_subkey_with_flags(&name, KEY_READ | view) else {
                    continue;
                };
                let Some(app) = desktop_app(&key, &name, scope, architecture) else {
                    continue;
                };
                // The per-user uninstall registry can be shared between WOW64 views.
                let same_key = format!(r"ARP\{scope}\X64\{name}").to_ascii_lowercase();
                if let Some(existing) = inventory.apps.iter_mut().find(|existing| {
                    existing.id == same_key
                        && existing.name == app.name
                        && existing.version == app.version
                        && existing.location == app.location
                }) {
                    existing.local_identifiers.extend(app.local_identifiers);
                } else {
                    inventory.apps.push(app);
                }
            }
        }
    }
    let packaged = visit_user_packages(|package| {
        if check_cancel(handle).is_err() {
            return false;
        }
        let verified_installer = package
            .Id()
            .and_then(|id| id.FamilyName())
            .is_ok_and(|name| name == APP_INSTALLER);
        let signed_installer = package.SignatureKind().is_ok_and(|kind| {
            matches!(
                kind,
                PackageSignatureKind::Store | PackageSignatureKind::System
            )
        });
        if verified_installer && signed_installer && !package.IsDevelopmentMode().unwrap_or(true) {
            inventory.winget = package
                .InstalledPath()
                .ok()
                .map(|path| PathBuf::from(path.to_os_string()).join("winget.exe"))
                .filter(|path| path.is_absolute() && path.is_file());
        }
        if let Some(app) = package_app(&package) {
            inventory.apps.push(app);
        }
        true
    });
    check_cancel(handle)?;
    if packaged.is_err() {
        inventory
            .warnings
            .push("Could not read the current user's packaged applications.".into());
    }
    inventory.apps.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then(left.id.cmp(&right.id))
    });
    inventory.apps.dedup_by(|left, right| left.id == right.id);
    Ok(inventory)
}
