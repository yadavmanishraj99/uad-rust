//! Platform-independent core for the UAD WinUI debloater.
//!
//! No UI code, no Windows-only code. Everything here is testable on any OS:
//! `cargo test -p uad-core`.
//!
//! The debloat list is UAD-ng's `uad_lists.json` (GPL-3.0, 5,399 entries,
//! embedded as a pinned snapshot; see `lists.rs`). The ADB layer spawns the
//! `adb` binary from PATH, exactly like UAD / UAD-ng — no ADB-protocol client.

pub mod adb;
pub mod filter;
pub mod lists;
pub mod snapshot;

pub use adb::{AdbClient, AdbError, Phone, User, build_state_commands_for, friendly_error};
pub use filter::{Filter, PackageInfo};
pub use lists::{Package, PackageMap, PackageState, Removal, UadList};
pub use snapshot::{CorePackage, PhoneBackup, UserBackup};
