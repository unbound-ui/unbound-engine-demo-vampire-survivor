//! `survivor-demo`：3D 第三人称吸血鬼幸存者整机集成应用库。

pub mod app;
pub mod audio;
pub mod contracts;
pub mod render;
pub mod survivor;
pub mod ui;

pub use app::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, NODE_OVERLAY_ROOT, NODE_ROOT, NODE_VIEWPORT,
    SurvivorApp, SurvivorAppState,
};
pub use contracts::{
    AudioEvent, CameraTarget, EnemyKind, GamePhase, GameSimulation, HudSnapshot, InputState,
    ParticleSnapshot, PassiveKind, PassiveSlotHud, ProjectileSnapshot, RenderEntityKind,
    RenderEntitySnapshot, RenderSceneSnapshot, SimulationStepOutput, TelegraphRingSnapshot,
    UiAction, UpgradeCard, UpgradeChoice, WeaponKind, WeaponSlotHud,
};
pub use survivor::{SurvivorConfig, SurvivorSimulation};
