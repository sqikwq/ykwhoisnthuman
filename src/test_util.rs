//! Shared helpers for tests.
//!
//! Every temporary directory lives under the system temp directory and is
//! removed when the guard is dropped, so unit tests never touch the real user
//! save directory.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// An isolated directory that cleans itself up.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Creates a fresh directory with a process-unique name.
    pub fn new(label: &str) -> Self {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("ykw-test-{}-{label}-{counter}", std::process::id()));

        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp directory");

        Self { path }
    }

    /// Returns the directory path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
