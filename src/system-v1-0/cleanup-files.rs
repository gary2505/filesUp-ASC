use crate::{cancel::OpHandle, windows_scan::check_cancel};
use std::{
    ffi::OsString,
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};
use walkdir::{DirEntry, WalkDir};
use winapi::um::{
    fileapi::{
        GetFileInformationByHandle, GetFinalPathNameByHandleW, SetFileInformationByHandle,
        FILE_DISPOSITION_INFO,
    },
    minwinbase::FileDispositionInfo,
    winbase::FILE_FLAG_OPEN_REPARSE_POINT,
    winnt::{
        DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_READ_DATA, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    },
};

#[derive(PartialEq, Eq)]
struct FileStamp {
    volume: u32,
    file_id: u64,
    created: u64,
    modified: u64,
    bytes: u64,
}

pub(super) struct Candidate {
    path: PathBuf,
    stamp: FileStamp,
}

pub(super) fn reparse(metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn drive_letter(component: Option<Component<'_>>) -> Option<u8> {
    match component {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter),
            _ => None,
        },
        _ => None,
    }
}

// Reject redirected cleanup roots and check every ancestor before walking.
pub(super) fn local_path(path: &Path) -> io::Result<PathBuf> {
    let mut requested = path.components();
    let drive = drive_letter(requested.next());
    if !path.is_absolute() || drive.is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a local drive path",
        ));
    }
    for ancestor in path.ancestors() {
        if reparse(&fs::symlink_metadata(ancestor)?) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Redirected path",
            ));
        }
    }
    let canonical = fs::canonicalize(path)?;
    let mut resolved = canonical.components();
    // Canonicalization must keep the same location even if an ancestor changed
    // after the metadata checks. The verbatim drive prefix may differ.
    if drive_letter(resolved.next()) != drive
        || requested.clone().count() != resolved.clone().count()
        || !requested
            .zip(resolved)
            .all(|(left, right)| left.as_os_str().eq_ignore_ascii_case(right.as_os_str()))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Redirected path",
        ));
    }
    Ok(canonical)
}

fn opened_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = [0u16; 512];
    let length = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle().cast(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    if length < buffer.len() {
        return Ok(OsString::from_wide(&buffer[..length]).into());
    }
    let mut buffer = vec![0u16; length];
    let length = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle().cast(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(OsString::from_wide(&buffer[..length]).into())
}

fn open_candidate(path: &Path, for_deletion: bool) -> io::Result<(File, FileStamp)> {
    let (access, share) = if for_deletion {
        (FILE_READ_ATTRIBUTES | DELETE, FILE_SHARE_READ)
    } else {
        (
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        )
    };
    open_checked(path, access, share)
}

fn open_checked(path: &Path, access: u32, share: u32) -> io::Result<(File, FileStamp)> {
    let file = OpenOptions::new()
        .access_mode(access)
        .share_mode(share)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    // Check the opened file before using the handle for cleanup or comparison.
    let mut info = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || info.nNumberOfLinks != 1
        || opened_path(&file)? != path
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "File changed or is linked",
        ));
    }
    let combine = |high, low| (u64::from(high) << 32) | u64::from(low);
    let stamp = FileStamp {
        volume: info.dwVolumeSerialNumber,
        file_id: combine(info.nFileIndexHigh, info.nFileIndexLow),
        created: combine(
            info.ftCreationTime.dwHighDateTime,
            info.ftCreationTime.dwLowDateTime,
        ),
        modified: combine(
            info.ftLastWriteTime.dwHighDateTime,
            info.ftLastWriteTime.dwLowDateTime,
        ),
        bytes: combine(info.nFileSizeHigh, info.nFileSizeLow),
    };
    Ok((file, stamp))
}

fn remove_candidate(candidate: &Candidate) -> io::Result<()> {
    let (file, current) = open_candidate(&candidate.path, true)?;
    if current != candidate.stamp {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "File changed since the scan",
        ));
    }
    let mut disposition = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    let success = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle().cast(),
            FileDispositionInfo,
            (&mut disposition as *mut FILE_DISPOSITION_INFO).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

impl Candidate {
    pub(super) fn probe(path: PathBuf) -> io::Result<(File, Self)> {
        let (file, stamp) = open_candidate(&path, false)?;
        Ok((file, Self { path, stamp }))
    }

    pub(super) fn bytes(&self) -> u64 {
        self.stamp.bytes
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn open_for_scan(path: PathBuf) -> io::Result<(File, Self)> {
        let (file, stamp) = open_checked(
            &path,
            FILE_READ_DATA | FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ,
        )?;
        Ok((file, Self { path, stamp }))
    }

    pub(super) fn compared_file(&self, allow_recycle: bool) -> io::Result<File> {
        let share = FILE_SHARE_READ | if allow_recycle { FILE_SHARE_DELETE } else { 0 };
        let (file, stamp) = open_checked(&self.path, FILE_READ_DATA | FILE_READ_ATTRIBUTES, share)?;
        if stamp != self.stamp {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "File changed since the scan",
            ));
        }
        Ok(file)
    }

    pub(super) fn verify_path(&self, file: &File) -> io::Result<()> {
        if opened_path(file)? != self.path || local_path(&self.path)? != self.path {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "File moved since verification",
            ));
        }
        let (_, stamp) = open_candidate(&self.path, false)?;
        if stamp != self.stamp {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "File changed since the scan",
            ));
        }
        Ok(())
    }

    pub(super) fn remove(&self) -> io::Result<()> {
        remove_candidate(self)
    }
}

pub(super) fn walk_files(
    root: &Path,
    handle: &OpHandle,
    exclude: impl Fn(&DirEntry) -> bool,
    mut visit: impl FnMut(Result<(DirEntry, Metadata), walkdir::Error>),
) -> Result<(), String> {
    let files = WalkDir::new(root)
        .follow_links(false)
        .follow_root_links(false)
        .into_iter()
        .filter_entry(|entry| {
            !exclude(entry)
                && entry
                    .metadata()
                    .map_or(true, |metadata| !reparse(&metadata))
        });
    for entry in files {
        check_cancel(handle)?;
        match entry {
            Ok(entry) if entry.file_type().is_file() => match entry.metadata() {
                Ok(metadata) if !reparse(&metadata) => visit(Ok((entry, metadata))),
                Err(error) => visit(Err(error)),
                _ => {}
            },
            Err(error) => visit(Err(error)),
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn database_files<'a>(
    profile: &'a Path,
    filename: &'a str,
) -> impl Iterator<Item = (PathBuf, io::Result<Metadata>)> + 'a {
    ["", "-wal", "-shm", "-journal"]
        .into_iter()
        .map(move |suffix| {
            let path = profile.join(format!("{filename}{suffix}"));
            let metadata = local_path(&path).and_then(fs::metadata);
            (path, metadata)
        })
}
