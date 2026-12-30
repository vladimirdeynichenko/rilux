//! Язык интерфейса. Обе версии текста стоят рядом: `t!("Настройки", "Settings")`,
//! а с подстановкой — `tf!("Нажмите {}", "Press {}", key)`.

use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

/// `ui` из настроек: «ru», «en» или пусто — как в системе.
pub fn set(ui: &str) {
    EN.store(resolve(ui) == "en", Ordering::Relaxed);
}

pub fn resolve(ui: &str) -> &'static str {
    match ui {
        "ru" => "ru",
        "en" => "en",
        _ if sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("ru")) => "ru",
        _ => "en",
    }
}

macro_rules! t {
    ($ru:literal, $en:literal) => {
        if $crate::i18n::en() { $en } else { $ru }
    };
}

macro_rules! tf {
    ($ru:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::en() { format!($en $(, $a)*) } else { format!($ru $(, $a)*) }
    };
}
