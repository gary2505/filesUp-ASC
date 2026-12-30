//! Thin IPC adapter: application policy/ownership here; format state stays in Rust engine.
use filesup_office::*;
use std::sync::Arc;
use tauri::{State, WebviewWindow};
#[path = "session-store.rs"]
mod session_store;
#[path = "cleanup.rs"]
mod cleanup;
pub(crate) use session_store::OfficeRegistry;

/* LLOG-T:TYP:start */
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
static NEXT_TYPING_TRACE: AtomicU64 = AtomicU64::new(1);

fn office_trace(operation: &'static str, session: &str) -> impl Fn(&str, String) + Send + 'static {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let enabled = *ENABLED.get_or_init(|| cfg!(debug_assertions) && std::env::var_os("FILESUP_OFFICE_TRACE").is_some());
    let id = NEXT_TYPING_TRACE.fetch_add(1, Ordering::Relaxed);
    let session = session.to_owned();
    let started = Instant::now();
    move |event, note| {
        if !enabled { return; }
        crate::debug::debug_bundle::log_event(
            "ON",
            event,
            std::path::Path::new(&session),
            &format!(
                "T:TYP scope={operation} nativeId={id} ms={:.1} {}",
                started.elapsed().as_secs_f64() * 1000.0,
                note.replace(['\r', '\n', '|'], " ")
            ),
        );
    }
}

fn trace_office_lock(trace: &impl Fn(&str, String), dispatched: Instant, worker: Instant) {
    trace(
        "TLCK",
        format!(
            "dispatchMs={:.1} lockMs={:.1}",
            worker.duration_since(dispatched).as_secs_f64() * 1000.0,
            worker.elapsed().as_secs_f64() * 1000.0
        ),
    );
}

fn trace_office_result<T>(
    trace: &impl Fn(&str, String),
    started: Instant,
    result: &OfficeResult<T>,
) {
    trace(
        if result.is_ok() { "TEND" } else { "TFLR" },
        format!(
            "workMs={:.1} error={}",
            started.elapsed().as_secs_f64() * 1000.0,
            result
                .as_ref()
                .err()
                .map(|error| format!("{:?}: {}", error.code, error.message))
                .unwrap_or_else(|| "-".into())
        ),
    );
}
/* LLOG-T:TYP:end */

fn internal(message: impl Into<String>) -> OfficeError {
    OfficeError {
        code: ErrorCode::Io,
        message: message.into(),
        assessment: None,
    }
}

async fn with_session<T: Send + 'static>(
    window: WebviewWindow,
    state: &Arc<OfficeRegistry>,
    id: String,
    operation: &'static str,
    work: impl FnOnce(&mut OfficeSession) -> OfficeResult<T> + Send + 'static,
) -> OfficeResult<T> {
    let trace = office_trace(operation, &id); // T:TYP
    trace("TSTA", "dispatch".into()); // T:TYP
    let session = state.get(window.label(), &id)?;
    let dispatched = Instant::now(); // T:TYP
    tauri::async_runtime::spawn_blocking(move || {
        let worker = Instant::now(); // T:TYP
        let mut session = session
            .lock()
            .map_err(|_| internal("Office session lock failed"))?;
        trace_office_lock(&trace, dispatched, worker); // T:TYP
        let started = Instant::now(); // T:TYP
        let result = work(&mut session);
        trace_office_result(&trace, started, &result); // T:TYP
        result
    })
    .await
    .map_err(|error| internal(error.to_string()))?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenedDocument {
    read_only: Option<&'static str>,
    cleanup_token: Option<String>,
    session_id: String,
    info: SessionInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_stamp: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppliedEdit {
    #[serde(flatten)]
    result: EditResult,
    info: SessionInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    paragraphs: Option<Vec<ParagraphView>>,
}

#[tauri::command]
pub(crate) async fn office_v2_open(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    path: String,
    view_id: String,
    request_id: String,
    pdf_import: Option<crate::converter_backend::PdfImport>,
    docx_as_odt: Option<bool>,
    comparison: Option<bool>,
    op_id: String,
) -> OfficeResult<OpenedDocument> {
    if document_lock::artifact(std::path::Path::new(&path)) {
        return Err(internal("Temporary or lock file"));
    }
    let registry = state.inner().clone();
    let owner = window.label().to_string();
    let slot = registry.begin(&owner, &view_id, &request_id)?;
    let converted = if let Some(import) = pdf_import {
        let source = path.clone();
        Some(crate::converter_backend::with_operation(op_id, move |handle| {
            crate::converter_backend::import_pdf_for_compare(std::path::Path::new(&source), import, handle)
        }).await.map_err(internal)?)
    } else {
        None
    };
    let permit = registry.workers.clone().try_acquire_owned().map_err(|_| {
        internal("Office import workers are busy; retry after the current open completes")
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let stamp = if comparison.unwrap_or(false) || docx_as_odt.unwrap_or(false) {
            Some(crate::compare_v1::utils::file_stamp(&path).ok_or_else(|| internal("Cannot read source file"))?)
        } else {
            None
        };
        let (session, source) = if let Some((bytes, stamp)) = converted {
            let source = session_store::ConvertedSource { path: path.clone(), stamp, protected: false };
            (registry.engine.open(bytes, "comparison.odt")?, Some(source))
        } else if docx_as_odt.unwrap_or(false) {
            let (bytes, protected) = crate::converter_backend::import_docx_for_compare(
                std::path::Path::new(&path), &registry.engine,
            ).map_err(|error| internal(error.to_string()))?;
            let source = session_store::ConvertedSource {
                path: path.clone(), stamp: stamp.clone().unwrap_or_default(), protected,
            };
            (registry.engine.open(bytes, "comparison.odt")?, Some(source))
        } else {
            (registry.engine.open_path(&path)?, None)
        };
        let source_stamp = source.as_ref().map(|source| source.stamp.clone()).or(stamp);
        if source_stamp.is_some() && crate::compare_v1::utils::file_stamp(&path) != source_stamp {
            return Err(internal("Document changed during import"));
        }
        let (read_only, cleanup_token) = cleanup::notice(&session);
        let mut info = session.info();
        if source.as_ref().is_some_and(|source| source.protected) {
            info.capabilities.edit_text = false;
            info.capabilities.edit_structure = false;
            info.capabilities.inline_format = false;
        }
        let source = source.or_else(|| source_stamp.as_ref().map(|stamp| session_store::ConvertedSource {
            path, stamp: stamp.clone(), protected: !info.capabilities.edit_text,
        }));
        let session_id = registry.insert(&owner, &slot, &request_id, session, source)?;
        Ok(OpenedDocument { session_id, info, source_stamp, read_only, cleanup_token })
    })
    .await
    .map_err(|error| internal(error.to_string()))?
}

#[tauri::command]
pub(crate) fn office_v2_cancel_open(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    view_id: String,
    request_id: String,
) {
    state.cancel(window.label(), &view_id, &request_id);
}

#[tauri::command]
pub(crate) async fn office_v2_info(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
) -> OfficeResult<SessionInfo> {
    let protected = state.converted(window.label(), &session_id)?.is_some_and(|source| source.protected);
    with_session(window, &state, session_id, "info", move |s| {
        let mut info = s.info();
        if protected {
            info.capabilities.edit_text = false;
            info.capabilities.edit_structure = false;
            info.capabilities.inline_format = false;
        }
        Ok(info)
    }).await
}
#[tauri::command]
pub(crate) async fn office_v2_read_blocks(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    offset: usize,
    limit: usize,
) -> OfficeResult<Vec<ParagraphView>> {
    with_session(window, &state, session_id, "read_blocks", move |s| {
        s.read_blocks(offset, limit)
    })
    .await
}
#[tauri::command]
pub(crate) async fn office_v2_read_nodes(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    node_ids: Vec<NodeId>,
) -> OfficeResult<Vec<ParagraphView>> {
    with_session(window, &state, session_id, "read_nodes", move |s| {
        s.read_nodes(&node_ids)
    })
    .await
}

#[tauri::command]
pub(crate) async fn office_v2_apply(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    request: EditRequest,
) -> OfficeResult<AppliedEdit> {
    if state.converted(window.label(), &session_id)?.is_some_and(|source| source.protected) {
        return Err(internal("The original DOCX is protected against editing"));
    }
    with_session(window, &state, session_id, "apply", move |s| {
        let result = s.apply(request)?;
        let info = s.info();
        let paragraphs = if result.changed_nodes.len() <= 200 { Some(s.read_nodes(&result.changed_nodes)?) } else { None };
        Ok(AppliedEdit { result, info, paragraphs })
    })
    .await
}

#[tauri::command]
pub(crate) async fn office_v2_surface(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    revision: Revision,
    request: SurfaceRequest,
) -> OfficeResult<SurfaceState> {
    with_session(window, &state, session_id, "surface", move |s| {
        s.surface(revision, request)
    })
    .await
}
#[tauri::command]
pub(crate) async fn office_v2_assess_save(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    request: SaveRequest,
) -> OfficeResult<SaveAssessment> {
    with_session(window, &state, session_id, "assess_save", move |s| {
        s.assess_save(&request)
    })
    .await
}
#[tauri::command]
pub(crate) async fn office_v2_recheck(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
) -> OfficeResult<Option<bool>> {
    let registry = state.inner().clone();
    with_session(window, &state, session_id, "recheck", move |session| {
        session.recheck(&registry.engine)
    }).await
}

#[tauri::command]
pub(crate) async fn office_v2_cleanup(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    token: String,
) -> OfficeResult<()> {
    with_session(window, &state, session_id, "cleanup", move |session| {
        cleanup::remove(session, &token).map_err(internal)
    }).await
}

#[tauri::command]
pub(crate) async fn office_v2_save(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    request: SaveRequest,
    authorization: Option<SaveAuthorization>,
) -> OfficeResult<SaveResult> {
    with_session(window, &state, session_id, "save", move |s| {
        s.save(&request, authorization.as_ref())
    })
    .await
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConvertedExport {
    destination: String,
    stamp: String,
    destination_stamp: Option<String>,
    other_path: String,
    addons: crate::converter_backend::Addons,
}

#[tauri::command]
pub(crate) async fn office_v2_stage_export(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    request: SaveRequest,
    assessment_id: String,
    target: ConvertedExport,
    op_id: String,
) -> OfficeResult<ExportPreview> {
    let mut source = state.converted(window.label(), &session_id)?
        .ok_or_else(|| internal("Expected a comparison session"))?;
    // A direct Office save can advance the source stamp in the same session.
    // A converted working copy must still match the original import.
    let extension = crate::commands::document_text::extension(std::path::Path::new(&source.path));
    if request.format.extension() == extension {
        source.stamp = target.stamp.clone();
    }
    if source.protected || source.stamp != target.stamp {
        return Err(internal("The original document is protected or has changed"));
    }
    let session = state.get(window.label(), &session_id)?;
    let registry = state.inner().clone();
    let owner = window.label().to_owned();
    crate::converter_backend::with_operation(op_id, move |handle| {
        let format = extension;
        if request.policy != SavePolicy::Semantic || !matches!(format.as_str(), "docx" | "odt" | "pdf") {
            anyhow::bail!("Expected a document conversion");
        }
        if crate::compare_v1::utils::file_stamp(&source.path).as_deref() != Some(&source.stamp) {
            anyhow::bail!("The original document changed on disk");
        }
        // Generate a private preview only. Publishing requires a separate approval.
        let authorization = SaveAuthorization { assessment_id, accept_known_losses: true };
        let output = session.lock().map_err(|_| anyhow::anyhow!("Office session lock failed"))?
            .save_bytes(&request, Some(&authorization))?;
        let bytes = match (format.as_str(), request.format) {
            ("pdf", OfficeFormat::Odt) => crate::converter_backend::export_compare_pdf(&output.bytes, &target.addons, handle)?,
            ("docx", OfficeFormat::Odt) => crate::converter_backend::export_compare_docx(output.bytes, handle)?,
            ("docx", OfficeFormat::Docx) | ("odt", OfficeFormat::Odt) => output.bytes,
            _ => anyhow::bail!("Unsupported comparison export format"),
        };
        let directory = tempfile::tempdir()?;
        let path = directory.path().join(format!("preview.{format}"));
        std::fs::write(&path, &bytes)?;
        if crate::cancel::is_canceled(handle) {
            anyhow::bail!("Conversion canceled");
        }
        let id = uuid::Uuid::new_v4().to_string();
        let preview = ExportPreview { id: id.clone(), path: path.clone() };
        registry.stage(&owner, &session_id, session_store::StagedExport {
            id, _directory: directory, path, digest: blake3::hash(&bytes), source, target, revision: request.expected_revision,
        })?;
        Ok(preview)
    }).await.map_err(internal)
}

#[derive(serde::Serialize)]
pub(crate) struct ExportPreview {
    id: String,
    path: std::path::PathBuf,
}

#[tauri::command]
pub(crate) async fn office_v2_finish_export(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    token: String,
    approve: bool,
    op_id: String,
) -> OfficeResult<()> {
    let preview = state.take_stage(window.label(), &session_id, &token)?;
    if !approve { return Ok(()); }
    let session = state.get(window.label(), &session_id)?;
    crate::converter_backend::with_operation(op_id, move |handle| {
        let document = session.lock().map_err(|_| anyhow::anyhow!("Office session lock failed"))?;
        if document.info().revision != preview.revision {
            anyhow::bail!("The document changed after the preview was generated");
        }
        let bytes = std::fs::read(&preview.path)?;
        if blake3::hash(&bytes) != preview.digest {
            anyhow::bail!("The preview changed on disk");
        }
        let target = &preview.target;
        crate::compare_v1::save::commit_converted(
            &preview.source.path, &preview.source.stamp, &target.destination, target.destination_stamp.as_deref(),
            &target.other_path, &bytes, handle,
        ).map_err(anyhow::Error::msg)?;
        Ok(())
    }).await.map_err(internal)
}

#[tauri::command]
pub(crate) async fn office_v2_split_odt(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    revision: Revision,
    page: usize,
) -> OfficeResult<[std::path::PathBuf; 2]> {
    with_session(window, &state, session_id, "split_odt", move |s| s.split_odt(revision, page)).await
}

#[tauri::command]
pub(crate) async fn office_v2_layout(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    revision: Revision,
) -> OfficeResult<Vec<PageInfo>> {
    with_session(window, &state, session_id, "layout", move |s| {
        s.layout(revision)
    })
    .await
}
#[tauri::command]
pub(crate) async fn office_v2_render_page(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
    revision: Revision,
    page: usize,
    dpi: f32,
) -> OfficeResult<tauri::ipc::Response> {
    let job = with_session(window, &state, session_id, "render_prepare", move |s| {
        s.prepare_render_page(revision, page, dpi)
    }).await?;
    // CRITICAL for future agents: never put rasterization back inside with_session.
    tauri::async_runtime::spawn_blocking(move || {
        job.render().map(|result| tauri::ipc::Response::new(result.png))
    }).await.map_err(|error| internal(error.to_string()))?
}
#[tauri::command]
pub(crate) fn office_v2_close(
    window: WebviewWindow,
    state: State<'_, Arc<OfficeRegistry>>,
    session_id: String,
) -> OfficeResult<()> {
    state.close(window.label(), &session_id)
}
