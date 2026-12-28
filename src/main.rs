use std::path::PathBuf;

use survivor_demo::ui::{SurvivorStrings, load_default_locale_preference};
use survivor_demo::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, SurvivorApp, SurvivorCliOptions,
    build_control_plane_config,
};
use unbound_app::control_plane::ControlPlanePolicy;
use unbound_app::{WindowedRunOptions, run_windowed_with_options};
use unbound_engine::prelude::{CrashPreset, CrashRuntime, GameWindowConfig, GameWindowMode};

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

fn build_game_window_config(title: &str) -> GameWindowConfig {
    GameWindowConfig::new(title)
        .with_size(DEFAULT_WINDOW_WIDTH as u32, DEFAULT_WINDOW_HEIGHT as u32)
        .with_mode(GameWindowMode::BorderlessWindowed)
}

fn build_windowed_run_options(
    app: SurvivorApp,
    config: &GameWindowConfig,
    cli: &SurvivorCliOptions,
) -> WindowedRunOptions<SurvivorApp> {
    let host_capabilities = config
        .host_capabilities()
        .with_control_plane_policy(ControlPlanePolicy::Enabled);
    WindowedRunOptions::with_capabilities(host_capabilities, config.to_window_config(), app)
        .with_control_plane_config(build_control_plane_config(cli))
}

fn main() {
    let cli = SurvivorCliOptions::from_env();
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
    let app = SurvivorApp::default()
        .with_locale_preference(locale_pref)
        .with_debug_capabilities(cli.debug_capabilities_enabled);
    let options = build_windowed_run_options(app, &config, &cli);
    if let Err(err) = run_windowed_with_options(options) {
        eprintln!("Failed to launch Unbound Survivor: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use survivor_demo::{FLAG_DEV_CTL, FLAG_ENABLE_DEBUG_CAPABILITIES};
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

    #[test]
    fn windowed_run_options_enable_control_plane_and_gate_debug_flags() {
        let config = build_game_window_config("Unbound Survivor");
        let default_cli = SurvivorCliOptions::from_args(Vec::<&str>::new());
        let default_app =
            SurvivorApp::default().with_debug_capabilities(default_cli.debug_capabilities_enabled);
        assert!(!default_app.debug_capabilities_enabled());
        let default_opts = build_windowed_run_options(default_app, &config, &default_cli);
        assert_eq!(
            default_opts.control_plane_config.policy,
            ControlPlanePolicy::Enabled
        );

        for flag in [FLAG_ENABLE_DEBUG_CAPABILITIES, FLAG_DEV_CTL] {
            let debug_cli = SurvivorCliOptions::from_args([flag]);
            assert!(debug_cli.debug_capabilities_enabled);
            let debug_app = SurvivorApp::default()
                .with_debug_capabilities(debug_cli.debug_capabilities_enabled);
            assert!(debug_app.debug_capabilities_enabled());
            let debug_opts = build_windowed_run_options(debug_app, &config, &debug_cli);
            assert_eq!(
                debug_opts.control_plane_config.policy,
                ControlPlanePolicy::Enabled
            );
        }
    }
}
