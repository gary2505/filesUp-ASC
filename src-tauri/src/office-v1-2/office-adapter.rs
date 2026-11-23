//! Thin IPC adapter: application policy/ownership here; format state stays in Rust engine.
use filesup_office::*;
use std::sync::Arc;
use tauri::{State, WebviewWindow};
#[path = "session-store.rs"]
mod session_store;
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
    session_id: String,
    info: SessionInfo,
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
) -> OfficeResult<OpenedDocument> {
    let registry = state.inner().clone();
    let owner = window.label().to_string();
    let slot = registry.begin(&owner, &view_id, &request_id)?;
    let permit = registry.workers.clone().try_acquire_owned().map_err(|_| {
        internal("Office import workers are busy; retry after the current open completes")
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let session = registry.engine.open_path(path)?;
        let info = session.info();
        let session_id = registry.insert(&owner, &slot, &request_id, session)?;
        Ok(OpenedDocument { session_id, info })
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
    with_session(window, &state, session_id, "info", |s| Ok(s.info())).await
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
