//! Survivor-like 声明式多语言 UI 覆层、视图模型与状态机控制器模块。

pub mod controller;
pub mod dash;
pub mod i18n;
pub mod overlay;
pub mod viewmodel;

pub use controller::{SurvivorUiController, UiScreen};
pub use dash::{DEFAULT_DASH_COOLDOWN_SECS, DashCooldownHud, DashCooldownTracker};
pub use i18n::{
    LocalePreference, SurvivorStrings, load_default_locale_preference,
    locale_preference_display_label, save_default_locale_preference,
};
pub use overlay::{SurvivorOverlayBuilder, resolve_widget_action, widget_keys};
pub use unbound_engine::ui::InputMapper;
pub use viewmodel::*;
