pub mod debug_bundle;
pub mod report_storage;

#[cfg(test)]
struct TestDirectory(std::path::PathBuf);
#[cfg(test)]
impl TestDirectory {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}
#[cfg(test)]
impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[cfg(test)]
fn test_directory() -> std::io::Result<TestDirectory> {
    let path =
        std::env::temp_dir().join(format!("filesup-diagnostics-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&path)?;
    Ok(TestDirectory(path))
}
