use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    UnsupportedFormat,
    BackendUnavailable,
    InvalidDocument,
    ResourceLimit,
    InvalidPosition,
    InvalidCommand,
    StaleRevision,
    DuplicateOperation,
    PreservationRisk,
    ExactSaveUnavailable,
    AuthorizationRequired,
    SourceChanged,
    DestinationExists,
    Io,
    NoHistory,
    Canceled,
}

#[derive(Clone, Debug, thiserror::Error, Serialize, Deserialize)]
#[error("{message}")]
#[serde(rename_all = "camelCase")]
pub struct OfficeError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assessment: Option<Box<crate::SaveAssessment>>,
}
impl OfficeError {
    pub(crate) fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            assessment: None,
        }
    }
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidDocument, message)
    }
    pub(crate) fn limit(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ResourceLimit, message)
    }
}
impl From<std::io::Error> for OfficeError {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorCode::Io, error.to_string())
    }
}
pub type OfficeResult<T> = Result<T, OfficeError>;
