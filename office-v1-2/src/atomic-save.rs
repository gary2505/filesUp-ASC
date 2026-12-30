use crate::*;
use std::io::{Read, Write};
use std::path::Path;
static SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn commit(
    path: &Path,
    bytes: &[u8],
    expected: Option<blake3::Hash>,
) -> OfficeResult<()> {
    save_document_safely(
        path,
        |file| Ok(file.write_all(bytes)?),
        || {
            if let Some(hash) = expected {
                let source = crate::file_io::open_regular(path)?;
                const MAX_SOURCE_BYTES: u64 = 128 * 1024 * 1024;
                if source.metadata()?.len() > MAX_SOURCE_BYTES {
                    return Err(OfficeError::new(
                        ErrorCode::SourceChanged,
                        "The source grew beyond the supported input envelope",
                    ));
                }
                let mut source = source.take(MAX_SOURCE_BYTES + 1);
                let mut current = blake3::Hasher::new();
                let mut buffer = [0u8; 64 * 1024];
                loop {
                    let count = source.read(&mut buffer)?;
                    if count == 0 {
                        break;
                    }
                    current.update(&buffer[..count]);
                }
                if current.finalize() != hash {
                    return Err(OfficeError::new(
                        ErrorCode::SourceChanged,
                        "The source changed on disk; save to a new file",
                    ));
                }
            }
            Ok(())
        },
        expected.is_none(),
    )
}

pub fn save_document_safely(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> OfficeResult<()>,
    before_commit: impl FnOnce() -> OfficeResult<()>,
    create_new: bool,
) -> OfficeResult<()> {
    let _save_guard = SAVE_LOCK
        .lock()
        .map_err(|_| OfficeError::new(ErrorCode::Io, "Office save lock failed"))?;
    if !path.is_absolute() {
        return Err(OfficeError::new(
            ErrorCode::InvalidCommand,
            "Save paths must be absolute",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| OfficeError::new(ErrorCode::InvalidCommand, "Missing parent directory"))?;
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    if metadata
        .as_ref()
        .is_some_and(|m| !m.is_file() || m.file_type().is_symlink())
    {
        return Err(OfficeError::new(
            ErrorCode::PreservationRisk,
            "Refusing to replace a symlink or non-regular file",
        ));
    }
    if metadata.is_some() && create_new {
        return Err(OfficeError::new(
            ErrorCode::DestinationExists,
            "Save As never replaces an existing destination",
        ));
    }
    let mut staged = tempfile::Builder::new()
        .prefix(".filesup-office-")
        .suffix(".recovery")
        .tempfile_in(parent)?;
    write(staged.as_file_mut())?;
    staged.as_file().sync_all()?;
    before_commit()?;
    if let Some(metadata) = metadata {
        staged.as_file().set_permissions(metadata.permissions())?;
    }
    document_lock::check(path).map_err(|reason| OfficeError::new(ErrorCode::Io, reason))?;
    let result = if !create_new {
        staged.persist(path)
    } else {
        staged.persist_noclobber(path)
    };
    let saved = result.map_err(|error| {
        let message = error.error.to_string();
        let recovery = error.file.keep().ok().map(|(_, p)| p.display().to_string());
        OfficeError::new(
            ErrorCode::Io,
            format!("Atomic replacement failed: {message}; recovery: {recovery:?}"),
        )
    })?;
    saved.sync_all()?;
    #[cfg(unix)]
    std::fs::File::open(parent)?.sync_all()?;
    Ok(())
}
