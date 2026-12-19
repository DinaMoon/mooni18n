//! Process-wide global localization registry backed by a shared [`I18nEngine`].
//!
//! Provides zero-boilerplate free functions used by [`crate::tr!`], [`crate::try_tr!`],
//! [`crate::tr_in!`], and [`crate::tr_attr!`] so multiple libraries and binaries in the same
//! process can register their own FTL bundles into a unified dictionary pool.
//!
//! ### Quick Start
//!
//! ```rust
//! use mooni18n::registry;
//!
//! registry::register_resource("en", "reg-hello = Hello from global registry!");
//! registry::register_resource("es", "reg-hello = Hola desde el registro global!");
//!
//! assert_eq!(registry::translate_in("es", "reg-hello", None), "Hola desde el registro global!");
//! ```

use std::path::Path;
use std::sync::LazyLock;

use fluent::{FluentArgs, FluentValue};

use crate::engine::{I18nEngine, MissingKeyPolicy};
use crate::error::Result;

/// Process-wide singleton [`I18nEngine`] lazily initialized on first access.
static GLOBAL_ENGINE: LazyLock<I18nEngine> = LazyLock::new(I18nEngine::new);

/// Returns a static reference to the process-wide global [`I18nEngine`].
#[inline]
pub fn global() -> &'static I18nEngine {
    &GLOBAL_ENGINE
}

/// Registers an FTL resource string into the global engine leniently.
///
/// See [`I18nEngine::register_resource`] for details.
pub fn register_resource(lang: &str, source: impl Into<String>) {
    global().register_resource(lang, source);
}

/// Strictly parses and registers an FTL resource string into the global engine.
///
/// See [`I18nEngine::try_register_resource`] for error conditions.
///
/// # Errors
///
/// Returns [`crate::error::I18nError::InvalidLocale`] or [`crate::error::I18nError::Parse`].
pub fn try_register_resource(lang: &str, source: impl Into<String>) -> Result<()> {
    global().try_register_resource(lang, source)
}

/// Registers multiple FTL source strings for `lang` into the global [`I18nEngine`].
///
/// Accepts any [`IntoIterator`] yielding items implementing [`Into`]<[`String`]>.
/// See [`I18nEngine::register_resources`] for details.
pub fn register_resources<I, S>(lang: &str, sources: I)
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    global().register_resources(lang, sources);
}

/// Reads an `.ftl` file from disk ([`Path`]) and strictly registers it into the global [`I18nEngine`].
///
/// See [`I18nEngine::load_file`] for details.
///
/// # Errors
///
/// Returns [`crate::error::I18nError::Io`], [`crate::error::I18nError::InvalidLocale`], or [`crate::error::I18nError::Parse`].
pub fn load_file(lang: &str, path: impl AsRef<Path>) -> Result<()> {
    global().load_file(lang, path)
}

/// Loads all `.ftl` translation files from a directory tree (`dir/<locale>/*.ftl`) into the global [`I18nEngine`].
///
/// Returns the number ([`usize`]) of loaded files. See [`I18nEngine::load_dir`] for details.
///
/// # Errors
///
/// Returns [`crate::error::I18nError`] if `dir` ([`Path`]) is invalid, unreadable, or contains invalid FTL files.
pub fn load_dir(dir: impl AsRef<Path>) -> Result<usize> {
    global().load_dir(dir)
}

/// Sets the process-wide global active locale override (e.g. `"ru"`, `"en-US"`).
///
/// See [`I18nEngine::set_locale`] for details.
pub fn set_global_locale(locale: &str) {
    global().set_locale(locale);
}

/// Clears the process-wide global locale override, returning resolution to OS or fallback defaults.
///
/// See [`I18nEngine::clear_locale`] for details.
pub fn clear_global_locale() {
    global().clear_locale();
}

/// Sets a single fallback locale on the global [`I18nEngine`].
///
/// See [`I18nEngine::set_fallback_locale`] for details.
pub fn set_fallback_locale(locale: &str) {
    global().set_fallback_locale(locale);
}

/// Sets an ordered fallback locale chain on the global [`I18nEngine`].
///
/// See [`I18nEngine::set_fallback_locales`] for details.
pub fn set_fallback_locales<I, S>(locales: I)
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    global().set_fallback_locales(locales);
}

/// Configures the [`MissingKeyPolicy`] on the global [`I18nEngine`].
///
/// See [`I18nEngine::set_missing_key_policy`] for details.
pub fn set_missing_key_policy(policy: MissingKeyPolicy) {
    global().set_missing_key_policy(policy);
}

/// Registers a custom Fluent function operating on [`FluentValue`] and [`FluentArgs`] on the global [`I18nEngine`].
///
/// See [`I18nEngine::register_function`] for details.
pub fn register_function<F>(name: &str, func: F)
where
    F: for<'a> Fn(&[FluentValue<'a>], &FluentArgs<'_>) -> FluentValue<'a>
        + Send
        + Sync
        + 'static,
{
    global().register_function(name, func);
}

/// Returns the currently active resolved locale [`String`] for the calling context.
///
/// See [`I18nEngine::current_locale`] for details.
pub fn current_locale() -> String {
    global().current_locale()
}

/// Returns a sorted [`Vec`]<[`String`]> of all canonical locale tags registered in the global [`I18nEngine`].
///
/// See [`I18nEngine::available_locales`] for details.
pub fn available_locales() -> Vec<String> {
    global().available_locales()
}

/// Returns `true` ([`bool`]) if `key` exists in the global [`I18nEngine`]'s active locale or fallback chain.
///
/// See [`I18nEngine::has_key`] for details.
pub fn has_key(key: &str) -> bool {
    global().has_key(key)
}

/// Returns `true` ([`bool`]) if `key` exists for `locale` in the global [`I18nEngine`].
///
/// See [`I18nEngine::has_key_in`] for details.
pub fn has_key_in(locale: &str, key: &str) -> bool {
    global().has_key_in(locale, key)
}

/// Returns a [`Vec`]<[`String`]> of all keys registered in `reference_locale` that are missing from `target_locale` in the global [`I18nEngine`].
///
/// See [`I18nEngine::missing_keys`] for details.
pub fn missing_keys(reference_locale: &str, target_locale: &str) -> Vec<String> {
    global().missing_keys(reference_locale, target_locale)
}

/// Translates `key` with optional [`FluentArgs`] in the active locale on the global [`I18nEngine`].
///
/// See [`I18nEngine::translate`] for details.
pub fn translate(key: &str, args: Option<&FluentArgs<'_>>) -> String {
    global().translate(key, args)
}

/// Translates `key` with optional [`FluentArgs`] in an explicit `locale` on the global [`I18nEngine`].
///
/// See [`I18nEngine::translate_in`] for details.
pub fn translate_in(locale: &str, key: &str, args: Option<&FluentArgs<'_>>) -> String {
    global().translate_in(locale, key, args)
}

/// Translates attribute `attr` of message `key` with optional [`FluentArgs`] in the active locale on the global [`I18nEngine`].
///
/// See [`I18nEngine::translate_attr`] for details.
pub fn translate_attr(key: &str, attr: &str, args: Option<&FluentArgs<'_>>) -> String {
    global().translate_attr(key, attr, args)
}

/// Attempts to translate `key` with optional [`FluentArgs`] in the active locale on the global [`I18nEngine`], returning [`None`] if missing.
///
/// See [`I18nEngine::try_translate`] for details.
pub fn try_translate(key: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
    global().try_translate(key, args)
}

/// Attempts to translate `key` with optional [`FluentArgs`] in an explicit `locale` on the global [`I18nEngine`], returning [`None`] if missing.
///
/// See [`I18nEngine::try_translate_in`] for details.
pub fn try_translate_in(locale: &str, key: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
    global().try_translate_in(locale, key, args)
}

/// Attempts to translate attribute `attr` of message `key` with optional [`FluentArgs`] in the active locale on the global [`I18nEngine`], returning [`Option`]<[`String`]>.
///
/// See [`I18nEngine::try_translate_attr`] for details.
pub fn try_translate_attr(
    key: &str,
    attr: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<String> {
    global().try_translate_attr(key, attr, args)
}
