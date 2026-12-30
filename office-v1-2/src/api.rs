use crate::*;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct OfficeEngine {
    options: EngineOptions,
}
impl OfficeEngine {
    pub fn new(options: EngineOptions) -> OfficeResult<Self> {
        if options.max_input_bytes == 0
            || options.max_input_bytes > 128 * 1024 * 1024
            || options.max_expanded_bytes == 0
            || options.max_expanded_bytes > 512 * 1024 * 1024
            || options.max_part_bytes == 0
            || options.max_part_bytes > 64 * 1024 * 1024
            || options.max_part_bytes > options.max_expanded_bytes
            || options.max_entries == 0
            || options.max_entries > 10_000
            || options.max_history_groups == 0
            || options.max_history_groups > 256
            || options.max_text_bytes == 0
            || options.max_text_bytes > 32 * 1024 * 1024
            || options.max_xml_nodes == 0
            || options.max_xml_nodes > 2_000_000
            || options.max_paragraphs == 0
            || options.max_paragraphs > 100_000
        {
            return Err(OfficeError::limit(
                "Engine limits exceed the supported envelope",
            ));
        }
        Ok(Self { options })
    }

    pub fn open(&self, bytes: Vec<u8>, name: &str) -> OfficeResult<OfficeSession> {
        if bytes.len() > self.options.max_input_bytes {
            return Err(OfficeError::limit("Document exceeds the input byte limit"));
        }
        #[cfg(feature = "opendoc-backend")]
        {
            let backend = crate::opendoc_backend::open(&bytes, name, &self.options)?;
            Ok(OfficeSession::new(backend, bytes, self.options.clone()))
        }
        #[cfg(not(feature = "opendoc-backend"))]
        {
            let _ = (bytes, name);
            Err(OfficeError::new(
                ErrorCode::BackendUnavailable,
                "No document backend is enabled",
            ))
        }
    }

    pub fn open_path(&self, path: impl AsRef<Path>) -> OfficeResult<OfficeSession> {
        if document_lock::artifact(path.as_ref()) {
            return Err(OfficeError::invalid("Temporary or lock file"));
        }
        let path = path.as_ref().canonicalize()?;
        let file = crate::file_io::open_regular(&path)?;
        if !file.metadata()?.is_file() {
            return Err(OfficeError::invalid("Not a regular file"));
        }
        let mut bytes = Vec::new();
        file.take(self.options.max_input_bytes as u64 + 1)
            .read_to_end(&mut bytes)?;
        let mut session = self.open(bytes, &path.to_string_lossy())?;
        session.read_only = document_lock::check(&path).err();
        session.source_path = Some(path);
        Ok(session)
    }
}
