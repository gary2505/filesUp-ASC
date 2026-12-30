use filesup_office::{ErrorCode, OfficeEngine, OfficeError, OfficeResult, OfficeSession};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub(crate) struct ConvertedSource {
    pub path: String,
    pub stamp: String,
    pub protected: bool,
}

pub(crate) struct StagedExport {
    pub id: String,
    pub _directory: tempfile::TempDir,
    pub path: std::path::PathBuf,
    pub digest: blake3::Hash,
    pub source: ConvertedSource,
    pub target: super::ConvertedExport,
    pub revision: filesup_office::Revision,
}

pub(crate) struct Entry {
    owner: String,
    slot: String,
    request_id: String,
    session: Arc<Mutex<OfficeSession>>,
    converted: Option<ConvertedSource>,
    staged: Option<StagedExport>,
}
pub(crate) struct OfficeRegistry {
    sessions: Mutex<HashMap<String, Entry>>,
    openings: Mutex<HashMap<String, String>>,
    pub engine: OfficeEngine,
    pub workers: Arc<tokio::sync::Semaphore>,
}
impl Default for OfficeRegistry {
    fn default() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            openings: Mutex::new(HashMap::new()),
            engine: OfficeEngine::default(),
            workers: Arc::new(tokio::sync::Semaphore::new(2)),
        }
    }
}
fn error(code: ErrorCode, message: &str) -> OfficeError {
    OfficeError {
        code,
        message: message.into(),
        assessment: None,
    }
}

impl OfficeRegistry {
    pub fn begin(&self, owner: &str, view_id: &str, request_id: &str) -> OfficeResult<String> {
        if view_id.is_empty()
            || view_id.len() > 128
            || request_id.is_empty()
            || request_id.len() > 128
        {
            return Err(error(
                ErrorCode::InvalidCommand,
                "Invalid Office view/request ID",
            ));
        }
        let slot = format!("{owner}\0{view_id}");
        let mut openings = self
            .openings
            .lock()
            .map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?;
        if openings.len() >= 16 && !openings.contains_key(&slot) {
            return Err(error(ErrorCode::ResourceLimit, "Too many Office views"));
        }
        openings.insert(slot.clone(), request_id.into());
        Ok(slot)
    }

    pub fn insert(
        &self,
        owner: &str,
        slot: &str,
        request_id: &str,
        session: OfficeSession,
        converted: Option<ConvertedSource>,
    ) -> OfficeResult<String> {
        let openings = self
            .openings
            .lock()
            .map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?;
        if openings.get(slot).map(String::as_str) != Some(request_id) {
            return Err(error(
                ErrorCode::Canceled,
                "Office open was superseded or canceled",
            ));
        }
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?;
        if sessions.len() >= 6 {
            return Err(error(
                ErrorCode::ResourceLimit,
                "Close an Office document before opening another",
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        sessions.insert(
            id.clone(),
            Entry {
                owner: owner.into(),
                slot: slot.into(),
                request_id: request_id.into(),
                session: Arc::new(Mutex::new(session)),
                converted,
                staged: None,
            },
        );
        Ok(id)
    }

    pub fn get(&self, owner: &str, id: &str) -> OfficeResult<Arc<Mutex<OfficeSession>>> {
        self.sessions
            .lock()
            .map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?
            .get(id)
            .filter(|entry| entry.owner == owner)
            .map(|entry| entry.session.clone())
            .ok_or_else(|| {
                error(
                    ErrorCode::InvalidCommand,
                    "Office session is closed or belongs to another window",
                )
            })
    }

    pub fn converted(&self, owner: &str, id: &str) -> OfficeResult<Option<ConvertedSource>> {
        self.sessions
            .lock()
            .map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?
            .get(id)
            .filter(|entry| entry.owner == owner)
            .map(|entry| entry.converted.clone())
            .ok_or_else(|| error(ErrorCode::InvalidCommand, "Office session is closed or belongs to another window"))
    }

    pub fn stage(&self, owner: &str, id: &str, export: StagedExport) -> OfficeResult<()> {
        let mut sessions = self.sessions.lock().map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?;
        let entry = sessions.get_mut(id).filter(|entry| entry.owner == owner)
            .ok_or_else(|| error(ErrorCode::InvalidCommand, "Office session is closed"))?;
        entry.staged = Some(export);
        Ok(())
    }

    pub fn take_stage(&self, owner: &str, id: &str, token: &str) -> OfficeResult<StagedExport> {
        let mut sessions = self.sessions.lock().map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?;
        let entry = sessions.get_mut(id).filter(|entry| entry.owner == owner)
            .ok_or_else(|| error(ErrorCode::InvalidCommand, "Office session is closed"))?;
        if entry.staged.as_ref().is_some_and(|export| export.id == token) {
            return Ok(entry.staged.take().unwrap());
        }
        Err(error(ErrorCode::InvalidCommand, "The export preview has expired"))
    }

    pub fn close(&self, owner: &str, id: &str) -> OfficeResult<()> {
        let mut openings = self
            .openings
            .lock()
            .map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?;
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| error(ErrorCode::Io, "Office registry lock failed"))?;
        if let Some(entry) = sessions.get(id) {
            if entry.owner != owner {
                return Err(error(
                    ErrorCode::InvalidCommand,
                    "Office session belongs to another window",
                ));
            }
            if openings.get(&entry.slot) == Some(&entry.request_id) {
                openings.remove(&entry.slot);
            }
            sessions.remove(id);
        }
        Ok(())
    }
    pub fn cancel(&self, owner: &str, view_id: &str, request_id: &str) {
        if let Ok(mut openings) = self.openings.lock() {
            let slot = format!("{owner}\0{view_id}");
            if openings.get(&slot).map(String::as_str) == Some(request_id) {
                openings.remove(&slot);
                if let Ok(mut sessions) = self.sessions.lock() {
                    sessions.retain(|_, entry| {
                        entry.owner != owner || entry.slot != slot || entry.request_id != request_id
                    });
                }
            }
        }
    }
    pub fn close_owner(&self, owner: &str) {
        if let Ok(mut openings) = self.openings.lock() {
            openings.retain(|key, _| !key.starts_with(&format!("{owner}\0")));
        }
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.retain(|_, entry| entry.owner != owner);
        }
    }
}
