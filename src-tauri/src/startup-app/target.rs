use std::{
    ffi::{c_void, OsString},
    io,
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null_mut, NonNull},
};

use windows::core::Interface as _;
use windows::{
    core::{w, GUID, HSTRING},
    Win32::{
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
            },
            Environment::ExpandEnvironmentStringsW,
            SystemInformation::{
                GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
                SYSTEM_INFO,
            },
        },
        UI::Shell::{
            IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DONT_VERIFY, SLGP_RAWPATH,
        },
    },
};

use super::FileStatus;

pub(super) fn has_32_bit_registry() -> bool {
    let mut info = SYSTEM_INFO::default();
    unsafe {
        GetNativeSystemInfo(&mut info);
        matches!(
            info.Anonymous.Anonymous.wProcessorArchitecture,
            PROCESSOR_ARCHITECTURE_AMD64 | PROCESSOR_ARCHITECTURE_ARM64
        )
    }
}

pub(super) fn known_folder(id: &GUID) -> windows::core::Result<PathBuf> {
    // SHGetKnownFolderPath allocates a null-terminated string with the COM allocator.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None)?;
        let path = PathBuf::from(OsString::from_wide(raw.as_wide()));
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(path)
    }
}

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub(super) fn shortcut_path(path: &Path) -> Option<PathBuf> {
    if !local_path(path) {
        return None;
    }
    // Read the stored target without asking Windows to resolve or launch the shortcut.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let _apartment = ComApartment;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        persist
            .Load(&HSTRING::from(path.as_os_str()), STGM_READ)
            .ok()?;
        let mut buffer = [0; 260];
        link.GetPath(&mut buffer, null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
        let len = buffer.iter().position(|&unit| unit == 0)?;
        if len == 0 {
            return None;
        }
        let raw = String::from_utf16_lossy(&buffer[..len]);
        Some(PathBuf::from(expand(&raw).unwrap_or(raw)))
    }
}

fn expand(value: &str) -> Option<String> {
    let input = HSTRING::from(value);
    // The API returns the required length including the terminator.
    let len = unsafe { ExpandEnvironmentStringsW(&input, None) };
    if len == 0 {
        return None;
    }
    let mut buffer = vec![0; len as usize];
    let written = unsafe { ExpandEnvironmentStringsW(&input, Some(&mut buffer)) };
    (written > 0 && written <= len)
        .then(|| String::from_utf16_lossy(&buffer[..written as usize - 1]))
}

pub(super) fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

pub(super) fn local_path(path: &Path) -> bool {
    path.is_absolute()
        && matches!(
            path.components().next(),
            Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        )
}

pub(super) fn command_path(command: &str, expandable: bool) -> Option<PathBuf> {
    let expanded = expandable.then(|| expand(command)).flatten();
    let command = expanded.as_deref().unwrap_or(command).trim();
    if command.is_empty() {
        return None;
    }
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted.split_once('"').map(|(path, _)| PathBuf::from(path));
    }

    // Unquoted executable paths can contain spaces. Check prefixes in Windows launch order
    // and retain the likely path for display if the executable is missing.
    let mut likely_path = None;
    for end in command
        .char_indices()
        .filter(|&(_, character)| character == ' ' || character == '\t')
        .map(|(index, _)| index)
        .chain(std::iter::once(command.len()))
    {
        let candidate = Path::new(command[..end].trim_end());
        if !local_path(candidate) {
            continue;
        }
        if has_extension(candidate, "exe") || has_extension(candidate, "com") {
            if candidate.is_file() {
                return Some(candidate.to_path_buf());
            }
            likely_path.get_or_insert_with(|| candidate.to_path_buf());
            break;
        }
        if candidate.extension().is_none() {
            let executable = candidate.with_extension("exe");
            if executable.is_file() {
                return Some(executable);
            }
        }
    }
    likely_path.or_else(|| command.split_whitespace().next().map(PathBuf::from))
}

pub(super) fn status(path: Option<&Path>) -> FileStatus {
    let Some(path) = path.filter(|path| local_path(path)) else {
        return FileStatus::Unresolved;
    };
    match path.metadata() {
        Ok(info) if info.is_file() => FileStatus::Available,
        Err(error) if error.kind() == io::ErrorKind::NotFound => FileStatus::Missing,
        _ => FileStatus::Unresolved,
    }
}

pub(super) fn version_strings(path: &Path) -> (Option<String>, Option<String>) {
    let filename = HSTRING::from(path.as_os_str());
    let size = unsafe { GetFileVersionInfoSizeW(&filename, None) };
    if size == 0 {
        return (None, None);
    }
    let mut data = vec![0u32; (size as usize).div_ceil(4)];
    let buffer = data.as_mut_ptr().cast();
    if unsafe { GetFileVersionInfoW(&filename, None, size, buffer) }.is_err() {
        return (None, None);
    }
    let mut translations = null_mut();
    let mut len = 0;
    let has_translations = unsafe {
        VerQueryValueW(
            buffer,
            w!(r"\VarFileInfo\Translation"),
            &mut translations,
            &mut len,
        )
        .as_bool()
    };
    let mut languages = Vec::new();
    if let Some(pointer) = NonNull::new(translations).filter(|_| has_translations) {
        for offset in 0..len as usize / 4 {
            let translation = unsafe {
                pointer
                    .cast::<[u16; 2]>()
                    .as_ptr()
                    .add(offset)
                    .read_unaligned()
            };
            languages.push(translation);
        }
    }
    languages.extend([[0x0409, 0x04b0], [0x0409, 0x04e4]]);
    let get = |key: &str| {
        languages.iter().find_map(|[language, codepage]| {
            let query = HSTRING::from(format!(
                r"\StringFileInfo\{language:04x}{codepage:04x}\{key}"
            ));
            version_string(buffer, &query)
        })
    };
    (get("CompanyName"), get("FileDescription"))
}

fn version_string(buffer: *const c_void, query: &HSTRING) -> Option<String> {
    let mut string = null_mut();
    let mut len = 0;
    if !unsafe { VerQueryValueW(buffer, query, &mut string, &mut len) }.as_bool() || len == 0 {
        return None;
    }
    // Windows returns a UTF-16 string within the version-information buffer.
    let units = unsafe {
        std::slice::from_raw_parts(NonNull::new(string)?.cast::<u16>().as_ptr(), len as usize)
    };
    let text = String::from_utf16_lossy(units)
        .trim_matches('\0')
        .trim()
        .to_owned();
    (!text.is_empty()).then_some(text)
}
