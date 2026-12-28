use crate::audio::{SurvivorAudioEngine, auto_detect_procedural_audio, headless_procedural_audio};
use crate::contracts::{
    AudioEvent, GamePhase, GameSimulation, HudSnapshot, InputState, RenderSceneSnapshot, UiAction,
};
use crate::control_plane::{
    APP_NAME, SurvivorTimeMachine, debug_capability_specs, handle_debug_capability, phase_name,
};
use crate::render::{BatchStats, ProceduralSceneBatcher, SceneRenderer};
use crate::survivor::{SurvivorConfig, SurvivorSimulation};
use crate::ui::{
    InputMapper, LocalePreference, SurvivorOverlayBuilder, SurvivorStrings, SurvivorUiController,
    save_default_locale_preference, widget_keys,
};
use serde_json::{Value, json};
use unbound_app::AppKey;
use unbound_app::capability::{
    CapabilityError, CapabilityResult, CapabilitySpec, InvocationContext,
};
use unbound_app::control_plane_types::CommandRisk;
use unbound_app::{AppVersionInfo, GracefulExitDecision};
use unbound_engine::gpu::ViewportId;
use unbound_engine::prelude::{
    AppContext, AppEvent, Application, Dim, DirtyFlags, EventOutcome, RawNodeDesc, ViewBuilder,
    Viewport3DDesc, ViewportBridge, ViewportBridgeConfig, mount_viewport_3d_with_overlay,
};

pub const NODE_ROOT: u64 = 0x5355_5256_9000;
pub const NODE_VIEWPORT: u64 = 0x5355_5256_9001;
pub const NODE_OVERLAY_ROOT: u64 = 0x5355_5256_9002;

pub const DEFAULT_WINDOW_WIDTH: f32 = 1280.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 720.0;

#[derive(Debug)]
pub struct SurvivorAppState {
    pub simulation: SurvivorSimulation,
    pub renderer: ProceduralSceneBatcher,
    pub bridge: ViewportBridge,
    pub ui_controller: SurvivorUiController,
    pub input_mapper: InputMapper,
    pub audio: SurvivorAudioEngine,
    pub last_hud: HudSnapshot,
    pub last_scene: RenderSceneSnapshot,
    pub last_batch_stats: BatchStats,
    pub last_steps_executed: u32,
    pub viewport_size: (f32, f32),
    pub total_audio_events_routed: u64,
    pub quit_requested: bool,
    pub time_machine: SurvivorTimeMachine,
    window_minimized: bool,
}

impl SurvivorAppState {
    #[must_use]
    pub fn phase(&self) -> GamePhase {
        self.simulation.phase()
    }

    #[must_use]
    pub fn aspect_ratio(&self) -> f32 {
        let (w, h) = self.viewport_size;
        if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            w / h
        } else {
            DEFAULT_WINDOW_WIDTH / DEFAULT_WINDOW_HEIGHT
        }
    }
}

#[derive(Debug, Clone)]
pub struct SurvivorApp {
    config: SurvivorConfig,
    bridge_config: ViewportBridgeConfig,
    force_headless_audio: bool,
    locale_preference: LocalePreference,
    persist_preferences: bool,
    debug_capabilities_enabled: bool,
}

impl Default for SurvivorApp {
    fn default() -> Self {
        Self::new(SurvivorConfig::default())
    }
}

impl SurvivorApp {
    #[must_use]
    pub fn new(config: SurvivorConfig) -> Self {
        Self {
            config,
            bridge_config: ViewportBridgeConfig::default(),
            force_headless_audio: false,
            locale_preference: LocalePreference::Auto,
            persist_preferences: true,
            debug_capabilities_enabled: false,
        }
    }

    #[must_use]
    pub fn new_headless(config: SurvivorConfig) -> Self {
        Self {
            config,
            bridge_config: ViewportBridgeConfig::default(),
            force_headless_audio: true,
            locale_preference: LocalePreference::Auto,
            persist_preferences: false,
            debug_capabilities_enabled: false,
        }
    }

    #[must_use]
    pub fn with_bridge_config(mut self, bridge_config: ViewportBridgeConfig) -> Self {
        self.bridge_config = bridge_config;
        self
    }

    #[must_use]
    pub fn with_locale_preference(mut self, preference: LocalePreference) -> Self {
        self.locale_preference = preference;
        self
    }

    #[must_use]
    pub const fn with_debug_capabilities(mut self, enabled: bool) -> Self {
        self.debug_capabilities_enabled = enabled;
        self
    }

    #[must_use]
    pub const fn debug_capabilities_enabled(&self) -> bool {
        self.debug_capabilities_enabled
    }

    pub(crate) fn refresh_snapshot_for_control_plane(state: &mut SurvivorAppState) {
        let snap = state.simulation.snapshot();
        Self::sync_ui_and_render(state, snap.scene, snap.hud, 0.0, false);
    }

    pub(crate) fn apply_control_plane_ui_action(
        state: &mut SurvivorAppState,
        action: UiAction,
        ctx: &mut AppContext,
    ) {
        Self::apply_ui_action(state, action, ctx);
    }

    pub(crate) fn inject_key_press_for_control_plane(
        state: &mut SurvivorAppState,
        key: AppKey,
        ctx: &mut AppContext,
    ) {
        let modifiers = unbound_engine::prelude::Modifiers::default();
        if matches!(key, AppKey::Character('r' | 'R'))
            && matches!(
                state.simulation.phase(),
                GamePhase::Playing | GamePhase::Paused | GamePhase::Victory | GamePhase::Defeat
            )
        {
            Self::apply_ui_action(state, UiAction::RestartGame, ctx);
            return;
        }
        state.input_mapper.on_key(key, true, modifiers);
        let edge_input = state.input_mapper.sample_and_clear_edges();
        state.ui_controller.handle_input_edges(&edge_input);
        if let Some(card_idx) = match key {
            AppKey::Character('1') => Some(0),
            AppKey::Character('2') => Some(1),
            AppKey::Character('3') => Some(2),
            _ => None,
        } {
            let _ = state.ui_controller.handle_card_hotkey(card_idx);
        }
        let _ = Self::drain_and_apply_ui_actions(state, ctx);
        state.input_mapper.on_key(key, false, modifiers);
    }

    fn sync_audio_mixer(state: &mut SurvivorAppState) {
        let vol = state.ui_controller.master_volume();
        let muted = state.ui_controller.is_muted();
        state.audio.mixer_mut().set_master_volume(vol);
        state.audio.mixer_mut().muted = muted;
    }

    fn route_audio_events(state: &mut SurvivorAppState, events: &[AudioEvent]) {
        if events.is_empty() {
            return;
        }
        Self::sync_audio_mixer(state);
        state.audio.submit_events(events);
        state.total_audio_events_routed = state
            .total_audio_events_routed
            .saturating_add(events.len() as u64);
    }

    fn sync_ui_and_render(
        state: &mut SurvivorAppState,
        scene: RenderSceneSnapshot,
        hud: HudSnapshot,
        dt: f32,
        snap_camera: bool,
    ) {
        state.ui_controller.sync_hud(&hud);
        let (dash_rem, dash_total) = state.simulation.dash_cooldown_remaining_and_total();
        state.ui_controller.sync_dash_cooldown(dash_rem, dash_total);

        if snap_camera {
            state.renderer.camera_rig_mut().snap_to(scene.camera_target);
            state.renderer.camera_rig_mut().clear_shake();
        } else {
            state.renderer.prepare_frame(&scene, dt);
        }

        state.last_batch_stats = state
            .renderer
            .sync_to_host_buffered(state.bridge.controller(), &scene);
        state.last_scene = scene;
        state.last_hud = hud;
    }

    fn apply_ui_action(state: &mut SurvivorAppState, action: UiAction, ctx: &mut AppContext) {
        match action {
            UiAction::StartGame | UiAction::RestartGame | UiAction::ReturnToTitle => {
                state.input_mapper.clear_held_keys();
                state.input_mapper.set_aim_dir(None);
                state.simulation.apply_action(action);
                let reset_out = state.simulation.tick(0.0, &InputState::default());
                state.last_steps_executed = reset_out.steps_executed;
                Self::route_audio_events(state, &reset_out.audio_events);
                Self::sync_ui_and_render(state, reset_out.scene, reset_out.hud, 0.0, true);
                if state.simulation.phase() == GamePhase::Playing && !state.window_minimized {
                    ctx.request_animation_frame();
                }
            }
            UiAction::PauseGame => {
                state.input_mapper.clear_held_keys();
                state.simulation.apply_action(action);
                let out = state.simulation.tick(0.0, &InputState::default());
                state.last_steps_executed = out.steps_executed;
                Self::route_audio_events(state, &out.audio_events);
                Self::sync_ui_and_render(state, out.scene, out.hud, 0.0, false);
            }
            UiAction::ResumeGame | UiAction::SelectUpgrade(_) => {
                state.simulation.apply_action(action);
                let out = state.simulation.tick(0.0, &InputState::default());
                state.last_steps_executed = out.steps_executed;
                Self::route_audio_events(state, &out.audio_events);
                Self::sync_ui_and_render(state, out.scene, out.hud, 0.0, false);
                if state.simulation.phase() == GamePhase::Playing && !state.window_minimized {
                    ctx.request_animation_frame();
                }
            }
            UiAction::SetMasterVolume(_) | UiAction::ToggleMute => {
                Self::sync_audio_mixer(state);
                Self::route_audio_events(state, &[AudioEvent::UiConfirm]);
            }
            UiAction::QuitApp => {
                state.quit_requested = true;
                Self::route_audio_events(state, &[AudioEvent::UiConfirm]);
                ctx.exit_app();
            }
        }
    }

    fn drain_and_apply_ui_actions(state: &mut SurvivorAppState, ctx: &mut AppContext) -> bool {
        let actions = state.ui_controller.drain_actions();
        if actions.is_empty() {
            return false;
        }
        for action in actions {
            Self::apply_ui_action(state, action, ctx);
        }
        true
    }

    fn step_simulation_frame(state: &mut SurvivorAppState, dt: f32, ctx: &mut AppContext) {
        let safe_dt = if dt.is_finite() && dt > 0.0 {
            dt.min(0.1)
        } else {
            0.0
        };

        let raw_input = state.input_mapper.sample_and_clear_edges();
        let was_playing = state.simulation.phase() == GamePhase::Playing;

        state.ui_controller.handle_input_edges(&raw_input);
        let _ = Self::drain_and_apply_ui_actions(state, ctx);

        let is_playing = state.simulation.phase() == GamePhase::Playing;
        let sim_input = InputState {
            move_axis: if is_playing {
                raw_input.move_axis
            } else {
                unbound_engine::core::Vec2::ZERO
            },
            aim_dir: if is_playing { raw_input.aim_dir } else { None },
            pause_pressed: false,
            confirm_pressed: was_playing && is_playing && raw_input.confirm_pressed,
        };

        let output = state.simulation.tick(safe_dt, &sim_input);
        if matches!(output.hud.phase, GamePhase::Victory | GamePhase::Defeat) {
            state.input_mapper.clear_held_keys();
        }
        state.last_steps_executed = output.steps_executed;
        Self::route_audio_events(state, &output.audio_events);
        Self::sync_ui_and_render(state, output.scene, output.hud, safe_dt, false);

        if state.simulation.phase() == GamePhase::Playing && !state.window_minimized {
            ctx.request_animation_frame();
        }
    }
}

impl Application for SurvivorApp {
    type State = SurvivorAppState;

    fn init(&mut self, ctx: &mut AppContext) -> Self::State {
        let bridge = ViewportBridge::new(self.bridge_config.clone());
        let viewport_id = ViewportId::new(self.bridge_config.viewport_id);
        let host_for_factory = bridge.controller().clone();
        ctx.register_viewport_pass_factory(viewport_id, move || {
            Box::new(host_for_factory.build_pass())
        });

        let simulation = SurvivorSimulation::new(self.config);
        let mut renderer = ProceduralSceneBatcher::new();
        let mut ui_controller =
            SurvivorUiController::with_locale_preference(viewport_id, self.locale_preference);
        let audio = if self.force_headless_audio {
            headless_procedural_audio()
        } else {
            auto_detect_procedural_audio()
        };

        let initial = simulation.snapshot();
        ui_controller.sync_hud(&initial.hud);
        let (dash_rem, dash_total) = simulation.dash_cooldown_remaining_and_total();
        ui_controller.sync_dash_cooldown(dash_rem, dash_total);

        renderer
            .camera_rig_mut()
            .snap_to(initial.scene.camera_target);
        let last_batch_stats = renderer.sync_to_host_buffered(bridge.controller(), &initial.scene);

        ctx.request_animation_frame();

        SurvivorAppState {
            simulation,
            renderer,
            bridge,
            ui_controller,
            input_mapper: InputMapper::new(),
            audio,
            last_hud: initial.hud,
            last_scene: initial.scene,
            last_batch_stats,
            last_steps_executed: 0,
            viewport_size: (DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT),
            total_audio_events_routed: 0,
            quit_requested: false,
            time_machine: SurvivorTimeMachine::default(),
            window_minimized: false,
        }
    }

    fn reduce(
        &mut self,
        state: &mut Self::State,
        event: AppEvent,
        ctx: &mut AppContext,
    ) -> EventOutcome {
        match event {
            AppEvent::Key {
                key,
                pressed,
                modifiers,
            } => {
                if pressed
                    && matches!(key, AppKey::Character('r' | 'R'))
                    && matches!(
                        state.simulation.phase(),
                        GamePhase::Playing
                            | GamePhase::Paused
                            | GamePhase::Victory
                            | GamePhase::Defeat
                    )
                {
                    Self::apply_ui_action(state, UiAction::RestartGame, ctx);
                    return EventOutcome::new(DirtyFlags::ALL);
                }
                state.input_mapper.on_key(key, pressed, modifiers);
                if pressed && state.simulation.phase() != GamePhase::Playing {
                    let edge_input = state.input_mapper.sample_and_clear_edges();
                    state.ui_controller.handle_input_edges(&edge_input);
                    if let Some(card_idx) = match key {
                        AppKey::Character('1') => Some(0),
                        AppKey::Character('2') => Some(1),
                        AppKey::Character('3') => Some(2),
                        _ => None,
                    } {
                        let _ = state.ui_controller.handle_card_hotkey(card_idx);
                    }
                    let acted = Self::drain_and_apply_ui_actions(state, ctx);
                    if acted {
                        return EventOutcome::new(DirtyFlags::ALL);
                    }
                }
                if state.simulation.phase() == GamePhase::Playing && !state.window_minimized {
                    ctx.request_animation_frame();
                }
                EventOutcome::new(DirtyFlags::PAINT)
            }
            AppEvent::PointerMove { pos, .. } => {
                let (w, h) = state.viewport_size;
                state
                    .input_mapper
                    .set_aim_from_viewport_cursor(pos.x, pos.y, w, h);
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::Click { node, .. } => {
                if node == widget_keys::BTN_CYCLE_LANGUAGE {
                    let (next_pref, _resolved) = state.ui_controller.cycle_locale_preference();
                    if self.persist_preferences {
                        let _ = save_default_locale_preference(next_pref);
                    }
                    Self::route_audio_events(state, &[AudioEvent::UiConfirm]);
                    return EventOutcome::new(DirtyFlags::ALL);
                }
                if let Some(action) = ctx.action::<UiAction>(node) {
                    state.ui_controller.enqueue_action(action);
                } else {
                    let _ = state.ui_controller.on_widget_click(node);
                }
                let acted = Self::drain_and_apply_ui_actions(state, ctx);
                if acted {
                    EventOutcome::new(DirtyFlags::ALL)
                } else {
                    EventOutcome::new(DirtyFlags::NONE)
                }
            }
            AppEvent::Resize { size } => {
                if size.x.is_finite() && size.y.is_finite() && size.x > 0.0 && size.y > 0.0 {
                    state.viewport_size = (size.x, size.y);
                }
                EventOutcome::new(DirtyFlags::ALL)
            }
            AppEvent::WindowFocused(false) => {
                state.input_mapper.clear_held_keys();
                if state.simulation.phase() == GamePhase::Playing {
                    Self::apply_ui_action(state, UiAction::PauseGame, ctx);
                    return EventOutcome::new(DirtyFlags::ALL);
                }
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::WindowMinimized(minimized) => {
                state.window_minimized = minimized;
                if minimized {
                    state.input_mapper.clear_held_keys();
                    if state.simulation.phase() == GamePhase::Playing {
                        Self::apply_ui_action(state, UiAction::PauseGame, ctx);
                        return EventOutcome::new(DirtyFlags::ALL);
                    }
                } else if state.simulation.phase() == GamePhase::Playing {
                    ctx.request_animation_frame();
                }
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::CloseRequested => {
                state.quit_requested = true;
                ctx.exit_app();
                EventOutcome::new(DirtyFlags::NONE)
            }
            AppEvent::Tick { dt } => {
                Self::step_simulation_frame(state, dt, ctx);
                EventOutcome::new(DirtyFlags::ALL)
            }
            _ => EventOutcome::new(DirtyFlags::NONE),
        }
    }

    fn view(&mut self, state: &Self::State, view: &mut ViewBuilder<'_>) {
        let root_desc = RawNodeDesc::container()
            .column()
            .width(Dim::percent(100.0))
            .height(Dim::percent(100.0));

        let viewport_id = state.ui_controller.viewport_id();
        let strings = SurvivorStrings::for_locale(state.ui_controller.active_locale());
        let vp_desc = Viewport3DDesc::new(viewport_id).with_alt(strings.viewport_alt);
        let vp_node_desc = RawNodeDesc::container()
            .width(Dim::percent(100.0))
            .height(Dim::percent(100.0));

        view.container(NODE_ROOT, root_desc, |root| {
            mount_viewport_3d_with_overlay(root, NODE_VIEWPORT, vp_node_desc, &vp_desc, |ov| {
                let overlay_shell = RawNodeDesc::container()
                    .absolute()
                    .width(Dim::percent(100.0))
                    .height(Dim::percent(100.0));
                ov.container(NODE_OVERLAY_ROOT, overlay_shell, |hud_layer| {
                    SurvivorOverlayBuilder::new().build_for_controller(
                        &state.ui_controller,
                        &state.last_hud,
                        hud_layer,
                    );
                });
            });
        });
    }

    fn capabilities(&self) -> Vec<CapabilitySpec> {
        if self.debug_capabilities_enabled {
            debug_capability_specs()
        } else {
            Vec::new()
        }
    }

    fn on_capability(
        &mut self,
        state: &mut Self::State,
        method: &str,
        params: Value,
        ctx: &InvocationContext,
        app_ctx: &mut AppContext,
    ) -> CapabilityResult {
        if !self.debug_capabilities_enabled {
            return Err(CapabilityError::permission_denied(
                format!(
                    "debug capability `{method}` is disabled; restart with --enable-debug-capabilities or --dev-ctl"
                ),
                Some(CommandRisk::Mutating),
            ));
        }
        handle_debug_capability(state, method, params, ctx, app_ctx)
    }

    fn on_graceful_exit(
        &mut self,
        state: &mut Self::State,
        ctx: &mut AppContext,
    ) -> GracefulExitDecision {
        state.quit_requested = true;
        ctx.exit_app();
        GracefulExitDecision::Allow
    }

    fn on_health_check(&self, state: &Self::State, _ctx: &AppContext) -> Option<Value> {
        Some(json!({
            "phase": phase_name(state.phase()),
            "tickCount": state.simulation.tick_count(),
            "enemyCount": state.simulation.enemy_count(),
            "debugCapabilitiesEnabled": self.debug_capabilities_enabled,
            "quitRequested": state.quit_requested,
        }))
    }

    fn app_version_info(&self) -> Option<AppVersionInfo> {
        Some(AppVersionInfo::new(APP_NAME, env!("CARGO_PKG_VERSION")))
    }
}
