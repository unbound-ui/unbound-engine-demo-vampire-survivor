//! `survivor-demo` 3D 第三人称吸血鬼幸存者可执行入口。

use std::path::PathBuf;

use survivor_demo::{DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, SurvivorApp};
use unbound_engine::prelude::{
    CrashPreset, CrashRuntime, SurvivorStrings, WindowConfig, run_windowed,
};
use unbound_engine::ui::load_default_locale_preference;

/// 解析跨平台默认崩溃日志目录（Windows：`%LOCALAPPDATA%`/`%APPDATA%`，Linux：`$XDG_STATE_HOME`/`~/.local/state`）。
fn default_crash_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("survivor-demo").join("crashes")
}

fn main() {
    let crash_dir = default_crash_dir();
    let _ = std::fs::create_dir_all(&crash_dir);
    let _crash_runtime = CrashRuntime::builder("survivor-demo", crash_dir)
        .app_version(env!("CARGO_PKG_VERSION"))
        .preset(CrashPreset::DesktopApp)
        .issue_url("https://github.com/unbound-ui/unbound-engine-demo-vampire-survivor/issues/new")
        .install();
    let locale_pref = load_default_locale_preference();
    let active_locale = locale_pref.apply_global();
    let strings = SurvivorStrings::for_locale(active_locale);
    let config = WindowConfig {
        title: String::from(strings.window_title),
        width: DEFAULT_WINDOW_WIDTH as u32,
        height: DEFAULT_WINDOW_HEIGHT as u32,
        ..WindowConfig::default()
    };
    let app = SurvivorApp::default().with_locale_preference(locale_pref);
    if let Err(err) = run_windowed(app, config) {
        eprintln!("Failed to launch Unbound Survivor: {err}");
        std::process::exit(1);
    }
}
