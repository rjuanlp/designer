//! Language of the texts shown to the user.
//!
//! It is one setting for the whole process, because warnings and names come
//! from places that know nothing about the preferences.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

/// A language of the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// Spanish, the default.
    #[default]
    Spanish,
    /// English.
    English,
}

impl Language {
    /// Every language, in the order they are offered.
    pub const ALL: [Self; 2] = [Self::Spanish, Self::English];
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// The language in use.
pub fn current() -> Language {
    if ENGLISH.load(Ordering::Relaxed) {
        Language::English
    } else {
        Language::Spanish
    }
}

/// Change the language in use.
pub fn set(language: Language) {
    ENGLISH.store(language == Language::English, Ordering::Relaxed);
}

/// The text for the language in use.
pub fn pick<T>(spanish: T, english: T) -> T {
    match current() {
        Language::Spanish => spanish,
        Language::English => english,
    }
}

/// [`format!`] with one template for each language.
#[macro_export]
macro_rules! say {
    ($spanish:literal, $english:literal $(, $argument:expr)* $(,)?) => {
        match $crate::language::current() {
            $crate::language::Language::Spanish => format!($spanish $(, $argument)*),
            $crate::language::Language::English => format!($english $(, $argument)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_name_each_language() {
        for (language, name) in Language::ALL
            .into_iter()
            .zip(["\"spanish\"", "\"english\""])
        {
            assert_eq!(serde_json::to_string(&language).unwrap(), name);
        }
        // The setting belongs to the whole process, so tests leave it alone.
        assert_eq!(pick(1, 2), 1);
        assert_eq!(say!("{} a", "{} b", 3), "3 a");
    }
}
