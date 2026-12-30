use super::{impact_reader, sources, EntryKey};
use crate::{cancel::OpHandle, windows_scan::check_cancel};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use windows::Win32::System::SystemInformation::GetTickCount64;

pub(super) const ARGUMENT: &str = "--change-machine-startup";
const APPROVAL_WINDOW_MS: u64 = 180_000;
const MAX_ARGUMENT: usize = 30_000;

#[derive(Deserialize, Serialize)]
struct Request {
    key: EntryKey,
    fingerprint: [u8; 32],
    marker: u8,
    enabled: bool,
    expires: u64,
}

pub(super) fn request(
    key: &EntryKey,
    fingerprint: [u8; 32],
    marker: u8,
    enabled: bool,
    handle: &OpHandle,
) -> Result<bool, String> {
    check_cancel(handle)?;
    let request = Request {
        key: EntryKey {
            source: key.source,
            name: key.name.clone(),
        },
        fingerprint,
        marker,
        enabled,
        expires: ticks().saturating_add(APPROVAL_WINDOW_MS),
    };
    let encoded =
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&request).map_err(|error| error.to_string())?);
    if encoded.len() > MAX_ARGUMENT {
        return Err(
            "This startup entry is too long to send for Windows administrator approval.".into(),
        );
    }
    impact_reader::request_machine_change(&encoded, handle)
}

pub(super) fn apply(encoded: &str) -> Result<bool, String> {
    if encoded.len() > MAX_ARGUMENT {
        return Err("Invalid all-users startup request.".into());
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| "Invalid all-users startup request.")?;
    let request: Request =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid all-users startup request.")?;
    let now = ticks();
    if request.expires <= now || request.expires - now > APPROVAL_WINDOW_MS {
        return Err("Windows administrator approval for this startup change expired.".into());
    }
    sources::apply_machine_change(
        &request.key,
        request.fingerprint,
        request.marker,
        request.enabled,
    )
}

fn ticks() -> u64 {
    unsafe { GetTickCount64() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup_app::Source;

    #[test]
    fn admin_helper_rejects_unrelated_sources_and_expired_requests() {
        let mut request = Request {
            key: EntryKey {
                source: Source::UserRun,
                name: "FilesUp Test".into(),
            },
            fingerprint: [0; 32],
            marker: 2,
            enabled: false,
            expires: ticks() + APPROVAL_WINDOW_MS,
        };
        let encode =
            |request: &Request| URL_SAFE_NO_PAD.encode(serde_json::to_vec(request).unwrap());
        assert!(apply(&encode(&request)).unwrap_err().contains("all-users"));
        request.key.source = Source::MachineFolder;
        request.key.name = r"..\not-a-startup-item.lnk".into();
        assert!(apply(&encode(&request))
            .unwrap_err()
            .contains("Invalid startup entry"));
        request.expires = 0;
        assert!(apply(&encode(&request)).unwrap_err().contains("expired"));
    }
}
