use unbound_3d_core::{AlphaMode, EnvironmentSource, LightingConfig, PbrMaterial};

pub const HIT_FLASH_MATERIAL_THRESHOLD: f32 = 0.15;

#[repr(usize)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaterialSlot {
    ArenaFloor = 0,
    ArenaAccent = 1,
    OpaqueUnit = 2,
    ArmoredUnit = 3,
    HitFlash = 4,
    AllyEnergyFx = 5,
    AllyImpactFx = 6,
    EnemyDangerFx = 7,
    PickupGlow = 8,
    TelegraphRing = 9,
    DeathDebris = 10,
}

impl MaterialSlot {
    pub const COUNT: usize = 11;

    pub const ALL: [Self; Self::COUNT] = [
        Self::ArenaFloor,
        Self::ArenaAccent,
        Self::OpaqueUnit,
        Self::ArmoredUnit,
        Self::HitFlash,
        Self::AllyEnergyFx,
        Self::AllyImpactFx,
        Self::EnemyDangerFx,
        Self::PickupGlow,
        Self::TelegraphRing,
        Self::DeathDebris,
    ];

    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MaterialPalette;

impl MaterialPalette {
    #[must_use]
    pub fn build_materials() -> Vec<PbrMaterial> {
        vec![
            PbrMaterial::default()
                .with_base_color([0.19, 0.22, 0.27, 1.0])
                .with_roughness(0.90)
                .with_metallic(0.04),
            PbrMaterial::default()
                .with_base_color([0.46, 0.66, 0.80, 1.0])
                .with_roughness(0.36)
                .with_metallic(0.62)
                .with_emissive([0.14, 0.56, 0.82], 0.65),
            PbrMaterial::default()
                .with_base_color([1.0, 1.0, 1.0, 1.0])
                .with_roughness(0.48)
                .with_metallic(0.12),
            PbrMaterial::default()
                .with_base_color([1.0, 1.0, 1.0, 1.0])
                .with_roughness(0.30)
                .with_metallic(0.78),
            PbrMaterial::default()
                .with_base_color([1.0, 1.0, 1.0, 1.0])
                .with_roughness(0.20)
                .with_metallic(0.0)
                .with_emissive([1.0, 0.96, 0.92], 2.8),
            PbrMaterial::default()
                .with_base_color([0.92, 0.98, 1.0, 1.0])
                .with_roughness(0.22)
                .with_metallic(0.05)
                .with_emissive([0.24, 0.86, 1.0], 2.1),
            PbrMaterial::default()
                .with_base_color([1.0, 0.96, 0.86, 1.0])
                .with_roughness(0.24)
                .with_metallic(0.18)
                .with_emissive([1.0, 0.72, 0.24], 2.2),
            PbrMaterial::default()
                .with_base_color([1.0, 0.82, 0.84, 1.0])
                .with_roughness(0.20)
                .with_metallic(0.05)
                .with_emissive([1.0, 0.14, 0.18], 2.6),
            PbrMaterial::default()
                .with_base_color([0.95, 1.0, 0.96, 1.0])
                .with_roughness(0.18)
                .with_metallic(0.35)
                .with_emissive([0.26, 0.92, 0.62], 1.45),
            PbrMaterial::default()
                .with_base_color([1.0, 0.34, 0.28, 0.46])
                .with_roughness(0.32)
                .with_metallic(0.0)
                .with_alpha_mode(AlphaMode::Blend)
                .with_double_sided(true)
                .with_emissive([1.0, 0.18, 0.14], 1.75),
            PbrMaterial::default()
                .with_base_color([1.0, 1.0, 1.0, 1.0])
                .with_roughness(0.42)
                .with_metallic(0.22)
                .with_emissive([0.55, 0.40, 0.30], 0.55),
        ]
    }
}

#[must_use]
pub fn survivor_lighting_config() -> LightingConfig {
    LightingConfig {
        key_light_direction: [0.58, 0.76, 0.36],
        key_light_color: [1.0, 0.94, 0.86],
        key_light_intensity: 2.8,
        environment: EnvironmentSource::ProceduralStudio {
            intensity: 0.85,
            rotation_rad: 0.4,
        },
        exposure: 1.05,
    }
}

#[must_use]
pub fn linear_channel_to_srgb(channel: f32) -> f32 {
    if !channel.is_finite() {
        return 0.0;
    }
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[must_use]
pub fn linear_to_srgb(linear: [f32; 3]) -> [f32; 3] {
    [
        linear_channel_to_srgb(linear[0]),
        linear_channel_to_srgb(linear[1]),
        linear_channel_to_srgb(linear[2]),
    ]
}

#[must_use]
pub fn sanitize_linear_color(color: [f32; 3]) -> [f32; 3] {
    [
        if color[0].is_finite() {
            color[0].clamp(0.0, 1.0)
        } else {
            0.0
        },
        if color[1].is_finite() {
            color[1].clamp(0.0, 1.0)
        } else {
            0.0
        },
        if color[2].is_finite() {
            color[2].clamp(0.0, 1.0)
        } else {
            0.0
        },
    ]
}

#[must_use]
pub fn apply_hit_flash_tint(base_linear: [f32; 3], hit_flash: f32) -> [f32; 3] {
    let base = sanitize_linear_color(base_linear);
    let flash = if hit_flash.is_finite() {
        hit_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    [
        base[0] + (1.0 - base[0]) * flash,
        base[1] + (1.0 - base[1]) * flash,
        base[2] + (1.0 - base[2]) * flash,
    ]
}

#[must_use]
pub fn is_enemy_projectile(color: [f32; 3]) -> bool {
    let [r, g, b] = sanitize_linear_color(color);
    r >= 0.72 && g <= 0.45 && b <= 0.45 && r > g * 1.8 && r > b * 1.8
}
