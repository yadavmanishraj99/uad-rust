//! Snapshot / backup, export and import.
//!
//! Ported from UAD-ng `save.rs` / `utils.rs`, with one deliberate fix:
//! restore matches packages to the **per-user** id from the backup file.
//! UAD-ng uses a single `selected_user` for all users in the file, which
//! looks like a bug — do not copy it.
//!
//! A snapshot backs up **all** packages for each user, not only changed
//! ones, and is taken *before* the first command of a batch.

use crate::lists::{PackageState, Removal, UadList};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorePackage {
    pub name: String,
    pub description: String,
    pub removal: Removal,
    pub state: PackageState,
    pub list: UadList,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserBackup {
    pub id: u16,
    pub packages: Vec<CorePackage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneBackup {
    pub device_id: String,
    pub users: Vec<UserBackup>,
}

impl PhoneBackup {
    /// File name UAD-ng uses: `<device_id>/YYYY-MM-DD_HH-MM-SS.json`.
    /// The caller supplies the timestamped file name.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// Export selection: one package id per line, no header.
/// (UAD-ng writes this to the current working directory as
/// `selection_export.txt`.)
pub fn export_selection(ids: &[&str]) -> String {
    let mut out = String::new();
    for id in ids {
        out.push_str(id);
        out.push('\n');
    }
    out
}

/// Import a selection file: one package id per line, blank lines and
/// surrounding whitespace ignored. UAD-ng has no import — this is new.
pub fn import_selection(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Export uninstalled packages as CSV: header `Package Name,Description`,
/// newlines in descriptions replaced with spaces.
pub fn export_uninstalled_csv(packages: &[(String, String)]) -> String {
    let mut out = String::from("Package Name,Description\n");
    for (name, description) in packages {
        out.push_str(name);
        out.push(',');
        out.push_str(&description.replace('\n', " "));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_round_trips() {
        let backup = PhoneBackup {
            device_id: "emulator-5554".into(),
            users: vec![UserBackup {
                id: 0,
                packages: vec![CorePackage {
                    name: "com.example.app".into(),
                    description: "Example".into(),
                    removal: Removal::Recommended,
                    state: PackageState::Enabled,
                    list: UadList::Google,
                }],
            }],
        };
        let json = backup.to_json_pretty().unwrap();
        assert_eq!(PhoneBackup::from_json(&json).unwrap(), backup);
    }

    #[test]
    fn selection_export_import_round_trips() {
        let exported = export_selection(&["com.a", "com.b"]);
        assert_eq!(exported, "com.a\ncom.b\n");
        assert_eq!(
            import_selection("com.a\n\n  com.b  \n"),
            vec!["com.a".to_string(), "com.b".to_string()]
        );
    }
}
