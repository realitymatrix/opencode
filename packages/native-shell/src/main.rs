#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

//! Runs OpenCode Native Shell in a native window (Windows, macOS, Linux).
//! The web build uses `nsh package --target web` with `nsh.json`.

#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn main() -> impl std::process::Termination {
    env_logger::init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<opencode_native_shell::App>()),
        platform::AppOptions {
            title: "OpenCode".to_owned(),
            app_id: "ai.opencode.nativeshell".to_owned(),
            size: (1080, 720),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn main() {}
