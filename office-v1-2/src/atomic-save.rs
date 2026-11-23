use crate::*;
use std::io::{Read, Write};
use std::path::Path;
static SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn commit(
    path: &Path,
    bytes: &[u8],
    expected: Option<blake3::Hash>,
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
    if metadata.is_some() && expected.is_none() {
        return Err(OfficeError::new(
            ErrorCode::DestinationExists,
            "Save As never replaces an existing destination",
        ));
    }
    let mut staged = tempfile::Builder::new()
        .prefix(".filesup-office-")
        .suffix(".recovery")
        .tempfile_in(parent)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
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
        drop(source);
        if let Some(metadata) = metadata {
            staged.as_file().set_permissions(metadata.permissions())?;
        }
    }
    let result = if expected.is_some() {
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
