// Stage the Windows App SDK runtime next to the exe (self-contained).
// Only on Windows: the staging step downloads the runtime with curl.exe /
// tar.exe, which do not exist on Linux. On Linux this build script is a
// no-op, which also lets `cargo check --target x86_64-pc-windows-msvc`
// verify the UI code from a Linux machine.
fn main() {
    #[cfg(target_os = "windows")]
    windows_reactor_setup::as_self_contained();
}
