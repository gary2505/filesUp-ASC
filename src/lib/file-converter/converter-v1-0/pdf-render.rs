use super::{check_canceled, images, run, with_operation, Job};
use anyhow::{bail, Context, Result};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc, LazyLock};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;

use crate::cancel::OpHandle;

pub(super) type PdfPageRenderer<'a> = &'a dyn Fn(u32) -> Result<Vec<u8>>;
type RenderReply = Result<String, String>;
type PendingPages = HashMap<String, mpsc::SyncSender<RenderReply>>;
static PENDING_PAGES: LazyLock<Mutex<PendingPages>> = LazyLock::new(Mutex::default);

#[derive(Serialize)]
pub(crate) struct PageRequest {
    token: String,
    page: u32,
}

#[tauri::command]
pub(crate) async fn converter_run_rendered_pdf(
    job: Job,
    render_requests: Channel<PageRequest>,
    op_id: String,
) -> Result<Vec<PathBuf>, String> {
    with_operation(op_id, move |handle| {
        if !cfg!(windows) {
            bail!("PDF.js image exports are available on Windows");
        }
        run(
            job,
            Some(&|page| request_page(&render_requests, page, handle)),
            handle,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn converter_render_reply(
    token: String,
    result: RenderReply,
) -> Result<(), String> {
    let sender = PENDING_PAGES
        .lock()
        .remove(&token)
        .ok_or_else(|| "The PDF page render is no longer pending".to_string())?;
    sender
        .send(result)
        .map_err(|_| "The PDF conversion ended".to_string())
}

// Request and stage one page at a time so a large range never accumulates PNGs in IPC or memory.
fn request_page(channel: &Channel<PageRequest>, page: u32, handle: &OpHandle) -> Result<Vec<u8>> {
    check_canceled(handle)?;
    let token = uuid::Uuid::new_v4().to_string();
    let (sender, receiver) = mpsc::sync_channel(1);
    PENDING_PAGES.lock().insert(token.clone(), sender);
    let result = (|| {
        channel.send(PageRequest {
            token: token.clone(),
            page,
        })?;
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            check_canceled(handle)?;
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(reply) => {
                    return images::decode_rendered_png(
                        &reply.map_err(anyhow::Error::msg)?,
                        160 * 1024 * 1024,
                    )
                }
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
                Err(_) => bail!("Timed out rendering the PDF page"),
            }
        }
    })();
    PENDING_PAGES.lock().remove(&token);
    result.with_context(|| format!("Cannot render PDF page {page}"))
}
