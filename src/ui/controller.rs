use crate::contracts::{GamePhase, HudSnapshot, InputState, UiAction};
use unbound_3d_ui::ViewportId;
use unbound_i18n::Locale;

use crate::ui::dash::{DEFAULT_DASH_COOLDOWN_SECS, DashCooldownHud, DashCooldownTracker};
use crate::ui::i18n::LocalePreference;
use crate::ui::overlay::resolve_widget_action;
use crate::ui::viewmodel::{
    HudViewModel, LevelUpViewModel, PauseMenuViewModel, SummaryViewModel, TitleMenuViewModel,
    build_hud_view_model_for_locale, build_level_up_view_model_for_locale,
    build_pause_view_model_for_locale, build_summary_view_model_for_locale,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UiScreen {
    #[default]
    TitleMenu,
    ActiveHud,
    LevelUpModal,
    PauseMenu,
    VictorySummary,
    DefeatSummary,
}

impl UiScreen {
    #[must_use]
    pub const fn from_phase(phase: GamePhase) -> Self {
        match phase {
            GamePhase::Title => Self::TitleMenu,
            GamePhase::Playing => Self::ActiveHud,
            GamePhase::LevelUp => Self::LevelUpModal,
            GamePhase::Paused => Self::PauseMenu,
            GamePhase::Victory => Self::VictorySummary,
            GamePhase::Defeat => Self::DefeatSummary,
        }
    }
}

#[derive(Debug)]
pub struct SurvivorUiController {
    viewport_id: ViewportId,
    screen: UiScreen,
    locale_preference: LocalePreference,
    active_locale: Locale,
    master_volume: f32,
    muted: bool,
    available_upgrade_cards: usize,
    dash_tracker: DashCooldownTracker,
    pending_actions: Vec<UiAction>,
}

impl Default for SurvivorUiController {
    fn default() -> Self {
        Self::new(ViewportId::new(1))
    }
}

impl SurvivorUiController {
    #[must_use]
    pub fn new(viewport_id: ViewportId) -> Self {
        Self::with_locale_preference(viewport_id, LocalePreference::Auto)
    }

    #[must_use]
    pub fn with_locale_preference(viewport_id: ViewportId, preference: LocalePreference) -> Self {
        let active_locale = preference.apply_global();
        Self {
            viewport_id,
            screen: UiScreen::TitleMenu,
            locale_preference: preference,
            active_locale,
            master_volume: 0.8,
            muted: false,
            available_upgrade_cards: 3,
            dash_tracker: DashCooldownTracker::new(DEFAULT_DASH_COOLDOWN_SECS),
            pending_actions: Vec::new(),
        }
    }

    #[must_use]
    pub const fn viewport_id(&self) -> ViewportId {
        self.viewport_id
    }

    #[must_use]
    pub const fn active_screen(&self) -> UiScreen {
        self.screen
    }

    #[must_use]
    pub const fn locale_preference(&self) -> LocalePreference {
        self.locale_preference
    }

    #[must_use]
    pub const fn active_locale(&self) -> Locale {
        self.active_locale
    }

    pub fn set_locale_preference(&mut self, preference: LocalePreference) -> Locale {
        self.locale_preference = preference;
        self.active_locale = preference.apply_global();
        self.active_locale
    }

    pub fn cycle_locale_preference(&mut self) -> (LocalePreference, Locale) {
        let next_pref = self.locale_preference.next();
        let resolved = self.set_locale_preference(next_pref);
        (next_pref, resolved)
    }

    #[must_use]
    pub const fn master_volume(&self) -> f32 {
        self.master_volume
    }

    #[must_use]
    pub const fn is_muted(&self) -> bool {
        self.muted
    }

    #[must_use]
    pub fn dash_hud(&self) -> DashCooldownHud {
        self.dash_tracker.snapshot()
    }

    pub fn tick_dash_cooldown(&mut self, delta_seconds: f32) {
        if self.screen == UiScreen::ActiveHud {
            self.dash_tracker.tick(delta_seconds);
        }
    }

    pub fn sync_dash_cooldown(&mut self, remaining_secs: f32, total_secs: f32) {
        self.dash_tracker.sync(remaining_secs, total_secs);
    }

    pub fn sync_hud(&mut self, hud: &HudSnapshot) {
        let next_screen = UiScreen::from_phase(hud.phase);
        if next_screen == UiScreen::TitleMenu && self.screen != UiScreen::TitleMenu {
            self.dash_tracker.reset();
        }
        self.screen = next_screen;
        self.available_upgrade_cards = if next_screen == UiScreen::LevelUpModal {
            hud.upgrade_cards.len().min(3)
        } else if hud.upgrade_cards.is_empty() {
            3
        } else {
            hud.upgrade_cards.len().min(3)
        };
    }

    pub fn enqueue_action(&mut self, action: UiAction) {
        match action {
            UiAction::StartGame | UiAction::RestartGame => {
                self.dash_tracker.reset();
            }
            UiAction::SetMasterVolume(vol) if vol.is_finite() => {
                self.master_volume = vol.clamp(0.0, 1.0);
            }
            UiAction::ToggleMute => {
                self.muted = !self.muted;
            }
            _ => {}
        }
        self.pending_actions.push(action);
    }

    pub fn on_widget_click(&mut self, widget_key: u64) -> Option<UiAction> {
        let action = resolve_widget_action(widget_key)?;
        if let UiAction::SelectUpgrade(idx) = action
            && (self.screen != UiScreen::LevelUpModal || idx >= self.available_upgrade_cards)
        {
            return None;
        }
        self.enqueue_action(action);
        Some(action)
    }

    pub fn handle_card_hotkey(&mut self, card_index: usize) -> bool {
        if self.screen == UiScreen::LevelUpModal && card_index < self.available_upgrade_cards {
            self.enqueue_action(UiAction::SelectUpgrade(card_index));
            true
        } else {
            false
        }
    }

    pub fn handle_input_edges(&mut self, input: &InputState) {
        match self.screen {
            UiScreen::TitleMenu if input.confirm_pressed => {
                self.enqueue_action(UiAction::StartGame);
            }
            UiScreen::ActiveHud => {
                if input.pause_pressed {
                    self.enqueue_action(UiAction::PauseGame);
                } else if input.confirm_pressed {
                    let _ = self.dash_tracker.try_trigger();
                }
            }
            UiScreen::PauseMenu if input.pause_pressed => {
                self.enqueue_action(UiAction::ResumeGame);
            }

            UiScreen::VictorySummary | UiScreen::DefeatSummary if input.confirm_pressed => {
                self.enqueue_action(UiAction::RestartGame);
            }
            _ => {}
        }
    }

    pub fn drain_actions(&mut self) -> Vec<UiAction> {
        let mut out = Vec::with_capacity(self.pending_actions.len());
        out.append(&mut self.pending_actions);
        out
    }

    #[must_use]
    pub fn build_title_view_model(&self) -> TitleMenuViewModel {
        TitleMenuViewModel::for_locale(self.active_locale, self.locale_preference)
    }

    #[must_use]
    pub fn build_hud_view_model(&self, hud: &HudSnapshot) -> HudViewModel {
        build_hud_view_model_for_locale(hud, self.dash_hud(), self.active_locale)
    }

    #[must_use]
    pub fn build_level_up_view_model(&self, hud: &HudSnapshot) -> LevelUpViewModel {
        build_level_up_view_model_for_locale(hud, self.active_locale)
    }

    #[must_use]
    pub fn build_pause_view_model(&self, hud: &HudSnapshot) -> PauseMenuViewModel {
        build_pause_view_model_for_locale(
            hud,
            self.master_volume,
            self.muted,
            self.active_locale,
            self.locale_preference,
        )
    }

    #[must_use]
    pub fn build_summary_view_model(&self, hud: &HudSnapshot) -> SummaryViewModel {
        build_summary_view_model_for_locale(hud, self.active_locale)
    }
}
