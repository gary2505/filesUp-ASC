use crate::startup_approval::optional;
use std::io;
use winreg::{
    enums::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE},
    transaction::Transaction,
    RegKey,
};

const STATE: &str = "State";
const ENABLED_ONCE: &str = "UserEnabledStartupOnce";
const WRITE: u32 = KEY_QUERY_VALUE | KEY_SET_VALUE;
const POLICY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";

#[derive(Clone, Copy)]
pub(super) enum TaskType {
    FullTrust,
    Uwp,
    Unknown,
}

pub(super) struct Policy {
    full_trust: bool,
    uwp: bool,
}

impl Policy {
    pub fn read() -> Self {
        let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
        match optional(machine.open_subkey_with_flags(POLICY, KEY_QUERY_VALUE)) {
            Ok(key) => Self {
                full_trust: policy_allows(
                    key.as_ref(),
                    "SupportFullTrustStartupTasks",
                    "EnableFullTrustStartupTasks",
                ),
                uwp: policy_allows(
                    key.as_ref(),
                    "SupportUwpStartupTasks",
                    "EnableUwpStartupTasks",
                ),
            },
            Err(_) => Self {
                full_trust: false,
                uwp: false,
            },
        }
    }

    pub fn allows(&self, kind: TaskType) -> bool {
        match kind {
            TaskType::FullTrust => self.full_trust,
            TaskType::Uwp => self.uwp,
            TaskType::Unknown => self.full_trust && self.uwp,
        }
    }
}

fn policy_allows(key: Option<&RegKey>, support: &str, enable: &str) -> bool {
    key.is_none_or(|key| {
        matches!(
            optional(key.get_value::<u32, _>(support)),
            Ok(None | Some(1))
        ) && matches!(
            optional(key.get_value::<u32, _>(enable)),
            Ok(None | Some(2))
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Disabled,
    DisabledByUser,
    Enabled,
    DisabledByPolicy,
    EnabledByPolicy,
}

impl State {
    fn read(key: &RegKey) -> io::Result<Self> {
        match key.get_value::<u32, _>(STATE)? {
            0 => Ok(Self::Disabled),
            1 => Ok(Self::DisabledByUser),
            2 => Ok(Self::Enabled),
            3 => Ok(Self::DisabledByPolicy),
            4 => Ok(Self::EnabledByPolicy),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unknown packaged startup state",
            )),
        }
    }

    fn enabled(self) -> bool {
        matches!(self, Self::Enabled | Self::EnabledByPolicy)
    }

    fn user_controlled(self) -> bool {
        matches!(self, Self::Disabled | Self::DisabledByUser | Self::Enabled)
    }
}

fn consent(key: &RegKey) -> io::Result<Option<u32>> {
    let value = optional(key.get_value::<u32, _>(ENABLED_ONCE))?;
    if matches!(value, None | Some(0 | 1)) {
        Ok(value)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unknown packaged startup consent value",
        ))
    }
}

pub(super) fn inspect(root: &RegKey, path: &str, policy_allows: bool) -> (Option<bool>, bool) {
    let Ok(key) = root.open_subkey_with_flags(path, KEY_QUERY_VALUE) else {
        return (None, false);
    };
    let Ok(state) = State::read(&key) else {
        return (None, false);
    };
    let writable = policy_allows
        && state.user_controlled()
        && consent(&key).is_ok()
        && root.open_subkey_with_flags(path, WRITE).is_ok();
    (Some(state.enabled()), writable)
}

pub(super) fn write(
    root: &RegKey,
    path: &str,
    kind: TaskType,
    enabled: bool,
) -> Result<bool, String> {
    if !Policy::read().allows(kind) {
        return Err("Windows policy manages this packaged startup task.".into());
    }
    write_user_state(root, path, enabled)
}

fn write_user_state(root: &RegKey, path: &str, enabled: bool) -> Result<bool, String> {
    let transaction = Transaction::new().map_err(|error| error.to_string())?;
    // Only edit an existing, registered task. Both values are committed
    // together when the user enables the task from the FilesUp switch.
    let key = root
        .open_subkey_transacted_with_flags(path, &transaction, WRITE)
        .map_err(|error| {
            format!("Windows could not open this packaged startup setting for editing: {error}")
        })?;
    let state = State::read(&key)
        .map_err(|error| format!("Could not read the packaged startup state: {error}"))?;
    if !state.user_controlled() {
        return Err("Windows policy manages this packaged startup task.".into());
    }
    let user_enabled_once = consent(&key).map_err(|error| error.to_string())?;
    if state.enabled() == enabled {
        return Ok(false);
    }

    if enabled && user_enabled_once != Some(1) {
        key.set_value(ENABLED_ONCE, &1u32)
            .map_err(|error| error.to_string())?;
    }
    let next = if enabled { 2u32 } else { 1u32 };
    key.set_value(STATE, &next)
        .map_err(|error| error.to_string())?;
    drop(key);
    transaction
        .commit()
        .map_err(|error| format!("Could not save the packaged startup setting: {error}"))?;

    let confirmed = root
        .open_subkey_with_flags(path, KEY_QUERY_VALUE)
        .map_err(|error| error.to_string())?;
    if confirmed.get_value::<u32, _>(STATE).ok() != Some(next)
        || (enabled && consent(&confirmed).ok().flatten() != Some(1))
    {
        return Err(
            "Windows did not confirm the packaged startup setting. Review the refreshed entry."
                .into(),
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::enums::HKEY_CURRENT_USER;

    struct Fixture(String);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.0);
        }
    }

    #[test]
    fn toggles_existing_tasks_and_preserves_policy_and_unknown_states() {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let fixture = Fixture(format!(
            r"Software\Classes\FilesUp-packaged-startup-test-{}",
            uuid::Uuid::new_v4()
        ));
        assert!(write_user_state(&root, &fixture.0, true).is_err());
        assert!(optional(root.open_subkey(&fixture.0)).unwrap().is_none());
        let (key, _) = root.create_subkey(&fixture.0).unwrap();
        key.set_value(STATE, &0u32).unwrap();
        key.set_value("OtherValue", &42u32).unwrap();
        assert_eq!(inspect(&root, &fixture.0, true), (Some(false), true));
        assert!(write_user_state(&root, &fixture.0, true).unwrap());
        assert_eq!(State::read(&key).unwrap(), State::Enabled);
        assert_eq!(consent(&key).unwrap(), Some(1));
        assert!(!write_user_state(&root, &fixture.0, true).unwrap());
        assert!(write_user_state(&root, &fixture.0, false).unwrap());
        assert_eq!(State::read(&key).unwrap(), State::DisabledByUser);
        assert_eq!(consent(&key).unwrap(), Some(1));
        assert_eq!(key.get_value::<u32, _>("OtherValue").unwrap(), 42);
        for state in [3u32, 4, 99] {
            key.set_value(STATE, &state).unwrap();
            assert!(!inspect(&root, &fixture.0, true).1);
            assert!(write_user_state(&root, &fixture.0, true).is_err());
            assert!(write_user_state(&root, &fixture.0, false).is_err());
            assert_eq!(key.get_value::<u32, _>(STATE).unwrap(), state);
        }
        key.set_value(STATE, &0u32).unwrap();
        key.set_value(ENABLED_ONCE, &6u32).unwrap();
        assert!(!inspect(&root, &fixture.0, true).1);
        assert!(write_user_state(&root, &fixture.0, true).is_err());
        assert_eq!(State::read(&key).unwrap(), State::Disabled);
    }
}
