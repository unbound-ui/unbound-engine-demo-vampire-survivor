pub mod config;
pub mod director;
pub mod weapons;

use std::f32::consts::TAU;

use crate::contracts::{
    AudioEvent, CameraTarget, EnemyKind, GamePhase, GameSimulation, HudSnapshot, InputState,
    ParticleSnapshot, PassiveKind, ProjectileSnapshot, RenderEntityKind, RenderEntitySnapshot,
    RenderSceneSnapshot, SimulationStepOutput, TelegraphRingSnapshot, UiAction, UpgradeCard,
    UpgradeChoice, WeaponKind,
};
pub use crate::survivor::config::SurvivorConfig;
use crate::survivor::config::{
    EVOLVED_WEAPON_LEVEL, MAX_BASE_WEAPON_LEVEL, MAX_PASSIVE_LEVEL, enemy_archetype,
};
use crate::survivor::director::{SpawnOrder, WaveDirector};
use crate::survivor::weapons::{
    ComputedPlayerStats, PassiveState, WeaponState, base_weapon_cooldown, compute_player_stats,
    generate_upgrade_cards, xp_required_for_level,
};
use unbound_engine::core::Blake3Hasher;
use unbound_engine::core::ecs::{Entity, World};
use unbound_engine::core::events::EventBus;
use unbound_engine::core::math::{Vec2, Vec3, lerp_angle};
use unbound_engine::core::rng::DeterministicRng;
use unbound_engine::core::spatial::{
    CircleBody, SpatialHashGrid, segment_circle_hit, solve_circle_separations,
};
use unbound_engine::core::time::FixedTimestepClock;
use unbound_engine::nav::{FlowFieldGrid, GridCoord, IMPASSABLE_CELL};

const MAX_PARTICLES: usize = 320;
const MAX_XP_GEMS: usize = 240;
const FLOW_GRID_WIDTH: u32 = 128;
const FLOW_GRID_HEIGHT: u32 = 128;

#[derive(Debug, Clone)]
struct PlayerState {
    entity: Entity,
    prev_pos: Vec2,
    pos: Vec2,
    prev_yaw: f32,
    yaw: f32,
    hp: f32,
    max_hp: f32,
    level: u32,
    xp_current: u32,
    xp_next: u32,
    hit_flash: f32,
    invuln_timer: f32,
    dash_timer: f32,
    dash_cooldown: f32,
    dash_dir: Vec2,
    weapons: Vec<WeaponState>,
    passives: Vec<PassiveState>,
}

#[derive(Debug, Clone)]
struct EnemyEntity {
    entity: Entity,
    kind: EnemyKind,
    is_elite: bool,
    prev_pos: Vec2,
    pos: Vec2,
    yaw: f32,
    hp: f32,
    max_hp: f32,
    move_speed: f32,
    radius: f32,
    contact_damage: f32,
    xp_value: u32,
    knockback_resist: f32,
    knockback_vel: Vec2,
    hit_flash: f32,
    tint: [f32; 3],
    attack_timer: f32,
    special_timer: f32,
    orbit_hit_cooldown: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectileBehavior {
    Homing { evolved: bool },
    Boomerang { returning: bool },
    EnemyShot,
}

#[derive(Debug, Clone)]
struct ProjectileEntity {
    weapon: WeaponKind,
    behavior: ProjectileBehavior,
    prev_pos: Vec2,
    pos: Vec2,
    vel: Vec2,
    speed: f32,
    radius: f32,
    damage: f32,
    knockback: f32,
    life: f32,
    max_life: f32,
    pierce_left: u8,
    color: [f32; 3],
    hit_targets: Vec<u64>,
}

#[derive(Debug, Clone)]
struct HazardZone {
    is_player_attack: bool,
    center: Vec2,
    radius: f32,
    elapsed: f32,
    duration: f32,
    damage: f32,
    knockback: f32,
    color: [f32; 3],
    visual_only: bool,
}

#[derive(Debug, Clone)]
struct XpGemEntity {
    entity: Entity,
    prev_pos: Vec2,
    pos: Vec2,
    vel: Vec2,
    height: f32,
    vy: f32,
    value: u32,
    magnetized: bool,
    pull_timer: f32,
}

#[derive(Debug, Clone)]
struct HealPickupEntity {
    entity: Entity,
    pos: Vec2,
    heal_amount: f32,
    bob_phase: f32,
}

#[derive(Debug, Clone)]
struct ParticleEntity {
    pos: Vec3,
    vel: Vec3,
    size: f32,
    life: f32,
    max_life: f32,
    color: [f32; 3],
    gravity: f32,
}

#[derive(Debug, Clone, Copy)]
struct ArenaProp {
    entity: Entity,
    pos: Vec2,
    radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SurvivorDebugKeyframe {
    pub tick_count: u64,
    pub phase: GamePhase,
    pub elapsed_secs: f32,
    pub kills: u32,
    pub player_hp: f32,
    pub player_max_hp: f32,
    pub player_pos: [f32; 2],
    pub level: u32,
    pub xp_current: u32,
    pub state_hash_hex: String,
}

#[derive(Debug)]
pub struct SurvivorSimulation {
    config: SurvivorConfig,
    clock: FixedTimestepClock,
    world: World,
    rng: DeterministicRng,
    audio_bus: EventBus<AudioEvent>,
    director: WaveDirector,
    flow_grid: FlowFieldGrid,
    enemy_grid: SpatialHashGrid,
    grid_scratch: Vec<u64>,
    separation_bodies: Vec<CircleBody>,
    spawn_orders: Vec<SpawnOrder>,

    phase: GamePhase,
    tick_count: u64,
    elapsed_secs: f32,
    kills: u32,
    elite_kills: u32,
    camera_shake: f32,
    orbit_angle: f32,

    player: PlayerState,
    enemies: Vec<EnemyEntity>,
    projectiles: Vec<ProjectileEntity>,
    hazards: Vec<HazardZone>,
    xp_gems: Vec<XpGemEntity>,
    heal_pickups: Vec<HealPickupEntity>,
    particles: Vec<ParticleEntity>,
    props: Vec<ArenaProp>,
    upgrade_cards: Vec<UpgradeCard>,
}

impl Default for SurvivorSimulation {
    fn default() -> Self {
        Self::new(SurvivorConfig::default())
    }
}

impl SurvivorSimulation {
    #[must_use]
    pub fn new(config: SurvivorConfig) -> Self {
        let mut world = World::new();
        let player_entity = world.spawn(());
        let props = build_arena_props(&mut world, config.arena_half_extent);
        let flow_grid = build_arena_flow_field(config.arena_half_extent, &props);

        let player = PlayerState {
            entity: player_entity,
            prev_pos: Vec2::ZERO,
            pos: Vec2::ZERO,
            prev_yaw: 0.0,
            yaw: 0.0,
            hp: config.player_base_hp,
            max_hp: config.player_base_hp,
            level: 1,
            xp_current: 0,
            xp_next: xp_required_for_level(1),
            hit_flash: 0.0,
            invuln_timer: 0.0,
            dash_timer: 0.0,
            dash_cooldown: 0.0,
            dash_dir: Vec2::new(1.0, 0.0),
            weapons: vec![WeaponState::new(WeaponKind::ArcBolt)],
            passives: Vec::new(),
        };

        Self {
            clock: FixedTimestepClock::new(config.fixed_dt, config.max_frame_dt),
            world,
            rng: DeterministicRng::new(config.seed),
            audio_bus: EventBus::new(),
            director: WaveDirector::new(),
            flow_grid,
            enemy_grid: SpatialHashGrid::new(3.0),
            grid_scratch: Vec::with_capacity(64),
            separation_bodies: Vec::with_capacity(config.max_enemies),
            spawn_orders: Vec::with_capacity(16),
            config,
            phase: GamePhase::Title,
            tick_count: 0,
            elapsed_secs: 0.0,
            kills: 0,
            elite_kills: 0,
            camera_shake: 0.0,
            orbit_angle: 0.0,
            player,
            enemies: Vec::with_capacity(config.max_enemies),
            projectiles: Vec::with_capacity(128),
            hazards: Vec::with_capacity(32),
            xp_gems: Vec::with_capacity(128),
            heal_pickups: Vec::with_capacity(16),
            particles: Vec::with_capacity(MAX_PARTICLES),
            props,
            upgrade_cards: Vec::new(),
        }
    }

    #[must_use]
    pub const fn config(&self) -> &SurvivorConfig {
        &self.config
    }

    #[must_use]
    pub const fn tick_count(&self) -> u64 {
        self.tick_count
    }

    #[must_use]
    pub const fn flow_grid(&self) -> &FlowFieldGrid {
        &self.flow_grid
    }

    #[must_use]
    pub fn state_hash(&self) -> [u8; 32] {
        let mut hasher = Blake3Hasher::new();
        hasher.write_u64(self.tick_count);
        let phase_tag: u64 = match self.phase {
            GamePhase::Title => 0,
            GamePhase::Playing => 1,
            GamePhase::Paused => 2,
            GamePhase::LevelUp => 3,
            GamePhase::Victory => 4,
            GamePhase::Defeat => 5,
        };
        hasher.write_u64(phase_tag);
        hasher.write_f32(self.elapsed_secs);
        hasher.write_u64(u64::from(self.kills));
        hasher.write_u64(u64::from(self.elite_kills));
        hasher.write_vec2(self.player.pos);
        hasher.write_f32(self.player.hp);
        hasher.write_f32(self.player.max_hp);
        hasher.write_u64(u64::from(self.player.xp_current));
        hasher.write_u64(u64::from(self.player.level));
        hasher.write_f32(self.player.dash_cooldown);
        hasher.write_bytes(&self.flow_grid.deterministic_hash());
        hasher.write_u64(self.enemies.len() as u64);
        for enemy in &self.enemies {
            hasher.write_vec2(enemy.pos);
            hasher.write_f32(enemy.hp);
            hasher.write_f32(enemy.hit_flash);
        }
        hasher.write_u64(self.projectiles.len() as u64);
        for proj in &self.projectiles {
            hasher.write_vec2(proj.pos);
            hasher.write_vec2(proj.vel);
        }
        hasher.write_u64(self.xp_gems.len() as u64);
        for gem in &self.xp_gems {
            hasher.write_vec2(gem.pos);
            hasher.write_u64(u64::from(gem.value));
        }
        hasher.finalize()
    }

    #[must_use]
    pub fn player_stats(&self) -> ComputedPlayerStats {
        compute_player_stats(&self.config, &self.player.passives)
    }

    #[must_use]
    pub fn enemy_count(&self) -> usize {
        self.enemies.len()
    }

    #[must_use]
    pub const fn elite_kills(&self) -> u32 {
        self.elite_kills
    }

    #[must_use]
    pub fn is_dashing(&self) -> bool {
        self.player.dash_timer > 0.0
    }

    #[must_use]
    pub fn is_player_invulnerable(&self) -> bool {
        self.player.invuln_timer > 0.0
    }

    #[must_use]
    pub fn dash_cooldown_ratio(&self) -> f32 {
        let stats = self.player_stats();
        if stats.dash_cooldown <= 1e-4 {
            return 1.0;
        }
        (1.0 - self.player.dash_cooldown / stats.dash_cooldown).clamp(0.0, 1.0)
    }

    #[must_use]
    pub fn dash_cooldown_remaining_and_total(&self) -> (f32, f32) {
        let total = self.player_stats().dash_cooldown.max(0.05);
        (self.player.dash_cooldown.clamp(0.0, total), total)
    }

    #[must_use]
    pub const fn player_position(&self) -> Vec2 {
        self.player.pos
    }

    #[must_use]
    pub const fn player_yaw(&self) -> f32 {
        self.player.yaw
    }

    #[must_use]
    pub fn xp_gem_count(&self) -> usize {
        self.xp_gems.len()
    }

    #[must_use]
    pub fn heal_pickup_count(&self) -> usize {
        self.heal_pickups.len()
    }

    pub fn trigger_dash(&mut self, preferred_dir: Vec2) -> bool {
        if self.phase != GamePhase::Playing || self.player.dash_cooldown > 0.0 {
            return false;
        }
        let dir = {
            let candidate = preferred_dir.normalize_or_zero();
            if candidate.length_squared() > 1e-4 {
                candidate
            } else {
                Vec2::from_angle(self.player.yaw)
            }
        };
        let stats = self.player_stats();
        self.player.dash_dir = dir;
        self.player.dash_timer = self.config.dash_duration_secs;
        self.player.dash_cooldown = stats.dash_cooldown;
        self.player.invuln_timer = self.player.invuln_timer.max(self.config.dash_invuln_secs);
        self.add_camera_shake(0.14);
        self.spawn_burst_particles(
            vec3_from_xz(self.player.pos, 0.5),
            6,
            [0.35, 0.90, 1.0],
            3.5,
            0.28,
        );
        true
    }

    pub fn grant_xp(&mut self, amount: u32) {
        if self.phase != GamePhase::Playing || amount == 0 {
            return;
        }
        self.player.xp_current = self.player.xp_current.saturating_add(amount);
        self.check_level_up();
    }

    pub fn set_weapon_level(&mut self, kind: WeaponKind, level: u8) {
        let clamped = level.clamp(1, EVOLVED_WEAPON_LEVEL);
        if let Some(slot) = self.player.weapons.iter_mut().find(|w| w.kind == kind) {
            slot.level = clamped;
            slot.cooldown_duration = base_weapon_cooldown(kind, clamped);
            slot.cooldown_remaining = 0.0;
        } else {
            let mut slot = WeaponState::new(kind);
            slot.level = clamped;
            slot.cooldown_duration = base_weapon_cooldown(kind, clamped);
            slot.cooldown_remaining = 0.0;
            self.player.weapons.push(slot);
        }
    }

    pub fn set_passive_level(&mut self, kind: PassiveKind, level: u8) {
        let clamped = level.clamp(1, MAX_PASSIVE_LEVEL);
        let old_max_hp = self.player.max_hp;
        if let Some(slot) = self.player.passives.iter_mut().find(|p| p.kind == kind) {
            slot.level = clamped;
        } else {
            self.player.passives.push(PassiveState {
                kind,
                level: clamped,
            });
        }
        let stats = self.player_stats();
        self.player.max_hp = stats.max_hp;
        if stats.max_hp > old_max_hp {
            self.player.hp = (self.player.hp + (stats.max_hp - old_max_hp)).min(stats.max_hp);
        }
    }

    pub fn spawn_enemy_at(&mut self, kind: EnemyKind, position: Vec2, is_elite: bool) -> u64 {
        self.spawn_enemy_internal(
            SpawnOrder {
                kind,
                is_elite,
                hp_scale: if is_elite { 3.0 } else { 1.0 },
                speed_scale: 1.0,
            },
            Some(position),
        )
    }

    pub fn set_player_hp(&mut self, hp: f32) -> f32 {
        let clamped = if hp.is_finite() {
            hp.clamp(0.0, self.player.max_hp)
        } else {
            self.player.hp
        };
        self.player.hp = clamped;
        if self.phase == GamePhase::Playing && self.player.hp <= 0.0 {
            self.phase = GamePhase::Defeat;
        }
        self.player.hp
    }

    pub fn set_player_position(&mut self, pos: Vec2) -> Vec2 {
        if pos.x.is_finite() && pos.y.is_finite() {
            let bound = (self.config.arena_half_extent - 1.0).max(1.0);
            let clamped = Vec2::new(pos.x.clamp(-bound, bound), pos.y.clamp(-bound, bound));
            self.player.pos = clamped;
            self.player.prev_pos = clamped;
        }
        self.player.pos
    }

    #[must_use]
    pub fn capture_debug_keyframe(&self) -> SurvivorDebugKeyframe {
        let hash = self.state_hash();
        let mut hex = String::with_capacity(64);
        for byte in hash {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{byte:02x}");
        }
        SurvivorDebugKeyframe {
            tick_count: self.tick_count,
            phase: self.phase,
            elapsed_secs: self.elapsed_secs,
            kills: self.kills,
            player_hp: self.player.hp,
            player_max_hp: self.player.max_hp,
            player_pos: [self.player.pos.x, self.player.pos.y],
            level: self.player.level,
            xp_current: self.player.xp_current,
            state_hash_hex: hex,
        }
    }

    pub fn restore_debug_keyframe(&mut self, keyframe: &SurvivorDebugKeyframe) {
        self.tick_count = keyframe.tick_count;
        self.phase = keyframe.phase;
        self.elapsed_secs = keyframe.elapsed_secs;
        self.kills = keyframe.kills;
        self.player.max_hp = keyframe.player_max_hp.max(1.0);
        self.player.hp = keyframe.player_hp.clamp(0.0, self.player.max_hp);
        let pos = Vec2::new(keyframe.player_pos[0], keyframe.player_pos[1]);
        self.player.pos = pos;
        self.player.prev_pos = pos;
        self.player.level = keyframe.level.max(1);
        self.player.xp_current = keyframe.xp_current;
        self.player.xp_next = xp_required_for_level(self.player.level);
    }

    #[must_use]
    pub fn snapshot(&self) -> SimulationStepOutput {
        let alpha = self.clock.alpha();
        SimulationStepOutput {
            steps_executed: 0,
            scene: self.build_scene_snapshot(alpha),
            hud: self.build_hud_snapshot(),
            audio_events: Vec::new(),
        }
    }

    fn reset_match(&mut self, target_phase: GamePhase) {
        self.clock.reset();
        self.world.clear();
        self.rng = DeterministicRng::new(self.config.seed);
        self.director.reset();
        self.enemy_grid.clear();
        self.grid_scratch.clear();
        self.separation_bodies.clear();
        self.spawn_orders.clear();

        self.tick_count = 0;
        self.elapsed_secs = 0.0;
        self.kills = 0;
        self.elite_kills = 0;
        self.camera_shake = 0.0;
        self.orbit_angle = 0.0;

        self.enemies.clear();
        self.projectiles.clear();
        self.hazards.clear();
        self.xp_gems.clear();
        self.heal_pickups.clear();
        self.particles.clear();
        self.upgrade_cards.clear();
        self.audio_bus.clear();

        let player_entity = self.world.spawn(());
        self.props = build_arena_props(&mut self.world, self.config.arena_half_extent);
        self.flow_grid = build_arena_flow_field(self.config.arena_half_extent, &self.props);
        self.player = PlayerState {
            entity: player_entity,
            prev_pos: Vec2::ZERO,
            pos: Vec2::ZERO,
            prev_yaw: 0.0,
            yaw: 0.0,
            hp: self.config.player_base_hp,
            max_hp: self.config.player_base_hp,
            level: 1,
            xp_current: 0,
            xp_next: xp_required_for_level(1),
            hit_flash: 0.0,
            invuln_timer: 0.0,
            dash_timer: 0.0,
            dash_cooldown: 0.0,
            dash_dir: Vec2::new(1.0, 0.0),
            weapons: vec![WeaponState::new(WeaponKind::ArcBolt)],
            passives: Vec::new(),
        };

        self.set_phase(target_phase);
    }

    fn set_phase(&mut self, next: GamePhase) {
        if self.phase != next {
            self.phase = next;
            self.audio_bus
                .push(AudioEvent::PhaseChanged { phase: next });
        }
    }

    fn add_camera_shake(&mut self, intensity: f32) {
        if intensity.is_finite() && intensity > self.camera_shake {
            self.camera_shake = intensity.min(1.5);
        }
    }

    fn apply_upgrade_choice(&mut self, index: usize) {
        if self.phase != GamePhase::LevelUp {
            return;
        }
        let Some(card) = self.upgrade_cards.get(index).cloned() else {
            return;
        };

        match card.choice {
            UpgradeChoice::Weapon(kind) => {
                if let Some(slot) = self.player.weapons.iter_mut().find(|w| w.kind == kind) {
                    slot.level = card.next_level.clamp(1, EVOLVED_WEAPON_LEVEL);
                    slot.cooldown_duration = base_weapon_cooldown(kind, slot.level);
                    slot.cooldown_remaining = slot.cooldown_remaining.min(slot.cooldown_duration);
                } else {
                    self.player.weapons.push(WeaponState::new(kind));
                }
            }
            UpgradeChoice::Passive(kind) => {
                let old_max_hp = self.player.max_hp;
                if let Some(slot) = self.player.passives.iter_mut().find(|p| p.kind == kind) {
                    slot.level = card.next_level.clamp(1, MAX_PASSIVE_LEVEL);
                } else {
                    self.player.passives.push(PassiveState {
                        kind,
                        level: card.next_level.clamp(1, MAX_PASSIVE_LEVEL),
                    });
                }
                let stats = self.player_stats();
                self.player.max_hp = stats.max_hp;
                if stats.max_hp > old_max_hp {
                    self.player.hp =
                        (self.player.hp + (stats.max_hp - old_max_hp)).min(stats.max_hp);
                }
            }
            UpgradeChoice::Heal => {
                let heal = self.player.max_hp * 0.35;
                self.player.hp = (self.player.hp + heal).min(self.player.max_hp);
                self.trigger_level_up_shockwave();
            }
        }

        self.upgrade_cards.clear();
        self.audio_bus.push(AudioEvent::UiConfirm);
        self.set_phase(GamePhase::Playing);
        self.check_level_up();
    }

    fn check_level_up(&mut self) {
        if self.phase != GamePhase::Playing {
            return;
        }
        if self.player.xp_current < self.player.xp_next {
            return;
        }
        self.player.xp_current -= self.player.xp_next;
        self.player.level = self.player.level.saturating_add(1);
        self.player.xp_next = xp_required_for_level(self.player.level);

        self.trigger_level_up_shockwave();
        self.upgrade_cards =
            generate_upgrade_cards(&self.player.weapons, &self.player.passives, &mut self.rng);
        self.audio_bus.push(AudioEvent::LevelUp);
        self.set_phase(GamePhase::LevelUp);
    }

    fn trigger_level_up_shockwave(&mut self) {
        let radius = self.config.level_up_shockwave_radius;
        let impulse = self.config.level_up_shockwave_impulse;
        let origin = self.player.pos;

        for enemy in &mut self.enemies {
            let delta = enemy.pos - origin;
            let dist_sq = delta.length_squared();
            if dist_sq <= radius * radius {
                let dir = if dist_sq <= 1e-6 {
                    Vec2::new(1.0, 0.0)
                } else {
                    delta * (dist_sq.sqrt().recip())
                };
                let push = impulse * (1.0 - enemy.knockback_resist * 0.6);
                enemy.knockback_vel += dir * push;
                enemy.hit_flash = enemy.hit_flash.max(0.65);
            }
        }

        self.hazards.push(HazardZone {
            is_player_attack: true,
            center: origin,
            radius,
            elapsed: 0.0,
            duration: 0.35,
            damage: 0.0,
            knockback: 0.0,
            color: [0.35, 0.92, 1.0],
            visual_only: true,
        });
        self.add_camera_shake(0.38);
        self.spawn_burst_particles(vec3_from_xz(origin, 0.6), 16, [0.45, 0.95, 1.0], 7.5, 0.45);
    }

    fn step_fixed(&mut self, dt: f32, input: &InputState) {
        self.tick_count = self.tick_count.saturating_add(1);
        self.elapsed_secs += dt;
        self.camera_shake = (self.camera_shake - dt * 2.4).max(0.0);
        self.orbit_angle = (self.orbit_angle + dt * 3.4) % TAU;

        let stats = self.player_stats();
        self.step_player(dt, input, &stats);
        if let Some(goal_cell) = self.flow_grid.world_to_grid(self.player.pos) {
            self.flow_grid.set_goals(&[goal_cell]);
        }
        let _ = self.flow_grid.rebuild_if_needed(self.tick_count);
        self.step_director(dt);
        self.rebuild_enemy_grid();
        self.step_weapons(dt, &stats);
        self.step_projectiles(dt);
        self.step_hazards(dt);
        self.step_enemies(dt, &stats);
        self.step_pickups(dt, &stats);
        self.step_particles(dt);

        if self.player.hp <= 0.0 {
            self.player.hp = 0.0;
            self.set_phase(GamePhase::Defeat);
            return;
        }
        if self.elapsed_secs >= self.config.match_duration_secs {
            self.set_phase(GamePhase::Victory);
            return;
        }
        self.check_level_up();
    }

    fn step_player(&mut self, dt: f32, input: &InputState, stats: &ComputedPlayerStats) {
        self.player.prev_pos = self.player.pos;
        self.player.prev_yaw = self.player.yaw;
        self.player.hit_flash = (self.player.hit_flash - dt * 5.0).max(0.0);
        self.player.invuln_timer = (self.player.invuln_timer - dt).max(0.0);
        self.player.dash_cooldown = (self.player.dash_cooldown - dt).max(0.0);

        let move_dir = input.move_axis.normalize_or_zero();
        let velocity = if self.player.dash_timer > 0.0 {
            self.player.dash_timer = (self.player.dash_timer - dt).max(0.0);
            self.player.dash_dir * (stats.move_speed * self.config.dash_speed_multiplier)
        } else {
            move_dir * stats.move_speed
        };

        self.player.pos = self.clamp_and_resolve_arena_props(
            self.player.pos + velocity * dt,
            self.config.player_radius,
        );

        let look_dir = input
            .aim_dir
            .map(Vec2::normalize_or_zero)
            .filter(|v| v.length_squared() > 1e-4)
            .or_else(|| (move_dir.length_squared() > 1e-4).then_some(move_dir));
        if let Some(dir) = look_dir {
            let target_yaw = vec2_angle_rad(dir);
            self.player.yaw = lerp_angle(self.player.yaw, target_yaw, (14.0 * dt).min(1.0));
        }
    }

    fn step_director(&mut self, dt: f32) {
        self.director.update(
            dt,
            self.elapsed_secs,
            self.enemies.len(),
            &self.config,
            &mut self.rng,
            &mut self.spawn_orders,
        );
        let mut orders = std::mem::take(&mut self.spawn_orders);
        for order in orders.drain(..) {
            let _ = self.spawn_enemy_internal(order, None);
        }
        self.spawn_orders = orders;
    }

    fn spawn_enemy_internal(&mut self, order: SpawnOrder, explicit_pos: Option<Vec2>) -> u64 {
        let arch = enemy_archetype(order.kind);
        let radius = if order.is_elite {
            arch.radius * 1.35
        } else {
            arch.radius
        };
        let pos = explicit_pos.unwrap_or_else(|| {
            let dir = self.rng.unit_circle_dir();
            let spawn_dist = self.rng.range_f32(16.0, 23.0);
            self.clamp_and_resolve_arena_props(self.player.pos + dir * spawn_dist, radius)
        });
        let entity = self.world.spawn(());
        let max_hp = arch.max_hp * order.hp_scale;
        let tint = if order.is_elite {
            [1.0, 0.84, 0.25]
        } else {
            arch.tint
        };

        self.enemies.push(EnemyEntity {
            entity,
            kind: order.kind,
            is_elite: order.is_elite,
            prev_pos: pos,
            pos,
            yaw: vec2_angle_rad(self.player.pos - pos),
            hp: max_hp,
            max_hp,
            move_speed: arch.move_speed * order.speed_scale,
            radius,
            contact_damage: arch.contact_damage * if order.is_elite { 1.35 } else { 1.0 },
            xp_value: arch.xp_value * if order.is_elite { 5 } else { 1 },
            knockback_resist: if order.is_elite {
                (arch.knockback_resist + 0.35).min(0.85)
            } else {
                arch.knockback_resist
            },
            knockback_vel: Vec2::ZERO,
            hit_flash: 0.0,
            tint,
            attack_timer: 1.4,
            special_timer: 3.2,
            orbit_hit_cooldown: 0.0,
        });
        entity.to_bits().get()
    }

    fn rebuild_enemy_grid(&mut self) {
        self.enemy_grid.clear();
        for (idx, enemy) in self.enemies.iter().enumerate() {
            self.enemy_grid.insert(idx as u64, enemy.pos);
        }
    }

    fn step_weapons(&mut self, dt: f32, stats: &ComputedPlayerStats) {
        let mut fired_weapons: Vec<(WeaponKind, u8)> = Vec::new();
        let mut orbit_level: Option<u8> = None;

        for slot in &mut self.player.weapons {
            if slot.kind == WeaponKind::OrbitBlade {
                orbit_level = Some(slot.level);
            }
            let effective_cd =
                (base_weapon_cooldown(slot.kind, slot.level) * stats.cooldown_multiplier).max(0.18);
            slot.cooldown_duration = effective_cd;
            slot.cooldown_remaining -= dt;
            if slot.cooldown_remaining <= 0.0 {
                slot.cooldown_remaining += effective_cd;
                fired_weapons.push((slot.kind, slot.level));
            }
        }

        if let Some(level) = orbit_level {
            self.step_orbit_blades(level, stats);
        }

        for (kind, level) in fired_weapons {
            match kind {
                WeaponKind::ArcBolt => self.fire_arc_bolt(level, stats),
                WeaponKind::OrbitBlade => {
                    self.audio_bus
                        .push(AudioEvent::WeaponFired { weapon: kind });
                }
                WeaponKind::MeteorOrb => self.fire_meteor_orb(level, stats),
                WeaponKind::PiercingLance => self.fire_piercing_lance(level, stats),
                WeaponKind::PulseNova => self.fire_pulse_nova(level, stats),
            }
        }
    }

    fn fire_arc_bolt(&mut self, level: u8, stats: &ComputedPlayerStats) {
        let evolved = level >= EVOLVED_WEAPON_LEVEL;
        let count = if evolved {
            4
        } else {
            1 + usize::from(level / 2)
        };
        let damage = (if evolved {
            34.0
        } else {
            18.0 + f32::from(level) * 5.0
        }) * stats.damage_multiplier;
        let speed = if evolved { 22.0 } else { 17.5 };
        let base_dir = self
            .find_nearest_enemy_pos(self.player.pos, 26.0)
            .map_or_else(
                || Vec2::from_angle(self.player.yaw),
                |target| (target - self.player.pos).normalize_or_zero(),
            );
        let base_angle = vec2_angle_rad(base_dir);
        let spread = 0.18;

        for i in 0..count {
            let offset = (i as f32 - (count as f32 - 1.0) * 0.5) * spread;
            let dir = Vec2::from_angle(base_angle + offset);
            self.projectiles.push(ProjectileEntity {
                weapon: WeaponKind::ArcBolt,
                behavior: ProjectileBehavior::Homing { evolved },
                prev_pos: self.player.pos,
                pos: self.player.pos + dir * 0.65,
                vel: dir * speed,
                speed,
                radius: (if evolved { 0.42 } else { 0.30 }) * stats.area_multiplier,
                damage,
                knockback: if evolved { 5.2 } else { 3.5 },
                life: 1.85,
                max_life: 1.85,
                pierce_left: if evolved { 1 } else { 0 },
                color: if evolved {
                    [0.55, 0.95, 1.0]
                } else {
                    [0.25, 0.72, 1.0]
                },
                hit_targets: Vec::new(),
            });
        }
        self.audio_bus.push(AudioEvent::WeaponFired {
            weapon: WeaponKind::ArcBolt,
        });
    }

    fn step_orbit_blades(&mut self, level: u8, stats: &ComputedPlayerStats) {
        let evolved = level >= EVOLVED_WEAPON_LEVEL;
        let blade_count = if evolved {
            6
        } else {
            2 + usize::from(level.min(MAX_BASE_WEAPON_LEVEL)) / 2
        };
        let orbit_radius = (if evolved {
            3.85
        } else {
            2.6 + f32::from(level) * 0.22
        }) * stats.area_multiplier;
        let blade_radius = (if evolved { 0.62 } else { 0.46 }) * stats.area_multiplier;
        let damage = (if evolved {
            32.0
        } else {
            15.0 + f32::from(level) * 4.5
        }) * stats.damage_multiplier;
        let spin_speed = if evolved { 1.65 } else { 1.0 };

        let mut hits: Vec<(usize, Vec2)> = Vec::new();
        for b in 0..blade_count {
            let angle = self.orbit_angle * spin_speed + (b as f32) * (TAU / blade_count as f32);
            let blade_pos = self.player.pos + Vec2::from_angle(angle) * orbit_radius;

            self.enemy_grid
                .query_radius(blade_pos, blade_radius + 2.0, &mut self.grid_scratch);
            for &raw_idx in &self.grid_scratch {
                let idx = raw_idx as usize;
                let Some(enemy) = self.enemies.get(idx) else {
                    continue;
                };
                if enemy.orbit_hit_cooldown > 0.0 {
                    continue;
                }
                let hit_r = blade_radius + enemy.radius;
                if blade_pos.distance_squared(enemy.pos) <= hit_r * hit_r {
                    let knock_dir = (enemy.pos - self.player.pos).normalize_or_zero();
                    hits.push((idx, knock_dir));
                }
            }
        }

        for (idx, knock_dir) in hits {
            if let Some(enemy) = self.enemies.get_mut(idx) {
                if enemy.orbit_hit_cooldown > 0.0 || enemy.hp <= 0.0 {
                    continue;
                }
                enemy.orbit_hit_cooldown = if evolved { 0.18 } else { 0.28 };
            }
            self.damage_enemy_by_index(idx, damage, knock_dir * 6.0, stats.crit_chance);
        }
    }

    fn fire_meteor_orb(&mut self, level: u8, stats: &ComputedPlayerStats) {
        let evolved = level >= EVOLVED_WEAPON_LEVEL;
        let strikes = if evolved {
            3
        } else {
            1 + usize::from(level >= 4)
        };
        let radius = (if evolved {
            3.9
        } else {
            2.5 + f32::from(level) * 0.25
        }) * stats.area_multiplier;
        let damage = (if evolved {
            96.0
        } else {
            42.0 + f32::from(level) * 12.0
        }) * stats.damage_multiplier;

        for s in 0..strikes {
            let target = if !self.enemies.is_empty() {
                let pick = (self.rng.next_usize(self.enemies.len()) + s) % self.enemies.len();
                self.enemies[pick].pos
            } else {
                let dir = self.rng.unit_circle_dir();
                let dist = self.rng.range_f32(5.0, 12.0);
                self.clamp_to_arena(self.player.pos + dir * dist, radius)
            };

            self.hazards.push(HazardZone {
                is_player_attack: true,
                center: target,
                radius,
                elapsed: 0.0,
                duration: if evolved { 0.55 } else { 0.72 },
                damage,
                knockback: 9.5,
                color: if evolved {
                    [1.0, 0.35, 0.12]
                } else {
                    [1.0, 0.62, 0.18]
                },
                visual_only: false,
            });
        }
        self.audio_bus.push(AudioEvent::WeaponFired {
            weapon: WeaponKind::MeteorOrb,
        });
    }

    fn fire_piercing_lance(&mut self, level: u8, stats: &ComputedPlayerStats) {
        let count = 1 + usize::from(level >= 3) + usize::from(level >= 5);
        let damage = (24.0 + f32::from(level) * 7.5) * stats.damage_multiplier;
        let base_dir = self
            .find_nearest_enemy_pos(self.player.pos, 24.0)
            .map_or_else(
                || Vec2::from_angle(self.player.yaw),
                |target| (target - self.player.pos).normalize_or_zero(),
            );
        let base_angle = vec2_angle_rad(base_dir);

        for i in 0..count {
            let offset = (i as f32 - (count as f32 - 1.0) * 0.5) * 0.26;
            let dir = Vec2::from_angle(base_angle + offset);
            let speed = 19.5;
            self.projectiles.push(ProjectileEntity {
                weapon: WeaponKind::PiercingLance,
                behavior: ProjectileBehavior::Boomerang { returning: false },
                prev_pos: self.player.pos,
                pos: self.player.pos + dir * 0.8,
                vel: dir * speed,
                speed,
                radius: 0.44 * stats.area_multiplier,
                damage,
                knockback: 4.8,
                life: 1.5,
                max_life: 1.5,
                pierce_left: 6 + level,
                color: [0.95, 0.88, 0.32],
                hit_targets: Vec::new(),
            });
        }
        self.audio_bus.push(AudioEvent::WeaponFired {
            weapon: WeaponKind::PiercingLance,
        });
    }

    fn fire_pulse_nova(&mut self, level: u8, stats: &ComputedPlayerStats) {
        let radius = (4.2 + f32::from(level) * 0.55) * stats.area_multiplier;
        let damage = (22.0 + f32::from(level) * 7.0) * stats.damage_multiplier;
        let origin = self.player.pos;

        self.enemy_grid
            .query_radius(origin, radius + 2.0, &mut self.grid_scratch);
        let candidates: Vec<usize> = self.grid_scratch.iter().map(|&v| v as usize).collect();

        for idx in candidates {
            let Some(enemy) = self.enemies.get(idx) else {
                continue;
            };
            let hit_r = radius + enemy.radius;
            let delta = enemy.pos - origin;
            if delta.length_squared() <= hit_r * hit_r {
                let dir = delta.normalize_or_zero();
                self.damage_enemy_by_index(idx, damage, dir * 8.5, stats.crit_chance);
            }
        }

        self.hazards.push(HazardZone {
            is_player_attack: true,
            center: origin,
            radius,
            elapsed: 0.0,
            duration: 0.28,
            damage: 0.0,
            knockback: 0.0,
            color: [0.68, 0.42, 1.0],
            visual_only: true,
        });
        self.spawn_burst_particles(vec3_from_xz(origin, 0.45), 10, [0.72, 0.48, 1.0], 6.0, 0.35);
        self.audio_bus.push(AudioEvent::WeaponFired {
            weapon: WeaponKind::PulseNova,
        });
    }

    fn step_projectiles(&mut self, dt: f32) {
        let stats = self.player_stats();
        let mut idx = 0;
        while idx < self.projectiles.len() {
            let mut remove_proj = false;
            let mut splash_pos: Option<(Vec2, f32)> = None;

            let (prev_pos, next_pos, radius, behavior, damage, knockback) = {
                let proj = &mut self.projectiles[idx];
                proj.prev_pos = proj.pos;
                proj.life -= dt;
                if proj.life <= 0.0 {
                    remove_proj = true;
                }

                match proj.behavior {
                    ProjectileBehavior::Homing { evolved } => {
                        let current_pos = proj.pos;
                        let speed = proj.speed;
                        let turn_rate = if evolved { 10.0 } else { 6.5 };
                        if let Some(target) =
                            find_nearest_enemy_in(&self.enemies, current_pos, 18.0)
                        {
                            let desired = (target - current_pos).normalize_or_zero() * speed;
                            let blended = proj.vel.lerp(desired, (turn_rate * dt).min(1.0));
                            proj.vel = blended.normalize_or_zero() * speed;
                        }
                    }
                    ProjectileBehavior::Boomerang { ref mut returning } => {
                        if !*returning && proj.life <= proj.max_life * 0.52 {
                            *returning = true;
                            proj.hit_targets.clear();
                        }
                        if *returning {
                            let to_player = (self.player.pos - proj.pos).normalize_or_zero();
                            proj.vel = to_player * (proj.speed * 1.15);
                            if proj.pos.distance_squared(self.player.pos) <= 1.2 * 1.2 {
                                remove_proj = true;
                            }
                        }
                    }
                    ProjectileBehavior::EnemyShot => {}
                }

                proj.pos += proj.vel * dt;
                (
                    proj.prev_pos,
                    proj.pos,
                    proj.radius,
                    proj.behavior,
                    proj.damage,
                    proj.knockback,
                )
            };

            if !remove_proj {
                match behavior {
                    ProjectileBehavior::EnemyShot => {
                        if segment_circle_hit(
                            prev_pos,
                            next_pos,
                            self.player.pos,
                            radius + self.config.player_radius,
                        )
                        .is_some()
                        {
                            self.damage_player(damage, &stats);
                            remove_proj = true;
                        }
                    }
                    ProjectileBehavior::Homing { .. } | ProjectileBehavior::Boomerang { .. } => {
                        let query_center = prev_pos.lerp(next_pos, 0.5);
                        let query_radius = prev_pos.distance(next_pos) * 0.5 + radius + 2.2;
                        self.enemy_grid.query_radius(
                            query_center,
                            query_radius,
                            &mut self.grid_scratch,
                        );
                        let candidates: Vec<usize> =
                            self.grid_scratch.iter().map(|&v| v as usize).collect();

                        for enemy_idx in candidates {
                            let Some(enemy) = self.enemies.get(enemy_idx) else {
                                continue;
                            };
                            if enemy.hp <= 0.0 {
                                continue;
                            }
                            let enemy_uid = enemy.entity.to_bits().get();
                            let enemy_pos = enemy.pos;
                            let enemy_radius = enemy.radius;
                            if self.projectiles[idx].hit_targets.contains(&enemy_uid) {
                                continue;
                            }
                            if segment_circle_hit(
                                prev_pos,
                                next_pos,
                                enemy_pos,
                                radius + enemy_radius,
                            )
                            .is_some()
                            {
                                let dir = self.projectiles[idx].vel.normalize_or_zero();
                                self.projectiles[idx].hit_targets.push(enemy_uid);
                                self.damage_enemy_by_index(
                                    enemy_idx,
                                    damage,
                                    dir * knockback,
                                    stats.crit_chance,
                                );

                                if matches!(behavior, ProjectileBehavior::Homing { evolved: true })
                                {
                                    splash_pos = Some((enemy_pos, damage * 0.45));
                                }

                                if self.projectiles[idx].pierce_left == 0 {
                                    remove_proj = true;
                                    break;
                                }
                                self.projectiles[idx].pierce_left -= 1;
                            }
                        }
                    }
                }
            }

            if let Some((center, splash_dmg)) = splash_pos {
                self.enemy_grid
                    .query_radius(center, 3.2, &mut self.grid_scratch);
                let splash_targets: Vec<usize> =
                    self.grid_scratch.iter().map(|&v| v as usize).collect();
                for enemy_idx in splash_targets {
                    if let Some(enemy) = self.enemies.get(enemy_idx)
                        && enemy.pos.distance_squared(center) <= 2.8 * 2.8
                    {
                        self.damage_enemy_by_index(
                            enemy_idx,
                            splash_dmg,
                            Vec2::ZERO,
                            stats.crit_chance,
                        );
                    }
                }
                self.spawn_burst_particles(
                    vec3_from_xz(center, 0.55),
                    5,
                    [0.60, 0.95, 1.0],
                    4.5,
                    0.26,
                );
            }

            if remove_proj {
                self.projectiles.swap_remove(idx);
            } else {
                idx += 1;
            }
        }
    }

    fn step_hazards(&mut self, dt: f32) {
        let stats = self.player_stats();
        let mut detonations: Vec<HazardZone> = Vec::new();
        let mut idx = 0;

        while idx < self.hazards.len() {
            self.hazards[idx].elapsed += dt;
            if self.hazards[idx].elapsed >= self.hazards[idx].duration {
                let finished = self.hazards.swap_remove(idx);
                if !finished.visual_only {
                    detonations.push(finished);
                }
            } else {
                idx += 1;
            }
        }

        for zone in detonations {
            if zone.is_player_attack {
                self.enemy_grid.query_radius(
                    zone.center,
                    zone.radius + 2.0,
                    &mut self.grid_scratch,
                );
                let targets: Vec<usize> = self.grid_scratch.iter().map(|&v| v as usize).collect();
                for enemy_idx in targets {
                    let Some(enemy) = self.enemies.get(enemy_idx) else {
                        continue;
                    };
                    let hit_r = zone.radius + enemy.radius;
                    let delta = enemy.pos - zone.center;
                    if delta.length_squared() <= hit_r * hit_r {
                        let dir = delta.normalize_or_zero();
                        self.damage_enemy_by_index(
                            enemy_idx,
                            zone.damage,
                            dir * zone.knockback,
                            stats.crit_chance,
                        );
                    }
                }
                self.add_camera_shake(0.36);
                self.spawn_burst_particles(
                    vec3_from_xz(zone.center, 0.4),
                    14,
                    zone.color,
                    7.2,
                    0.45,
                );
            } else {
                let hit_r = zone.radius + self.config.player_radius;
                if self.player.pos.distance_squared(zone.center) <= hit_r * hit_r {
                    self.damage_player(zone.damage, &stats);
                }
                self.add_camera_shake(0.42);
                self.spawn_burst_particles(
                    vec3_from_xz(zone.center, 0.35),
                    14,
                    [1.0, 0.22, 0.28],
                    6.5,
                    0.42,
                );
            }
        }
    }

    fn step_enemies(&mut self, dt: f32, stats: &ComputedPlayerStats) {
        let mut dead_indices = Vec::new();
        for (idx, enemy) in self.enemies.iter().enumerate() {
            if enemy.hp <= 0.0 {
                dead_indices.push(idx);
            }
        }
        let mut boss_defeated = false;
        for idx in dead_indices.into_iter().rev() {
            let dead = self.enemies.swap_remove(idx);
            let _ = self.world.despawn(dead.entity);
            self.kills = self.kills.saturating_add(1);
            self.audio_bus
                .push(AudioEvent::EnemyDefeated { kind: dead.kind });
            self.spawn_burst_particles(
                vec3_from_xz(dead.pos, dead.radius * 0.8),
                if dead.kind == EnemyKind::Boss {
                    28
                } else if dead.is_elite {
                    18
                } else {
                    8
                },
                dead.tint,
                if dead.kind == EnemyKind::Boss {
                    9.5
                } else {
                    5.2
                },
                0.48,
            );

            self.spawn_xp_gem(dead.pos, dead.xp_value);
            if dead.is_elite {
                self.elite_kills = self.elite_kills.saturating_add(1);
                self.trigger_elite_chest_drop(dead.pos);
            }
            if dead.kind == EnemyKind::Boss {
                boss_defeated = true;
                self.add_camera_shake(0.9);
            }
        }

        if boss_defeated {
            self.set_phase(GamePhase::Victory);
            return;
        }

        let player_pos = self.player.pos;
        let damping = (-8.5 * dt).exp();
        let mut enemy_shots: Vec<(Vec2, Vec2, f32)> = Vec::new();
        let mut boss_telegraphs: Vec<Vec2> = Vec::new();
        let mut contact_damage = 0.0_f32;

        for enemy in &mut self.enemies {
            enemy.prev_pos = enemy.pos;
            enemy.hit_flash = (enemy.hit_flash - dt * 6.5).max(0.0);
            enemy.orbit_hit_cooldown = (enemy.orbit_hit_cooldown - dt).max(0.0);

            let to_player = player_pos - enemy.pos;
            let dist = to_player.length();
            let direct_dir = to_player.normalize_or_zero();
            let nav_dir = if dist > 2.2 {
                let flow_dir = self.flow_grid.sample_flow_vec2(enemy.pos);
                if flow_dir.length_squared() > 1e-4 {
                    flow_dir.normalize_or_zero()
                } else {
                    direct_dir
                }
            } else {
                direct_dir
            };
            if nav_dir.length_squared() > 1e-4 {
                enemy.yaw = vec2_angle_rad(nav_dir);
            }

            let move_vel = match enemy.kind {
                EnemyKind::Spitter => {
                    enemy.attack_timer -= dt;
                    if dist < 13.0 && enemy.attack_timer <= 0.0 {
                        enemy.attack_timer = 2.1;
                        enemy_shots.push((enemy.pos, direct_dir, 12.0));
                    }
                    if dist > 8.5 {
                        nav_dir * enemy.move_speed
                    } else if dist < 5.5 {
                        direct_dir * (-enemy.move_speed * 0.55)
                    } else {
                        Vec2::ZERO
                    }
                }
                EnemyKind::Boss => {
                    enemy.special_timer -= dt;
                    if enemy.special_timer <= 0.0 {
                        enemy.special_timer = 3.6;
                        boss_telegraphs.push(player_pos);
                        let flank = Vec2::from_angle(enemy.yaw + 0.9) * 3.6;
                        boss_telegraphs.push(player_pos + flank);
                        boss_telegraphs.push(player_pos - flank);
                    }
                    enemy.attack_timer -= dt;
                    if enemy.attack_timer <= 0.0 {
                        enemy.attack_timer = 2.6;
                        for k in 0..8 {
                            let angle = enemy.yaw + (k as f32) * (TAU / 8.0);
                            enemy_shots.push((enemy.pos, Vec2::from_angle(angle), 16.0));
                        }
                    }
                    nav_dir * enemy.move_speed
                }
                _ => nav_dir * enemy.move_speed,
            };

            enemy.pos += (move_vel + enemy.knockback_vel) * dt;
            enemy.knockback_vel *= damping;

            let touch_r = enemy.radius + self.config.player_radius;
            if enemy.pos.distance_squared(player_pos) <= touch_r * touch_r {
                contact_damage = contact_damage.max(enemy.contact_damage);
            }
        }

        self.separation_bodies.clear();
        let mut max_radius = 0.5_f32;
        for (idx, enemy) in self.enemies.iter().enumerate() {
            max_radius = max_radius.max(enemy.radius);
            self.separation_bodies.push(CircleBody {
                id: idx as u64,
                position: enemy.pos,
                radius: enemy.radius,
            });
        }
        solve_circle_separations(
            &mut self.separation_bodies,
            &mut self.enemy_grid,
            &mut self.grid_scratch,
            max_radius,
            0.65,
        );
        let half_extent = self.config.arena_half_extent;
        let props = &self.props;
        for (enemy, body) in self.enemies.iter_mut().zip(&self.separation_bodies) {
            enemy.pos =
                clamp_and_resolve_arena_props_with(body.position, enemy.radius, half_extent, props);
        }

        for (origin, dir, damage) in enemy_shots {
            self.projectiles.push(ProjectileEntity {
                weapon: WeaponKind::ArcBolt,
                behavior: ProjectileBehavior::EnemyShot,
                prev_pos: origin,
                pos: origin + dir * 0.75,
                vel: dir * 9.2,
                speed: 9.2,
                radius: 0.32,
                damage,
                knockback: 0.0,
                life: 3.2,
                max_life: 3.2,
                pierce_left: 0,
                color: [1.0, 0.22, 0.35],
                hit_targets: Vec::new(),
            });
        }

        for center in boss_telegraphs {
            self.hazards.push(HazardZone {
                is_player_attack: false,
                center: self.clamp_to_arena(center, 2.8),
                radius: 2.8,
                elapsed: 0.0,
                duration: 1.15,
                damage: 24.0,
                knockback: 0.0,
                color: [1.0, 0.16, 0.22],
                visual_only: false,
            });
        }

        if contact_damage > 0.0 {
            self.damage_player(contact_damage, stats);
        }
    }

    fn trigger_elite_chest_drop(&mut self, origin: Vec2) {
        for gem in &mut self.xp_gems {
            gem.magnetized = true;
            gem.pull_timer = 0.0;
        }
        let heal_entity = self.world.spawn(());
        self.heal_pickups.push(HealPickupEntity {
            entity: heal_entity,
            pos: origin,
            heal_amount: self.player.max_hp * 0.30,
            bob_phase: 0.0,
        });
        for _ in 0..3 {
            self.spawn_xp_gem(origin, 12);
        }
        self.add_camera_shake(0.32);
    }

    fn spawn_xp_gem(&mut self, origin: Vec2, value: u32) {
        if self.xp_gems.len() >= MAX_XP_GEMS {
            if let Some(last) = self.xp_gems.last_mut() {
                last.value = last.value.saturating_add(value);
            }
            return;
        }
        let entity = self.world.spawn(());
        let scatter = self.rng.unit_circle_dir() * self.rng.range_f32(1.4, 3.6);
        self.xp_gems.push(XpGemEntity {
            entity,
            prev_pos: origin,
            pos: origin,
            vel: scatter,
            height: 0.35,
            vy: self.rng.range_f32(3.8, 5.6),
            value,
            magnetized: false,
            pull_timer: 0.0,
        });
    }

    fn step_pickups(&mut self, dt: f32, stats: &ComputedPlayerStats) {
        let player_pos = self.player.pos;
        let magnet_r_sq = stats.pickup_radius * stats.pickup_radius;
        let collect_r_sq = (self.config.player_radius + 0.55).powi(2);

        let mut idx = 0;
        while idx < self.xp_gems.len() {
            let mut collected = false;
            let mut xp_gain = 0;
            {
                let gem = &mut self.xp_gems[idx];
                gem.prev_pos = gem.pos;

                if !gem.magnetized {
                    if gem.height > 0.0 || gem.vy > 0.0 {
                        gem.vy -= 16.0 * dt;
                        gem.height += gem.vy * dt;
                        if gem.height <= 0.0 {
                            gem.height = 0.0;
                            if gem.vy.abs() > 1.4 {
                                gem.vy = -gem.vy * 0.38;
                            } else {
                                gem.vy = 0.0;
                            }
                        }
                    }
                    gem.pos += gem.vel * dt;
                    gem.vel *= (-6.0 * dt).exp();

                    if gem.pos.distance_squared(player_pos) <= magnet_r_sq {
                        gem.magnetized = true;
                        gem.pull_timer = 0.0;
                    }
                }

                if gem.magnetized {
                    gem.pull_timer += dt;
                    let to_player = (player_pos - gem.pos).normalize_or_zero();
                    let pull_speed = if gem.pull_timer < 0.08 {
                        -2.2
                    } else {
                        11.5 + gem.pull_timer * 26.0
                    };
                    gem.pos += to_player * (pull_speed * dt);
                    gem.height = gem.height.lerp_f32(0.45, (10.0 * dt).min(1.0));
                }

                if gem.pos.distance_squared(player_pos) <= collect_r_sq {
                    collected = true;
                    xp_gain = gem.value;
                }
            }

            if collected {
                let removed = self.xp_gems.swap_remove(idx);
                let _ = self.world.despawn(removed.entity);
                self.player.xp_current = self.player.xp_current.saturating_add(xp_gain);
                self.audio_bus.push(AudioEvent::XpCollected);
            } else {
                idx += 1;
            }
        }

        let mut h_idx = 0;
        while h_idx < self.heal_pickups.len() {
            self.heal_pickups[h_idx].bob_phase += dt * 4.0;
            let pickup_pos = self.heal_pickups[h_idx].pos;
            if pickup_pos.distance_squared(player_pos) <= (self.config.player_radius + 0.9).powi(2)
            {
                let pickup = self.heal_pickups.swap_remove(h_idx);
                let _ = self.world.despawn(pickup.entity);
                self.player.hp = (self.player.hp + pickup.heal_amount).min(self.player.max_hp);
                self.audio_bus.push(AudioEvent::XpCollected);
                self.spawn_burst_particles(
                    vec3_from_xz(pickup.pos, 0.5),
                    10,
                    [0.25, 1.0, 0.55],
                    4.2,
                    0.35,
                );
            } else {
                h_idx += 1;
            }
        }
    }

    fn step_particles(&mut self, dt: f32) {
        let mut idx = 0;
        while idx < self.particles.len() {
            let p = &mut self.particles[idx];
            p.life -= dt;
            if p.life <= 0.0 {
                self.particles.swap_remove(idx);
                continue;
            }
            p.vel.y -= p.gravity * dt;
            p.pos += p.vel * dt;
            if p.pos.y < 0.05 {
                p.pos.y = 0.05;
                p.vel.y = -p.vel.y * 0.25;
                p.vel.x *= 0.7;
                p.vel.z *= 0.7;
            }
            idx += 1;
        }
    }

    fn damage_enemy_by_index(
        &mut self,
        index: usize,
        raw_damage: f32,
        knockback: Vec2,
        crit_chance: f32,
    ) {
        let Some(enemy) = self.enemies.get_mut(index) else {
            return;
        };
        if enemy.hp <= 0.0 {
            return;
        }
        let critical = self.rng.chance(crit_chance);
        let damage = if critical {
            raw_damage * 1.65
        } else {
            raw_damage
        };
        enemy.hp -= damage;
        enemy.hit_flash = 1.0;
        let resist = (1.0 - enemy.knockback_resist).clamp(0.05, 1.0);
        enemy.knockback_vel += knockback * resist;
        self.audio_bus.push(AudioEvent::EnemyHit { critical });
    }

    fn damage_player(&mut self, raw_damage: f32, stats: &ComputedPlayerStats) {
        if self.player.invuln_timer > 0.0 || self.phase != GamePhase::Playing {
            return;
        }
        let after_pct = raw_damage * (1.0 - stats.armor_percent);
        let final_damage = (after_pct - stats.armor_flat).max(1.0);
        self.player.hp = (self.player.hp - final_damage).max(0.0);
        self.player.hit_flash = 1.0;
        self.player.invuln_timer = self.config.hurt_invuln_secs;
        self.add_camera_shake(0.55);
        self.audio_bus.push(AudioEvent::PlayerDamaged {
            amount: final_damage,
        });
        self.spawn_burst_particles(
            vec3_from_xz(self.player.pos, 0.75),
            10,
            [1.0, 0.25, 0.25],
            5.0,
            0.35,
        );
    }

    fn spawn_burst_particles(
        &mut self,
        origin: Vec3,
        count: usize,
        color: [f32; 3],
        speed: f32,
        lifetime: f32,
    ) {
        for _ in 0..count {
            if self.particles.len() >= MAX_PARTICLES {
                break;
            }
            let dir = self.rng.unit_circle_dir();
            let spd = self.rng.range_f32(speed * 0.35, speed);
            let vy = self.rng.range_f32(1.8, speed * 0.9);
            let max_life = self.rng.range_f32(lifetime * 0.65, lifetime * 1.25);
            self.particles.push(ParticleEntity {
                pos: origin,
                vel: Vec3::new(dir.x * spd, vy, dir.y * spd),
                size: self.rng.range_f32(0.14, 0.32),
                life: max_life,
                max_life,
                color,
                gravity: 11.5,
            });
        }
    }

    fn find_nearest_enemy_pos(&self, origin: Vec2, max_radius: f32) -> Option<Vec2> {
        self.find_nearest_enemy_pos_readonly(origin, max_radius)
    }

    fn find_nearest_enemy_pos_readonly(&self, origin: Vec2, max_radius: f32) -> Option<Vec2> {
        find_nearest_enemy_in(&self.enemies, origin, max_radius)
    }

    fn clamp_to_arena(&self, pos: Vec2, radius: f32) -> Vec2 {
        let limit = (self.config.arena_half_extent - radius).max(1.0);
        Vec2::new(pos.x.clamp(-limit, limit), pos.y.clamp(-limit, limit))
    }

    fn clamp_and_resolve_arena_props(&self, pos: Vec2, radius: f32) -> Vec2 {
        clamp_and_resolve_arena_props_with(pos, radius, self.config.arena_half_extent, &self.props)
    }

    fn build_scene_snapshot(&self, alpha: f32) -> RenderSceneSnapshot {
        let interp_player = self.player.prev_pos.lerp(self.player.pos, alpha);
        let interp_yaw = lerp_angle(self.player.prev_yaw, self.player.yaw, alpha);

        let mut entities = Vec::with_capacity(
            1 + self.enemies.len()
                + self.xp_gems.len()
                + self.heal_pickups.len()
                + self.props.len(),
        );

        entities.push(RenderEntitySnapshot {
            id: self.player.entity.to_bits().get(),
            kind: RenderEntityKind::Player,
            position: vec3_from_xz(interp_player, 0.0),
            yaw_rad: interp_yaw,
            radius: self.config.player_radius,
            hit_flash: self.player.hit_flash,
            tint: if self.is_dashing() {
                [0.45, 0.95, 1.0]
            } else {
                [0.28, 0.68, 0.98]
            },
        });

        for enemy in &self.enemies {
            let pos = enemy.prev_pos.lerp(enemy.pos, alpha);
            entities.push(RenderEntitySnapshot {
                id: enemy.entity.to_bits().get(),
                kind: RenderEntityKind::Enemy(enemy.kind),
                position: vec3_from_xz(pos, 0.0),
                yaw_rad: enemy.yaw,
                radius: enemy.radius,
                hit_flash: enemy.hit_flash,
                tint: enemy.tint,
            });
        }

        for gem in &self.xp_gems {
            let pos = gem.prev_pos.lerp(gem.pos, alpha);
            entities.push(RenderEntitySnapshot {
                id: gem.entity.to_bits().get(),
                kind: RenderEntityKind::XpGem,
                position: vec3_from_xz(pos, gem.height),
                yaw_rad: self.elapsed_secs * 2.5,
                radius: if gem.value >= 10 { 0.34 } else { 0.24 },
                hit_flash: 0.0,
                tint: if gem.value >= 10 {
                    [1.0, 0.85, 0.22]
                } else {
                    [0.25, 0.95, 0.72]
                },
            });
        }

        for pickup in &self.heal_pickups {
            entities.push(RenderEntitySnapshot {
                id: pickup.entity.to_bits().get(),
                kind: RenderEntityKind::PickupHeal,
                position: vec3_from_xz(pickup.pos, 0.3 + pickup.bob_phase.sin() * 0.12),
                yaw_rad: self.elapsed_secs * 1.8,
                radius: 0.42,
                hit_flash: 0.0,
                tint: [0.22, 1.0, 0.48],
            });
        }

        for prop in &self.props {
            entities.push(RenderEntitySnapshot {
                id: prop.entity.to_bits().get(),
                kind: RenderEntityKind::Prop,
                position: vec3_from_xz(prop.pos, 0.0),
                yaw_rad: 0.0,
                radius: prop.radius,
                hit_flash: 0.0,
                tint: [0.35, 0.38, 0.44],
            });
        }

        let mut projectiles = Vec::with_capacity(self.projectiles.len() + 6);
        for proj in &self.projectiles {
            let pos = proj.prev_pos.lerp(proj.pos, alpha);
            let dir_2d = proj.vel.normalize_or_zero();
            projectiles.push(ProjectileSnapshot {
                weapon: proj.weapon,
                position: vec3_from_xz(pos, 0.55),
                direction: vec3_from_xz(dir_2d, 0.0),
                radius: proj.radius,
                color: proj.color,
            });
        }

        if let Some(orbit_slot) = self
            .player
            .weapons
            .iter()
            .find(|w| w.kind == WeaponKind::OrbitBlade)
        {
            let stats = self.player_stats();
            let evolved = orbit_slot.is_evolved();
            let count = if evolved {
                6
            } else {
                2 + usize::from(orbit_slot.level.min(MAX_BASE_WEAPON_LEVEL)) / 2
            };
            let orbit_r = (if evolved {
                3.85
            } else {
                2.6 + f32::from(orbit_slot.level) * 0.22
            }) * stats.area_multiplier;
            let spin = if evolved { 1.65 } else { 1.0 };
            for b in 0..count {
                let angle = self.orbit_angle * spin + (b as f32) * (TAU / count as f32);
                let blade_pos = interp_player + Vec2::from_angle(angle) * orbit_r;
                let tangent = Vec2::from_angle(angle + std::f32::consts::FRAC_PI_2);
                projectiles.push(ProjectileSnapshot {
                    weapon: WeaponKind::OrbitBlade,
                    position: vec3_from_xz(blade_pos, 0.65),
                    direction: vec3_from_xz(tangent, 0.0),
                    radius: (if evolved { 0.62 } else { 0.46 }) * stats.area_multiplier,
                    color: if evolved {
                        [1.0, 0.42, 0.92]
                    } else {
                        [0.85, 0.92, 1.0]
                    },
                });
            }
        }

        let particles = self
            .particles
            .iter()
            .map(|p| ParticleSnapshot {
                position: p.pos,
                size: p.size,
                life_ratio: (p.life / p.max_life.max(1e-4)).clamp(0.0, 1.0),
                color: p.color,
            })
            .collect();

        for hazard in &self.hazards {
            if hazard.is_player_attack && !hazard.visual_only {
                let progress = (hazard.elapsed / hazard.duration.max(1e-4)).clamp(0.0, 1.0);
                let altitude = (1.0 - progress) * 14.0 + 0.55;
                projectiles.push(ProjectileSnapshot {
                    weapon: WeaponKind::MeteorOrb,
                    position: vec3_from_xz(hazard.center, altitude),
                    direction: Vec3::new(0.0, -1.0, 0.0),
                    radius: (hazard.radius * 0.22).clamp(0.38, 0.85),
                    color: [1.0, 0.54, 0.16],
                });
            }
        }

        let telegraphs = self
            .hazards
            .iter()
            .map(|h| TelegraphRingSnapshot {
                center: vec3_from_xz(h.center, 0.05),
                radius: h.radius,
                progress: (h.elapsed / h.duration.max(1e-4)).clamp(0.0, 1.0),
                color: h.color,
            })
            .collect();

        let effective_shake = if self.phase == GamePhase::Playing {
            self.camera_shake
        } else {
            0.0
        };

        RenderSceneSnapshot {
            phase: self.phase,
            interpolation_alpha: alpha,
            elapsed_secs: self.elapsed_secs,
            arena_half_extent: self.config.arena_half_extent,
            camera_target: CameraTarget {
                focus: vec3_from_xz(interp_player, 0.0),
                offset: CameraTarget::default().offset,
                shake_intensity: effective_shake,
            },
            entities,
            projectiles,
            particles,
            telegraphs,
        }
    }

    fn build_hud_snapshot(&self) -> HudSnapshot {
        let boss_hp_ratio = self
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::Boss && e.hp > 0.0)
            .map(|b| (b.hp / b.max_hp.max(1.0)).clamp(0.0, 1.0));

        HudSnapshot {
            phase: self.phase,
            elapsed_secs: self.elapsed_secs,
            player_hp: self.player.hp,
            player_max_hp: self.player.max_hp,
            level: self.player.level,
            xp_current: self.player.xp_current,
            xp_next: self.player.xp_next,
            kills: self.kills,
            wave: self.director.current_wave(),
            weapons: self.player.weapons.iter().map(|w| w.to_hud()).collect(),
            passives: self.player.passives.iter().map(|p| p.to_hud()).collect(),
            upgrade_cards: if self.phase == GamePhase::LevelUp {
                self.upgrade_cards.clone()
            } else {
                Vec::new()
            },
            boss_hp_ratio,
        }
    }
}

impl GameSimulation for SurvivorSimulation {
    fn apply_action(&mut self, action: UiAction) {
        match action {
            UiAction::StartGame | UiAction::RestartGame => {
                self.audio_bus.push(AudioEvent::UiConfirm);
                self.reset_match(GamePhase::Playing);
            }
            UiAction::PauseGame => {
                if self.phase == GamePhase::Playing {
                    self.audio_bus.push(AudioEvent::UiConfirm);
                    self.set_phase(GamePhase::Paused);
                }
            }
            UiAction::ResumeGame => {
                if self.phase == GamePhase::Paused {
                    self.audio_bus.push(AudioEvent::UiConfirm);
                    self.set_phase(GamePhase::Playing);
                }
            }
            UiAction::SelectUpgrade(index) => {
                self.apply_upgrade_choice(index);
            }
            UiAction::ReturnToTitle => {
                self.audio_bus.push(AudioEvent::UiConfirm);
                self.reset_match(GamePhase::Title);
            }
            UiAction::SetMasterVolume(_) | UiAction::ToggleMute | UiAction::QuitApp => {}
        }
    }

    fn tick(&mut self, delta_seconds: f32, input: &InputState) -> SimulationStepOutput {
        if input.pause_pressed {
            match self.phase {
                GamePhase::Playing => self.apply_action(UiAction::PauseGame),
                GamePhase::Paused => self.apply_action(UiAction::ResumeGame),
                _ => {}
            }
        }

        if input.confirm_pressed {
            match self.phase {
                GamePhase::Title => self.apply_action(UiAction::StartGame),
                GamePhase::Victory | GamePhase::Defeat => {
                    self.apply_action(UiAction::RestartGame);
                }
                GamePhase::Playing => {
                    let _ = self.trigger_dash(input.move_axis);
                }
                GamePhase::LevelUp | GamePhase::Paused => {}
            }
        }

        let mut steps_executed = 0;
        if self.phase == GamePhase::Playing {
            let scheduled = self.clock.advance(delta_seconds);
            let dt = self.clock.fixed_dt();
            for _ in 0..scheduled {
                if self.phase != GamePhase::Playing {
                    break;
                }
                self.step_fixed(dt, input);
                steps_executed += 1;
            }
        }

        let alpha = self.clock.alpha();
        SimulationStepOutput {
            steps_executed,
            scene: self.build_scene_snapshot(alpha),
            hud: self.build_hud_snapshot(),
            audio_events: self.audio_bus.drain_all(),
        }
    }

    fn phase(&self) -> GamePhase {
        self.phase
    }
}

fn build_arena_props(world: &mut World, arena_half_extent: f32) -> Vec<ArenaProp> {
    let ring = (arena_half_extent * 0.72).max(10.0);
    let mut props = Vec::with_capacity(8);
    for i in 0..8 {
        let angle = (i as f32) * (TAU / 8.0);
        props.push(ArenaProp {
            entity: world.spawn(()),
            pos: Vec2::from_angle(angle) * ring,
            radius: 1.1,
        });
    }
    props
}

fn build_arena_flow_field(arena_half_extent: f32, props: &[ArenaProp]) -> FlowFieldGrid {
    let world_half = (arena_half_extent + 4.0).max(16.0);
    let cell_size = (world_half * 2.0) / (FLOW_GRID_WIDTH as f32);
    let origin = Vec2::new(-world_half, -world_half);
    let mut grid = FlowFieldGrid::new(FLOW_GRID_WIDTH, FLOW_GRID_HEIGHT, origin, cell_size)
        .expect("valid 128x128 arena flow field grid");

    for prop in props {
        let r_pad = prop.radius + 0.4;
        let r2 = r_pad * r_pad;
        for gy in 0..FLOW_GRID_HEIGHT {
            for gx in 0..FLOW_GRID_WIDTH {
                let wx = origin.x + (gx as f32 + 0.5) * cell_size;
                let wy = origin.y + (gy as f32 + 0.5) * cell_size;
                let dx = wx - prop.pos.x;
                let dy = wy - prop.pos.y;
                if dx * dx + dy * dy <= r2 {
                    grid.set_cost(GridCoord::new(gx, gy), IMPASSABLE_CELL);
                }
            }
        }
    }

    grid.set_goals(&[GridCoord::new(FLOW_GRID_WIDTH / 2, FLOW_GRID_HEIGHT / 2)]);
    grid.rebuild();
    grid
}

fn clamp_and_resolve_arena_props_with(
    mut pos: Vec2,
    radius: f32,
    half_extent: f32,
    props: &[ArenaProp],
) -> Vec2 {
    let limit = (half_extent - radius).max(1.0);
    pos.x = pos.x.clamp(-limit, limit);
    pos.y = pos.y.clamp(-limit, limit);

    for prop in props {
        let diff = pos - prop.pos;
        let min_dist = prop.radius + radius;
        let d2 = diff.length_squared();
        if d2 < min_dist * min_dist {
            let dir = if d2 > 1e-6 { diff / d2.sqrt() } else { Vec2::X };
            pos = prop.pos + dir * min_dist;
        }
    }

    pos.x = pos.x.clamp(-limit, limit);
    pos.y = pos.y.clamp(-limit, limit);
    pos
}

trait ScalarLerp {
    fn lerp_f32(self, target: Self, t: Self) -> Self;
}

impl ScalarLerp for f32 {
    fn lerp_f32(self, target: Self, t: Self) -> Self {
        self + (target - self) * t
    }
}

#[cfg(test)]
mod tests;

fn find_nearest_enemy_in(enemies: &[EnemyEntity], origin: Vec2, max_radius: f32) -> Option<Vec2> {
    let mut best_dist_sq = max_radius * max_radius;
    let mut best_pos = None;
    for enemy in enemies {
        if enemy.hp <= 0.0 {
            continue;
        }
        let d_sq = origin.distance_squared(enemy.pos);
        if d_sq < best_dist_sq {
            best_dist_sq = d_sq;
            best_pos = Some(enemy.pos);
        }
    }
    best_pos
}

#[inline]
const fn vec3_from_xz(xz: Vec2, y: f32) -> Vec3 {
    Vec3::new(xz.x, y, xz.y)
}

#[inline]
fn vec2_angle_rad(v: Vec2) -> f32 {
    v.y.atan2(v.x)
}
