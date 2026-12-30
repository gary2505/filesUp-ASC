//! Cancel Registry - Cooperative cancellation for async operations
//!
//! Provides a global registry for tracking and cancelling in-flight operations:
//! 1. Register operation with its request_id (`register_op`) and keep the `OpHandle`
//! 2. Frontend can send cancel_operation command with the SAME request_id
//! 3. Backend checks `is_canceled` (sync loops) or `canceled` (async) between work items,
//!    yielding to the runtime now and then so the cancel command itself gets CPU
//! 4. Return E_CANCELED error to gracefully abort
//!
//! Part of the bulletproof GPS (Global Priority Scheduler) system.
//!
//! Id contract: Tauri matches command arguments by the camelCase Rust parameter name,
//! so the frontend sends the id as `opId` and cancels with
//! `invoke('cancel_operation', { requestId })`.
//!
//! Cancellation is sticky in both directions:
//! - AFTER the cancel: the handle wraps a `CancellationToken`, so every later check sees
//!   it and a waiter that registers later still wakes (a one-shot `Notify` had already
//!   forgotten the signal by the next poll).
//! - BEFORE the registration: a cancel for an id that is not registered yet is kept, so
//!   a request the frontend already dropped is born cancelled and never starts its disk
//!   work.

use dashmap::mapref::entry::Entry;
use dashmap::DashMap;
use once_cell::sync::Lazy;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// Error code returned by an operation that observed its cancel.
pub const E_CANCELED: &str = "E_CANCELED";

/// How long a cancel is kept for an operation that never came to register.
const EARLY_CANCEL_TTL: Duration = Duration::from_secs(30);

/// Handle for a cancellable operation
///
/// Internally a `CancellationToken`: once cancelled it stays cancelled, so a check that
/// runs after the cancel sees it.
#[derive(Clone)]
pub struct OpHandle(CancellationToken);

/// One registry entry: the operation's token, or an already-cancelled token when the
/// cancel arrived before the operation registered.
struct OpSlot {
    token: CancellationToken,
    created: Instant,
}

/// Global registry of in-flight operations
///
/// Maps request_id (String) → OpSlot
/// Thread-safe via DashMap (lock-free concurrent hash map)
static OPS: Lazy<DashMap<String, OpSlot>> = Lazy::new(DashMap::new);

/// Register a new operation with the given ID
///
/// Call this at the start of every cancellable operation.
/// Returns a handle that can be checked for cancellation. A cancel that arrived under
/// this id before the registration makes the handle start already cancelled.
///
/// # Arguments
/// * `id` - Unique request_id (usually UUID from frontend)
///
/// # Returns
/// OpHandle that can be passed to `is_canceled()` / `canceled()` to check status
pub fn register_op(id: &str) -> OpHandle {
    // `entry` holds the shard lock across both arms, so a cancel racing this
    // registration either finds the slot (and cancels this very token) or finds it
    // vacant and leaves an already-cancelled one for the registration to pick up.
    let token = match OPS.entry(id.to_string()) {
        Entry::Occupied(slot) => slot.get().token.clone(),
        Entry::Vacant(slot) => {
            let token = CancellationToken::new();
            let _ = slot.insert(OpSlot { token: token.clone(), created: Instant::now() });
            token
        }
    };
    OpHandle(token)
}

/// Cancel an operation by ID
///
/// Call this from the cancel_operation command when frontend requests cancellation.
///
/// # Arguments
/// * `id` - Request ID to cancel
pub fn cancel_op(id: &str) {
    match OPS.entry(id.to_string()) {
        // Registered: cancel it in place; the operation's own cleanup_op removes the entry.
        Entry::Occupied(slot) => slot.get().token.cancel(),
        // Not registered (yet): keep an already-cancelled token, so a registration that
        // arrives after this cancel starts cancelled instead of doing obsolete work.
        Entry::Vacant(slot) => {
            let token = CancellationToken::new();
            token.cancel();
            let _ = slot.insert(OpSlot { token, created: Instant::now() });
        }
    }
    // Forget cancels no operation came to claim (and entries cancelled long ago).
    OPS.retain(|_, slot| !(slot.token.is_cancelled() && slot.created.elapsed() >= EARLY_CANCEL_TTL));
}

/// Check if operation was cancelled (non-blocking, no `.await` needed)
///
/// Use this in tight sync loops — a walkdir loop or a per-file step — between work items.
///
/// # Arguments
/// * `handle` - OpHandle from `register_op()`
///
/// # Returns
/// true if cancelled, false if still active
pub fn is_canceled(handle: &OpHandle) -> bool {
    handle.0.is_cancelled()
}

/// Check if operation was cancelled (non-blocking)
///
/// Async form of `is_canceled` for `.await` call sites: resolves at once, it never
/// waits for the cancel.
///
/// # Arguments
/// * `handle` - OpHandle from `register_op()`
///
/// # Returns
/// true if cancelled, false if still active
pub async fn canceled(handle: &OpHandle) -> bool {
    is_canceled(handle)
}

pub async fn wait_for_cancel(handle: &OpHandle) {
    handle.0.cancelled().await;
}

/// Cleanup operation from registry
///
/// Call this when operation completes (success, error or cancel).
/// Removes from registry to prevent memory leaks.
///
/// # Arguments
/// * `id` - Request ID to cleanup
pub fn cleanup_op(id: &str) {
    if OPS.remove(id).is_some() {
        // eprintln!("[cancel] Cleaned up operation: {}", id);
    }
}

/// Tauri command handler for cancellation requests
///
/// Invoked by frontend via `invoke('cancel_operation', { requestId })`
///
/// # Arguments
/// * `request_id` - ID of operation to cancel
///
/// # Returns
/// Ok(()) always (cancellation is best-effort)
#[tauri::command]
pub async fn cancel_operation(request_id: String) -> Result<(), String> {
    cancel_op(&request_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Distinct ids per test: the registry is global and tests run in parallel.
    const STICKY: &str = "cancel-test-sticky";
    const EARLY: &str = "cancel-test-early";
    const WAIT: &str = "cancel-test-wait";
    const CLEANUP: &str = "cancel-test-cleanup";
    const EXPIRE: &str = "cancel-test-expire";
    const SWEEP_A: &str = "cancel-test-sweep-a";
    const SWEEP_B: &str = "cancel-test-sweep-b";

    #[tokio::test]
    async fn cancel_is_seen_by_every_later_check() {
        let handle = register_op(STICKY);
        assert!(!canceled(&handle).await);
        cancel_op(STICKY);
        // The Notify-based handle returned false here: the signal was already gone
        // when the walk polled again.
        assert!(canceled(&handle).await);
        assert!(is_canceled(&handle));
        assert!(is_canceled(&handle));
    }

    #[tokio::test]
    async fn cancel_before_registration_starts_cancelled() {
        // The frontend gave up before this request registered.
        cancel_op(EARLY);
        let handle = register_op(EARLY);
        assert!(canceled(&handle).await);

        cleanup_op(EARLY);
        assert!(!OPS.contains_key(EARLY));
    }

    #[tokio::test]
    async fn waiter_registered_after_cancel_still_wakes() {
        let handle = register_op(WAIT);
        cancel_op(WAIT);
        // Awaited AFTER the cancel: with the Notify-based handle this waiter slept
        // forever, because notify_waiters only reached waiters registered before it.
        tokio::time::timeout(Duration::from_secs(1), handle.0.cancelled())
            .await
            .expect("waiter must wake after the cancel");
        cleanup_op(WAIT);
    }

    #[test]
    fn cleanup_removes_state_and_a_late_cancel_misses_the_finished_op() {
        let handle = register_op(CLEANUP);
        cleanup_op(CLEANUP);
        assert!(!OPS.contains_key(CLEANUP));

        // Finished already: the cancel is remembered, but the returned handle is untouched.
        cancel_op(CLEANUP);
        assert!(!is_canceled(&handle));
        cleanup_op(CLEANUP);
        assert!(!OPS.contains_key(CLEANUP));
    }

    #[test]
    fn cancel_nobody_claims_expires() {
        cancel_op(EXPIRE); // nothing registered under this id
        assert!(OPS.contains_key(EXPIRE));

        // Age it past the TTL; the next unrelated cancel sweeps it out.
        OPS.get_mut(EXPIRE).unwrap().created =
            Instant::now().checked_sub(EARLY_CANCEL_TTL).expect("system uptime shorter than the TTL");
        cancel_op(SWEEP_A);
        assert!(!OPS.contains_key(EXPIRE));

        cleanup_op(SWEEP_A);
    }

    #[test]
    fn cancel_sweeps_only_cancelled_entries() {
        let keep = register_op("cancel-test-keep");
        let old = register_op("cancel-test-old");
        OPS.get_mut("cancel-test-old").unwrap().created =
            Instant::now().checked_sub(EARLY_CANCEL_TTL).expect("system uptime shorter than the TTL");
        // `old` is aged but NOT cancelled: the sweep must leave it alone, and a later
        // cancel must still reach it.
        cancel_op(SWEEP_B);
        assert!(OPS.contains_key("cancel-test-keep"));
        assert!(OPS.contains_key("cancel-test-old"));
        assert!(!is_canceled(&keep));
        assert!(!is_canceled(&old));
        cancel_op("cancel-test-old");
        assert!(is_canceled(&old));

        cleanup_op("cancel-test-keep");
        cleanup_op("cancel-test-old");
        cleanup_op(SWEEP_B);
    }
}
