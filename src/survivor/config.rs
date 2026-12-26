use crate::contracts::{EnemyKind, PassiveKind, WeaponKind};

pub const MAX_BASE_WEAPON_LEVEL: u8 = 5;
pub const EVOLVED_WEAPON_LEVEL: u8 = 6;
pub const MAX_PASSIVE_LEVEL: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponEvolutionKind {
    StormTempest,
    PhantomSawstorm,
    CataclysmBarrage,
}

impl WeaponEvolutionKind {
    #[must_use]
    pub const fn base_weapon(self) -> WeaponKind {
        match self {
            Self::StormTempest => WeaponKind::ArcBolt,
            Self::PhantomSawstorm => WeaponKind::OrbitBlade,
            Self::CataclysmBarrage => WeaponKind::MeteorOrb,
        }
    }

    #[must_use]
    pub const fn required_passive(self) -> PassiveKind {
        match self {
            Self::StormTempest => PassiveKind::Haste,
            Self::PhantomSawstorm => PassiveKind::Swiftness,
            Self::CataclysmBarrage => PassiveKind::Might,
        }
    }
}

#[must_use]
pub const fn evolution_for_weapon(weapon: WeaponKind) -> Option<WeaponEvolutionKind> {
    match weapon {
        WeaponKind::ArcBolt => Some(WeaponEvolutionKind::StormTempest),
        WeaponKind::OrbitBlade => Some(WeaponEvolutionKind::PhantomSawstorm),
        WeaponKind::MeteorOrb => Some(WeaponEvolutionKind::CataclysmBarrage),
        WeaponKind::PiercingLance | WeaponKind::PulseNova => None,
    }
}

pub const ALL_WEAPONS: [WeaponKind; 5] = [
    WeaponKind::ArcBolt,
    WeaponKind::OrbitBlade,
    WeaponKind::MeteorOrb,
    WeaponKind::PiercingLance,
    WeaponKind::PulseNova,
];

pub const ALL_PASSIVES: [PassiveKind; 6] = [
    PassiveKind::Haste,
    PassiveKind::Might,
    PassiveKind::Magnet,
    PassiveKind::Swiftness,
    PassiveKind::Vitality,
    PassiveKind::Armor,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyArchetype {
    pub kind: EnemyKind,
    pub max_hp: f32,
    pub move_speed: f32,
    pub radius: f32,
    pub contact_damage: f32,
    pub xp_value: u32,
    pub knockback_resist: f32,
    pub tint: [f32; 3],
}

#[must_use]
pub const fn enemy_archetype(kind: EnemyKind) -> EnemyArchetype {
    match kind {
        EnemyKind::Swarmer => EnemyArchetype {
            kind,
            max_hp: 22.0,
            move_speed: 3.1,
            radius: 0.55,
            contact_damage: 9.0,
            xp_value: 3,
            knockback_resist: 0.05,
            tint: [0.35, 0.85, 0.45],
        },
        EnemyKind::Sprinter => EnemyArchetype {
            kind,
            max_hp: 18.0,
            move_speed: 5.4,
            radius: 0.45,
            contact_damage: 11.0,
            xp_value: 4,
            knockback_resist: 0.0,
            tint: [0.95, 0.72, 0.22],
        },
        EnemyKind::Brute => EnemyArchetype {
            kind,
            max_hp: 110.0,
            move_speed: 2.0,
            radius: 0.92,
            contact_damage: 18.0,
            xp_value: 10,
            knockback_resist: 0.65,
            tint: [0.68, 0.32, 0.78],
        },
        EnemyKind::Spitter => EnemyArchetype {
            kind,
            max_hp: 42.0,
            move_speed: 2.6,
            radius: 0.58,
            contact_damage: 10.0,
            xp_value: 6,
            knockback_resist: 0.15,
            tint: [0.92, 0.30, 0.42],
        },
        EnemyKind::Boss => EnemyArchetype {
            kind,
            max_hp: 1650.0,
            move_speed: 2.55,
            radius: 1.75,
            contact_damage: 26.0,
            xp_value: 80,
            knockback_resist: 0.88,
            tint: [0.98, 0.18, 0.28],
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurvivorConfig {
    pub seed: u64,
    pub fixed_dt: f32,
    pub max_frame_dt: f32,
    pub arena_half_extent: f32,
    pub match_duration_secs: f32,
    pub boss_spawn_time_secs: f32,
    pub player_base_hp: f32,
    pub player_base_speed: f32,
    pub player_radius: f32,
    pub dash_duration_secs: f32,
    pub dash_cooldown_secs: f32,
    pub dash_speed_multiplier: f32,
    pub dash_invuln_secs: f32,
    pub hurt_invuln_secs: f32,
    pub base_pickup_radius: f32,
    pub level_up_shockwave_radius: f32,
    pub level_up_shockwave_impulse: f32,
    pub max_enemies: usize,
}

impl Default for SurvivorConfig {
    fn default() -> Self {
        Self {
            seed: 0x5EED_2026_0003,
            fixed_dt: 1.0 / 60.0,
            max_frame_dt: 0.1,
            arena_half_extent: 42.0,
            match_duration_secs: 300.0,
            boss_spawn_time_secs: 240.0,
            player_base_hp: 120.0,
            player_base_speed: 6.8,
            player_radius: 0.6,
            dash_duration_secs: 0.18,
            dash_cooldown_secs: 2.2,
            dash_speed_multiplier: 2.75,
            dash_invuln_secs: 0.28,
            hurt_invuln_secs: 0.45,
            base_pickup_radius: 4.5,
            level_up_shockwave_radius: 14.0,
            level_up_shockwave_impulse: 18.0,
            max_enemies: 260,
        }
    }
}
