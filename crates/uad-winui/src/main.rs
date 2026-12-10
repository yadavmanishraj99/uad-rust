#![windows_subsystem = "windows"]

//! UAD WinUI — Android debloater for Windows, in Rust with windows-reactor.
//!
//! Windows-only: build and run on Windows with `cargo run -p uad-winui`.
//! The core (`uad-core`) is platform-independent and testable on any OS.

mod app;
mod row;
mod settings;

use windows_reactor::App;

fn main() {
    App::run_component::<app::Shell>(()).unwrap();
}
