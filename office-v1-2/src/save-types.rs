use crate::{OfficeFormat, Revision};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SavePolicy {
    ExactIfUnchanged,
    PreserveWhenSafe,
    Semantic,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FindingKind {
    Preserved,
    Regenerated,
    KnownLoss,
    Risk,
    Unsupported,
    Warning,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub code: String,
    pub kind: FindingKind,
    pub part: Option<String>,
    pub message: String,
}
impl Finding {
    pub(crate) fn new(code: &str, kind: FindingKind, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            kind,
            part: None,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveRequest {
    pub expected_revision: Revision,
    pub format: OfficeFormat,
    pub policy: SavePolicy,
    pub destination: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAssessment {
    pub revision: Revision,
    pub format: OfficeFormat,
    pub policy: SavePolicy,
    pub can_save: bool,
    pub findings: Vec<Finding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_findings: Option<Vec<Finding>>,
    /// Authorizes this exact generated output and revision, never another edit.
    pub assessment_id: String,
    pub destination: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SaveOutput {
    pub bytes: Vec<u8>,
    pub assessment: SaveAssessment,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveAuthorization {
    pub assessment_id: String,
    pub accept_known_losses: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub path: String,
    pub revision: Revision,
    pub assessment: SaveAssessment,
}
