pub mod batcher;
pub mod materials;
pub mod models;

pub use batcher::{BatchScratchBuffers, BatchStats, ProceduralSceneBatcher};
pub use materials::{
    HIT_FLASH_MATERIAL_THRESHOLD, MaterialPalette, MaterialSlot, apply_hit_flash_tint,
    is_enemy_projectile, survivor_lighting_config,
};
pub use unbound_engine::render::{
    FollowCameraConfig, FollowCameraRig, SceneRenderer, ShakePreset, ViewportBridge,
    ViewportBridgeConfig,
};
