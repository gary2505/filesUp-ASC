// src-tauri/src/commands/os_integration.rs
use std::process::Command;
use tauri::command;

#[command]
pub async fn reveal_in_folder(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .args(["/select,", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-R", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        // Try different file managers
        let managers = ["nautilus", "dolphin", "thunar", "nemo"];
        let mut success = false;

        for manager in &managers {
            if Command::new(manager).arg(&path).spawn().is_ok() {
                success = true;
                break;
            }
        }

        if !success {
            // Fallback: open parent directory
            if let Some(parent) = std::path::Path::new(&path).parent() {
                Command::new("xdg-open")
                    .arg(parent)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    Ok(())
}

#[command]
pub async fn open_with_default_app(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        open_windows_item(std::ffi::OsStr::new(&path))?;
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[cfg(target_os = "windows")]
pub(crate) fn open_windows_item(item: &std::ffi::OsStr) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use winapi::um::{shellapi::ShellExecuteW, winuser::SW_SHOWNORMAL};

    let mut item: Vec<u16> = item.encode_wide().collect();
    if item.contains(&0) {
        return Err("Path contains a null character".into());
    }
    item.push(0);
    // Pass the item directly to Windows, without a command shell.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            item.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        return Err(format!("Windows could not open the item ({result})"));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CleanupBrowser {
    Edge,
    Chrome,
    Firefox,
}

#[cfg(target_os = "windows")]
impl CleanupBrowser {
    pub(crate) fn executable(self) -> Option<std::path::PathBuf> {
        use std::path::PathBuf;
        use winreg::{
            enums::{
                HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
            },
            RegKey,
        };

        let relative_path = match self {
            Self::Edge => r"Microsoft\Edge\Application\msedge.exe",
            Self::Chrome => r"Google\Chrome\Application\chrome.exe",
            Self::Firefox => r"Mozilla Firefox\firefox.exe",
        };
        let file_name = std::path::Path::new(relative_path).file_name()?;
        let key = format!(
            r"Software\Microsoft\Windows\CurrentVersion\App Paths\{}",
            file_name.to_string_lossy()
        );
        let registered = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .flat_map(|root| [KEY_WOW64_64KEY, KEY_WOW64_32KEY].map(|view| (root, view)))
            .filter_map(|(root, view)| {
                let entry = RegKey::predef(root)
                    .open_subkey_with_flags(&key, KEY_READ | view)
                    .ok()?;
                let value: String = entry.get_value("").ok()?;
                Some(PathBuf::from(value.trim().trim_matches('"')))
            });
        let install_paths = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(|base| PathBuf::from(base).join(relative_path));
        registered.chain(install_paths).find(|path| {
            path.is_absolute()
                && path
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case(file_name))
                && path.is_file()
        })
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SystemTool {
    Storage,
    TemporaryFiles,
    StartupApps,
}

#[command]
pub async fn open_system_tool(tool: SystemTool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::{ffi::OsStr, path::PathBuf};
        let destination = match tool {
            SystemTool::Storage => "ms-settings:storagesense",
            SystemTool::StartupApps => "ms-settings:startupapps",
            SystemTool::TemporaryFiles => {
                let disk_cleanup = std::env::var_os("SystemRoot")
                    .map(|root| PathBuf::from(root).join(r"System32\cleanmgr.exe"));
                if let Some(path) = disk_cleanup.filter(|path| path.is_absolute() && path.is_file())
                {
                    return open_windows_item(path.as_os_str());
                }
                "ms-settings:storagesense"
            }
        };
        open_windows_item(OsStr::new(destination))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = tool;
        Err("This system tool is available on Windows.".into())
    }
}

#[command]
pub async fn list_cleanup_browsers() -> Vec<CleanupBrowser> {
    #[cfg(target_os = "windows")]
    {
        [
            CleanupBrowser::Edge,
            CleanupBrowser::Chrome,
            CleanupBrowser::Firefox,
        ]
        .into_iter()
        .filter(|browser| browser.executable().is_some())
        .collect()
    }
    #[cfg(not(target_os = "windows"))]
    Vec::new()
}

#[command]
pub async fn open_cleanup_browser(browser: CleanupBrowser) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let path = browser
            .executable()
            .ok_or("The browser is no longer available.")?;
        open_windows_item(path.as_os_str())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = browser;
        Err("Browser cleanup shortcuts are available on Windows.".into())
    }
}
