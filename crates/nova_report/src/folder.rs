//! The reports on disk: one folder per report, named by its nonce.
//!
//! `report.json` is the exact message for the Office, and the other files are
//! the ones it names. It is written last, so a folder without it is a report
//! that the game did not finish, and nothing sends it.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use nova_assets::storage::{worlds_root, write_atomic};
use serde_json::Value;

/// The message of a report.
const MESSAGE_FILE: &str = "report.json";

/// The folder of all reports, beside the saved worlds. `None` when the platform
/// names no data folder.
pub fn reports_root() -> Option<PathBuf> {
    Some(worlds_root()?.with_file_name("reports"))
}

/// One report in its folder.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredReport {
    folder: PathBuf,
    /// The message for the Office.
    pub message: Value,
}

impl StoredReport {
    /// Write a report below `root`. Add the file names and inline pictures to the message.
    pub fn write(root: &Path, mut message: Value, files: &[(String, Vec<u8>)]) -> io::Result<Self> {
        let nonce = message["nonce"].as_str().unwrap_or_default();
        let folder = root.join(nonce);
        let mut body = message["body"].as_str().unwrap_or_default().to_owned();
        for (name, data) in files {
            write_atomic(&folder.join(name), data)?;
            if name.ends_with(".png") {
                body.push_str(&format!("\n\n![{name}](attachment:{name})"));
            }
        }
        message["body"] = body.into();
        message["files"] = files.iter().map(|(name, _)| name.as_str()).collect();
        write_atomic(&folder.join(MESSAGE_FILE), message.to_string().as_bytes())?;
        Ok(Self { folder, message })
    }

    /// The reports below `root` that wait for the Office, the oldest first.
    pub fn waiting(root: &Path) -> Vec<Self> {
        let mut found: Vec<_> = fs::read_dir(root)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let folder = entry.ok()?.path();
                let file = folder.join(MESSAGE_FILE);
                let written = fs::metadata(&file).ok()?.modified().ok()?;
                let message = serde_json::from_slice(&fs::read(&file).ok()?).ok()?;
                Some((written, Self { folder, message }))
            })
            .collect();
        found.sort_by_key(|(written, _)| *written);
        found.into_iter().map(|(_, report)| report).collect()
    }

    /// The ID that makes the report only one ticket.
    pub fn nonce(&self) -> &str {
        self.message["nonce"].as_str().unwrap_or_default()
    }

    /// The names of the files, in the order the Office wants them.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        let names = self.message["files"].as_array();
        names.into_iter().flatten().filter_map(Value::as_str)
    }

    /// The content of one file.
    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        fs::read(self.folder.join(name))
    }

    /// Remove the report. The message goes first, so a report that is removed
    /// only in part is never sent.
    pub fn remove(self) -> io::Result<()> {
        fs::remove_file(self.folder.join(MESSAGE_FILE))?;
        for name in self.files() {
            fs::remove_file(self.folder.join(name))?;
        }
        fs::remove_dir(&self.folder)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_report_waits_on_disk_until_it_is_removed() {
        let root = tempfile::tempdir().unwrap();
        assert!(StoredReport::waiting(root.path()).is_empty());
        let files = [("a.png".to_owned(), vec![1]), ("b.txt".to_owned(), vec![])];
        let report = StoredReport::write(root.path(), json!({"nonce": "n-1"}), &files).unwrap();
        assert_eq!(report.files().collect::<Vec<_>>(), ["a.png", "b.txt"]);
        assert_eq!(report.read("a.png").unwrap(), [1]);
        // The game ended while it wrote this one.
        fs::create_dir(root.path().join("n-2")).unwrap();
        fs::write(root.path().join("n-2/a.png"), [1]).unwrap();
        assert_eq!(
            StoredReport::waiting(root.path()),
            std::slice::from_ref(&report)
        );
        report.remove().unwrap();
        assert!(!root.path().join("n-1").exists());
        assert!(StoredReport::waiting(root.path()).is_empty());
    }
}
