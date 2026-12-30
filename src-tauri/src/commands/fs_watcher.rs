// src-tauri/src/commands/fs_watcher.rs
// File system watcher using notify crate - debounced directory change detection
use notify::event::{EventKind, ModifyKind};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

// Global watcher registry: path -> WatcherHandle
static WATCHERS: Lazy<Mutex<HashMap<String, WatchHandle>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

// 🔍 SEARCH: "watcher noise filter" - only item-list-affecting events reach the frontend.
// CRITICAL for next agent:
// 1) Drive roots (C:\) never go quiet on Windows: pagefile.sys rewrites, $RECYCLE.BIN and
//    System Volume Information churn. Unfiltered, every event re-triggered a panel refresh
//    loop (~every 2s). This filter is what makes auto-refresh safe to re-enable.
// 2) Only Create/Remove/Rename kinds matter for the item list. Content/metadata Modify
//    events (size/date columns) are deliberately ignored to keep watched roots quiet.
// 3) The rename-to-recycle-bin case (C:\foo.txt -> C:\$RECYCLE.BIN\S-...\foo.txt) must still
//    emit: its event carries BOTH paths, and the clean source path passes the noise check.
fn is_item_list_event(ev: &Event) -> bool {
    let list_relevant = matches!(
        ev.kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    if !list_relevant {
        return false;
    }
    const NOISE: [&str; 7] = [
        "pagefile.sys",
        "hiberfil.sys",
        "swapfile.sys",
        "dumpstack.log",
        "dumpstack.log.tmp",
        "$recycle.bin",
        "system volume information",
    ];
    ev.paths.iter().any(|p| match p.file_name().and_then(|n| n.to_str()) {
        Some(name) => {
            let lower = name.to_ascii_lowercase();
            !NOISE.contains(&lower.as_str())
        }
        None => false,
    })
}

struct WatchHandle {
    _watcher: RecommendedWatcher,     // Keep alive to prevent drop
    _last_event: Arc<Mutex<Instant>>, // Underscore prefix to suppress unused warning
}

#[tauri::command]
pub async fn watch_directory(path: String, app: AppHandle) -> Result<(), String> {

    // Check if already watching
    {
        let watchers = WATCHERS.lock().unwrap();
        if watchers.contains_key(&path) {
            return Ok(());
        }
    }

    let path_clone = path.clone();
    let (tx, rx) = channel();

    // Create watcher
    let mut watcher: RecommendedWatcher =
        notify::recommended_watcher(move |res: Result<Event, _>| {
            let _ = tx.send(res);
        })
        .map_err(|e| format!("Failed to create watcher: {}", e))?;

    // Watch the directory (non-recursive for performance)
    watcher
        .watch(std::path::Path::new(&path), RecursiveMode::NonRecursive)
        .map_err(|e| format!("Failed to watch path: {}", e))?;

    // checked_sub: plain subtraction panics if the monotonic clock epoch is <3s ago
    let last_event = Arc::new(Mutex::new(
        Instant::now()
            .checked_sub(Duration::from_secs(3))
            .unwrap_or_else(Instant::now),
    ));
    let last_clone = Arc::clone(&last_event);

    // Spawn debounced event loop
    std::thread::spawn(move || {
        let debounce = Duration::from_secs(2); // 2-second debounce

        loop {
            match rx.recv() {
                Ok(res) => {
                    match res {
                        Ok(ev) => {
                // 🔍 Noise gate (see is_item_list_event): OS churn never resets the
                // debounce window and never emits, so quiet folders stay quiet.
                if !is_item_list_event(&ev) {
                    continue;
                }
                // Check if enough time has passed since last event
                let mut last = last_clone.lock().unwrap();
                if last.elapsed() < debounce {
                    // 🔍 FIX: events inside the window were previously DROPPED, so a
                    // change arriving <2s after a previous emit never reached the UI.
                    // Coalesce instead: swallow further events until the window closes,
                    // then emit ONE trailing event.
                    drop(last);
                    loop {
                        let elapsed = last_clone.lock().unwrap().elapsed();
                        if elapsed >= debounce {
                            break;
                        }
                        match rx.recv_timeout(debounce - elapsed) {
                            Ok(_) => {} // swallow — still inside window
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    let mut last = last_clone.lock().unwrap();
                    *last = Instant::now();
                    drop(last);

                    // Emit Tauri event to frontend
                    let _ = app.emit("directory-changed", &path_clone);
                    continue;
                }
                *last = Instant::now();
                drop(last);

                // Emit Tauri event to frontend
                let _ = app.emit("directory-changed", &path_clone);
                        }
                        Err(_e) => {
                            // 🔍 SEARCH: "dead watcher detection" - deleting the watched folder
                            // itself invalidates the OS handle and notify reports an error (NOT
                            // a Remove event), so without this check the panels would never learn
                            // the folder died. Emit once (the frontend's path_exists check turns
                            // it into filesup:folder-deleted → panels navigate up), then stop.
                            if !std::path::Path::new(&path_clone).exists() {
                                let _ = app.emit("directory-changed", &path_clone);
                                WATCHERS.lock().unwrap().remove(&path_clone);
                                return;
                            }
                            // ✅ Still exists - keep watching (transient error; folder may
                            // have been temporarily unavailable, deleted then restored)
                        }
                    }
                }
                Err(_) => {
                    break; // Exit loop only if channel is closed
                }
            }
        }
    });

    // Store watcher to prevent drop
    {
        let mut watchers = WATCHERS.lock().unwrap();
        watchers.insert(
            path.clone(),
            WatchHandle {
                _watcher: watcher,
                _last_event: last_event,
            },
        );
    }

    Ok(())
}

#[tauri::command]
pub async fn unwatch_directory(path: String) -> Result<(), String> {
    let mut watchers = WATCHERS.lock().unwrap();
    watchers.remove(&path);
    Ok(())
}

#[tauri::command]
pub async fn get_watched_directories() -> Result<Vec<String>, String> {
    let watchers = WATCHERS.lock().unwrap();
    Ok(watchers.keys().cloned().collect())
}
