use std::io;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use winreg::{
    enums::{KEY_CREATE_SUB_KEY, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_64KEY, REG_BINARY},
    RegKey, RegValue,
};

const WRITE_STATE: u32 = KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY;

pub(super) fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

// Keep the existing marker family and leave unknown Windows states untouched.
pub(super) fn marker(key: Option<&RegKey>, name: &str) -> io::Result<Option<u8>> {
    let Some(value) = key
        .map(|key| optional(key.get_raw_value(name)))
        .transpose()?
        .flatten()
    else {
        return Ok(Some(2));
    };
    Ok(match value.bytes.as_slice() {
        [marker @ (2 | 3 | 6 | 7), 0, 0, 0, ..]
            if value.vtype == REG_BINARY && value.bytes.len() == 12 =>
        {
            Some(*marker)
        }
        _ => None,
    })
}

pub(super) fn can_write(root: &RegKey, path: &str) -> bool {
    write_access(root, path).is_ok()
}

pub(super) fn write_access(root: &RegKey, path: &str) -> io::Result<()> {
    match optional(root.open_subkey_with_flags(path, WRITE_STATE))? {
        Some(_) => Ok(()),
        None => {
            // A missing approval key is normal before the first change. Probe
            // the nearest existing parent without creating registry keys.
            let mut parent = path;
            while let Some((next, _)) = parent.rsplit_once('\\') {
                match optional(
                    root.open_subkey_with_flags(next, KEY_CREATE_SUB_KEY | KEY_WOW64_64KEY),
                )? {
                    Some(_) => return Ok(()),
                    None => parent = next,
                }
            }
            Err(io::Error::from(io::ErrorKind::NotFound))
        }
    }
}

#[derive(Debug)]
pub(super) struct WriteError {
    pub message: String,
    pub access_denied: bool,
}

impl WriteError {
    fn before_write(error: io::Error) -> Self {
        let access_denied = error.kind() == io::ErrorKind::PermissionDenied;
        Self {
            message: error.to_string(),
            access_denied,
        }
    }
}

impl From<&str> for WriteError {
    fn from(message: &str) -> Self {
        Self {
            message: message.into(),
            access_denied: false,
        }
    }
}

pub(super) fn write(
    root: &RegKey,
    path: &str,
    name: &str,
    enabled: bool,
    expected: Option<u8>,
) -> Result<bool, WriteError> {
    let approval = match optional(root.open_subkey_with_flags(path, WRITE_STATE)) {
        Ok(Some(key)) => Ok(key),
        Ok(None) => root
            .create_subkey_with_flags(path, WRITE_STATE)
            .map(|(key, _)| key),
        Err(error) => Err(error),
    }
    .map_err(WriteError::before_write)?;
    let current_marker = marker(Some(&approval), name)
        .map_err(|_| WriteError::from("Windows could not read the sign-in setting."))?
        .ok_or("Windows reported an unrecognized sign-in setting for this entry.")?;
    if (current_marker % 2 == 0) == enabled {
        return Ok(false);
    }
    if expected.is_some_and(|marker| current_marker != marker) {
        return Err("The sign-in setting changed. Refresh the startup list.".into());
    }

    let mut bytes = vec![0; 12];
    bytes[0] = (current_marker & !1) | u8::from(!enabled);
    if !enabled {
        let time = unsafe { GetSystemTimeAsFileTime() };
        bytes[4..8].copy_from_slice(&time.dwLowDateTime.to_le_bytes());
        bytes[8..12].copy_from_slice(&time.dwHighDateTime.to_le_bytes());
    }
    approval
        .set_raw_value(
            name,
            &RegValue {
                bytes: bytes.clone(),
                vtype: REG_BINARY,
            },
        )
        .map_err(WriteError::before_write)?;
    let confirmed = approval.get_raw_value(name).map_err(|_| {
        WriteError::from("Windows did not confirm the sign-in setting. Refresh the startup list.")
    })?;
    if confirmed.vtype != REG_BINARY || confirmed.bytes != bytes {
        return Err(
            "Windows did not confirm the sign-in setting. Refresh the startup list.".into(),
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::enums::HKEY_CURRENT_USER;

    struct TestKey(String);
    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.0);
        }
    }

    #[test]
    fn verifies_enable_and_disable_in_an_isolated_windows_registry_key() {
        let fixture = TestKey(format!(
            r"Software\FilesUp-startup-test-{}",
            uuid::Uuid::new_v4()
        ));
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let (root, _) = user.create_subkey(&fixture.0).unwrap();
        let path = r"Fixture\Approval";
        root.create_subkey("Fixture").unwrap();
        assert!(can_write(&root, path));
        assert!(optional(root.open_subkey(path)).unwrap().is_none());
        assert!(write(&root, path, "Test app", false, Some(2)).unwrap());
        let key = root.open_subkey_with_flags(path, WRITE_STATE).unwrap();
        let disabled = key.get_raw_value("Test app").unwrap();
        assert_eq!(&disabled.bytes[..4], &[3, 0, 0, 0]);
        assert!(disabled.bytes[4..].iter().any(|&byte| byte != 0));
        assert!(!write(&root, path, "Test app", false, Some(2)).unwrap());
        assert_eq!(key.get_raw_value("Test app").unwrap().bytes, disabled.bytes);
        assert!(write(&root, path, "Test app", true, Some(7)).is_err());
        assert!(write(&root, path, "Test app", true, Some(3)).unwrap());
        assert_eq!(marker(Some(&key), "Test app").unwrap(), Some(2));

        let mut unknown = vec![0; 12];
        unknown[0] = 15;
        key.set_raw_value(
            "Test app",
            &RegValue {
                bytes: unknown.clone(),
                vtype: REG_BINARY,
            },
        )
        .unwrap();
        assert!(write(&root, path, "Test app", false, None).is_err());
        assert_eq!(key.get_raw_value("Test app").unwrap().bytes, unknown);
    }

    #[test]
    #[ignore = "reads the current Windows startup inventory without changing it"]
    fn reads_live_startup_entries() {
        let snapshot = crate::startup_app::windows_inventory();
        assert!(!snapshot.entries.is_empty());
        assert!(snapshot.entries.iter().any(|entry| entry.enabled.is_some()));
    }
}
