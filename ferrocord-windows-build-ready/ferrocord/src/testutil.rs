//! Helpers for tests that need a throwaway folder on disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::discord::{Channel, Install, APP_ASAR};

/// A scratch directory that is removed again when dropped.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> Scratch {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ferrocord-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// A fake Discord whose `app.asar` contains the text "original".
    pub fn discord(&self) -> Install {
        let resources = self.0.join("resources");
        fs::create_dir_all(&resources).unwrap();
        fs::write(resources.join(APP_ASAR), "original").unwrap();
        Install {
            channel: Channel::Ptb,
            resources,
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
