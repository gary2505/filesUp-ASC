use crate::*;
use std::path::Path;

pub(crate) fn open_regular(path: &Path) -> OfficeResult<std::fs::File> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(OfficeError::invalid("Not a regular file"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A path swapped for a FIFO/symlink must not block an import worker.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(OfficeError::invalid("Not a regular file"));
    }
    Ok(file)
}
