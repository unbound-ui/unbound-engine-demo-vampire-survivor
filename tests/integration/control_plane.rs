use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use survivor_demo::control_plane::{
    APP_NAME, CAP_INPUT_INJECT, CAP_TIME_MACHINE_REWIND, CAP_TIME_MACHINE_SNAPSHOT,
    CAP_TIME_MACHINE_STATUS, CAP_WORLD_RESET, CAP_WORLD_SET_PLAYER_HP, CAP_WORLD_SPAWN_ENEMY,
    CAP_WORLD_STATE, FLAG_DEV_CTL, FLAG_ENABLE_DEBUG_CAPABILITIES, SurvivorCliOptions,
    SurvivorControlPlaneHost, build_control_plane_config_for_test, send_local_ipc_http_request,
};
use survivor_demo::{SurvivorApp, SurvivorConfig};
use unbound_mcp::{McpCapabilityTier, McpPolicy, McpPolicyStore};

fn unique_runtime_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "survivor-cp-test-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

struct RunningHost {
    endpoint: String,
    token: Option<String>,
    mcp_policy: McpPolicyStore,
    stop: Arc<AtomicBool>,
    exited_gracefully: Arc<AtomicBool>,
    runtime_dir: PathBuf,
    handle: Option<thread::JoinHandle<()>>,
}

impl RunningHost {
    fn spawn(tag: &str, cli: SurvivorCliOptions) -> Self {
        let runtime_dir = unique_runtime_dir(tag);
        let config = build_control_plane_config_for_test(runtime_dir.clone(), &cli);
        let stop = Arc::new(AtomicBool::new(false));
        let exited_gracefully = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let exited_bg = Arc::clone(&exited_gracefully);
        let (tx, rx) = mpsc::channel();

        let handle = thread::spawn(move || {
            let app = SurvivorApp::new_headless(SurvivorConfig::default())
                .with_debug_capabilities(cli.debug_capabilities_enabled);
            let mut host = SurvivorControlPlaneHost::start(app, config)
                .expect("failed to start SurvivorControlPlaneHost");
            let endpoint = host
                .ipc_endpoint()
                .expect("LocalIpc endpoint must exist")
                .to_owned();
            let token = host.token().map(ToOwned::to_owned);
            let mcp_policy = host.mcp_policy().clone();
            let _ = tx.send((endpoint, token, mcp_policy));

            while !stop_bg.load(Ordering::Relaxed) {
                host.poll_once();
                if host.should_exit() {
                    exited_bg.store(true, Ordering::SeqCst);
                    break;
                }
                thread::sleep(Duration::from_millis(5));
            }
        });

        let (endpoint, token, mcp_policy) = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("timed out waiting for SurvivorControlPlaneHost startup");

        Self {
            endpoint,
            token,
            mcp_policy,
            stop,
            exited_gracefully,
            runtime_dir,
            handle: Some(handle),
        }
    }

    fn get_json(&self, path: &str) -> (u16, Value) {
        let (status, body) =
            send_local_ipc_http_request(&self.endpoint, "GET", path, self.token.as_deref(), None)
                .expect("GET over LocalIpc failed");
        let json: Value = serde_json::from_str(&body)
            .unwrap_or_else(|e| panic!("invalid JSON from GET {path}: {e}; body={body}"));
        (status, json)
    }

    fn post_json(&self, path: &str, payload: Value) -> (u16, Value) {
        let raw = payload.to_string();
        let (status, body) = send_local_ipc_http_request(
            &self.endpoint,
            "POST",
            path,
            self.token.as_deref(),
            Some(&raw),
        )
        .expect("POST over LocalIpc failed");
        let json: Value = serde_json::from_str(&body)
            .unwrap_or_else(|e| panic!("invalid JSON from POST {path}: {e}; body={body}"));
        (status, json)
    }

    fn post_ext(&self, method: &str, params: Value) -> (u16, Value) {
        self.post_json("/ext", json!({ "method": method, "params": params }))
    }

    fn post_mcp(&self, id: u64, method: &str, params: Value) -> (u16, Value) {
        self.post_json(
            "/mcp",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": method,
                "params": params,
            }),
        )
    }

    fn wait_for_graceful_exit(&mut self) -> bool {
        for _ in 0..200 {
            if self.exited_gracefully.load(Ordering::SeqCst) {
                if let Some(handle) = self.handle.take() {
                    let _ = handle.join();
                }
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

impl Drop for RunningHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_dir_all(&self.runtime_dir);
    }
}

fn extract_command_entries(commands_json: &Value) -> &[Value] {
    commands_json
        .as_array()
        .or_else(|| commands_json.get("commands").and_then(Value::as_array))
        .expect("commands array missing")
}

fn extract_command_names(commands_json: &Value) -> Vec<String> {
    extract_command_entries(commands_json)
        .iter()
        .filter_map(|item| item["name"].as_str().map(ToOwned::to_owned))
        .collect()
}

fn extract_mcp_tool_names(mcp_list_json: &Value) -> Vec<String> {
    mcp_list_json["result"]["tools"]
        .as_array()
        .expect("MCP tools array missing")
        .iter()
        .filter_map(|item| item["name"].as_str().map(ToOwned::to_owned))
        .collect()
}

fn mcp_call_is_error(resp: &Value) -> bool {
    resp.get("error").is_some()
        || resp
            .pointer("/result/isError")
            .and_then(Value::as_bool)
            .unwrap_or(false)
}

#[test]
fn default_mode_exposes_only_least_privilege_lifecycle_capabilities_and_rejects_debug() {
    let cli = SurvivorCliOptions::from_args(Vec::<&str>::new());
    assert!(!cli.debug_capabilities_enabled);
    let mut host = RunningHost::spawn("default-least-priv", cli);

    let (status, commands_json) = host.get_json("/commands");
    assert_eq!(status, 200);
    let names = extract_command_names(&commands_json);

    for builtin in [
        "app.capabilities",
        "app.version",
        "app.health",
        "app.graceful_exit",
    ] {
        assert!(
            names.iter().any(|n| n == builtin),
            "missing builtin capability {builtin} in {names:?}"
        );
    }

    for debug_cap in [
        CAP_WORLD_STATE,
        CAP_WORLD_SET_PLAYER_HP,
        CAP_WORLD_SPAWN_ENEMY,
        CAP_WORLD_RESET,
        CAP_INPUT_INJECT,
        CAP_TIME_MACHINE_STATUS,
        CAP_TIME_MACHINE_SNAPSHOT,
        CAP_TIME_MACHINE_REWIND,
    ] {
        assert!(
            !names.iter().any(|n| n == debug_cap),
            "debug capability {debug_cap} must not be exposed in default mode"
        );
    }

    let (ver_status, ver_json) = host.post_ext("app.version", json!({}));
    assert_eq!(ver_status, 200);
    let ver_payload = ver_json.get("result").unwrap_or(&ver_json);
    assert_eq!(
        ver_payload["appName"], APP_NAME,
        "unexpected app.version payload: {ver_json}"
    );

    let (health_status, health_json) = host.post_ext("app.health", json!({}));
    assert_eq!(health_status, 200);
    let health_payload = health_json.get("result").unwrap_or(&health_json);
    assert_eq!(
        health_payload["custom"]["phase"], "title",
        "unexpected app.health payload: {health_json}"
    );
    assert_eq!(health_payload["custom"]["debugCapabilitiesEnabled"], false);

    let (caps_status, caps_json) = host.post_ext("app.capabilities", json!({}));
    assert_eq!(caps_status, 200);
    let caps_payload = caps_json.get("result").unwrap_or(&caps_json);
    let caps_list = caps_payload["capabilities"]
        .as_array()
        .unwrap_or_else(|| panic!("capabilities array missing in {caps_json}"));
    assert!(caps_list.iter().all(
        |item| item["name"].as_str().unwrap_or("").starts_with("app.")
            || item["name"].as_str().unwrap_or("").starts_with("job.")
    ));

    for rejected in [
        CAP_WORLD_STATE,
        CAP_WORLD_SET_PLAYER_HP,
        CAP_INPUT_INJECT,
        CAP_TIME_MACHINE_REWIND,
    ] {
        let (st, resp) = host.post_ext(rejected, json!({}));
        assert!(
            st >= 400 || resp.get("error").is_some(),
            "debug capability {rejected} must be rejected in default mode, got status={st} body={resp}"
        );
    }

    let (mcp_list_status, mcp_list) = host.post_mcp(1, "tools/list", json!({}));
    assert_eq!(mcp_list_status, 200);
    let mcp_tools = extract_mcp_tool_names(&mcp_list);
    assert!(mcp_tools.iter().any(|t| t == "app_version"));
    assert!(mcp_tools.iter().any(|t| t == "app_health"));
    assert!(mcp_tools.iter().any(|t| t == "app_capabilities"));
    assert!(
        !mcp_tools.iter().any(|t| t.starts_with("world_")
            || t.starts_with("input_")
            || t.starts_with("time_machine_")),
        "debug MCP tools must not be visible in default mode: {mcp_tools:?}"
    );

    let (mcp_ver_status, mcp_ver) = host.post_mcp(
        2,
        "tools/call",
        json!({ "name": "app_version", "arguments": {} }),
    );
    assert_eq!(mcp_ver_status, 200);
    assert!(
        !mcp_call_is_error(&mcp_ver),
        "app_version failed: {mcp_ver}"
    );

    let (mcp_health_status, mcp_health) = host.post_mcp(
        3,
        "tools/call",
        json!({ "name": "app_health", "arguments": {} }),
    );
    assert_eq!(mcp_health_status, 200);
    assert!(
        !mcp_call_is_error(&mcp_health),
        "app_health failed: {mcp_health}"
    );

    let (exit_status, exit_json) = host.post_ext("app.graceful_exit", json!({}));
    assert_eq!(
        exit_status, 200,
        "app.graceful_exit failed: status={exit_status} body={exit_json}"
    );
    assert!(
        host.wait_for_graceful_exit(),
        "host should exit gracefully after app.graceful_exit"
    );
}

#[test]
fn debug_flags_enable_capabilities_and_enforce_three_tier_mcp_policy_gating() {
    for flag in [FLAG_ENABLE_DEBUG_CAPABILITIES, FLAG_DEV_CTL] {
        let cli = SurvivorCliOptions::from_args([flag]);
        assert!(cli.debug_capabilities_enabled);
        let tag = flag.trim_start_matches('-');
        let mut host = RunningHost::spawn(tag, cli);

        let (status, commands_json) = host.get_json("/commands");
        assert_eq!(status, 200);
        let commands = extract_command_entries(&commands_json);

        let find_risk = |name: &str| -> String {
            commands
                .iter()
                .find(|c| c["name"] == name)
                .unwrap_or_else(|| panic!("missing debug capability {name}"))["risk"]
                .as_str()
                .expect("risk string missing")
                .to_owned()
        };

        assert_eq!(find_risk(CAP_WORLD_STATE), "read_only");
        assert_eq!(find_risk(CAP_TIME_MACHINE_STATUS), "read_only");
        assert_eq!(find_risk(CAP_INPUT_INJECT), "mutating");
        assert_eq!(find_risk(CAP_WORLD_SET_PLAYER_HP), "mutating");
        assert_eq!(find_risk(CAP_WORLD_SPAWN_ENEMY), "mutating");
        assert_eq!(find_risk(CAP_TIME_MACHINE_SNAPSHOT), "mutating");
        assert_eq!(find_risk(CAP_WORLD_RESET), "destructive");
        assert_eq!(find_risk(CAP_TIME_MACHINE_REWIND), "destructive");

        host.mcp_policy.update(|p| {
            *p = McpPolicy::default();
        });

        let (_, ro_world) = host.post_mcp(
            10,
            "tools/call",
            json!({ "name": "world_state", "arguments": {} }),
        );
        assert!(
            !mcp_call_is_error(&ro_world),
            "ReadOnly tool world_state should succeed under default McpPolicy: {ro_world}"
        );

        let (_, ro_tm) = host.post_mcp(
            11,
            "tools/call",
            json!({ "name": "time_machine_status", "arguments": {} }),
        );
        assert!(
            !mcp_call_is_error(&ro_tm),
            "ReadOnly tool time_machine_status should succeed: {ro_tm}"
        );

        let (_, blocked_write) = host.post_mcp(
            12,
            "tools/call",
            json!({ "name": "input_inject", "arguments": { "action": "start_game" } }),
        );
        assert!(
            mcp_call_is_error(&blocked_write),
            "Mutating->Write tool input_inject must be blocked when Write tier is disabled: {blocked_write}"
        );

        let (_, blocked_admin) = host.post_mcp(
            13,
            "tools/call",
            json!({ "name": "world_reset", "arguments": { "target": "title" } }),
        );
        assert!(
            mcp_call_is_error(&blocked_admin),
            "Destructive->Admin tool world_reset must be blocked when Admin tier is disabled: {blocked_admin}"
        );

        host.mcp_policy.update(|p| {
            p.enable_tier(McpCapabilityTier::Write);
        });

        let (_, start_ok) = host.post_mcp(
            20,
            "tools/call",
            json!({ "name": "input_inject", "arguments": { "action": "start_game" } }),
        );
        assert!(
            !mcp_call_is_error(&start_ok),
            "Write tool input_inject should succeed after enabling Write tier: {start_ok}"
        );

        let (_, snap_ok) = host.post_mcp(
            21,
            "tools/call",
            json!({ "name": "time_machine_snapshot", "arguments": {} }),
        );
        assert!(
            !mcp_call_is_error(&snap_ok),
            "Write tool time_machine_snapshot should succeed: {snap_ok}"
        );

        let (_, hp_ok) = host.post_mcp(
            22,
            "tools/call",
            json!({ "name": "world_set_player_hp", "arguments": { "hp": 42.0 } }),
        );
        assert!(
            !mcp_call_is_error(&hp_ok),
            "Write tool world_set_player_hp should succeed: {hp_ok}"
        );

        let (_, still_blocked_admin) = host.post_mcp(
            23,
            "tools/call",
            json!({ "name": "time_machine_rewind", "arguments": {} }),
        );
        assert!(
            mcp_call_is_error(&still_blocked_admin),
            "Admin tool time_machine_rewind must remain blocked when only Write is enabled: {still_blocked_admin}"
        );

        host.mcp_policy.update(|p| {
            p.enable_tier(McpCapabilityTier::Admin);
        });

        let (_, rewind_ok) = host.post_mcp(
            30,
            "tools/call",
            json!({ "name": "time_machine_rewind", "arguments": {} }),
        );
        assert!(
            !mcp_call_is_error(&rewind_ok),
            "Admin tool time_machine_rewind should succeed after enabling Admin tier: {rewind_ok}"
        );

        let (_, reset_ok) = host.post_mcp(
            31,
            "tools/call",
            json!({ "name": "world_reset", "arguments": { "target": "title" } }),
        );
        assert!(
            !mcp_call_is_error(&reset_ok),
            "Admin tool world_reset should succeed after enabling Admin tier: {reset_ok}"
        );

        let (exit_status, exit_json) = host.post_ext("app.graceful_exit", json!({}));
        assert_eq!(
            exit_status, 200,
            "app.graceful_exit failed: status={exit_status} body={exit_json}"
        );
        assert!(
            host.wait_for_graceful_exit(),
            "host launched with {flag} should exit gracefully"
        );
    }
}
