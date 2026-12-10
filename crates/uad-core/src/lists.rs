//! The UAD-ng debloat list.
//!
//! Format (verified against UAD-ng 1.3.1): a JSON **object**, keyed by package
//! id — not an array. Each value has `list`, `description`, `dependencies`,
//! `neededBy`, `labels`, `removal`. There is no `id` field; the map key is it.
//! Counts on the embedded snapshot: 5,399 entries — Oem 4,255, Misc 433,
//! Aosp 273, Carrier 254, Google 184; Recommended 3,018, Advanced 1,160,
//! Expert 923, Unsafe 298.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Remote list, fetched on launch in the background (never blocking the UI).
/// Parsed *before* it overwrites the cache — an invalid download must never
/// destroy a good cache.
pub const REMOTE_LISTS_URL: &str = "https://raw.githubusercontent.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation/main/resources/assets/uad_lists.json";
/// UAD-ng's body limit for the remote list.
pub const REMOTE_LISTS_MAX_BYTES: usize = 8 * 1024 * 1024;
/// Pinned embedded snapshot, so the app works offline.
pub const EMBEDDED_LISTS: &str = include_str!("../assets/uad_lists.json");

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UadList {
    #[default]
    All,
    Aosp,
    Carrier,
    Google,
    Misc,
    Oem,
    Pending,
    Unlisted,
}

impl UadList {
    pub const ALL: [Self; 8] = [
        Self::All,
        Self::Aosp,
        Self::Carrier,
        Self::Google,
        Self::Misc,
        Self::Oem,
        Self::Pending,
        Self::Unlisted,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All lists",
            Self::Aosp => "AOSP",
            Self::Carrier => "Carrier",
            Self::Google => "Google",
            Self::Misc => "Misc",
            Self::Oem => "OEM",
            Self::Pending => "Pending",
            Self::Unlisted => "Unlisted",
        }
    }
}

impl std::fmt::Display for UadList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Removal {
    All,
    #[default]
    Recommended,
    Advanced,
    Expert,
    Unsafe,
    Unlisted,
}

impl Removal {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Recommended,
        Self::Advanced,
        Self::Expert,
        Self::Unsafe,
        Self::Unlisted,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Recommended => "Recommended",
            Self::Advanced => "Advanced",
            Self::Expert => "Expert",
            Self::Unsafe => "Unsafe",
            Self::Unlisted => "Unlisted",
        }
    }
    /// One-line consequence for the detail pane. Never colour alone.
    pub fn consequence(self) -> &'static str {
        match self {
            Self::Recommended => "Safe to remove",
            Self::Advanced => "May affect some features",
            Self::Expert => "May break things — know what it does first",
            Self::Unsafe => "High risk — can break the phone. Expert mode only.",
            Self::Unlisted => "Not evaluated yet",
            Self::All => "",
        }
    }
}

impl std::fmt::Display for Removal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PackageState {
    All,
    #[default]
    Enabled,
    Uninstalled,
    Disabled,
}

impl PackageState {
    pub const ALL: [Self; 4] = [Self::All, Self::Enabled, Self::Uninstalled, Self::Disabled];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All packages",
            Self::Enabled => "Enabled",
            Self::Uninstalled => "Uninstalled",
            Self::Disabled => "Disabled",
        }
    }
    /// The state a package ends in after the opposite action.
    pub fn opposite(self, disable: bool) -> Self {
        match self {
            Self::Enabled => {
                if disable {
                    Self::Disabled
                } else {
                    Self::Uninstalled
                }
            }
            Self::Uninstalled | Self::Disabled => Self::Enabled,
            Self::All => Self::All,
        }
    }
}

impl std::fmt::Display for PackageState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// One entry of the debloat list. `id` comes from the map key, not the JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    #[serde(skip, default)]
    pub id: String,
    #[serde(default)]
    pub list: UadList,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub needed_by: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub removal: Removal,
}

impl Default for Package {
    fn default() -> Self {
        Self {
            id: String::new(),
            list: UadList::Unlisted,
            description: String::new(),
            dependencies: Vec::new(),
            needed_by: Vec::new(),
            labels: Vec::new(),
            removal: Removal::Unlisted,
        }
    }
}

/// The list database: package id -> entry.
pub type PackageMap = HashMap<String, Package>;

/// Parse a list JSON document (object form). Unknown fields (e.g. NG's
/// dropped `suggestions`, typo keys) are ignored, matching UAD-ng.
pub fn parse_lists(json: &str) -> Result<PackageMap, serde_json::Error> {
    let mut map: HashMap<String, Package> = serde_json::from_str(json)?;
    for (id, pkg) in map.iter_mut() {
        pkg.id = id.clone();
    }
    Ok(map)
}

/// The embedded pinned snapshot.
pub fn load_embedded_lists() -> PackageMap {
    parse_lists(EMBEDDED_LISTS).expect("embedded uad_lists.json must parse")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_list_parses_and_counts() {
        let map = load_embedded_lists();
        assert_eq!(map.len(), 5399, "UAD-ng 1.3.1 snapshot has 5,399 entries");
        let jelly = map.get("org.lineageos.jelly").expect("sample entry");
        assert_eq!(jelly.list, UadList::Oem);
        assert_eq!(jelly.removal, Removal::Recommended);
        assert!(jelly.description.contains("LineageOS Browser"));
    }

    #[test]
    fn object_form_not_array() {
        let map = parse_lists(r#"{"com.example.app":{"list":"Google","description":"x","dependencies":[],"neededBy":[],"labels":[],"removal":"Advanced"}}"#).unwrap();
        assert_eq!(map["com.example.app"].id, "com.example.app");
        assert_eq!(map["com.example.app"].removal, Removal::Advanced);
    }

    #[test]
    fn opposite_state() {
        assert_eq!(
            PackageState::Enabled.opposite(false),
            PackageState::Uninstalled
        );
        assert_eq!(PackageState::Enabled.opposite(true), PackageState::Disabled);
        assert_eq!(
            PackageState::Uninstalled.opposite(false),
            PackageState::Enabled
        );
    }
}
