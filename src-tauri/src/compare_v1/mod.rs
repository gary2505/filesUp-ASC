// filepath: src-tauri/src/compare_v1/mod.rs
//! File comparison (compare_v1): a line and word diff of two text files.
//! Kept apart from `compare` (folder comparison): different input, engine and state.

pub mod commands;
pub mod diff;
pub mod save;
pub mod types;
pub mod utils;
