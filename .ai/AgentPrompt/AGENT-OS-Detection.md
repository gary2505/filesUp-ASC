# AI Agent Rules: OS Detection (Windows 10 / Windows 11 / Linux / macOS)

## Current State (audit 2026-11)

- Backend `src-tauri/src/lib.rs:122-136` `get_os_info()` returns only `os/arch/family` (`"windows"|"macos"|"linux"`). **Cannot distinguish Win10 vs Win11.**
- Frontend cache: `src/lib/stores/platform-store.ts` (`globalIsWindows()/globalIsMac()/globalIsLinux()`), initialized in `src/lib/app/main.ts:110,128`.
- **~10 modules bypass it** and sniff `navigator.userAgent/platform` themselves (inconsistent defaults).
- Dead duplicates: `src/lib/tauri/osInfo.ts` (unused), `get_system_info()` in `src-tauri/src/commands/mypc.rs:378` (no caller).
- No Windows build/version check exists anywhere.

## Rules

1. **Single source of truth**: Rust `get_os_info` → `platform-store.ts` cache. Never call `invoke('get_os_info')` elsewhere.
2. **Never sniff `navigator.userAgent` / `navigator.platform`** in new code. userAgent fallback for web-dev-preview allowed ONLY inside `platform-store.ts`.
3. **No Tauri plugins** — do NOT add `@tauri-apps/plugin-os` / `tauri-plugin-os`.
4. **No new dependencies.** Use `winreg` (already in `[target.'cfg(windows)'.dependencies]`).
5. **Windows 11 = build >= 22000** (`CurrentBuildNumber`). Registry `ProductName` is UNRELIABLE (upgraded Win11 reports "Windows 10") — never use it for version.
6. When touching a file with its own sniffer, replace with `platform-store` import. Sniffer list to migrate:
   - `src/lib/stores/pinned.store.ts:34` (`getOSKey`)
   - `src/lib/P2/NavigationHistory/pathUtils.ts:15` + identical P3 copy (`isWindows`)
   - `src/lib/shared/folderNameValidation.ts:102` (`detectRuntimeOS`)
   - `src/lib/services/NewItemService.ts:14`, `src/lib/services/known-folders.ts:252`
   - `src/lib/tauri/mypc.ts:172`, `src/lib/folderTree/contextMenu/pasteRenamePatterns.ts:22`
   - `src/lib/folderTree/properties/properties-dialog.svelte:246`, `src/lib/system/ux-controller/key-controller.ts:49`
   - `src/lib/shared/paths.ts:29` (keep only as fallback pattern reference)
7. Delete dead duplicates: `src/lib/tauri/osInfo.ts`, `get_system_info()` in `commands/mypc.rs` (+ its registration in `lib.rs:327`).
8. No Svelte runes; plain TS in stores.

## Rust — replace `lib.rs:122-136`

```rust
#[derive(Serialize)]
struct OsInfo {
    os: String,     // "windows", "macos", "linux"
    arch: String,   // "x86", "x86_64", "arm", "aarch64"
    family: String, // "unix", "windows"
    #[serde(rename = "winVer")]
    win_ver: String, // "windows11" | "windows10" | "" (non-Windows)
    build: u32,      // Windows build number (e.g. 26200), 0 elsewhere
    version: String, // Win: DisplayVersion "25H2" | macOS: "15.1" | Linux: PRETTY_NAME
}

#[tauri::command]
fn get_os_info() -> OsInfo {
    let (win_ver, build, version) = os_version_detail();
    OsInfo { os: OS.to_string(), arch: ARCH.to_string(), family: FAMILY.to_string(), win_ver, build, version }
}

/// Win11 rule: build >= 22000. ProductName is NOT reliable — do not use it.
#[cfg(windows)]
fn os_version_detail() -> (String, u32, String) {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    let (build, display) = (|| {
        let k = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", KEY_READ)
            .ok()?;
        let s: String = k.get_value("CurrentBuildNumber").ok()?;
        let build: u32 = s.trim().parse().unwrap_or(0);
        let display: String = k
            .get_value("DisplayVersion")
            .or_else(|_| k.get_value::<String, _>("ReleaseId"))
            .unwrap_or_default();
        Some((build, display))
    })()
    .unwrap_or((0, String::new()));

    let win_ver = if build >= 22000 { "windows11" } else if build > 0 { "windows10" } else { "" };
    (win_ver.to_string(), build, display)
}

#[cfg(target_os = "macos")]
fn os_version_detail() -> (String, u32, String) {
    let v = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    (String::new(), 0, v)
}

#[cfg(target_os = "linux")]
fn os_version_detail() -> (String, u32, String) {
    let v = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("PRETTY_NAME="))
                .map(|l| l["PRETTY_NAME=".len()..].trim_matches('"').to_string())
        })
        .unwrap_or_default();
    (String::new(), 0, v)
}
```

## TS — extend `src/lib/stores/platform-store.ts`

```ts
export interface OSInfo {
	os: string; // "windows", "macos", "linux"
	arch: string;
	family: string;
	winVer: string; // "windows11" | "windows10" | ""
	build: number; // Windows build (26200), 0 elsewhere
	version: string; // "25H2" | "15.1" | "Ubuntu 24.04 LTS"
}

export function globalIsWindows11(): boolean {
	return _osInfoCache?.winVer === 'windows11';
}
export function globalIsWindows10(): boolean {
	return _osInfoCache?.winVer === 'windows10';
}
/** "Windows 11" | "Windows 10" | "macOS" | "Linux" | "Unknown" */
export function globalOSLabel(): string {
	const i = _osInfoCache;
	if (!i) return 'Unknown';
	if (i.os === 'windows') return i.winVer === 'windows11' ? 'Windows 11' : 'Windows 10';
	if (i.os === 'macos') return 'macOS';
	if (i.os === 'linux') return 'Linux';
	return i.os;
}
```

## Test (this machine: Windows 11, build 26200)

`get_os_info()` → `{ os: "windows", arch: "x86_64", family: "windows", winVer: "windows11", build: 26200, version: "25H2" }`
Boundary: build 21999 → `windows10`, 22000 → `windows11`.
