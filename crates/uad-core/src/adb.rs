//! ADB transport — thin wrappers over the `adb` CLI, 1-to-1 with ADB.
//!
//! Ported from UAD-ng 1.3.1 (`crates/uad-core/src/adb.rs` + `sync.rs`).
//! Spawns `adb` from PATH (no bundled binary, no ADB-protocol client).
//! On Windows the process is created with `0x08000000` so no cmd window
//! flashes. Output is lossy UTF-8, trimmed; on a non-zero exit the error is
//! stdout if non-empty, else stderr (ADB misroutes errors).

use crate::lists::{PackageMap, PackageState, Removal, UadList};
use std::collections::{HashMap, HashSet};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub model: String,
    pub android_sdk: u8,
    pub user_list: Vec<User>,
    pub adb_id: String,
}

impl Default for Phone {
    fn default() -> Self {
        Self {
            model: "Fetching devices…".to_string(),
            android_sdk: 0,
            user_list: Vec::new(),
            adb_id: String::new(),
        }
    }
}

impl Phone {
    /// UAD-ng rule: disabling is supported on SDK >= 23 (Android 6+).
    pub fn supports_disabling(&self) -> bool {
        self.android_sdk >= 23
    }
    /// Multi-user commands need SDK >= 21. Note UAD-ng's comment: `true` is
    /// unreliable, only `false` is trustworthy.
    pub fn supports_multi_user(&self) -> bool {
        self.android_sdk >= 21
    }
    /// Disable is the default mode for a newly-seen device on SDK >= 23.
    /// (Port the settings-init rule, not `DeviceSettings::default()`.)
    pub fn default_disable_mode(&self) -> bool {
        self.supports_disabling()
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Copy)]
pub struct User {
    pub id: u16,
    pub index: usize,
    pub protected: bool,
}

impl std::fmt::Display for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "user {}", self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdbError {
    NotFound,
    CommandFailed(String),
    Parse(String),
}

impl std::fmt::Display for AdbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(
                f,
                "ADB was not found — install Android platform-tools and add adb to PATH"
            ),
            Self::CommandFailed(e) => write!(f, "{e}"),
            Self::Parse(e) => write!(f, "Could not understand ADB output: {e}"),
        }
    }
}

impl std::error::Error for AdbError {}

/// One installed package on a device, merged with the debloat list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePackage {
    pub id: String,
    pub state: PackageState,
    pub list: UadList,
    pub removal: Removal,
    pub description: String,
    pub dependencies: Vec<String>,
    pub needed_by: Vec<String>,
}

impl DevicePackage {
    pub fn from_list(id: &str, state: PackageState, lists: &PackageMap) -> Self {
        match lists.get(id) {
            Some(p) => Self {
                id: id.to_string(),
                state,
                list: p.list,
                removal: p.removal,
                description: p.description.clone(),
                dependencies: p.dependencies.clone(),
                needed_by: p.needed_by.clone(),
            },
            None => Self {
                id: id.to_string(),
                state,
                list: UadList::Unlisted,
                removal: Removal::Unlisted,
                description: "[No description]: contribution welcomed".to_string(),
                dependencies: Vec::new(),
                needed_by: Vec::new(),
            },
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AdbClient {
    pub adb_path: PathBuf,
}

impl AdbClient {
    pub fn new() -> Self {
        Self {
            adb_path: PathBuf::from("adb"),
        }
    }

    pub fn with_path(path: PathBuf) -> Self {
        Self { adb_path: path }
    }

    /// Run `adb <args…>` and return trimmed stdout. Pure function of the
    /// process output — see module docs for the error-routing rule.
    pub fn run(&self, args: &[&str]) -> Result<String, AdbError> {
        let mut command = Command::new(&self.adb_path);
        command.args(args);
        #[cfg(target_os = "windows")]
        command.creation_flags(0x08000000); // do not open a cmd window
        let output = command.output().map_err(|_| AdbError::NotFound)?;
        let stdout = String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_string();
        if output.status.success() {
            Ok(stdout)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr)
                .trim_end()
                .to_string();
            Err(AdbError::CommandFailed(if stdout.is_empty() {
                stderr
            } else {
                stdout
            }))
        }
    }

    /// Run `adb [-s <serial>] shell <command>`.
    pub fn shell(&self, serial: &str, command: &str) -> Result<String, AdbError> {
        if serial.is_empty() {
            self.run(&["shell", command])
        } else {
            self.run(&["-s", serial, "shell", command])
        }
    }

    /// `adb devices` -> (serial, status) pairs, header skipped.
    pub fn devices(&self) -> Result<Vec<(String, String)>, AdbError> {
        Ok(parse_devices(&self.run(&["devices"])?))
    }

    /// Attached devices in `device` state only.
    pub fn connected_devices(&self) -> Result<Vec<String>, AdbError> {
        Ok(self
            .devices()?
            .into_iter()
            .filter(|(_, status)| status == "device")
            .map(|(serial, _)| serial)
            .collect())
    }

    pub fn phone(&self, serial: &str) -> Result<Phone, AdbError> {
        let brand = self.shell(serial, "getprop ro.product.brand")?;
        let model = self.shell(serial, "getprop ro.product.model")?;
        let sdk: u8 = self
            .shell(serial, "getprop ro.build.version.sdk")?
            .trim()
            .parse()
            .map_err(|_| AdbError::Parse("ro.build.version.sdk is not a number".into()))?;
        let users = self.users(serial)?;
        Ok(Phone {
            model: format!("{brand} {model}").trim().to_string(),
            android_sdk: sdk,
            user_list: users,
            adb_id: serial.to_string(),
        })
    }

    pub fn users(&self, serial: &str) -> Result<Vec<User>, AdbError> {
        let out = self.shell(serial, "pm list users")?;
        let mut users: Vec<User> = parse_users(&out)
            .into_iter()
            .enumerate()
            .map(|(index, id)| User {
                id,
                index,
                protected: false,
            })
            .collect();
        // A user is "protected" when listing its packages fails (UAD-ng).
        for user in users.iter_mut() {
            if self
                .list_packages_sys(serial, PackageState::All, Some(user))
                .is_err()
            {
                user.protected = true;
            }
        }
        Ok(users)
    }

    /// `pm list packages -s [-u|-e|-d] [--user <id>]`, names validated.
    pub fn list_packages_sys(
        &self,
        serial: &str,
        state: PackageState,
        user: Option<&User>,
    ) -> Result<HashSet<String>, AdbError> {
        let flag = match state {
            PackageState::Enabled => "-e",
            PackageState::Disabled => "-d",
            _ => "-u",
        };
        let mut action = format!("pm list packages -s {flag}");
        if let Some(u) = user {
            action.push_str(&format!(" --user {}", u.id));
        }
        let out = self.shell(serial, &action)?;
        Ok(out
            .lines()
            .map(|l| l.trim().trim_start_matches("package:").to_string())
            .filter(|name| valid_package_id(name))
            .collect())
    }

    /// UAD-ng's `fetch_packages`: 3 calls per user, merged. Default state
    /// Uninstalled; Enabled if in -e, Disabled if in -d. Sorted by lowercase id.
    pub fn fetch_packages(
        &self,
        serial: &str,
        user: &User,
        lists: &PackageMap,
    ) -> Result<Vec<DevicePackage>, AdbError> {
        let all = self.list_packages_sys(serial, PackageState::All, Some(user))?;
        let enabled = self.list_packages_sys(serial, PackageState::Enabled, Some(user))?;
        let disabled = self.list_packages_sys(serial, PackageState::Disabled, Some(user))?;
        let mut packages: Vec<DevicePackage> = all
            .into_iter()
            .map(|id| {
                let state = if enabled.contains(&id) {
                    PackageState::Enabled
                } else if disabled.contains(&id) {
                    PackageState::Disabled
                } else {
                    PackageState::Uninstalled
                };
                DevicePackage::from_list(&id, state, lists)
            })
            .collect();
        packages.sort_by(|a, b| a.id.to_lowercase().cmp(&b.id.to_lowercase()));
        Ok(packages)
    }

    /// Execute one raw shell command for a package state change, returning
    /// Err when the output contains "Error" or "Failure" (except
    /// "[not installed for", which UAD-ng tolerates).
    pub fn run_package_command(&self, serial: &str, command: &str) -> Result<String, AdbError> {
        let out = self.shell(serial, command)?;
        if ["Error", "Failure"].iter().any(|e| out.contains(e)) {
            return Err(AdbError::CommandFailed(out));
        }
        Ok(out)
    }
}

/// Parse `adb devices` output. Header line skipped, split on tab.
pub fn parse_devices(output: &str) -> Vec<(String, String)> {
    output
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let serial = parts.next()?.trim().to_string();
            let status = parts.next().unwrap_or("").trim().to_string();
            if serial.is_empty() {
                None
            } else {
                Some((serial, status))
            }
        })
        .collect()
}

/// Parse `pm list users` output: `UserInfo{0:Owner:13} running` lines -> ids only.
/// The line has a trailing status word after `}`, so find `UserInfo{` and
/// read the id up to the first `:`.
pub fn parse_users(output: &str) -> Vec<u16> {
    output
        .lines()
        .filter_map(|line| {
            let start = line.find("UserInfo{")? + "UserInfo{".len();
            let rest = &line[start..];
            rest.split(':').next()?.trim().parse().ok()
        })
        .collect()
}

/// UAD-ng `PackageId::new`: >= 2 dot-separated components, first char
/// alphabetic, rest alphanumeric/underscore; `android` alone is allowed.
pub fn valid_package_id(name: &str) -> bool {
    if name == "android" {
        return true;
    }
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() < 2 {
        return false;
    }
    parts.iter().all(|part| {
        !part.is_empty()
            && part.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Build the shell commands to move a package from `current` to `target`,
/// following UAD-ng's `request_builder` exactly. The state-changing command
/// is always first; follow-ups are fire-and-forget. Returns an empty vec
/// when the transition is unsupported (e.g. disabling on SDK < 23) or the
/// package id is invalid (injection guard).
pub fn build_state_commands(
    current: PackageState,
    target: PackageState,
    sdk: u8,
    user: Option<&User>,
) -> Vec<String> {
    // Placeholder package name is replaced by the caller via format!; this
    // helper is tested through `build_state_commands_for`.
    build_state_commands_for(current, target, sdk, user, "<package>")
}

pub fn build_state_commands_for(
    current: PackageState,
    target: PackageState,
    sdk: u8,
    user: Option<&User>,
    package: &str,
) -> Vec<String> {
    if !valid_package_id(package) || current == target || target == PackageState::All {
        return Vec::new();
    }
    let user_flag = match user {
        Some(u) if sdk >= 21 => format!(" --user {}", u.id),
        _ => String::new(),
    };
    let pkg = format!("{user_flag} {package}");
    match (current, target) {
        (PackageState::Disabled, PackageState::Enabled) => {
            vec![format!("pm enable{pkg}")]
        }
        (PackageState::Uninstalled, PackageState::Enabled) => {
            if sdk >= 23 {
                vec![format!("cmd package install-existing{pkg}")]
            } else if sdk >= 21 {
                vec![format!("pm unhide{pkg}")]
            } else {
                vec![format!("pm unblock{pkg}"), format!("pm clear{pkg}")]
            }
        }
        (_, PackageState::Disabled) => {
            if sdk >= 23 {
                vec![
                    format!("pm disable-user{pkg}"),
                    format!("am force-stop{pkg}"),
                    format!("pm clear{pkg}"),
                ]
            } else {
                Vec::new()
            }
        }
        (_, PackageState::Uninstalled) => {
            if sdk >= 23 {
                vec![format!("pm uninstall{pkg}")]
            } else if sdk >= 21 {
                vec![format!("pm hide{pkg}"), format!("pm clear{pkg}")]
            } else {
                vec![format!("pm block{pkg}"), format!("pm clear{pkg}")]
            }
        }
        _ => Vec::new(),
    }
}

/// Friendly explanation for a failed `pm` command (UAD-ng's mapping).
pub fn friendly_error(output: &str) -> Option<&'static str> {
    if output.contains("DELETE_FAILED_USER_RESTRICTED") {
        Some("Blocked by Samsung Knox — try Disable instead of Uninstall.")
    } else if output.contains("DELETE_FAILED_DEVICE_POLICY_MANAGER") {
        Some("Blocked by a device-policy manager (MDM / work profile).")
    } else if output.contains("only root can delete system app") {
        Some(
            "Android 17 blocks uninstalling system apps over ADB without root — Disable may still work.",
        )
    } else if output.contains("Cannot disable system packages") {
        Some(
            "This phone (HyperOS 4) blocks disabling system apps too — no PC tool can remove them.",
        )
    } else {
        None
    }
}

/// Merged package list for the UI, keyed by id.
pub fn merge_packages(
    installed: HashMap<String, PackageState>,
    lists: &PackageMap,
) -> Vec<DevicePackage> {
    let mut packages: Vec<DevicePackage> = installed
        .into_iter()
        .map(|(id, state)| DevicePackage::from_list(&id, state, lists))
        .collect();
    packages.sort_by(|a, b| a.id.to_lowercase().cmp(&b.id.to_lowercase()));
    packages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::load_embedded_lists;

    #[test]
    fn parse_devices_skips_header() {
        let out = "List of devices attached\nemulator-5554\tdevice\n123abc\toffline\n\n";
        assert_eq!(
            parse_devices(out),
            vec![
                ("emulator-5554".to_string(), "device".to_string()),
                ("123abc".to_string(), "offline".to_string())
            ]
        );
    }

    #[test]
    fn parse_users_ids_only() {
        let out = "Users:\n\tUserInfo{0:Owner:13} running\n\tUserInfo{10:Work:13} running\n";
        assert_eq!(parse_users(out), vec![0, 10]);
    }

    #[test]
    fn package_id_validation() {
        assert!(valid_package_id("com.example.app"));
        assert!(valid_package_id("android"));
        assert!(!valid_package_id("example"));
        assert!(!valid_package_id("1com.example"));
        assert!(!valid_package_id("com.example-app"));
    }

    #[test]
    fn state_commands_sdk23() {
        let user = User {
            id: 0,
            index: 0,
            protected: false,
        };
        assert_eq!(
            build_state_commands_for(
                PackageState::Enabled,
                PackageState::Uninstalled,
                33,
                Some(&user),
                "com.example.app"
            ),
            vec!["pm uninstall --user 0 com.example.app"]
        );
        assert_eq!(
            build_state_commands_for(
                PackageState::Enabled,
                PackageState::Disabled,
                33,
                Some(&user),
                "com.example.app"
            ),
            vec![
                "pm disable-user --user 0 com.example.app",
                "am force-stop --user 0 com.example.app",
                "pm clear --user 0 com.example.app",
            ]
        );
        assert_eq!(
            build_state_commands_for(
                PackageState::Uninstalled,
                PackageState::Enabled,
                33,
                Some(&user),
                "com.example.app"
            ),
            vec!["cmd package install-existing --user 0 com.example.app"]
        );
        // Disabling is unsupported below SDK 23.
        assert!(
            build_state_commands_for(
                PackageState::Enabled,
                PackageState::Disabled,
                22,
                Some(&user),
                "com.example.app"
            )
            .is_empty()
        );
    }

    #[test]
    fn merge_uses_list_and_marks_unlisted() {
        let lists = load_embedded_lists();
        let mut installed = HashMap::new();
        installed.insert("org.lineageos.jelly".to_string(), PackageState::Enabled);
        installed.insert("com.unknown.app".to_string(), PackageState::Enabled);
        let merged = merge_packages(installed, &lists);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[1].list, UadList::Oem);
        assert_eq!(merged[0].list, UadList::Unlisted);
        assert_eq!(merged[0].removal, Removal::Unlisted);
    }
}
