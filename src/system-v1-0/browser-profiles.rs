use crate::{cleanup_files::local_path, commands::os_integration::CleanupBrowser};
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Serialize)]
pub(super) struct ProfileLabel {
    pub id: String,
    pub name: String,
}

pub(super) struct Profile {
    pub label: ProfileLabel,
    pub directory: PathBuf,
    pub caches: Vec<PathBuf>,
}

#[derive(Serialize)]
pub struct BrowserProfiles {
    browser: CleanupBrowser,
    profiles: Vec<ProfileLabel>,
}

fn chromium_profiles(browser: CleanupBrowser, local: &Path) -> Vec<Profile> {
    let relative = if browser == CleanupBrowser::Chrome {
        r"Google\Chrome\User Data"
    } else {
        r"Microsoft\Edge\User Data"
    };
    let Ok(root) = local_path(&local.join(relative)) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut profiles = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str() else {
            continue;
        };
        let profile_name = if id == "Default" {
            "Default profile"
        } else if id
            .strip_prefix("Profile ")
            .is_some_and(|number| number.parse::<u32>().is_ok())
        {
            id
        } else {
            continue;
        };
        let Ok(directory) = local_path(&entry.path()) else {
            continue;
        };
        if !directory.is_dir() {
            continue;
        }
        let caches = ["Cache", "Code Cache", "GPUCache"]
            .into_iter()
            .map(|name| directory.join(name))
            .collect();
        profiles.push(Profile {
            label: ProfileLabel {
                id: id.into(),
                name: profile_name.into(),
            },
            directory,
            caches,
        });
    }
    profiles
}

fn firefox_names(config: &str) -> HashMap<String, String> {
    let mut names = HashMap::new();
    for section in config
        .split('[')
        .filter(|section| section.starts_with("Profile"))
    {
        let mut path = None;
        let mut name = None;
        for line in section.lines() {
            if let Some(value) = line.trim().strip_prefix("Path=Profiles/") {
                path = Some(value);
            }
            if let Some(value) = line.trim().strip_prefix("Name=") {
                name = Some(value);
            }
        }
        if let (Some(path), Some(name)) = (path, name) {
            names.insert(path.to_owned(), name.to_owned());
        }
    }
    names
}

fn firefox_profiles(local: &Path) -> Vec<Profile> {
    let Some(config) = dirs::config_dir() else {
        return Vec::new();
    };
    let firefox = config.join(r"Mozilla\Firefox");
    let Ok(firefox) = local_path(&firefox) else {
        return Vec::new();
    };
    let names = local_path(&firefox.join("profiles.ini"))
        .and_then(fs::read_to_string)
        .ok()
        .map(|config| firefox_names(&config))
        .unwrap_or_default();
    let Ok(entries) = local_path(&firefox.join("Profiles")).and_then(fs::read_dir) else {
        return Vec::new();
    };
    let mut profiles = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str() else {
            continue;
        };
        let Ok(directory) = local_path(&entry.path()) else {
            continue;
        };
        if !directory.is_dir() || (!names.contains_key(id) && !directory.join("prefs.js").is_file())
        {
            continue;
        }
        let profile_name = names
            .get(id)
            .filter(|name| !name.is_empty())
            .map_or(id, String::as_str);
        let local_profile = local.join(r"Mozilla\Firefox\Profiles").join(id);
        // Cache entries are disposable. Leave the Firefox cache index and every profile database alone.
        let mut caches = vec![
            local_profile.join(r"cache2\entries"),
            directory.join(r"cache2\entries"),
        ];
        caches.dedup();
        profiles.push(Profile {
            label: ProfileLabel {
                id: id.into(),
                name: profile_name.into(),
            },
            directory,
            caches,
        });
    }
    profiles
}

pub(super) fn profiles(browser: CleanupBrowser) -> Vec<Profile> {
    let Some(local) = dirs::data_local_dir() else {
        return Vec::new();
    };
    let mut profiles = match browser {
        CleanupBrowser::Chrome | CleanupBrowser::Edge => chromium_profiles(browser, &local),
        CleanupBrowser::Firefox => firefox_profiles(&local),
    };
    profiles.sort_by(|left, right| left.label.id.cmp(&right.label.id));
    profiles
}

#[tauri::command]
pub async fn list_browser_profiles() -> Result<Vec<BrowserProfiles>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        [
            CleanupBrowser::Chrome,
            CleanupBrowser::Edge,
            CleanupBrowser::Firefox,
        ]
        .into_iter()
        .filter(|browser| browser.executable().is_some())
        .map(|browser| BrowserProfiles {
            browser,
            profiles: profiles(browser)
                .into_iter()
                .map(|profile| profile.label)
                .collect(),
        })
        .collect()
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn open_browser_privacy_settings(
    browser: CleanupBrowser,
    profile_id: Option<String>,
) -> Result<(), String> {
    let executable = browser
        .executable()
        .ok_or("The browser is no longer available.")?;
    let profile = profile_id
        .map(|id| {
            profiles(browser)
                .into_iter()
                .find(|profile| profile.label.id == id)
                .ok_or("The selected browser profile is no longer available.")
        })
        .transpose()?;
    let mut command = Command::new(executable);
    if let Some(profile) = profile {
        if browser == CleanupBrowser::Firefox {
            command.arg("-profile").arg(profile.directory);
        } else {
            command.arg(format!("--profile-directory={}", profile.label.id));
        }
    }
    let page = match browser {
        CleanupBrowser::Chrome => "chrome://settings/clearBrowserData",
        CleanupBrowser::Edge => "edge://settings/clearBrowserData",
        CleanupBrowser::Firefox => "about:preferences#privacy",
    };
    command
        .arg(page)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}
