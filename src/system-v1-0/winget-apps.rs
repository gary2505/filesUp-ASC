use crate::{cancel::OpHandle, windows_scan::check_cancel};
use serde::Deserialize;
use std::{
    io::{Read, Seek, SeekFrom},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use winapi::um::winbase::{CREATE_NEW_CONSOLE, CREATE_NO_WINDOW};

const CAPTURE_LIMIT: u64 = 4 * 1024 * 1024;
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Match {
    pub local_id: String,
    pub package_id: String,
    pub installed: String,
    pub available: Option<String>,
    pub scope: Option<&'static str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Source {
    name: String,
    arg: String,
    identifier: String,
    trust_level: Vec<String>,
}

fn capture(exe: &Path, args: &[&str], handle: &OpHandle) -> Result<String, String> {
    check_cancel(handle)?;
    let mut output = tempfile::tempfile().map_err(|error| error.to_string())?;
    let mut child = Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(|error| error.to_string())?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let started = Instant::now();
    let status = loop {
        if let Err(reason) = check_cancel(handle).and_then(|()| {
            (started.elapsed() < CAPTURE_TIMEOUT)
                .then_some(())
                .ok_or("WinGet update check timed out.".to_owned())
        }) {
            // This child is a read-only inventory query. Never terminate installers here.
            let _ = child.kill();
            let _ = child.wait();
            return Err(reason);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(80)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.to_string());
            }
        }
    };
    if !status.success() {
        return Err(format!(
            "WinGet could not check the catalog (0x{:08X}).",
            status.code().unwrap_or_default() as u32
        ));
    }
    output
        .seek(SeekFrom::Start(0))
        .map_err(|error| error.to_string())?;
    let mut text = String::new();
    output
        .take(CAPTURE_LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    if text.len() as u64 > CAPTURE_LIMIT {
        return Err("WinGet returned too much application data.".into());
    }
    Ok(text)
}

fn approved_source(exe: &Path, handle: &OpHandle) -> Result<(), String> {
    let output = capture(
        exe,
        &[
            "source",
            "export",
            "--name",
            "winget",
            "--disable-interactivity",
        ],
        handle,
    )?;
    let source: Source = serde_json::from_str(output.trim_start_matches('\u{feff}').trim())
        .map_err(|_| "Could not verify the Windows Package Manager source.")?;
    if source.name != "winget"
        || source.arg != "https://cdn.winget.microsoft.com/cache"
        || source.identifier != "Microsoft.Winget.Source_8wekyb3d8bbwe"
        || !source.trust_level.iter().any(|level| level == "Trusted")
    {
        return Err("The default trusted WinGet source is unavailable.".into());
    }
    Ok(())
}

fn safe_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'+'))
}

#[derive(Default)]
struct Record {
    package_id: String,
    local_id: Option<String>,
    installed: Option<String>,
    available: Option<String>,
    scope: Option<&'static str>,
    upgrades: bool,
    ambiguous: bool,
}

impl Record {
    fn finish(self) -> Option<Match> {
        if self.ambiguous || (self.upgrades && self.available.is_none()) {
            return None;
        }
        Some(Match {
            package_id: self.package_id,
            local_id: self.local_id?.to_ascii_lowercase(),
            installed: self.installed?,
            available: self.available,
            scope: self.scope,
        })
    }
}

fn detail_header(line: &str, first: bool) -> Option<&str> {
    let numbered = line.strip_prefix('(').and_then(|line| {
        let (count, title) = line.split_once(") ")?;
        let (index, total) = count.split_once('/')?;
        index.parse::<usize>().ok()?;
        total.parse::<usize>().ok()?;
        Some(title)
    });
    // WinGet omits the (1/1) counter for a single matching application.
    // Only allow this form before a record, so upgrade rows remain version data.
    let title = numbered.or_else(|| first.then_some(line))?;
    let (_, package) = title.rsplit_once(" [")?;
    package.strip_suffix(']').filter(|value| safe_token(value))
}

fn parse_details(output: &str) -> Result<Vec<Match>, String> {
    let mut rows = Vec::new();
    let mut current: Option<Record> = None;
    let mut recognized = false;
    for line in output
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        if let Some(package_id) = detail_header(line, !recognized) {
            if let Some(record) = current.take().and_then(Record::finish) {
                rows.push(record);
            }
            current = Some(Record {
                package_id: package_id.into(),
                ..Record::default()
            });
            recognized = true;
            continue;
        }
        let Some(record) = &mut current else {
            continue;
        };
        if let Some(value) = line.strip_prefix("Local Identifier: ") {
            if value.starts_with(r"ARP\") || value.starts_with(r"MSIX\") {
                record.local_id = Some(value.into());
            }
        } else if let Some(value) = line.strip_prefix("Version: ") {
            if safe_token(value) && !value.eq_ignore_ascii_case("unknown") {
                record.installed = Some(value.into());
            }
        } else if let Some(scope) = line.strip_prefix("Installed Scope: ") {
            record.scope = match scope {
                "User" => Some("user"),
                "Machine" => Some("machine"),
                _ => None,
            };
        } else if line == "Available Upgrades:" {
            record.upgrades = true;
        } else if record.upgrades {
            if let Some(version) = line
                .strip_prefix("winget [")
                .and_then(|line| line.strip_suffix(']'))
                .filter(|version| safe_token(version))
            {
                if record.available.is_some() {
                    record.ambiguous = true;
                } else {
                    record.available = Some(version.into());
                }
            }
        }
    }
    if let Some(record) = current.and_then(Record::finish) {
        rows.push(record);
    }
    if !recognized && !output.contains("No installed package found matching input criteria") {
        return Err("This WinGet version did not return a recognizable package inventory.".into());
    }
    Ok(rows)
}

fn list(exe: &Path, extra: &[&str], handle: &OpHandle) -> Result<Vec<Match>, String> {
    let mut args = vec![
        "list",
        "--source",
        "winget",
        "--disable-interactivity",
        "--output-locale",
        "en-US",
        "--details",
    ];
    args.extend_from_slice(extra);
    parse_details(&capture(exe, &args, handle)?)
}

pub(super) fn updates(exe: &Path, handle: &OpHandle) -> Result<Vec<Match>, String> {
    approved_source(exe, handle)?;
    list(exe, &[], handle)
}

pub(super) fn verify<'a>(
    exe: &Path,
    entry: &'a Match,
    handle: &OpHandle,
) -> Result<Vec<&'a str>, String> {
    approved_source(exe, handle)?;
    let mut filter = vec!["--id", entry.package_id.as_str(), "--exact"];
    if let Some(scope) = entry.scope {
        filter.extend(["--scope", scope]);
    }
    let live = list(exe, &filter, handle)?;
    if live.len() != 1 || live.first() != Some(entry) {
        return Err(
            "This installed package changed since the scan. Scan again before continuing.".into(),
        );
    }
    Ok(filter)
}

pub(super) fn change(
    exe: &Path,
    entry: &Match,
    update: bool,
    handle: &OpHandle,
) -> Result<(), String> {
    let filter = verify(exe, entry, handle)?;
    let version = if update {
        entry
            .available
            .as_deref()
            .ok_or("No verified update is available for this application.")?
    } else {
        &entry.installed
    };
    check_cancel(handle)?;
    let mut command = Command::new(exe);
    command
        .creation_flags(CREATE_NEW_CONSOLE)
        .arg(if update { "upgrade" } else { "uninstall" })
        .args([
            "--source",
            "winget",
            "--interactive",
            "--disable-interactivity",
            "--version",
            version,
        ])
        .args(filter);
    let status = command.status().map_err(|error| error.to_string())?;
    if !status.success() {
        return Err(format!(
            "WinGet returned 0x{:08X}. The application may need attention in its installer.",
            status.code().unwrap_or_default() as u32
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exact_local_identities_and_catalog_versions() {
        let output = "(1/2) Foo [Vendor.Foo]\nVersion: 1.2\nLocal Identifier: ARP\\Machine\\X64\\Foo_is1\nInstalled Scope: Machine\nAvailable Upgrades:\n  winget [1.3]\n(2/2) Bar [Vendor.Bar]\nVersion: 6.0.0.0\nLocal Identifier: MSIX\\Vendor.Bar_6.0.0.0_x64\n";
        let rows = parse_details(output).unwrap();
        assert_eq!(rows[0].local_id, r"arp\machine\x64\foo_is1");
        assert_eq!(rows[0].available.as_deref(), Some("1.3"));
        assert_eq!(rows[0].scope, Some("machine"));
        assert_eq!(rows[1].available, None);
        let single = "Foo [Vendor.Foo]\nVersion: 1.2\nLocal Identifier: ARP\\Machine\\X64\\Foo_is1\nInstalled Scope: Machine\nAvailable Upgrades:\n  winget [1.3]\n";
        assert_eq!(parse_details(single).unwrap(), rows[..1]);
    }

    #[test]
    fn ignores_ambiguous_and_unrecognized_upgrades() {
        let duplicate = "(1/1) Foo [Vendor.Foo]\nVersion: 1.2\nLocal Identifier: ARP\\User\\X64\\Foo\nAvailable Upgrades:\n winget [1.3]\n winget [1.4]";
        assert!(parse_details(duplicate).unwrap().is_empty());
        assert!(parse_details("Name  Id  Version\nFoo  Vendor.Foo  1.2").is_err());
        assert!(!safe_token("--force"));
    }
}
