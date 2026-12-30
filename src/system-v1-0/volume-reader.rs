use crate::cancel::{is_canceled, OpHandle};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    mem::offset_of,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows::core::HRESULT;
use windows::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE},
    Storage::FileSystem::{
        FileIdExtdDirectoryInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_EXTD_DIR_INFO,
        FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    },
};

pub(super) struct Entry {
    pub name: OsString,
    pub id: [u8; 16],
    pub bytes: u64,
    pub directory: bool,
    pub reparse: bool,
}

/// Enumerate Windows allocation sizes in batches, without opening individual files.
pub(super) struct VolumeReader {
    pub volume: u32,
    directories: HashSet<u64>,
    buffer: Vec<u64>,
}

impl VolumeReader {
    pub fn new(root: &Path) -> io::Result<Self> {
        let (_, info) = open_directory(root)?;
        Ok(Self {
            volume: info.dwVolumeSerialNumber,
            directories: HashSet::new(),
            buffer: vec![0; 64 * 1024 / size_of::<u64>()],
        })
    }

    pub fn read(
        &mut self,
        path: &Path,
        handle: &OpHandle,
        mut visit: impl FnMut(Entry),
    ) -> io::Result<()> {
        let (file, info) = open_directory(path)?;
        if info.dwVolumeSerialNumber != self.volume {
            return Err(io::Error::other("Directory is on another volume"));
        }
        let id = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        if id != 0 && !self.directories.insert(id) {
            return Ok(());
        }

        let handle_os = HANDLE(file.as_raw_handle());
        let capacity = self.buffer.len() * size_of::<u64>();
        loop {
            if is_canceled(handle) {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            // Vec<u64> keeps the Win32 output buffer aligned for its 64-bit fields.
            let result = unsafe {
                GetFileInformationByHandleEx(
                    handle_os,
                    FileIdExtdDirectoryInfo,
                    self.buffer.as_mut_ptr().cast(),
                    capacity as u32,
                )
            };
            if let Err(error) = result {
                let end = [ERROR_NO_MORE_FILES, ERROR_FILE_NOT_FOUND];
                if end
                    .iter()
                    .any(|code| error.code() == HRESULT::from_win32(code.0))
                {
                    return Ok(());
                }
                return Err(io::Error::other(error));
            }
            let bytes =
                unsafe { std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), capacity) };
            decode_batch(bytes, &mut visit)?;
        }
    }
}

fn open_directory(path: &Path) -> io::Result<(File, BY_HANDLE_FILE_INFORMATION)> {
    let file = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(io::Error::other)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    {
        return Err(io::Error::other("Directory was replaced or redirected"));
    }
    Ok((file, info))
}

fn decode_batch(mut batch: &[u8], visit: &mut impl FnMut(Entry)) -> io::Result<()> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid Windows directory entry",
        )
    };
    loop {
        if batch.len() < size_of::<FILE_ID_EXTD_DIR_INFO>() {
            return Err(invalid());
        }
        let record = unsafe {
            batch
                .as_ptr()
                .cast::<FILE_ID_EXTD_DIR_INFO>()
                .read_unaligned()
        };
        let next = record.NextEntryOffset as usize;
        let size = if next == 0 { batch.len() } else { next };
        let start = offset_of!(FILE_ID_EXTD_DIR_INFO, FileName);
        let end = start
            .checked_add(record.FileNameLength as usize)
            .ok_or_else(invalid)?;
        let name = batch
            .get(start..end)
            .filter(|name| end <= size && name.len() % 2 == 0)
            .ok_or_else(invalid)?;
        let wide: Vec<u16> = name
            .chunks_exact(2)
            .map(|unit| u16::from_ne_bytes([unit[0], unit[1]]))
            .collect();
        // Names come from an OS directory record. Never accept separators or parent components.
        if !wide.is_empty()
            && wide != [46]
            && wide != [46, 46]
            && !wide.iter().any(|unit| matches!(unit, 0 | 47 | 58 | 92))
        {
            visit(Entry {
                name: OsString::from_wide(&wide),
                id: record.FileId.Identifier,
                bytes: record.AllocationSize.max(0) as u64,
                directory: record.FileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
                reparse: record.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0,
            });
        }
        if next == 0 {
            return Ok(());
        }
        batch = batch.get(next..).ok_or_else(invalid)?;
    }
}
