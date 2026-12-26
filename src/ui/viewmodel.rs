use crate::contracts::{
    GamePhase, HudSnapshot, PassiveKind, PassiveSlotHud, UpgradeCard, UpgradeChoice, WeaponKind,
    WeaponSlotHud,
};
use unbound_i18n::{Locale, global_locale};

use crate::ui::dash::DashCooldownHud;
use crate::ui::i18n::{LocalePreference, SurvivorStrings};

pub const SURVIVAL_TARGET_SECS: f32 = 300.0;

pub const EVOLUTION_LEVEL_THRESHOLD: u8 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlHintItem {
    pub keys: &'static str,
    pub action: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleMenuViewModel {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub controls_heading: &'static str,
    pub controls: Vec<ControlHintItem>,
    pub mechanics_heading: &'static str,
    pub mechanics: Vec<&'static str>,
    pub start_button_text: &'static str,
    pub language_button_text: String,
}

impl TitleMenuViewModel {
    #[must_use]
    pub fn for_locale(locale: Locale, preference: LocalePreference) -> Self {
        let s = SurvivorStrings::for_locale(locale);
        let current_lang = crate::ui::i18n::locale_preference_display_label(preference, locale);
        let language_button_text = s.fmt_btn_cycle_language(&current_lang, s.language_label);
        Self {
            title: s.title_heading,
            subtitle: s.title_subtitle,
            controls_heading: s.section_controls,
            controls: vec![
                ControlHintItem {
                    keys: s.ctrl_move_keys,
                    action: s.ctrl_move_action,
                },
                ControlHintItem {
                    keys: s.ctrl_dash_keys,
                    action: s.ctrl_dash_action,
                },
                ControlHintItem {
                    keys: s.ctrl_pause_keys,
                    action: s.ctrl_pause_action,
                },
                ControlHintItem {
                    keys: s.ctrl_card_keys,
                    action: s.ctrl_card_action,
                },
            ],
            mechanics_heading: s.section_core_loop,
            mechanics: vec![s.mechanic_1, s.mechanic_2, s.mechanic_3, s.mechanic_4],
            start_button_text: s.btn_start_run,
            language_button_text,
        }
    }
}

impl Default for TitleMenuViewModel {
    fn default() -> Self {
        Self::for_locale(global_locale(), LocalePreference::Auto)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeaponSlotView {
    pub kind: WeaponKind,
    pub icon_code: &'static str,
    pub name: &'static str,
    pub level: u8,
    pub evolved: bool,
    pub cooldown_ratio: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassiveSlotView {
    pub kind: PassiveKind,
    pub icon_code: &'static str,
    pub name: &'static str,
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BossBarView {
    pub title: &'static str,
    pub hp_ratio: f32,
    pub hp_percent_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HudViewModel {
    pub hp_ratio: f32,
    pub hp_text: String,
    pub xp_ratio: f32,
    pub xp_text: String,
    pub level: u32,
    pub wave: u32,
    pub countdown_text: String,
    pub kills: u32,
    pub dash: DashCooldownHud,
    pub dash_text: String,
    pub weapons: Vec<WeaponSlotView>,
    pub passives: Vec<PassiveSlotView>,
    pub boss_bar: Option<BossBarView>,
    pub locale: Locale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpgradeCardCategory {
    Weapon,
    Passive,
    Evolution,
    Heal,
}

impl UpgradeCardCategory {
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        self.badge_label_for_locale(Locale::EnUs)
    }

    #[must_use]
    pub const fn badge_label_for_locale(self, locale: Locale) -> &'static str {
        let s = SurvivorStrings::for_locale(locale);
        match self {
            Self::Weapon => s.cat_weapon,
            Self::Passive => s.cat_passive,
            Self::Evolution => s.cat_evolution,
            Self::Heal => s.cat_heal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeCardView {
    pub index: usize,
    pub hotkey_label: &'static str,
    pub category: UpgradeCardCategory,
    pub icon_code: &'static str,
    pub title: String,
    pub description: String,
    pub level_badge: String,
    pub is_evolution: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelUpViewModel {
    pub header: &'static str,
    pub level: u32,
    pub cards: Vec<UpgradeCardView>,
    pub locale: Locale,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PauseMenuViewModel {
    pub title: &'static str,
    pub audio_status_text: String,
    pub mute_button_text: &'static str,
    pub language_button_text: String,
    pub elapsed_text: String,
    pub stats_summary: String,
    pub locale: Locale,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryViewModel {
    pub victory: bool,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub survival_time_text: String,
    pub kills: u32,
    pub level: u32,
    pub wave: u32,
    pub final_weapons: Vec<String>,
    pub final_passives: Vec<String>,
    pub locale: Locale,
}

#[must_use]
pub const fn weapon_display_name_for_locale(kind: WeaponKind, locale: Locale) -> &'static str {
    let s = SurvivorStrings::for_locale(locale);
    match kind {
        WeaponKind::ArcBolt => s.weapon_arc_bolt,
        WeaponKind::OrbitBlade => s.weapon_orbit_blade,
        WeaponKind::PulseNova => s.weapon_pulse_nova,
        WeaponKind::PiercingLance => s.weapon_piercing_lance,
        WeaponKind::MeteorOrb => s.weapon_meteor_orb,
    }
}

#[must_use]
pub const fn weapon_display_name(kind: WeaponKind) -> &'static str {
    weapon_display_name_for_locale(kind, Locale::EnUs)
}

#[must_use]
pub const fn weapon_icon_code(kind: WeaponKind) -> &'static str {
    match kind {
        WeaponKind::ArcBolt => "ARC",
        WeaponKind::OrbitBlade => "ORB",
        WeaponKind::PulseNova => "PLS",
        WeaponKind::PiercingLance => "LNC",
        WeaponKind::MeteorOrb => "MTR",
    }
}

#[must_use]
pub const fn passive_display_name_for_locale(kind: PassiveKind, locale: Locale) -> &'static str {
    let s = SurvivorStrings::for_locale(locale);
    match kind {
        PassiveKind::Vitality => s.passive_vitality,
        PassiveKind::Swiftness => s.passive_swiftness,
        PassiveKind::Might => s.passive_might,
        PassiveKind::Haste => s.passive_haste,
        PassiveKind::Magnet => s.passive_magnet,
        PassiveKind::Armor => s.passive_armor,
    }
}

#[must_use]
pub const fn passive_display_name(kind: PassiveKind) -> &'static str {
    passive_display_name_for_locale(kind, Locale::EnUs)
}

#[must_use]
pub const fn passive_icon_code(kind: PassiveKind) -> &'static str {
    match kind {
        PassiveKind::Vitality => "VIT",
        PassiveKind::Swiftness => "SWF",
        PassiveKind::Might => "MGT",
        PassiveKind::Haste => "HST",
        PassiveKind::Magnet => "MAG",
        PassiveKind::Armor => "ARM",
    }
}

#[must_use]
fn upgrade_card_copy(
    card: &UpgradeCard,
    evolution: bool,
    locale: Locale,
) -> (&'static str, &'static str) {
    let s = SurvivorStrings::for_locale(locale);
    match card.choice {
        UpgradeChoice::Weapon(kind) => {
            if evolution {
                match kind {
                    WeaponKind::ArcBolt => (s.evo_storm_tempest, s.evo_storm_tempest_desc),
                    WeaponKind::OrbitBlade => (s.evo_phantom_sawstorm, s.evo_phantom_sawstorm_desc),
                    WeaponKind::MeteorOrb => {
                        (s.evo_cataclysm_barrage, s.evo_cataclysm_barrage_desc)
                    }
                    WeaponKind::PulseNova => (s.weapon_pulse_nova, s.weapon_pulse_nova_desc),
                    WeaponKind::PiercingLance => {
                        (s.weapon_piercing_lance, s.weapon_piercing_lance_desc)
                    }
                }
            } else {
                match kind {
                    WeaponKind::ArcBolt => (s.weapon_arc_bolt, s.weapon_arc_bolt_desc),
                    WeaponKind::OrbitBlade => (s.weapon_orbit_blade, s.weapon_orbit_blade_desc),
                    WeaponKind::PulseNova => (s.weapon_pulse_nova, s.weapon_pulse_nova_desc),
                    WeaponKind::PiercingLance => {
                        (s.weapon_piercing_lance, s.weapon_piercing_lance_desc)
                    }
                    WeaponKind::MeteorOrb => (s.weapon_meteor_orb, s.weapon_meteor_orb_desc),
                }
            }
        }
        UpgradeChoice::Passive(kind) => match kind {
            PassiveKind::Vitality => (s.passive_vitality_card, s.passive_vitality_desc),
            PassiveKind::Swiftness => (s.passive_swiftness_card, s.passive_swiftness_desc),
            PassiveKind::Might => (s.passive_might_card, s.passive_might_desc),
            PassiveKind::Haste => (s.passive_haste_card, s.passive_haste_desc),
            PassiveKind::Magnet => (s.passive_magnet_card, s.passive_magnet_desc),
            PassiveKind::Armor => (s.passive_armor_card, s.passive_armor_desc),
        },
        UpgradeChoice::Heal => (s.heal_title, s.heal_desc),
    }
}

#[must_use]
pub fn format_mm_ss(seconds: f32) -> String {
    let clamped = if seconds.is_finite() && seconds > 0.0 {
        seconds.floor() as u32
    } else {
        0
    };
    let mins = clamped / 60;
    let secs = clamped % 60;
    format!("{mins:02}:{secs:02}")
}

#[must_use]
pub fn format_countdown(elapsed_secs: f32, target_secs: f32) -> String {
    let safe_target = if target_secs.is_finite() && target_secs > 0.0 {
        target_secs
    } else {
        SURVIVAL_TARGET_SECS
    };
    let safe_elapsed = if elapsed_secs.is_finite() && elapsed_secs > 0.0 {
        elapsed_secs
    } else {
        0.0
    };
    let remaining = (safe_target - safe_elapsed).max(0.0);
    format_mm_ss(remaining)
}

#[must_use]
pub const fn is_evolution_card(card: &UpgradeCard) -> bool {
    if !matches!(card.choice, UpgradeChoice::Weapon(_)) {
        return false;
    }
    card.is_evolution || card.next_level >= EVOLUTION_LEVEL_THRESHOLD
}

#[must_use]
pub fn build_hud_view_model(hud: &HudSnapshot, dash: DashCooldownHud) -> HudViewModel {
    build_hud_view_model_for_locale(hud, dash, global_locale())
}

#[must_use]
pub fn build_hud_view_model_for_locale(
    hud: &HudSnapshot,
    dash: DashCooldownHud,
    locale: Locale,
) -> HudViewModel {
    let s = SurvivorStrings::for_locale(locale);
    let max_hp = if hud.player_max_hp.is_finite() && hud.player_max_hp > 0.0 {
        hud.player_max_hp
    } else {
        1.0
    };
    let cur_hp = if hud.player_hp.is_finite() {
        hud.player_hp.clamp(0.0, max_hp)
    } else {
        0.0
    };
    let hp_ratio = (cur_hp / max_hp).clamp(0.0, 1.0);

    let xp_next = hud.xp_next.max(1);
    let xp_ratio = (hud.xp_current as f32 / xp_next as f32).clamp(0.0, 1.0);

    let dash_text = if dash.ready {
        String::from(s.dash_ready)
    } else {
        let secs = format!("{:.1}", dash.remaining_secs);
        s.fmt_dash_cooldown(&secs)
    };

    let weapons = hud
        .weapons
        .iter()
        .map(|slot| weapon_slot_to_view(slot, locale))
        .collect();
    let passives = hud
        .passives
        .iter()
        .map(|slot| passive_slot_to_view(slot, locale))
        .collect();
    let boss_bar = hud
        .boss_hp_ratio
        .filter(|ratio| ratio.is_finite())
        .map(|ratio| {
            let clamped = ratio.clamp(0.0, 1.0);
            let pct = (clamped * 100.0).round() as u32;
            BossBarView {
                title: s.boss_title,
                hp_ratio: clamped,
                hp_percent_text: format!("{pct}%"),
            }
        });

    HudViewModel {
        hp_ratio,
        hp_text: s.fmt_hud_hp(cur_hp.round() as u32, max_hp.round() as u32),
        xp_ratio,
        xp_text: s.fmt_hud_xp(hud.xp_current, hud.level, hud.xp_next),
        level: hud.level,
        wave: hud.wave,
        countdown_text: format_countdown(hud.elapsed_secs, SURVIVAL_TARGET_SECS),
        kills: hud.kills,
        dash,
        dash_text,
        weapons,
        passives,
        boss_bar,
        locale,
    }
}

#[must_use]
pub fn build_level_up_view_model(hud: &HudSnapshot) -> LevelUpViewModel {
    build_level_up_view_model_for_locale(hud, global_locale())
}

#[must_use]
pub fn build_level_up_view_model_for_locale(hud: &HudSnapshot, locale: Locale) -> LevelUpViewModel {
    const HOTKEYS: [&str; 3] = ["[1]", "[2]", "[3]"];
    let s = SurvivorStrings::for_locale(locale);

    let cards = hud
        .upgrade_cards
        .iter()
        .take(3)
        .enumerate()
        .map(|(index, card)| {
            let evolution = is_evolution_card(card);
            let (category, icon_code) = match card.choice {
                UpgradeChoice::Weapon(kind) => (
                    if evolution {
                        UpgradeCardCategory::Evolution
                    } else {
                        UpgradeCardCategory::Weapon
                    },
                    weapon_icon_code(kind),
                ),
                UpgradeChoice::Passive(kind) => {
                    (UpgradeCardCategory::Passive, passive_icon_code(kind))
                }
                UpgradeChoice::Heal => (UpgradeCardCategory::Heal, "HP+"),
            };

            let (title, description) = upgrade_card_copy(card, evolution, locale);

            let level_badge = if evolution {
                String::from(s.badge_evo)
            } else if card.next_level == 0 {
                String::from(s.badge_instant)
            } else {
                s.fmt_hud_level_badge(card.next_level)
            };

            UpgradeCardView {
                index,
                hotkey_label: HOTKEYS[index],
                category,
                icon_code,
                title: String::from(title),
                description: String::from(description),
                level_badge,
                is_evolution: evolution,
            }
        })
        .collect();

    LevelUpViewModel {
        header: s.level_up_header,
        level: hud.level,
        cards,
        locale,
    }
}

#[must_use]
pub fn build_pause_view_model(
    hud: &HudSnapshot,
    master_volume: f32,
    muted: bool,
) -> PauseMenuViewModel {
    build_pause_view_model_for_locale(
        hud,
        master_volume,
        muted,
        global_locale(),
        LocalePreference::Auto,
    )
}

#[must_use]
pub fn build_pause_view_model_for_locale(
    hud: &HudSnapshot,
    master_volume: f32,
    muted: bool,
    locale: Locale,
    preference: LocalePreference,
) -> PauseMenuViewModel {
    let s = SurvivorStrings::for_locale(locale);
    let volume_pct = if master_volume.is_finite() {
        (master_volume.clamp(0.0, 1.0) * 100.0).round() as u32
    } else {
        0
    };
    let audio_status_text = if muted {
        String::from(s.pause_audio_muted)
    } else {
        s.fmt_pause_audio_volume(volume_pct)
    };
    let mute_button_text = if muted { s.pause_unmute } else { s.pause_mute };
    let current_lang = crate::ui::i18n::locale_preference_display_label(preference, locale);
    let language_button_text = s.fmt_btn_cycle_language(&current_lang, s.language_label);

    PauseMenuViewModel {
        title: s.pause_title,
        audio_status_text,
        mute_button_text,
        language_button_text,
        elapsed_text: format_mm_ss(hud.elapsed_secs),
        stats_summary: s.fmt_pause_stats(hud.kills, hud.level, hud.wave),
        locale,
    }
}

#[must_use]
pub fn build_summary_view_model(hud: &HudSnapshot) -> SummaryViewModel {
    build_summary_view_model_for_locale(hud, global_locale())
}

#[must_use]
pub fn build_summary_view_model_for_locale(hud: &HudSnapshot, locale: Locale) -> SummaryViewModel {
    let s = SurvivorStrings::for_locale(locale);
    let victory = hud.phase == GamePhase::Victory;
    let final_weapons = hud
        .weapons
        .iter()
        .map(|slot| {
            let name = weapon_display_name_for_locale(slot.kind, locale);
            if slot.level >= EVOLUTION_LEVEL_THRESHOLD {
                s.fmt_summary_weapon_evo_item(slot.level, name)
            } else {
                s.fmt_summary_weapon_item(slot.level, name)
            }
        })
        .collect();

    let final_passives = hud
        .passives
        .iter()
        .map(|slot| {
            let name = passive_display_name_for_locale(slot.kind, locale);
            s.fmt_summary_passive_item(slot.level, name)
        })
        .collect();

    SummaryViewModel {
        victory,
        title: if victory {
            s.summary_victory_title
        } else {
            s.summary_defeat_title
        },
        subtitle: if victory {
            s.summary_victory_subtitle
        } else {
            s.summary_defeat_subtitle
        },
        survival_time_text: format_mm_ss(hud.elapsed_secs),
        kills: hud.kills,
        level: hud.level,
        wave: hud.wave,
        final_weapons,
        final_passives,
        locale,
    }
}

fn weapon_slot_to_view(slot: &WeaponSlotHud, locale: Locale) -> WeaponSlotView {
    let cooldown_ratio = if slot.cooldown_ratio.is_finite() {
        slot.cooldown_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    WeaponSlotView {
        kind: slot.kind,
        icon_code: weapon_icon_code(slot.kind),
        name: weapon_display_name_for_locale(slot.kind, locale),
        level: slot.level,
        evolved: slot.level >= EVOLUTION_LEVEL_THRESHOLD,
        cooldown_ratio,
    }
}

fn passive_slot_to_view(slot: &PassiveSlotHud, locale: Locale) -> PassiveSlotView {
    PassiveSlotView {
        kind: slot.kind,
        icon_code: passive_icon_code(slot.kind),
        name: passive_display_name_for_locale(slot.kind, locale),
        level: slot.level,
    }
}
