use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use unbound_app::capability::{
    CapabilityError, CapabilityResult, CapabilitySpec, InvocationContext,
};
use unbound_app::control_plane::{
    ControlBridgeHandle, ControlPlaneConfig, ControlPlaneGateway, ControlPlanePolicy,
    WindowSummary, connect_ipc,
};
use unbound_app::{AppContext, AppRuntime, HostCapabilities};
use unbound_engine::core::Vec2;
use unbound_engine::prelude::AppKey;
use unbound_mcp::McpPolicyStore;

use crate::app::{DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, SurvivorApp, SurvivorAppState};
use crate::contracts::{EnemyKind, GamePhase, GameSimulation, InputState, UiAction};
use crate::survivor::SurvivorDebugKeyframe;

pub const APP_NAME: &str = "survivor-demo";
pub const FLAG_ENABLE_DEBUG_CAPABILITIES: &str = "--enable-debug-capabilities";
pub const FLAG_DEV_CTL: &str = "--dev-ctl";
pub const FLAG_CONTROL_PLANE_HTTP: &str = "--control-plane-http";
pub const FLAG_CTL_HTTP: &str = "--ctl-http";

pub const CAP_WORLD_STATE: &str = "world.state";
pub const CAP_WORLD_SET_PLAYER_HP: &str = "world.set_player_hp";
pub const CAP_WORLD_SPAWN_ENEMY: &str = "world.spawn_enemy";
pub const CAP_WORLD_RESET: &str = "world.reset";
pub const CAP_INPUT_INJECT: &str = "input.inject";
pub const CAP_TIME_MACHINE_STATUS: &str = "time_machine.status";
pub const CAP_TIME_MACHINE_SNAPSHOT: &str = "time_machine.snapshot";
pub const CAP_TIME_MACHINE_REWIND: &str = "time_machine.rewind";

const DEFAULT_TIME_MACHINE_CAPACITY: usize = 32;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SurvivorCliOptions {
    pub debug_capabilities_enabled: bool,
    pub http_loopback: bool,
}

impl SurvivorCliOptions {
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_args(std::env::args().skip(1))
    }

    #[must_use]
    pub fn from_args<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut opts = Self::default();
        for arg in args {
            match arg.as_ref() {
                FLAG_ENABLE_DEBUG_CAPABILITIES | FLAG_DEV_CTL => {
                    opts.debug_capabilities_enabled = true;
                }
                FLAG_CONTROL_PLANE_HTTP | FLAG_CTL_HTTP => {
                    opts.http_loopback = true;
                }
                _ => {}
            }
        }
        opts
    }
}

#[derive(Debug, Clone)]
pub struct SurvivorTimeMachine {
    keyframes: VecDeque<SurvivorDebugKeyframe>,
    capacity: usize,
    total_rewinds: u64,
}

impl Default for SurvivorTimeMachine {
    fn default() -> Self {
        Self::new(DEFAULT_TIME_MACHINE_CAPACITY)
    }
}

impl SurvivorTimeMachine {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            keyframes: VecDeque::with_capacity(cap),
            capacity: cap,
            total_rewinds: 0,
        }
    }

    pub fn push(&mut self, keyframe: SurvivorDebugKeyframe) {
        if self.keyframes.len() >= self.capacity {
            let _ = self.keyframes.pop_front();
        }
        self.keyframes.push_back(keyframe);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.keyframes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keyframes.is_empty()
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    #[must_use]
    pub const fn total_rewinds(&self) -> u64 {
        self.total_rewinds
    }

    #[must_use]
    pub fn find_by_tick(&self, target_tick: Option<u64>) -> Option<SurvivorDebugKeyframe> {
        match target_tick {
            Some(tick) => self
                .keyframes
                .iter()
                .rev()
                .find(|kf| kf.tick_count <= tick)
                .or_else(|| self.keyframes.front())
                .cloned(),
            None => self.keyframes.back().cloned(),
        }
    }

    pub fn record_rewind(&mut self) {
        self.total_rewinds = self.total_rewinds.saturating_add(1);
    }

    pub fn clear(&mut self) {
        self.keyframes.clear();
    }

    #[must_use]
    pub fn status_json(&self) -> Value {
        let ticks: Vec<u64> = self.keyframes.iter().map(|kf| kf.tick_count).collect();
        json!({
            "capacity": self.capacity,
            "storedKeyframes": self.keyframes.len(),
            "oldestTick": self.keyframes.front().map(|kf| kf.tick_count),
            "newestTick": self.keyframes.back().map(|kf| kf.tick_count),
            "ticks": ticks,
            "totalRewinds": self.total_rewinds,
        })
    }
}

#[must_use]
pub const fn phase_name(phase: GamePhase) -> &'static str {
    match phase {
        GamePhase::Title => "title",
        GamePhase::Playing => "playing",
        GamePhase::LevelUp => "level_up",
        GamePhase::Paused => "paused",
        GamePhase::Victory => "victory",
        GamePhase::Defeat => "defeat",
    }
}

#[must_use]
pub fn build_control_plane_config(cli: &SurvivorCliOptions) -> ControlPlaneConfig {
    ControlPlaneConfig::default()
        .with_app_name(APP_NAME)
        .with_policy(ControlPlanePolicy::Enabled)
        .with_http_loopback(cli.http_loopback)
}

#[must_use]
pub fn build_control_plane_config_for_test(
    runtime_dir: PathBuf,
    cli: &SurvivorCliOptions,
) -> ControlPlaneConfig {
    build_control_plane_config(cli)
        .with_runtime_dir(runtime_dir)
        .with_headless(true)
}

fn spec_unchecked(
    name: &str,
    description: &str,
    group: &str,
    risk: unbound_app::control_plane_types::CommandRisk,
    input_schema: Value,
) -> CapabilitySpec {
    CapabilitySpec::new(name, description, risk, input_schema)
        .expect("static survivor debug capability spec must be valid")
        .with_group(group)
}

#[must_use]
pub fn debug_capability_specs() -> Vec<CapabilitySpec> {
    use unbound_app::control_plane_types::CommandRisk;
    vec![
        spec_unchecked(
            CAP_WORLD_STATE,
            "Inspect current survivor simulation phase, player telemetry, enemy count, and tick.",
            "world",
            CommandRisk::ReadOnly,
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        spec_unchecked(
            CAP_WORLD_SET_PLAYER_HP,
            "Override the player current HP within valid bounds for debug verification.",
            "world",
            CommandRisk::Mutating,
            json!({
                "type": "object",
                "properties": {
                    "hp": { "type": "number", "minimum": 0.0 }
                },
                "required": ["hp"],
                "additionalProperties": false
            }),
        ),
        spec_unchecked(
            CAP_WORLD_SPAWN_ENEMY,
            "Spawn a debug enemy entity at the specified arena coordinates.",
            "world",
            CommandRisk::Mutating,
            json!({
                "type": "object",
                "properties": {
                    "kind": {
                        "type": "string",
                        "enum": ["swarmer", "sprinter", "brute", "spitter", "boss"]
                    },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "isElite": { "type": "boolean" }
                },
                "required": ["kind"],
                "additionalProperties": false
            }),
        ),
        spec_unchecked(
            CAP_WORLD_RESET,
            "Destructively reset the survivor simulation back to title or fresh combat state.",
            "world",
            CommandRisk::Destructive,
            json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string", "enum": ["title", "playing"] }
                },
                "additionalProperties": false
            }),
        ),
        spec_unchecked(
            CAP_INPUT_INJECT,
            "Inject deterministic UI actions or gameplay inputs via the control plane.",
            "input",
            CommandRisk::Mutating,
            json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "start_game",
                            "pause_game",
                            "resume_game",
                            "restart_game",
                            "return_to_title",
                            "select_upgrade",
                            "dash",
                            "step"
                        ]
                    },
                    "index": { "type": "integer", "minimum": 0, "maximum": 2 },
                    "frames": { "type": "integer", "minimum": 1, "maximum": 120 },
                    "moveAxis": {
                        "type": "array",
                        "items": { "type": "number" },
                        "minItems": 2,
                        "maxItems": 2
                    },
                    "key": {
                        "type": "string",
                        "enum": ["enter", "escape", "space", "r", "1", "2", "3"]
                    }
                },
                "additionalProperties": false
            }),
        ),
        spec_unchecked(
            CAP_TIME_MACHINE_STATUS,
            "Inspect stored deterministic time-machine debug keyframes and rewind count.",
            "time_machine",
            CommandRisk::ReadOnly,
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        spec_unchecked(
            CAP_TIME_MACHINE_SNAPSHOT,
            "Capture a deterministic debug keyframe into the time-machine ring buffer.",
            "time_machine",
            CommandRisk::Mutating,
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        spec_unchecked(
            CAP_TIME_MACHINE_REWIND,
            "Destructively rewind the simulation state to a previously captured keyframe tick.",
            "time_machine",
            CommandRisk::Destructive,
            json!({
                "type": "object",
                "properties": {
                    "tick": { "type": "integer", "minimum": 0 }
                },
                "additionalProperties": false
            }),
        ),
    ]
}

#[must_use]
pub fn world_state_json(state: &SurvivorAppState) -> Value {
    let pos = state.simulation.player_position();
    let hud = &state.last_hud;
    json!({
        "phase": phase_name(state.phase()),
        "tickCount": state.simulation.tick_count(),
        "elapsedSecs": hud.elapsed_secs,
        "level": hud.level,
        "kills": hud.kills,
        "playerHp": hud.player_hp,
        "playerMaxHp": hud.player_max_hp,
        "playerPos": [pos.x, pos.y],
        "enemyCount": state.simulation.enemy_count(),
        "xpGemCount": state.simulation.xp_gem_count(),
        "quitRequested": state.quit_requested,
    })
}

fn keyframe_json(kf: &SurvivorDebugKeyframe) -> Value {
    json!({
        "tickCount": kf.tick_count,
        "phase": phase_name(kf.phase),
        "elapsedSecs": kf.elapsed_secs,
        "kills": kf.kills,
        "playerHp": kf.player_hp,
        "playerMaxHp": kf.player_max_hp,
        "playerPos": kf.player_pos,
        "level": kf.level,
        "xpCurrent": kf.xp_current,
        "stateHash": kf.state_hash_hex,
    })
}

fn parse_enemy_kind(raw: &str) -> Result<EnemyKind, CapabilityError> {
    match raw {
        "swarmer" => Ok(EnemyKind::Swarmer),
        "sprinter" => Ok(EnemyKind::Sprinter),
        "brute" => Ok(EnemyKind::Brute),
        "spitter" => Ok(EnemyKind::Spitter),
        "boss" => Ok(EnemyKind::Boss),
        other => Err(CapabilityError::invalid_input(format!(
            "unsupported enemy kind `{other}`"
        ))),
    }
}

fn parse_key_name(raw: &str) -> Result<AppKey, CapabilityError> {
    match raw.to_ascii_lowercase().as_str() {
        "enter" => Ok(AppKey::Enter),
        "escape" | "esc" => Ok(AppKey::Escape),
        "space" => Ok(AppKey::Space),
        "r" => Ok(AppKey::Character('r')),
        "1" => Ok(AppKey::Character('1')),
        "2" => Ok(AppKey::Character('2')),
        "3" => Ok(AppKey::Character('3')),
        other => Err(CapabilityError::invalid_input(format!(
            "unsupported key `{other}`"
        ))),
    }
}

pub fn handle_debug_capability(
    state: &mut SurvivorAppState,
    method: &str,
    params: Value,
    _ctx: &InvocationContext,
    app_ctx: &mut AppContext,
) -> CapabilityResult {
    match method {
        CAP_WORLD_STATE => Ok(world_state_json(state)),
        CAP_WORLD_SET_PLAYER_HP => {
            let hp = params
                .get("hp")
                .and_then(Value::as_f64)
                .ok_or_else(|| CapabilityError::invalid_input("missing numeric parameter `hp`"))?;
            let applied = state.simulation.set_player_hp(hp as f32);
            SurvivorApp::refresh_snapshot_for_control_plane(state);
            Ok(json!({
                "playerHp": applied,
                "phase": phase_name(state.phase()),
            }))
        }
        CAP_WORLD_SPAWN_ENEMY => {
            let kind_str = params
                .get("kind")
                .and_then(Value::as_str)
                .ok_or_else(|| CapabilityError::invalid_input("missing string parameter `kind`"))?;
            let kind = parse_enemy_kind(kind_str)?;
            let x = params.get("x").and_then(Value::as_f64).unwrap_or(6.0) as f32;
            let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let is_elite = params
                .get("isElite")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let entity_id = state
                .simulation
                .spawn_enemy_at(kind, Vec2::new(x, y), is_elite);
            SurvivorApp::refresh_snapshot_for_control_plane(state);
            Ok(json!({
                "entityId": entity_id,
                "enemyCount": state.simulation.enemy_count(),
            }))
        }
        CAP_WORLD_RESET => {
            let target = params
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("title");
            let action = match target {
                "title" => UiAction::ReturnToTitle,
                "playing" => UiAction::RestartGame,
                other => {
                    return Err(CapabilityError::invalid_input(format!(
                        "unsupported reset target `{other}`"
                    )));
                }
            };
            state.time_machine.clear();
            SurvivorApp::apply_control_plane_ui_action(state, action, app_ctx);
            Ok(world_state_json(state))
        }
        CAP_INPUT_INJECT => handle_input_inject(state, &params, app_ctx),
        CAP_TIME_MACHINE_STATUS => Ok(state.time_machine.status_json()),
        CAP_TIME_MACHINE_SNAPSHOT => {
            let kf = state.simulation.capture_debug_keyframe();
            let payload = keyframe_json(&kf);
            state.time_machine.push(kf);
            Ok(json!({
                "captured": payload,
                "storedKeyframes": state.time_machine.len(),
            }))
        }
        CAP_TIME_MACHINE_REWIND => {
            let tick = params.get("tick").and_then(Value::as_u64);
            let keyframe = state.time_machine.find_by_tick(tick).ok_or_else(|| {
                CapabilityError::invalid_input("time machine has no captured keyframes")
            })?;
            state.simulation.restore_debug_keyframe(&keyframe);
            state.time_machine.record_rewind();
            SurvivorApp::refresh_snapshot_for_control_plane(state);
            Ok(json!({
                "restored": keyframe_json(&keyframe),
                "totalRewinds": state.time_machine.total_rewinds(),
                "world": world_state_json(state),
            }))
        }
        other => Err(CapabilityError::not_found(
            format!("unknown capability `{other}`"),
            Some(other.to_owned()),
        )),
    }
}

fn handle_input_inject(
    state: &mut SurvivorAppState,
    params: &Value,
    app_ctx: &mut AppContext,
) -> CapabilityResult {
    if let Some(action_str) = params.get("action").and_then(Value::as_str) {
        match action_str {
            "start_game" => {
                SurvivorApp::apply_control_plane_ui_action(state, UiAction::StartGame, app_ctx);
            }
            "pause_game" => {
                SurvivorApp::apply_control_plane_ui_action(state, UiAction::PauseGame, app_ctx);
            }
            "resume_game" => {
                SurvivorApp::apply_control_plane_ui_action(state, UiAction::ResumeGame, app_ctx);
            }
            "restart_game" => {
                SurvivorApp::apply_control_plane_ui_action(state, UiAction::RestartGame, app_ctx);
            }
            "return_to_title" => {
                SurvivorApp::apply_control_plane_ui_action(state, UiAction::ReturnToTitle, app_ctx);
            }
            "select_upgrade" => {
                let idx = params.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                SurvivorApp::apply_control_plane_ui_action(
                    state,
                    UiAction::SelectUpgrade(idx),
                    app_ctx,
                );
            }
            "dash" => {
                let axis = parse_move_axis(params).unwrap_or(Vec2::new(1.0, 0.0));
                let _ = state.simulation.trigger_dash(axis);
                SurvivorApp::refresh_snapshot_for_control_plane(state);
            }
            "step" => {
                let frames = params
                    .get("frames")
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .clamp(1, 120);
                let axis = parse_move_axis(params).unwrap_or(Vec2::ZERO);
                let input = InputState {
                    move_axis: axis,
                    ..InputState::default()
                };
                for _ in 0..frames {
                    let _ = state.simulation.tick(1.0 / 60.0, &input);
                }
                SurvivorApp::refresh_snapshot_for_control_plane(state);
            }
            other => {
                return Err(CapabilityError::invalid_input(format!(
                    "unsupported input.inject action `{other}`"
                )));
            }
        }
        return Ok(world_state_json(state));
    }

    if let Some(key_str) = params.get("key").and_then(Value::as_str) {
        let key = parse_key_name(key_str)?;
        SurvivorApp::inject_key_press_for_control_plane(state, key, app_ctx);
        return Ok(world_state_json(state));
    }

    Err(CapabilityError::invalid_input(
        "input.inject requires either `action` or `key`",
    ))
}

fn parse_move_axis(params: &Value) -> Option<Vec2> {
    let arr = params.get("moveAxis")?.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let x = arr[0].as_f64()? as f32;
    let y = arr[1].as_f64()? as f32;
    Some(Vec2::new(x, y))
}

pub struct SurvivorControlPlaneHost {
    gateway: ControlPlaneGateway,
    runtime: AppRuntime<SurvivorApp>,
    bridge: ControlBridgeHandle,
}

impl SurvivorControlPlaneHost {
    pub fn start(app: SurvivorApp, config: ControlPlaneConfig) -> io::Result<Self> {
        let host_caps =
            HostCapabilities::bare_surface().with_control_plane_policy(ControlPlanePolicy::Enabled);
        let mut runtime = AppRuntime::with_host_capabilities(
            app,
            unbound_app::prelude::Vec2::new(DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT),
            host_caps,
        );
        let gateway = ControlPlaneGateway::start(config)?;
        let _ = gateway.apply_capability_registrar(runtime.collect_capability_registrar());
        let bridge = gateway.register_window(WindowSummary {
            id: 1,
            title: "Unbound Survivor".to_owned(),
            is_main: true,
            is_focused: true,
            width: DEFAULT_WINDOW_WIDTH as u32,
            height: DEFAULT_WINDOW_HEIGHT as u32,
        });
        let _ = runtime.tick(1.0 / 60.0);
        let _ = runtime.frame(0.0);
        Ok(Self {
            gateway,
            runtime,
            bridge,
        })
    }

    #[must_use]
    pub fn ipc_endpoint(&self) -> Option<&str> {
        self.gateway.ipc_endpoint()
    }

    #[must_use]
    pub fn token(&self) -> Option<&str> {
        self.gateway.token()
    }

    #[must_use]
    pub fn mcp_policy(&self) -> &McpPolicyStore {
        self.gateway.mcp_policy()
    }

    #[must_use]
    pub fn runtime(&self) -> &AppRuntime<SurvivorApp> {
        &self.runtime
    }

    pub fn poll_once(&mut self) {
        self.bridge.drain(&mut self.runtime, 1, None, None, None);
        let _ = self.runtime.tick(1.0 / 60.0);
        let _ = self.runtime.frame(0.0);
    }

    #[must_use]
    pub fn should_exit(&self) -> bool {
        self.runtime.state().quit_requested
    }
}

pub fn send_local_ipc_http_request(
    endpoint: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> io::Result<(u16, String)> {
    let mut stream = connect_ipc(endpoint, Duration::from_secs(5))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;

    let payload = body.unwrap_or("");
    let mut request =
        format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    if let Some(tok) = token {
        request.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    if body.is_some() {
        request.push_str("Content-Type: application/json\r\n");
        request.push_str(&format!("Content-Length: {}\r\n", payload.len()));
    }
    request.push_str("\r\n");
    request.push_str(payload);

    stream.write_all(request.as_bytes())?;
    stream.flush()?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let response_str = String::from_utf8_lossy(&raw).into_owned();
    let (head, body_part) = response_str
        .split_once("\r\n\r\n")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "malformed HTTP response"))?;
    let status_line = head.lines().next().unwrap_or("");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing HTTP status code"))?;
    Ok((status_code, body_part.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use unbound_app::control_plane_types::CommandRisk;

    #[test]
    fn cli_options_disable_debug_capabilities_by_default() {
        let opts = SurvivorCliOptions::from_args(Vec::<&str>::new());
        assert!(!opts.debug_capabilities_enabled);
        assert!(!opts.http_loopback);
    }

    #[test]
    fn cli_options_enable_debug_capabilities_for_explicit_flags() {
        let a = SurvivorCliOptions::from_args([FLAG_ENABLE_DEBUG_CAPABILITIES]);
        assert!(a.debug_capabilities_enabled);
        assert!(!a.http_loopback);

        let b = SurvivorCliOptions::from_args([FLAG_DEV_CTL, FLAG_CONTROL_PLANE_HTTP]);
        assert!(b.debug_capabilities_enabled);
        assert!(b.http_loopback);
    }

    #[test]
    fn debug_capability_specs_follow_naming_and_three_tier_risk_rules() {
        let specs = debug_capability_specs();
        assert_eq!(specs.len(), 8);
        let mut read_only = 0usize;
        let mut mutating = 0usize;
        let mut destructive = 0usize;
        for spec in &specs {
            assert!(
                spec.validate().is_ok(),
                "invalid capability spec {}",
                spec.name
            );
            assert!(spec.name.contains('.'));
            assert_eq!(spec.mcp_tool_name(), spec.name.replace('.', "_"));
            match spec.risk {
                CommandRisk::ReadOnly => read_only += 1,
                CommandRisk::Mutating => mutating += 1,
                CommandRisk::Destructive => destructive += 1,
            }
        }
        assert!(read_only >= 2);
        assert!(mutating >= 3);
        assert!(destructive >= 2);
    }
}
