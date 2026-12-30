#![cfg(debug_assertions)]

#[path = "../debug/llog_file.rs"]
mod debug_bundle;

mod delete_system_tests;
mod test_cases;
mod test_orchestrator;

fn ai_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.ai")
}

#[test]
#[ignore = "Run explicitly with pnpm autotest. Queued cases can delete their targets."]
fn autotest() -> Result<(), String> {
    test_orchestrator::run_queue()
}
