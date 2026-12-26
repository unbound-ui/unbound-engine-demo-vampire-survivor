//! `survivor-demo` 3D 第三人称吸血鬼幸存者可执行入口。

use std::path::PathBuf;

use survivor_demo::ui::{SurvivorStrings, load_default_locale_preference};
use survivor_demo::{DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, SurvivorApp};
use unbound_engine::prelude::{
    CrashPreset, CrashRuntime, GameWindowConfig, GameWindowMode, run_game,
};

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

/// 构造游戏宿主窗口配置（默认无边框窗口 + `BareSurface` 裸表面策略，不泄漏桌面快捷键与行为）。
fn build_game_window_config(title: &str) -> GameWindowConfig {
    GameWindowConfig::new(title)
        .with_size(DEFAULT_WINDOW_WIDTH as u32, DEFAULT_WINDOW_HEIGHT as u32)
        .with_mode(GameWindowMode::BorderlessWindowed)
}

fn main() {
    let crash_dir = default_crash_dir();
    let _ = std::fs::create_dir_all(&crash_dir);
    let _crash_runtime = CrashRuntime::builder("survivor-demo", crash_dir)
        .app_version(env!("CARGO_PKG_VERSION"))
        .preset(CrashPreset::BareSurface)
        .issue_url("https://github.com/unbound-ui/unbound-engine-demo-vampire-survivor/issues/new")
        .install();
    let locale_pref = load_default_locale_preference();
    let active_locale = locale_pref.apply_global();
    let strings = SurvivorStrings::for_locale(active_locale);
    let config = build_game_window_config(strings.window_title);
    let app = SurvivorApp::default().with_locale_preference(locale_pref);
    if let Err(err) = run_game(app, config) {
        eprintln!("Failed to launch Unbound Survivor: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unbound_app::HostCapabilities;

    #[test]
    fn game_window_config_uses_bare_surface_defaults() {
        let config = build_game_window_config("Unbound Survivor");
        assert_eq!(config.title, "Unbound Survivor");
        assert_eq!(config.width, DEFAULT_WINDOW_WIDTH as u32);
        assert_eq!(config.height, DEFAULT_WINDOW_HEIGHT as u32);
        assert_eq!(config.mode, GameWindowMode::BorderlessWindowed);
        assert_eq!(config.crash_preset, CrashPreset::BareSurface);
        assert_eq!(config.host_capabilities(), HostCapabilities::bare_surface());
        assert!(!config.debug_tools);
    }
}
