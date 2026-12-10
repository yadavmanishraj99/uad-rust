# UAD WinUI — Android debloater for Windows

A native WinUI 3 debloater for non-rooted Android devices, written in Rust with
`windows-rs` / `windows-reactor` (Microsoft's declarative WinUI framework for Rust).
GPL-3.0 — it is a derivative of Universal Android Debloater Next Generation
(UAD-ng 1.3.1), whose package list it embeds, with attribution to the
Universal-Debloater-Alliance and the original author 0x192.

## What it does

- Finds Android devices over ADB (USB / wireless debugging), lists users and packages.
- Matches installed packages against the UAD-ng debloat list (5,399 entries):
  list category (AOSP / Google / OEM / Carrier / Misc) and safety tier
  (Recommended / Advanced / Expert / Unsafe).
- Uninstall / Disable / Enable / Restore for user 0 (and other users), with a
  snapshot taken before any batch so everything can be restored.
- Virtualized package list (ItemsRepeater + VirtualSource, keyed by package id),
  debounced search, filters, detail pane, batch confirm dialog, activity log.

## Layout

- `crates/uad-core` — platform-independent core: ADB subprocess client, list
  loading/merging, command building, filtering, snapshot/export. No UI code.
  Testable on Linux/macOS: `cargo test -p uad-core`.
- `crates/uad-winui` — WinUI 3 shell in `windows-reactor` 0.101. Windows-only.
  Build and run on Windows only.

## Build (Windows)

Prerequisites: Windows 10 1809+ / Windows 11, Windows App SDK runtime
(or build self-contained — see `crates/uad-winui/build.rs`), Rust 1.95+,
Android platform-tools (`adb` on PATH).

```powershell
cargo run -p uad-winui
```

For a self-contained app (runtime staged next to the exe), the build script
already calls `windows_reactor_setup::as_self_contained()`.

## Safety

Use at your own risk. System apps are uninstalled only for the selected user —
the APK stays on /system and can be restored, and a factory reset restores
everything. Removing an essential package can bootloop a phone; the app gates
Unsafe packages behind Expert mode, confirms every batch, and snapshots
package states before changing anything. On Android 17, `pm uninstall` of
system apps is blocked without root, and on HyperOS 4 disabling is blocked
too — the app warns per device instead of failing silently per package.

## Design

See `~/workspace/uad-research/STUDY.md` and `DESIGN-BRIEF.md` (research notes):
Fluent 2, stock WinUI controls, Mica window, NavigationView shell, list/details
page, ContentDialog for batch actions, InfoBar for status, no ADB on the UI thread.
