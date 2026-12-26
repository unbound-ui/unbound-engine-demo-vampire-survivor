use crate::contracts::{
    PassiveKind, PassiveSlotHud, UpgradeCard, UpgradeChoice, WeaponKind, WeaponSlotHud,
};
use crate::survivor::config::{
    ALL_PASSIVES, ALL_WEAPONS, EVOLVED_WEAPON_LEVEL, MAX_BASE_WEAPON_LEVEL, MAX_PASSIVE_LEVEL,
    SurvivorConfig, WeaponEvolutionKind, evolution_for_weapon,
};
use unbound_engine::core::rng::DeterministicRng;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponState {
    pub kind: WeaponKind,
    pub level: u8,
    pub cooldown_remaining: f32,
    pub cooldown_duration: f32,
}

impl WeaponState {
    #[must_use]
    pub fn new(kind: WeaponKind) -> Self {
        let base_cd = base_weapon_cooldown(kind, 1);
        Self {
            kind,
            level: 1,
            cooldown_remaining: base_cd * 0.25,
            cooldown_duration: base_cd,
        }
    }

    #[must_use]
    pub const fn is_evolved(self) -> bool {
        self.level >= EVOLVED_WEAPON_LEVEL
    }

    #[must_use]
    pub const fn evolution_kind(self) -> Option<WeaponEvolutionKind> {
        if self.is_evolved() {
            evolution_for_weapon(self.kind)
        } else {
            None
        }
    }

    #[must_use]
    pub fn to_hud(self) -> WeaponSlotHud {
        let ratio = if self.cooldown_duration > 1e-4 {
            (1.0 - self.cooldown_remaining / self.cooldown_duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        WeaponSlotHud {
            kind: self.kind,
            level: self.level,
            cooldown_ratio: ratio,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassiveState {
    pub kind: PassiveKind,
    pub level: u8,
}

impl PassiveState {
    #[must_use]
    pub const fn to_hud(self) -> PassiveSlotHud {
        PassiveSlotHud {
            kind: self.kind,
            level: self.level,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputedPlayerStats {
    pub max_hp: f32,
    pub move_speed: f32,
    pub dash_cooldown: f32,
    pub damage_multiplier: f32,
    pub crit_chance: f32,
    pub cooldown_multiplier: f32,
    pub area_multiplier: f32,
    pub pickup_radius: f32,
    pub armor_flat: f32,
    pub armor_percent: f32,
}

#[must_use]
pub fn compute_player_stats(
    config: &SurvivorConfig,
    passives: &[PassiveState],
) -> ComputedPlayerStats {
    let level_of = |kind: PassiveKind| -> f32 {
        passives
            .iter()
            .find(|p| p.kind == kind)
            .map_or(0.0, |p| f32::from(p.level))
    };

    let vitality = level_of(PassiveKind::Vitality);
    let swiftness = level_of(PassiveKind::Swiftness);
    let might = level_of(PassiveKind::Might);
    let haste = level_of(PassiveKind::Haste);
    let magnet = level_of(PassiveKind::Magnet);
    let armor = level_of(PassiveKind::Armor);

    ComputedPlayerStats {
        max_hp: config.player_base_hp + vitality * 28.0,
        move_speed: config.player_base_speed * (1.0 + swiftness * 0.09),
        dash_cooldown: (config.dash_cooldown_secs * (1.0 - swiftness * 0.06)).max(0.9),
        damage_multiplier: 1.0 + might * 0.18,
        crit_chance: (0.08 + might * 0.04).min(0.45),
        cooldown_multiplier: (1.0 - haste * 0.10).max(0.42),
        area_multiplier: 1.0 + magnet * 0.11,
        pickup_radius: config.base_pickup_radius * (1.0 + magnet * 0.28),
        armor_flat: armor * 2.5,
        armor_percent: (armor * 0.08).min(0.55),
    }
}

#[must_use]
pub fn base_weapon_cooldown(kind: WeaponKind, level: u8) -> f32 {
    let lv = f32::from(level.clamp(1, EVOLVED_WEAPON_LEVEL));
    match kind {
        WeaponKind::ArcBolt => {
            if level >= EVOLVED_WEAPON_LEVEL {
                0.34
            } else {
                (0.95 - (lv - 1.0) * 0.09).max(0.48)
            }
        }
        WeaponKind::OrbitBlade => {
            if level >= EVOLVED_WEAPON_LEVEL {
                0.65
            } else {
                1.2
            }
        }
        WeaponKind::MeteorOrb => {
            if level >= EVOLVED_WEAPON_LEVEL {
                1.45
            } else {
                (2.85 - (lv - 1.0) * 0.24).max(1.75)
            }
        }
        WeaponKind::PiercingLance => (1.55 - (lv - 1.0) * 0.13).max(0.88),
        WeaponKind::PulseNova => (2.15 - (lv - 1.0) * 0.18).max(1.25),
    }
}

#[must_use]
pub fn can_evolve_weapon(
    weapon: WeaponKind,
    weapons: &[WeaponState],
    passives: &[PassiveState],
) -> Option<WeaponEvolutionKind> {
    let evo = evolution_for_weapon(weapon)?;
    let slot = weapons.iter().find(|w| w.kind == weapon)?;
    if slot.level != MAX_BASE_WEAPON_LEVEL {
        return None;
    }
    let has_passive = passives
        .iter()
        .any(|p| p.kind == evo.required_passive() && p.level >= 1);
    if has_passive { Some(evo) } else { None }
}

#[must_use]
pub fn generate_upgrade_cards(
    weapons: &[WeaponState],
    passives: &[PassiveState],
    rng: &mut DeterministicRng,
) -> Vec<UpgradeCard> {
    let mut evolutions = Vec::new();
    let mut regular_pool = Vec::new();

    for &weapon in &ALL_WEAPONS {
        if can_evolve_weapon(weapon, weapons, passives).is_some() {
            evolutions.push(UpgradeCard {
                choice: UpgradeChoice::Weapon(weapon),
                next_level: EVOLVED_WEAPON_LEVEL,
                is_evolution: true,
            });
            continue;
        }
        let current_level = weapons
            .iter()
            .find(|w| w.kind == weapon)
            .map_or(0, |w| w.level);
        if current_level < MAX_BASE_WEAPON_LEVEL {
            regular_pool.push(UpgradeCard {
                choice: UpgradeChoice::Weapon(weapon),
                next_level: current_level + 1,
                is_evolution: false,
            });
        }
    }

    for &passive in &ALL_PASSIVES {
        let current_level = passives
            .iter()
            .find(|p| p.kind == passive)
            .map_or(0, |p| p.level);
        if current_level < MAX_PASSIVE_LEVEL {
            regular_pool.push(UpgradeCard {
                choice: UpgradeChoice::Passive(passive),
                next_level: current_level + 1,
                is_evolution: false,
            });
        }
    }

    rng.shuffle(&mut evolutions);
    rng.shuffle(&mut regular_pool);

    let mut cards = Vec::with_capacity(3);
    for card in evolutions {
        if cards.len() < 3 {
            cards.push(card);
        }
    }
    for card in regular_pool {
        if cards.len() < 3 {
            cards.push(card);
        }
    }
    while cards.len() < 3 {
        cards.push(UpgradeCard {
            choice: UpgradeChoice::Heal,
            next_level: 0,
            is_evolution: false,
        });
    }

    cards
}

#[must_use]
pub const fn xp_required_for_level(level: u32) -> u32 {
    let lv = if level == 0 { 1 } else { level };
    10 + (lv - 1) * 8 + ((lv - 1) * (lv - 1)) / 2
}
