//! BCP-47 locale parsing, canonical normalization, host OS discovery, and fallback chain resolution.
//!
//! Handles common platform quirks (such as POSIX/Windows underscore delimiters `ru_RU` or
//! encoding suffixes like `en_US.UTF-8` and `sr_RS@latin`) and constructs deterministic
//! candidate lookup chains so regional tags gracefully fall back to base languages.
//!
//! ### Quick Start
//!
//! ```rust
//! use mooni18n::locale::{normalize_language_code, normalize_locale};
//!
//! assert_eq!(normalize_locale("ru_ru.UTF-8"), Some("ru-RU".to_string()));
//! assert_eq!(normalize_locale("zh_hans_cn"), Some("zh-Hans-CN".to_string()));
//! assert_eq!(normalize_language_code(Some("pt_BR")), "pt");
//! assert_eq!(normalize_language_code(None), "en");
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use unic_langid::LanguageIdentifier;

use crate::error::{I18nError, Result};

/// Canonical default fallback language code (`"en"`).
pub const DEFAULT_LOCALE: &str = "en";

/// Strips POSIX encoding/modifier suffixes (e.g. `.UTF-8`, `@euro`) and normalizes `_` to `-`.
fn sanitize_raw_tag(tag: &str) -> String {
    let trimmed = tag.trim();
    let without_encoding = trimmed.split('.').next().unwrap_or(trimmed);
    let without_modifier = without_encoding
        .split('@')
        .next()
        .unwrap_or(without_encoding);
    without_modifier.replace('_', "-")
}

/// Parses a raw locale string into a canonical [`LanguageIdentifier`].
///
/// Accepts BCP-47 tags (`"en-US"`, `"ru"`), Windows/POSIX tags with underscores (`"ru_RU"`),
/// and strings carrying encoding or modifier suffixes (`"en_US.UTF-8"`).
///
/// # Errors
///
/// Returns [`I18nError::InvalidLocale`] if `tag` cannot be parsed as a valid BCP-47 identifier.
pub fn parse_locale(tag: &str) -> Result<LanguageIdentifier> {
    let cleaned = sanitize_raw_tag(tag);
    LanguageIdentifier::from_str(&cleaned).map_err(|source| I18nError::InvalidLocale {
        tag: tag.to_string(),
        source,
    })
}

/// Normalizes a raw locale tag into its canonical BCP-47 [`String`] representation.
///
/// Returns [`Some`] with the normalized tag, or [`None`] if the tag is empty or invalid
/// according to BCP-47 rules.
///
/// # Examples
///
/// ```rust
/// use mooni18n::locale::normalize_locale;
///
/// assert_eq!(normalize_locale("ru_ru"), Some("ru-RU".to_string()));
/// assert_eq!(normalize_locale("EN-us"), Some("en-US".to_string()));
/// assert_eq!(normalize_locale("   "), None);
/// ```
pub fn normalize_locale(tag: &str) -> Option<String> {
    parse_locale(tag).ok().map(|id| id.to_string())
}

/// Normalizes an [`Option`]al raw language [`str`] tag to its lowercase primary ISO-639 language subtag [`String`].
///
/// Falls back to [`DEFAULT_LOCALE`] (`"en"`) if `code` is [`None`] or invalid.
///
/// # Examples
///
/// ```rust
/// use mooni18n::locale::normalize_language_code;
///
/// assert_eq!(normalize_language_code(Some("ru-RU")), "ru");
/// assert_eq!(normalize_language_code(Some("ja_JP.UTF-8")), "ja");
/// assert_eq!(normalize_language_code(None), "en");
/// ```
pub fn normalize_language_code(code: Option<&str>) -> String {
    match code.and_then(|raw| parse_locale(raw).ok()) {
        Some(id) => id.language.as_str().to_lowercase(),
        None => DEFAULT_LOCALE.to_string(),
    }
}

/// Discovers and normalizes the host operating system locale when the `sys-locale` feature is enabled.
///
/// Returns [`Option::None`] if the OS locale cannot be determined, is invalid, or the `sys-locale`
/// feature is disabled at compile time. Returns [`Some`] with the canonical [`String`] tag otherwise.
pub fn system_locale() -> Option<String> {
    #[cfg(feature = "sys-locale")]
    {
        sys_locale::get_locale().and_then(|raw| normalize_locale(&raw))
    }
    #[cfg(not(feature = "sys-locale"))]
    {
        None
    }
}

/// Expands a single locale tag into ordered candidate keys matching against `registered_keys`.
fn expand_locale_candidates<V>(
    tag: &str,
    registered: &BTreeMap<String, V>,
    out: &mut Vec<String>,
    seen: &mut BTreeSet<String>,
) {
    let mut push_if_registered = |candidate: &str| {
        if registered.contains_key(candidate) && seen.insert(candidate.to_string()) {
            out.push(candidate.to_string());
        }
    };

    // 1. Exact raw or normalized match
    push_if_registered(tag);

    let Ok(id) = parse_locale(tag) else {
        return;
    };

    let canonical = id.to_string();
    push_if_registered(&canonical);

    let lang = id.language.as_str();

    // 2. Strip region while preserving script (e.g. "zh-Hans-CN" -> "zh-Hans")
    if let Some(script) = id.script {
        let lang_script = format!("{}-{}", lang, script.as_str());
        push_if_registered(&lang_script);
    }

    // 3. Primary language subtag (e.g. "ru-RU" -> "ru", "pt-BR" -> "pt")
    push_if_registered(lang);

    // 4. Deterministic sibling regional variants sharing the same primary language
    //    (e.g. requested "ru" resolves registered "ru-RU"; requested "zh-Hans" prefers "zh-Hans-*")
    let prefix = format!("{lang}-");
    if let Some(script) = id.script {
        let script_prefix = format!("{}-{}-", lang, script.as_str());
        for key in registered.keys() {
            if key.starts_with(&script_prefix) {
                push_if_registered(key);
            }
        }
    }
    for key in registered.keys() {
        if key.starts_with(&prefix) {
            push_if_registered(key);
        }
    }
}

/// Builds an ordered, deduplicated list of registered locale keys to try for a translation lookup.
///
/// The chain walks the requested locale (exact -> `lang-Script` -> `lang` -> matching `lang-*`
/// regional bundles) followed by every configured fallback locale expanded in the same way.
pub(crate) fn build_candidate_chain<V>(
    requested: &str,
    fallbacks: &[String],
    registered: &BTreeMap<String, V>,
) -> Vec<String> {
    let mut chain = Vec::new();
    let mut seen = BTreeSet::new();

    expand_locale_candidates(requested, registered, &mut chain, &mut seen);
    for fb in fallbacks {
        expand_locale_candidates(fb, registered, &mut chain, &mut seen);
    }

    chain
}
