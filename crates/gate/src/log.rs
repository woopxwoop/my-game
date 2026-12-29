//! Appends to data/gate.log. A big log is set aside as gate.old.log at the next start.
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

const MAX_BYTES: u64 = 1024 * 1024;

pub struct Log(Option<File>);

impl Log {
    /// Logging is a convenience: if the file can't be opened, the gate still runs.
    pub fn open(folder: &Path) -> Self {
        let _ = std::fs::create_dir_all(folder);
        let path = folder.join("gate.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = std::fs::rename(&path, folder.join("gate.old.log"));
        }
        Self(OpenOptions::new().create(true).append(true).open(path).ok())
    }

    pub fn line(&mut self, text: &str) {
        let line = format!(
            "{} {text}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
        // Not print!: it panics when there is nowhere to print to.
        let _ = std::io::stdout().write_all(line.as_bytes());
        if let Some(file) = &mut self.0 {
            let _ = file.write_all(line.as_bytes());
        }
    }
}
