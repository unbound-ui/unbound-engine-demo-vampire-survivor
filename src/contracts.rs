pub use unbound_engine::core::{CameraTarget, InputState, Vec2, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GamePhase {
    #[default]
    Title,
    Playing,
    LevelUp,
    Paused,
    Victory,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponKind {
    ArcBolt,
    OrbitBlade,
    PulseNova,
    PiercingLance,
    MeteorOrb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PassiveKind {
    Vitality,
    Swiftness,
    Might,
    Haste,
    Magnet,
    Armor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyKind {
    Swarmer,
    Sprinter,
    Brute,
    Spitter,
    Boss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpgradeChoice {
    Weapon(WeaponKind),
    Passive(PassiveKind),
    Heal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UpgradeCard {
    pub choice: UpgradeChoice,
    pub next_level: u8,
    pub is_evolution: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UiAction {
    StartGame,
    RestartGame,
    PauseGame,
    ResumeGame,
    SelectUpgrade(usize),
    SetMasterVolume(f32),
    ToggleMute,
    ReturnToTitle,
    QuitApp,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AudioEvent {
    WeaponFired { weapon: WeaponKind },
    EnemyHit { critical: bool },
    EnemyDefeated { kind: EnemyKind },
    PlayerDamaged { amount: f32 },
    XpCollected,
    LevelUp,
    UiConfirm,
    PhaseChanged { phase: GamePhase },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenderEntityKind {
    Player,
    Enemy(EnemyKind),
    XpGem,
    PickupHeal,
    Prop,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderEntitySnapshot {
    pub id: u64,
    pub kind: RenderEntityKind,
    pub position: Vec3,
    pub yaw_rad: f32,
    pub radius: f32,
    pub hit_flash: f32,
    pub tint: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectileSnapshot {
    pub weapon: WeaponKind,
    pub position: Vec3,
    pub direction: Vec3,
    pub radius: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleSnapshot {
    pub position: Vec3,
    pub size: f32,
    pub life_ratio: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TelegraphRingSnapshot {
    pub center: Vec3,
    pub radius: f32,
    pub progress: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderSceneSnapshot {
    pub phase: GamePhase,
    pub interpolation_alpha: f32,
    pub elapsed_secs: f32,
    pub arena_half_extent: f32,
    pub camera_target: CameraTarget,
    pub entities: Vec<RenderEntitySnapshot>,
    pub projectiles: Vec<ProjectileSnapshot>,
    pub particles: Vec<ParticleSnapshot>,
    pub telegraphs: Vec<TelegraphRingSnapshot>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponSlotHud {
    pub kind: WeaponKind,
    pub level: u8,
    pub cooldown_ratio: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassiveSlotHud {
    pub kind: PassiveKind,
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HudSnapshot {
    pub phase: GamePhase,
    pub elapsed_secs: f32,
    pub player_hp: f32,
    pub player_max_hp: f32,
    pub level: u32,
    pub xp_current: u32,
    pub xp_next: u32,
    pub kills: u32,
    pub wave: u32,
    pub weapons: Vec<WeaponSlotHud>,
    pub passives: Vec<PassiveSlotHud>,
    pub upgrade_cards: Vec<UpgradeCard>,
    pub boss_hp_ratio: Option<f32>,
}

impl Default for HudSnapshot {
    fn default() -> Self {
        Self {
            phase: GamePhase::Title,
            elapsed_secs: 0.0,
            player_hp: 100.0,
            player_max_hp: 100.0,
            level: 1,
            xp_current: 0,
            xp_next: 10,
            kills: 0,
            wave: 1,
            weapons: Vec::new(),
            passives: Vec::new(),
            upgrade_cards: Vec::new(),
            boss_hp_ratio: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SimulationStepOutput {
    pub steps_executed: u32,
    pub scene: RenderSceneSnapshot,
    pub hud: HudSnapshot,
    pub audio_events: Vec<AudioEvent>,
}

pub trait GameSimulation {
    fn apply_action(&mut self, action: UiAction);

    fn tick(&mut self, delta_seconds: f32, input: &InputState) -> SimulationStepOutput;

    fn phase(&self) -> GamePhase;
}

#[cfg(test)]
mod tests {
    use super::{CameraTarget, GamePhase, HudSnapshot, RenderSceneSnapshot};

    #[test]
    fn contracts_have_consistent_defaults() {
        let hud = HudSnapshot::default();
        assert_eq!(hud.phase, GamePhase::Title);
        assert!(hud.player_max_hp > 0.0);
        assert_eq!(hud.level, 1);

        let scene = RenderSceneSnapshot::default();
        assert_eq!(scene.phase, GamePhase::Title);
        assert_eq!(scene.camera_target, CameraTarget::default());
        assert!(scene.entities.is_empty());
    }
}
