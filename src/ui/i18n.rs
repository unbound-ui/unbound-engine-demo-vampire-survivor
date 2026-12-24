//! Survivor-like 7 语种静态文案词典与语言标签辅助函数。

use unbound_i18n::Locale;

pub use unbound_engine::ui::{
    LocalePreference, load_default_locale_preference, load_locale_preference_from_path,
    save_default_locale_preference, save_locale_preference_to_path,
};

include!(concat!(env!("OUT_DIR"), "/survivor_strings.rs"));

/// 返回给定语言偏好在指定生效语种下的展示标签。
#[must_use]
pub fn locale_preference_display_label(
    preference: LocalePreference,
    active_locale: Locale,
) -> String {
    let strings = SurvivorStrings::for_locale(active_locale);
    match preference {
        LocalePreference::Auto => {
            strings.fmt_language_auto_resolved(strings.language_auto, active_locale.native_name())
        }
        LocalePreference::Fixed(locale) => String::from(locale.native_name()),
    }
}
