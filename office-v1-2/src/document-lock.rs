use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn artifact(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    name.starts_with(".~lock.")
        || name.starts_with("~$")
        || name.starts_with(".filesup-office-")
        || name.ends_with('~')
        || name.ends_with(".tmp")
        || name.ends_with(".temp")
        || name.ends_with(".lock")
        || name.ends_with(".lck")
}

pub fn libre_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        ".~lock.{}#",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
}

fn present(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn owner(path: &Path) -> Option<(String, String)> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let fields: Vec<_> = text.strip_suffix(';')?.split(',').collect();
    if fields.len() != 5
        || fields[1].is_empty()
        || fields[2].is_empty()
        || !fields[4].starts_with("file:")
        || text.chars().any(char::is_control)
        || text.contains('\\')
        || text.contains(";;")
    {
        return None;
    }
    Some((format!("{} on {}", fields[1], fields[2]), fields[4].to_owned()))
}

pub fn may_be_stale(age: std::time::Duration, editor_active: bool) -> bool {
    !editor_active && age >= std::time::Duration::from_secs(86400)
}

pub fn check(path: &Path) -> Result<(), String> {
    if artifact(path) {
        return Err("Temporary or lock file".into());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Unknown filename")?;
    let unknown = "Possible lock or inaccessible file. Owner unknown.";
    let libre = libre_path(path);
    if present(&libre).map_err(|_| unknown)? {
        return Err("Possible LibreOffice/OpenOffice lock. Owner unknown.".into());
    }
    let mut candidates = vec![format!("~${name}")];
    // Office also replaces the first two characters in some owner filenames.
    if let Some((offset, _)) = name.char_indices().nth(2) {
        candidates.push(format!("~${}", &name[offset..]));
    }
    for candidate in candidates {
        if present(&path.with_file_name(candidate)).map_err(|_| unknown)? {
            return Err("Possible Microsoft Office owner file. Owner unknown.".into());
        }
    }
    for suffix in [".lock", ".lck"] {
        if present(&path.with_file_name(format!("{name}{suffix}"))).map_err(|_| unknown)? {
            return Err(unknown.into());
        }
    }
    check_access(path)
}

pub fn check_access(path: &Path) -> Result<(), String> {
    let unknown = "Possible lock or inaccessible file. Owner unknown.";
    if present(path).map_err(|_| unknown)? {
        let meta = fs::symlink_metadata(path).map_err(|_| unknown)?;
        if !meta.is_file() || meta.permissions().readonly() {
            return Err(unknown.into());
        }
        let mut options = fs::OpenOptions::new();
        options.write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let file = options.open(path).map_err(|_| unknown)?;
        file.try_lock().map_err(|_| unknown)?;
    }
    Ok(())
}
