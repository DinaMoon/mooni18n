//! Thread-safe Project Fluent localization engine ([`I18nEngine`]) and builder ([`I18nBuilder`]).
//!
//! Each [`I18nEngine`] instance maintains isolated compiled [`FluentBundle`] dictionaries,
//! custom Fluent functions, fallback chains, BiDi isolation settings, missing-key policies,
//! and key parity introspection without requiring global mutable state.
//!
//! ### Quick Start
//!
//! ```rust
//! use mooni18n::engine::{I18nEngine, MissingKeyPolicy};
//!
//! let engine = I18nEngine::builder()
//!     .with_default_locale("en")
//!     .with_fallback_locales(["en"])
//!     .with_missing_key_policy(MissingKeyPolicy::RawKey)
//!     .with_resource("en-US", "greeting = Hello, {$name}!")
//!     .with_resource("es-ES", "greeting = Hola, {$name}!")
//!     .build();
//!
//! engine.set_locale("es");
//! let mut args = mooni18n::FluentArgs::new();
//! args.set("name", "Dina");
//! assert_eq!(engine.translate("greeting", Some(&args)), "Hola, Dina!");
//! assert_eq!(engine.translate("unknown-key", None), "unknown-key");
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::sync::{Arc, RwLock};

use fluent::bundle::FluentBundle;
use fluent::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast::Entry;
use unic_langid::LanguageIdentifier;

use crate::error::{I18nError, Result};
use crate::locale::{DEFAULT_LOCALE, build_candidate_chain, normalize_locale, parse_locale, system_locale};
use crate::scope::{current_task_locale, current_thread_locale};

/// Thread-safe concurrent Fluent bundle with memoization support.
type ConcurrentBundle = FluentBundle<FluentResource, intl_memoizer::concurrent::IntlLangMemoizer>;

/// Shared type-erased custom Fluent formatting function wrapped in [`Arc`].
///
/// Accepts positional [`FluentValue`] arguments and named [`FluentArgs`], and must be
/// [`Send`] + [`Sync`] + `'static`.
pub type FluentFunction = Arc<
    dyn for<'a> Fn(&[FluentValue<'a>], &FluentArgs<'_>) -> FluentValue<'a> + Send + Sync + 'static,
>;

/// Internal logging shim that compiles cleanly with or without the `log` feature.
macro_rules! i18n_log {
    (warn, $($arg:tt)*) => {{
        #[cfg(feature = "log")]
        log::warn!($($arg)*);
    }};
    (error, $($arg:tt)*) => {{
        #[cfg(feature = "log")]
        log::error!($($arg)*);
    }};
}

/// Strategy applied when a requested translation key or attribute is missing across all candidate bundles.
#[derive(Clone, Default)]
pub enum MissingKeyPolicy {
    /// Returns the key wrapped in square brackets, e.g. `"[missing-key]"` (default).
    #[default]
    Bracketed,
    /// Returns the bare key string as-is, e.g. `"missing-key"`.
    RawKey,
    /// Returns an empty [`String`] (`""`).
    Empty,
    /// Invokes a user-provided [`Fn`] formatter callback wrapped in [`Arc`] (`Send` + `Sync`) with the missing key [`str`].
    Custom(Arc<dyn Fn(&str) -> String + Send + Sync>),
}

impl fmt::Debug for MissingKeyPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bracketed => f.write_str("MissingKeyPolicy::Bracketed"),
            Self::RawKey => f.write_str("MissingKeyPolicy::RawKey"),
            Self::Empty => f.write_str("MissingKeyPolicy::Empty"),
            Self::Custom(_) => f.write_str("MissingKeyPolicy::Custom(<fn>)"),
        }
    }
}

impl MissingKeyPolicy {
    /// Formats a missing key label according to this policy.
    fn format_missing(&self, key: &str) -> String {
        match self {
            Self::Bracketed => format!("[{key}]"),
            Self::RawKey => key.to_string(),
            Self::Empty => String::new(),
            Self::Custom(cb) => cb(key),
        }
    }
}

/// Per-locale compiled bundle together with an index of message and attribute keys for introspection.
struct LocaleEntry {
    bundle: ConcurrentBundle,
    keys: BTreeSet<String>,
}

/// Internal synchronized state of an [`I18nEngine`].
struct EngineState {
    bundles: BTreeMap<String, LocaleEntry>,
    global_locale: Option<String>,
    fallback_locales: Vec<String>,
    use_isolating: bool,
    unescape_newlines: bool,
    missing_key_policy: MissingKeyPolicy,
    functions: BTreeMap<String, FluentFunction>,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            bundles: BTreeMap::new(),
            global_locale: None,
            fallback_locales: vec![DEFAULT_LOCALE.to_string()],
            use_isolating: false,
            unescape_newlines: true,
            missing_key_policy: MissingKeyPolicy::Bracketed,
            functions: BTreeMap::new(),
        }
    }
}

/// Fluent builder for constructing a pre-configured [`I18nEngine`].
///
/// ### Example
///
/// ```rust
/// use mooni18n::engine::I18nEngine;
///
/// let engine = I18nEngine::builder()
///     .with_default_locale("es")
///     .with_fallback_locales(["en"])
///     .with_resource("en", "hello = Hello")
///     .with_resource("es", "hello = Hola")
///     .build();
///
/// assert_eq!(engine.translate("hello", None), "Hola");
/// ```
#[derive(Default)]
pub struct I18nBuilder {
    default_locale: Option<String>,
    fallback_locales: Option<Vec<String>>,
    use_isolating: Option<bool>,
    unescape_newlines: Option<bool>,
    missing_key_policy: Option<MissingKeyPolicy>,
    resources: Vec<(String, String)>,
}

impl I18nBuilder {
    /// Creates a new builder with default settings (`use_isolating = false`, `unescape_newlines = true`, fallback `["en"]`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the initial engine-level active locale override (equivalent to [`I18nEngine::set_locale`]).
    pub fn with_default_locale(mut self, locale: impl Into<String>) -> Self {
        self.default_locale = Some(locale.into());
        self
    }

    /// Sets the ordered fallback locale chain consulted when a key is absent in the active locale.
    pub fn with_fallback_locales<I, S>(mut self, locales: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.fallback_locales = Some(locales.into_iter().map(Into::into).collect());
        self
    }

    /// Configures Unicode BiDi isolation marks (`\u{2068}` / `\u{2069}`). Disabled (`false`, [`bool`]) by default.
    pub fn with_use_isolating(mut self, use_isolating: bool) -> Self {
        self.use_isolating = Some(use_isolating);
        self
    }

    /// Configures whether literal `\n` sequences in FTL output are converted into real newlines. Enabled (`true`, [`bool`]) by default.
    pub fn with_unescape_newlines(mut self, unescape: bool) -> Self {
        self.unescape_newlines = Some(unescape);
        self
    }

    /// Configures the [`MissingKeyPolicy`] applied when a key cannot be resolved in any bundle.
    pub fn with_missing_key_policy(mut self, policy: MissingKeyPolicy) -> Self {
        self.missing_key_policy = Some(policy);
        self
    }

    /// Queues an FTL resource string to be registered for `lang` when [`Self::build`] is called.
    pub fn with_resource(mut self, lang: impl Into<String>, source: impl Into<String>) -> Self {
        self.resources.push((lang.into(), source.into()));
        self
    }

    /// Consumes the builder and constructs a ready-to-use [`I18nEngine`].
    pub fn build(self) -> I18nEngine {
        let engine = I18nEngine::new();
        if let Some(locale) = self.default_locale {
            engine.set_locale(&locale);
        }
        if let Some(fallbacks) = self.fallback_locales {
            engine.set_fallback_locales(fallbacks);
        }
        if let Some(isolating) = self.use_isolating {
            engine.set_use_isolating(isolating);
        }
        if let Some(unescape) = self.unescape_newlines {
            engine.set_unescape_newlines(unescape);
        }
        if let Some(policy) = self.missing_key_policy {
            engine.set_missing_key_policy(policy);
        }
        for (lang, source) in self.resources {
            engine.register_resource(&lang, source);
        }
        engine
    }
}

/// Thread-safe Project Fluent localization engine with isolated dictionaries and runtime locale resolution.
///
/// Can be instantiated independently via [`I18nEngine::new`] / [`I18nEngine::builder`] or accessed
/// through the process-wide global singleton via [`crate::registry::global`].
pub struct I18nEngine {
    state: RwLock<EngineState>,
}

impl Default for I18nEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for I18nEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let locales: Vec<&str> = state.bundles.keys().map(String::as_str).collect();
        f.debug_struct("I18nEngine")
            .field("locales", &locales)
            .field("global_locale", &state.global_locale)
            .field("fallback_locales", &state.fallback_locales)
            .field("use_isolating", &state.use_isolating)
            .field("unescape_newlines", &state.unescape_newlines)
            .field("missing_key_policy", &state.missing_key_policy)
            .finish()
    }
}

impl I18nEngine {
    /// Creates an empty [`I18nEngine`] with default settings.
    pub fn new() -> Self {
        Self {
            state: RwLock::new(EngineState::default()),
        }
    }

    /// Returns an [`I18nBuilder`] for fluent configuration.
    pub fn builder() -> I18nBuilder {
        I18nBuilder::new()
    }

    /// Sets the engine-wide active locale override.
    ///
    /// Empty or whitespace-only strings clear the override (same as [`Self::clear_locale`]).
    /// Raw tags (such as `"ru_RU"` or `"EN-us"`) are normalized to canonical BCP-47 form.
    pub fn set_locale(&self, locale: &str) {
        let trimmed = locale.trim();
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        if trimmed.is_empty() {
            state.global_locale = None;
        } else {
            state.global_locale = Some(normalize_locale(trimmed).unwrap_or_else(|| trimmed.to_string()));
        }
    }

    /// Clears the engine-wide active locale override so resolution falls back to OS or default locales.
    pub fn clear_locale(&self) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.global_locale = None;
    }

    /// Sets a single fallback locale used when keys are missing in the active locale.
    pub fn set_fallback_locale(&self, locale: &str) {
        self.set_fallback_locales([locale]);
    }

    /// Sets an ordered list of fallback locales checked after the active locale chain.
    pub fn set_fallback_locales<I, S>(&self, locales: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let normalized: Vec<String> = locales
            .into_iter()
            .filter_map(|item| {
                let trimmed = item.as_ref().trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(normalize_locale(trimmed).unwrap_or_else(|| trimmed.to_string()))
                }
            })
            .collect();

        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.fallback_locales = normalized;
    }

    /// Enables or disables Unicode BiDi directional isolation characters (`\u{2068}` / `\u{2069}`).
    ///
    /// Applies immediately to all already-registered bundles as well as any future bundles.
    pub fn set_use_isolating(&self, use_isolating: bool) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.use_isolating = use_isolating;
        for entry in state.bundles.values_mut() {
            entry.bundle.set_use_isolating(use_isolating);
        }
    }

    /// Configures whether escaped `\n` sequences are converted into real newline characters.
    pub fn set_unescape_newlines(&self, unescape: bool) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.unescape_newlines = unescape;
    }

    /// Configures the [`MissingKeyPolicy`] applied when a message or attribute cannot be found.
    pub fn set_missing_key_policy(&self, policy: MissingKeyPolicy) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.missing_key_policy = policy;
    }

    /// Registers a custom Fluent function across all existing and future language bundles.
    ///
    /// Existing bundles with a function of the same `name` ignore duplicate registration warnings;
    /// newly created bundles will also receive this function automatically.
    ///
    /// # Example
    ///
    /// ```rust
    /// use fluent::FluentValue;
    /// use mooni18n::engine::I18nEngine;
    ///
    /// let engine = I18nEngine::new();
    /// engine.register_function("UPPER", |args, _| match args.first() {
    ///     Some(FluentValue::String(s)) => FluentValue::String(s.to_uppercase().into()),
    ///     other => other.cloned().unwrap_or(FluentValue::None),
    /// });
    /// engine.register_resource("en", "shout = { UPPER(\"hello\") }!");
    /// assert_eq!(engine.translate("shout", None), "HELLO!");
    /// ```
    pub fn register_function<F>(&self, name: &str, func: F)
    where
        F: for<'a> Fn(&[FluentValue<'a>], &FluentArgs<'_>) -> FluentValue<'a>
            + Send
            + Sync
            + 'static,
    {
        let shared: FluentFunction = Arc::new(func);
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.functions.insert(name.to_string(), Arc::clone(&shared));

        for entry in state.bundles.values_mut() {
            let f = Arc::clone(&shared);
            let _ = entry.bundle.add_function(name, move |args, named| f(args, named));
        }
    }

    /// Registers an FTL resource string for `lang` leniently (logging parse errors instead of returning an error).
    ///
    /// If `lang` already has a registered bundle, new keys extend it and override conflicting keys.
    /// Syntax errors in the FTL input are logged (when the `log` feature is enabled) while still
    /// registering any valid entries recovered by the Fluent parser.
    pub fn register_resource(&self, lang: &str, source: impl Into<String>) {
        let raw_source = source.into();
        let resource = match FluentResource::try_new(raw_source) {
            Ok(res) => res,
            Err((res, _errors)) => {
                i18n_log!(
                    error,
                    "Syntax errors encountered while parsing FTL resource for locale '{}': {:?}",
                    lang,
                    _errors
                );
                res
            }
        };

        let (key, lang_id) = match parse_locale(lang) {
            Ok(id) => (id.to_string(), id),
            Err(_) => {
                i18n_log!(
                    error,
                    "Failed to parse language identifier '{}', falling back to '{}'",
                    lang,
                    DEFAULT_LOCALE
                );
                let fallback_id: LanguageIdentifier = DEFAULT_LOCALE
                    .parse()
                    .expect("DEFAULT_LOCALE must be a valid LanguageIdentifier");
                (DEFAULT_LOCALE.to_string(), fallback_id)
            }
        };

        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        Self::insert_resource_locked(&mut state, key, lang_id, resource);
    }

    /// Strictly parses and registers an FTL resource string for `lang`.
    ///
    /// Unlike [`Self::register_resource`], returns an explicit [`I18nError`] on invalid BCP-47 tags
    /// or FTL syntax errors without mutating any registered bundle.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::InvalidLocale`] if `lang` is not a valid BCP-47 identifier, or
    /// [`I18nError::Parse`] if the FTL parser reports any syntax error.
    pub fn try_register_resource(&self, lang: &str, source: impl Into<String>) -> Result<()> {
        let lang_id = parse_locale(lang)?;
        let canonical = lang_id.to_string();
        let resource = FluentResource::try_new(source.into()).map_err(|(_, errors)| I18nError::Parse {
            locale: canonical.clone(),
            errors: errors.into_iter().map(|e| format!("{e:?}")).collect(),
        })?;

        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        Self::insert_resource_locked(&mut state, canonical, lang_id, resource);
        Ok(())
    }

    /// Registers multiple FTL source strings for `lang` under a single write lock.
    pub fn register_resources<I, S>(&self, lang: &str, sources: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let (key, lang_id) = match parse_locale(lang) {
            Ok(id) => (id.to_string(), id),
            Err(_) => {
                i18n_log!(
                    error,
                    "Failed to parse language identifier '{}', falling back to '{}'",
                    lang,
                    DEFAULT_LOCALE
                );
                let fallback_id: LanguageIdentifier = DEFAULT_LOCALE
                    .parse()
                    .expect("DEFAULT_LOCALE must be a valid LanguageIdentifier");
                (DEFAULT_LOCALE.to_string(), fallback_id)
            }
        };

        let parsed: Vec<FluentResource> = sources
            .into_iter()
            .map(|src| match FluentResource::try_new(src.into()) {
                Ok(res) => res,
                Err((res, _errors)) => {
                    i18n_log!(
                        error,
                        "Syntax errors encountered while parsing FTL resource for locale '{}': {:?}",
                        key,
                        _errors
                    );
                    res
                }
            })
            .collect();

        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        for resource in parsed {
            Self::insert_resource_locked(&mut state, key.clone(), lang_id.clone(), resource);
        }
    }

    /// Reads an `.ftl` file from disk ([`Path`]) and strictly registers it under `lang`.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::Io`] if the file cannot be read, [`I18nError::InvalidLocale`] if `lang`
    /// is invalid, or [`I18nError::Parse`] if the file contains FTL syntax errors.
    pub fn load_file(&self, lang: &str, path: impl AsRef<Path>) -> Result<()> {
        let path_ref = path.as_ref();
        let content = std::fs::read_to_string(path_ref).map_err(|source| I18nError::Io {
            path: path_ref.to_path_buf(),
            source,
        })?;
        self.try_register_resource(lang, content)
    }

    /// Loads all `.ftl` translation files from a standard locale directory tree (`dir/<locale>/*.ftl`).
    ///
    /// Subdirectory names are parsed as BCP-47 locale identifiers (e.g., `en-US/`, `ru-RU/`).
    /// Files and directories are processed in deterministic sorted order, returning the total
    /// number ([`usize`]) of `.ftl` files loaded.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::InvalidDirectory`] if `dir` ([`Path`]) is not an existing directory,
    /// [`I18nError::Io`] on filesystem read failures, or [`I18nError::InvalidLocale`] /
    /// [`I18nError::Parse`] on invalid subdirectory names or FTL syntax errors.
    pub fn load_dir(&self, dir: impl AsRef<Path>) -> Result<usize> {
        let dir_ref = dir.as_ref();
        if !dir_ref.is_dir() {
            return Err(I18nError::InvalidDirectory(dir_ref.to_path_buf()));
        }

        let mut locale_dirs = Vec::new();
        let entries = std::fs::read_dir(dir_ref).map_err(|source| I18nError::Io {
            path: dir_ref.to_path_buf(),
            source,
        })?;

        for entry_res in entries {
            let entry = entry_res.map_err(|source| I18nError::Io {
                path: dir_ref.to_path_buf(),
                source,
            })?;
            let path = entry.path();
            if path.is_dir() {
                locale_dirs.push(path);
            }
        }
        locale_dirs.sort();

        let mut loaded_count = 0_usize;
        for locale_dir in locale_dirs {
            let Some(locale_name) = locale_dir.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            // Validate locale directory tag before reading files inside it
            let _ = parse_locale(locale_name)?;

            let mut ftl_files = Vec::new();
            let sub_entries = std::fs::read_dir(&locale_dir).map_err(|source| I18nError::Io {
                path: locale_dir.clone(),
                source,
            })?;
            for sub_res in sub_entries {
                let sub = sub_res.map_err(|source| I18nError::Io {
                    path: locale_dir.clone(),
                    source,
                })?;
                let file_path = sub.path();
                if file_path.is_file()
                    && file_path.extension().and_then(|e| e.to_str()) == Some("ftl")
                {
                    ftl_files.push(file_path);
                }
            }
            ftl_files.sort();

            for ftl_path in ftl_files {
                self.load_file(locale_name, &ftl_path)?;
                loaded_count += 1;
            }
        }

        Ok(loaded_count)
    }

    /// Removes the compiled bundle for `lang` (canonicalized via BCP-47), returning `true` ([`bool`]) if it existed.
    pub fn remove_locale(&self, lang: &str) -> bool {
        let key = normalize_locale(lang).unwrap_or_else(|| lang.trim().to_string());
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.bundles.remove(&key).is_some()
    }

    /// Removes all registered locale bundles from this engine while preserving configuration and custom functions.
    pub fn clear(&self) {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.bundles.clear();
    }

    /// Resolves the active locale tag using the 5-tier resolution hierarchy:
    /// `thread_local` -> `tokio task_local` -> `engine global_locale` -> `sys-locale` -> fallback/default (`"en"`).
    pub fn current_locale(&self) -> String {
        if let Some(tl) = current_thread_locale() {
            return normalize_locale(&tl).unwrap_or(tl);
        }
        if let Some(task_loc) = current_task_locale() {
            return normalize_locale(&task_loc).unwrap_or(task_loc);
        }

        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        if let Some(global) = &state.global_locale {
            return global.clone();
        }
        drop(state);

        if let Some(os_loc) = system_locale() {
            return os_loc;
        }

        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state
            .fallback_locales
            .first()
            .cloned()
            .unwrap_or_else(|| DEFAULT_LOCALE.to_string())
    }

    /// Returns a sorted [`Vec`]<[`String`]> of all canonical locale tags currently registered in this engine.
    pub fn available_locales(&self) -> Vec<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state.bundles.keys().cloned().collect()
    }

    /// Returns the configured fallback locale chain in priority order.
    pub fn fallback_locales(&self) -> Vec<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state.fallback_locales.clone()
    }

    /// Returns `true` if `key` (supports `"msg"` or `"msg.attr"`) exists in the active locale or its fallback chain.
    pub fn has_key(&self, key: &str) -> bool {
        let active = self.current_locale();
        self.has_key_in(&active, key)
    }

    /// Returns `true` if `key` (supports `"msg"` or `"msg.attr"`) exists in the specified `locale` bundle (or its same-language variants).
    pub fn has_key_in(&self, locale: &str, key: &str) -> bool {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let chain = build_candidate_chain(locale, &[], &state.bundles);
        let (msg_id, attr_opt) = split_key_attr(key);

        for candidate in chain {
            if let Some(entry) = state.bundles.get(&candidate)
                && let Some(msg) = entry.bundle.get_message(msg_id)
            {
                let exists = match attr_opt {
                    Some(attr) => msg.get_attribute(attr).is_some(),
                    None => msg.value().is_some(),
                };
                if exists {
                    return true;
                }
            }
        }
        false
    }

    /// Returns the full sorted [`BTreeSet`]<[`String`]> of message and `message.attribute` keys registered for `locale`.
    pub fn keys_in(&self, locale: &str) -> BTreeSet<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let key = normalize_locale(locale).unwrap_or_else(|| locale.trim().to_string());
        if let Some(entry) = state.bundles.get(&key) {
            return entry.keys.clone();
        }
        // Also support lookup via primary tag (e.g., "ru" finding "ru-RU")
        let chain = build_candidate_chain(locale, &[], &state.bundles);
        chain
            .first()
            .and_then(|first| state.bundles.get(first))
            .map(|entry| entry.keys.clone())
            .unwrap_or_default()
    }

    /// Audits translation parity by returning a [`Vec`]<[`String`]> of every key present in `reference_locale` that is absent from `target_locale`.
    ///
    /// Useful in CI/unit tests to guarantee 100% translation key parity across all supported languages.
    pub fn missing_keys(&self, reference_locale: &str, target_locale: &str) -> Vec<String> {
        let ref_keys = self.keys_in(reference_locale);
        let target_keys = self.keys_in(target_locale);
        ref_keys.difference(&target_keys).cloned().collect()
    }

    /// Attempts to translate `key` (supports `"msg"` or `"msg.attr"`) in the currently active locale chain.
    ///
    /// Returns [`None`] if the key cannot be resolved in any candidate or fallback bundle.
    pub fn try_translate(&self, key: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
        let locale = self.current_locale();
        self.try_translate_in(&locale, key, args)
    }

    /// Attempts to translate `key` (supports `"msg"` or `"msg.attr"`) starting from `locale` and walking fallbacks.
    pub fn try_translate_in(
        &self,
        locale: &str,
        key: &str,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<String> {
        let (msg_id, attr_opt) = split_key_attr(key);
        match attr_opt {
            Some(attr) => self.try_translate_attr_in(locale, msg_id, attr, args),
            None => self.try_resolve_pattern(locale, msg_id, None, args),
        }
    }

    /// Attempts to translate attribute `attr` of message `key` in the currently active locale chain.
    pub fn try_translate_attr(
        &self,
        key: &str,
        attr: &str,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<String> {
        let locale = self.current_locale();
        self.try_translate_attr_in(&locale, key, attr, args)
    }

    /// Attempts to translate attribute `attr` of message `key` starting from `locale` and walking fallbacks.
    pub fn try_translate_attr_in(
        &self,
        locale: &str,
        key: &str,
        attr: &str,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<String> {
        self.try_resolve_pattern(locale, key, Some(attr), args)
    }

    /// Translates `key` (supports `"msg"` or `"msg.attr"`) in the active locale, applying [`MissingKeyPolicy`] if absent.
    pub fn translate(&self, key: &str, args: Option<&FluentArgs<'_>>) -> String {
        let locale = self.current_locale();
        self.translate_in(&locale, key, args)
    }

    /// Translates `key` (supports `"msg"` or `"msg.attr"`) in `locale`, applying [`MissingKeyPolicy`] if absent.
    pub fn translate_in(&self, locale: &str, key: &str, args: Option<&FluentArgs<'_>>) -> String {
        if let Some(text) = self.try_translate_in(locale, key, args) {
            return text;
        }
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        state.missing_key_policy.format_missing(key)
    }

    /// Translates attribute `attr` of message `key` in the active locale, applying [`MissingKeyPolicy`] if absent.
    pub fn translate_attr(&self, key: &str, attr: &str, args: Option<&FluentArgs<'_>>) -> String {
        let locale = self.current_locale();
        self.translate_attr_in(&locale, key, attr, args)
    }

    /// Translates attribute `attr` of message `key` in `locale`, applying [`MissingKeyPolicy`] if absent.
    pub fn translate_attr_in(
        &self,
        locale: &str,
        key: &str,
        attr: &str,
        args: Option<&FluentArgs<'_>>,
    ) -> String {
        if let Some(text) = self.try_translate_attr_in(locale, key, attr, args) {
            return text;
        }
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let label = format!("{key}.{attr}");
        state.missing_key_policy.format_missing(&label)
    }

    /// Internal shared helper inserting a parsed `FluentResource` into `state.bundles`.
    fn insert_resource_locked(
        state: &mut EngineState,
        key: String,
        lang_id: LanguageIdentifier,
        resource: FluentResource,
    ) {
        let extracted_keys = extract_resource_keys(&resource);

        if let Some(existing) = state.bundles.get_mut(&key) {
            // Merge new keys into the existing bundle, overriding duplicates cleanly
            existing.bundle.add_resource_overriding(resource);
            existing.keys.extend(extracted_keys);
            return;
        }

        let mut bundle = FluentBundle::new_concurrent(vec![lang_id]);
        bundle.set_use_isolating(state.use_isolating);

        for (fn_name, func) in &state.functions {
            let f = Arc::clone(func);
            let _ = bundle.add_function(fn_name, move |args, named| f(args, named));
        }

        if let Err(errors) = bundle.add_resource(resource) {
            for _err in errors {
                i18n_log!(
                    warn,
                    "Duplicate or conflicting localization key in FTL bundle '{}': {:?}",
                    key,
                    _err
                );
            }
        }

        state.bundles.insert(
            key,
            LocaleEntry {
                bundle,
                keys: extracted_keys,
            },
        );
    }

    /// Core lookup routine walking the candidate locale chain for either a message value or attribute.
    fn try_resolve_pattern(
        &self,
        locale: &str,
        key: &str,
        attr: Option<&str>,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<String> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let chain = build_candidate_chain(locale, &state.fallback_locales, &state.bundles);

        for candidate in chain {
            let Some(entry) = state.bundles.get(&candidate) else {
                continue;
            };
            let Some(msg) = entry.bundle.get_message(key) else {
                continue;
            };
            let pattern = match attr {
                Some(attr_name) => msg.get_attribute(attr_name).map(|a| a.value()),
                None => msg.value(),
            };
            let Some(pat) = pattern else {
                continue;
            };

            let mut errors = Vec::new();
            let formatted = entry.bundle.format_pattern(pat, args, &mut errors);
            if !errors.is_empty() {
                i18n_log!(
                    warn,
                    "Formatting errors for key '{}' in locale '{}': {:?}",
                    key,
                    candidate,
                    errors
                );
            }

            if state.unescape_newlines && formatted.contains("\\n") {
                return Some(formatted.replace("\\n", "\n"));
            }
            return Some(formatted.into_owned());
        }

        None
    }
}

/// Splits `"msg-id.attr"` into `("msg-id", Some("attr"))`, or returns `(key, None)`.
fn split_key_attr(key: &str) -> (&str, Option<&str>) {
    match key.split_once('.') {
        Some((msg, attr)) if !msg.is_empty() && !attr.is_empty() => (msg, Some(attr)),
        _ => (key, None),
    }
}

/// Extracts all message IDs (if they have a value) and `msg.attr` entries from a [`FluentResource`].
fn extract_resource_keys(resource: &FluentResource) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for entry in resource.entries() {
        if let Entry::Message(msg) = entry {
            let id = msg.id.name;
            if msg.value.is_some() {
                keys.insert(id.to_string());
            }
            for attr in &msg.attributes {
                keys.insert(format!("{}.{}", id, attr.id.name));
            }
        }
    }
    keys
}
