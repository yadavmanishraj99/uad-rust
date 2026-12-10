//! Filtering for the package list.
//!
//! Filtering produces **indices** into the master list, never copies —
//! the virtualized UI then realises only the rows in view. Search matches
//! id + description, case-insensitive, and is meant to be debounced
//! (150–300 ms) and run off the UI thread.

use crate::adb::DevicePackage;
use crate::lists::{PackageState, Removal, UadList};

/// One row as the UI sees it. `selected` is the batch mark (checkbox);
/// `current` is the detail-pane selection. They are different actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    pub id: String,
    pub state: PackageState,
    pub list: UadList,
    pub removal: Removal,
    pub description: String,
    pub selected: bool,
    pub current: bool,
}

impl From<&DevicePackage> for PackageInfo {
    fn from(p: &DevicePackage) -> Self {
        Self {
            id: p.id.clone(),
            state: p.state,
            list: p.list,
            removal: p.removal,
            description: p.description.clone(),
            selected: false,
            current: false,
        }
    }
}

impl From<DevicePackage> for PackageInfo {
    fn from(p: DevicePackage) -> Self {
        PackageInfo::from(&p)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub query: String,
    pub list: UadList,
    pub state: PackageState,
    pub removal: Removal,
}

impl Filter {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            list: UadList::All,
            state: PackageState::All,
            removal: Removal::All,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.query.trim().is_empty()
            && self.list == UadList::All
            && self.state == PackageState::All
            && self.removal == Removal::All
    }

    /// Indices of matching packages, in master-list order.
    pub fn apply(&self, packages: &[PackageInfo]) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        packages
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                (self.list == UadList::All || p.list == self.list)
                    && (self.state == PackageState::All || p.state == self.state)
                    && (self.removal == Removal::All || p.removal == self.removal)
                    && (query.is_empty()
                        || p.id.to_lowercase().contains(&query)
                        || p.description.to_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<PackageInfo> {
        vec![
            PackageInfo {
                id: "com.google.android.gms".into(),
                state: PackageState::Enabled,
                list: UadList::Google,
                removal: Removal::Advanced,
                description: "Google Play services".into(),
                selected: false,
                current: false,
            },
            PackageInfo {
                id: "com.samsung.android.app".into(),
                state: PackageState::Disabled,
                list: UadList::Oem,
                removal: Removal::Recommended,
                description: "Samsung app".into(),
                selected: false,
                current: false,
            },
            PackageInfo {
                id: "com.unknown.app".into(),
                state: PackageState::Enabled,
                list: UadList::Unlisted,
                removal: Removal::Unlisted,
                description: String::new(),
                selected: false,
                current: false,
            },
        ]
    }

    #[test]
    fn filter_by_list_state_removal_and_query() {
        let pkgs = sample();
        let mut f = Filter::new();
        assert_eq!(f.apply(&pkgs), vec![0, 1, 2]);
        f.list = UadList::Google;
        assert_eq!(f.apply(&pkgs), vec![0]);
        f.list = UadList::All;
        f.state = PackageState::Disabled;
        assert_eq!(f.apply(&pkgs), vec![1]);
        f.state = PackageState::All;
        f.removal = Removal::Unlisted;
        assert_eq!(f.apply(&pkgs), vec![2]);
        f.removal = Removal::All;
        f.query = "samsung".into();
        assert_eq!(f.apply(&pkgs), vec![1]);
        f.query = "PLAY SERVICES".into();
        assert_eq!(f.apply(&pkgs), vec![0]);
        f.query = "nothing matches".into();
        assert!(f.apply(&pkgs).is_empty());
    }
}
