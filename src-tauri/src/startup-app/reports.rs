use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::{self, File},
    io::{self, Read},
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use windows::{
    core::{Owned, PWSTR},
    Win32::{
        Foundation::{LocalFree, HANDLE, HLOCAL},
        Security::{
            Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser, TOKEN_QUERY,
            TOKEN_USER,
        },
        System::{
            SystemInformation::GetSystemWindowsDirectoryW,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
};

use super::{target, xml};

const MAX_REPORTS: usize = 5;
const MAX_REPORT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Reports {
    pub(super) documents: Vec<String>,
    pub(super) restricted: bool,
}

impl Reports {
    pub(super) fn current_user() -> io::Result<Self> {
        Self::for_process(unsafe { GetCurrentProcess() })
    }

    // The caller supplies a live process handle. No SID, directory or filename comes from IPC.
    pub(super) fn for_process(process: HANDLE) -> io::Result<Self> {
        let sid = process_sid(process)?;
        let folder = report_folder()?;
        let (paths, directory_restricted) = candidates(&folder, &sid);
        let mut reports = Self::default();
        let mut logs = Vec::new();
        for path in paths {
            match File::open(path) {
                Ok(file) => {
                    let metadata = file.metadata()?;
                    if metadata.is_file() && metadata.len() <= MAX_REPORT_BYTES {
                        logs.push((metadata.modified().ok(), file));
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    reports.restricted = true;
                }
                Err(error) => return Err(error),
            }
        }
        logs.sort_unstable_by_key(|(time, _)| std::cmp::Reverse(*time));
        for (_, file) in logs.into_iter().take(MAX_REPORTS) {
            let mut bytes = Vec::new();
            file.take(MAX_REPORT_BYTES + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 <= MAX_REPORT_BYTES {
                if let Ok(document) = xml::decode(&bytes) {
                    reports.documents.push(document);
                }
            }
        }
        reports.restricted |= reports.documents.is_empty() && directory_restricted;
        Ok(reports)
    }
}

fn candidates(folder: &std::path::Path, sid: &str) -> (BTreeSet<PathBuf>, bool) {
    let mut paths = BTreeSet::new();
    let mut restricted = false;
    for (directory, prefix) in [
        (folder.to_path_buf(), format!("{sid}_")),
        (folder.join(sid), String::new()),
    ] {
        let names = std::iter::once("StartupInfo.xml".to_owned())
            .chain((0..=5).map(|index| format!("StartupInfo{index}.xml")));
        // A known report can be readable by name even when Windows denies listing its directory.
        paths.extend(names.map(|name| directory.join(format!("{prefix}{name}"))));
        let prefix = format!("{prefix}startupinfo").to_ascii_lowercase();
        match fs::read_dir(directory) {
            Ok(files) => paths.extend(files.flatten().filter_map(|file| {
                let name = file.file_name().to_str()?.to_ascii_lowercase();
                let index = name.strip_prefix(&prefix)?.strip_suffix(".xml")?;
                (index.bytes().all(|byte| byte.is_ascii_digit())).then(|| file.path())
            })),
            Err(error) => restricted |= error.kind() == io::ErrorKind::PermissionDenied,
        }
    }
    (paths, restricted)
}

fn report_folder() -> io::Result<PathBuf> {
    let system_dir = if cfg!(target_pointer_width = "32") && target::has_32_bit_registry() {
        "Sysnative"
    } else {
        "System32"
    };
    Ok(windows_directory()?
        .join(system_dir)
        .join(r"WDI\LogFiles\StartupInfo"))
}

pub(super) fn windows_directory() -> io::Result<PathBuf> {
    let mut buffer = [0u16; 260];
    let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut buffer)) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(io::Error::other(
            "Could not locate the Windows system directory.",
        ));
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..length])))
}

fn process_sid(process: HANDLE) -> windows::core::Result<String> {
    unsafe {
        let mut handle = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut handle)?;
        let token = Owned::new(handle);
        let mut length = 0;
        let query = GetTokenInformation(*token, TokenUser, None, 0, &mut length);
        if (length as usize) < size_of::<TOKEN_USER>() {
            return Err(query.err().unwrap_or_else(windows::core::Error::from_win32));
        }
        // TOKEN_USER contains a pointer to its SID inside this aligned allocation.
        let mut buffer = vec![0usize; (length as usize).div_ceil(size_of::<usize>())];
        let data = buffer.as_mut_ptr().cast();
        GetTokenInformation(*token, TokenUser, Some(data), length, &mut length)?;
        let user = &*data.cast::<TOKEN_USER>();
        let mut raw = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut raw)?;
        let text = raw
            .to_string()
            .map_err(|_| windows::core::Error::from_win32());
        let _ = LocalFree(Some(HLOCAL(raw.0.cast())));
        text
    }
}
