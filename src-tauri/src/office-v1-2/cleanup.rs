use filesup_office::{document_lock, OfficeSession};
use std::fs;
use sysinfo::{ProcessExt, System, SystemExt};

pub fn notice(session: &OfficeSession) -> (Option<&'static str>, Option<String>) {
    if session.read_only_reason().is_none() {
        return (None, None);
    }
    match inspect(session) {
        Ok(Some(token)) => (Some("possible"), Some(token)),
        Ok(None) => (Some("libreOffice"), None),
        Err(_) => (Some("possible"), None),
    }
}

fn inspect(session: &OfficeSession) -> Result<Option<String>, String> {
    let uncertain = "Cannot verify local ownership or editor activity. Lock retained.";
    let source = session.source_path().ok_or(uncertain)?;
    let lock = document_lock::libre_path(source);
    let (owner, profile) = document_lock::owner(&lock).ok_or(uncertain)?;
    let host = std::env::var("COMPUTERNAME").map_err(|_| uncertain)?;
    let user = std::env::var("USERNAME").map_err(|_| uncertain)?;
    if host.is_empty()
        || user.is_empty()
        || !owner.eq_ignore_ascii_case(&format!("{host}/{user} on {host}"))
        || !source
            .to_string_lossy()
            .strip_prefix(r"\\?\")
            .is_some_and(|path| path.as_bytes().get(1) == Some(&b':'))
    {
        return Err(uncertain.into());
    }
    let processes = System::new_all();
    if profile.to_ascii_lowercase().contains("/libreoffice/")
        && processes.processes().values().any(|process| {
            process.name().eq_ignore_ascii_case("soffice.bin")
                && process.exe().components().any(|part| {
                    part.as_os_str().eq_ignore_ascii_case("LibreOffice")
                })
        })
    {
        return Ok(None);
    }
    document_lock::check_access(source)?;
    let active = processes.processes().is_empty()
        || processes.processes().values().any(|process| {
            let name = process.name().to_ascii_lowercase();
            name.starts_with("soffice")
                || name.starts_with("libreoffice")
                || name.starts_with("openoffice")
        });
    let meta = fs::symlink_metadata(&lock).map_err(|_| uncertain)?;
    if !meta.is_file()
        || meta.len() > 4096
        || meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|age| !document_lock::may_be_stale(age, active))
    {
        return Err(uncertain.into());
    }
    let bytes = fs::read(&lock).map_err(|_| uncertain)?;
    Ok(Some(blake3::hash(&bytes).to_hex().to_string()))
}

pub fn remove(session: &OfficeSession, token: &str) -> Result<(), String> {
    if session.read_only_reason().is_none() || inspect(session)?.as_deref() != Some(token) {
        return Err("Lock changed. Reopen the document to review it.".into());
    }
    let source = session.source_path().ok_or("Missing source")?;
    fs::remove_file(document_lock::libre_path(source)).map_err(|e| e.to_string())
}
