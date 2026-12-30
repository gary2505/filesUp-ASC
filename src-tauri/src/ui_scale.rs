use crate::settings_manager::{load_module_settings, save_module_settings};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use tauri::{AppHandle, Emitter, Manager, Webview, WebviewWindow};

const MODULE: &str = "ui-scale";
const EVENT: &str = "filesup:ui-scale";
static REVISION: AtomicU64 = AtomicU64::new(0);

#[derive(Deserialize)]
struct ScaleValues {
    min: f64,
    max: f64,
    default: f64,
    step: f64,
}

static VALUES: LazyLock<ScaleValues> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../src/lib/features/settings/ui-scale-values.json"
    ))
    .expect("valid UI scale values")
});

#[derive(Clone, Serialize)]
pub(crate) struct ScaleSnapshot {
    percent: f64,
    revision: u64,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub(crate) enum ScaleRequest {
    Set { percent: f64 },
    In,
    Out,
    Reset,
}

fn managed(label: &str) -> bool {
    label == "main"
        || label
            .strip_prefix("doc-")
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
}

fn allowed(percent: f64) -> bool {
    (VALUES.min..=VALUES.max).contains(&percent)
}

fn load_percent() -> Result<f64, String> {
    let data = load_module_settings(MODULE.into())?;
    Ok(data["uiScalePercent"]
        .as_f64()
        .filter(|&percent| allowed(percent))
        .unwrap_or(VALUES.default))
}

fn apply(webview: &Webview, percent: f64) -> Result<(), String> {
    webview
        .set_zoom(percent / 100.0)
        .map_err(|error| error.to_string())
}

pub(crate) fn restore(webview: &Webview) {
    if managed(webview.label()) {
        if let Err(error) = load_percent().and_then(|percent| apply(webview, percent)) {
            log::warn!("[ui-scale] Could not restore scale: {error}");
        }
    }
}

fn authorize(window: &WebviewWindow) -> Result<(), String> {
    managed(window.label())
        .then_some(())
        .ok_or_else(|| "UI scale is unavailable in this window".into())
}

// Synchronous commands keep native scale changes ordered with page-load restoration.
#[tauri::command]
pub(crate) fn ui_scale_get(window: WebviewWindow) -> Result<ScaleSnapshot, String> {
    authorize(&window)?;
    let percent = load_percent()?;
    apply(window.as_ref(), percent)?;
    Ok(ScaleSnapshot {
        percent,
        revision: REVISION.load(Ordering::Relaxed),
    })
}

#[tauri::command]
pub(crate) fn ui_scale_change(
    app: AppHandle,
    window: WebviewWindow,
    request: ScaleRequest,
) -> Result<ScaleSnapshot, String> {
    authorize(&window)?;
    let current = load_percent()?;
    let percent = match request {
        ScaleRequest::Set { percent } if allowed(percent) => percent,
        ScaleRequest::Set { .. } => return Err("Invalid UI scale".into()),
        ScaleRequest::In => (current + VALUES.step).min(VALUES.max),
        ScaleRequest::Out => (current - VALUES.step).max(VALUES.min),
        ScaleRequest::Reset => VALUES.default,
    };

    apply(window.as_ref(), percent)?;
    if percent != current {
        if let Err(error) =
            save_module_settings(MODULE.into(), json!({ "uiScalePercent": percent }))
        {
            let _ = apply(window.as_ref(), current);
            return Err(error);
        }
    }

    for (label, other) in app.webview_windows() {
        if managed(&label) && label != window.label() {
            if let Err(error) = apply(other.as_ref(), percent) {
                log::debug!("[ui-scale] Could not scale {label}: {error}");
            }
        }
    }
    let snapshot = ScaleSnapshot {
        percent,
        revision: REVISION.fetch_add(1, Ordering::Relaxed) + 1,
    };
    let _ = app.emit(EVENT, &snapshot);
    Ok(snapshot)
}
