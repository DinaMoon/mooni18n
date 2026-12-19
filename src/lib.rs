//! # MoonI18n 🌍
//!
//! A thread-safe, ergonomic **Project Fluent** internationalization (`i18n`) and localization (`l10n`)
//! engine for Rust libraries, CLI tools, and asynchronous microservices.
//!
//! Provides both an instantiable [`I18nEngine`] for isolated contexts and a shared process-wide
//! [`registry`] so multi-crate workspaces can seamlessly contribute translation bundles into a single
//! unified lookup pool.
//!
//! ---
//!
//! ## 🚀 Quick Start
//!
//! ```rust
//! use mooni18n::{register_resource, set_global_locale, tr};
//!
//! register_resource("en-US", "items-found = Found {$count ->\n    [one] {$count} item\n   *[other] {$count} items\n}.");
//! register_resource("ru-RU", "items-found = Naydeno {$count} elementov.");
//!
//! set_global_locale("en");
//! assert_eq!(tr!("items-found", "count" => 1), "Found 1 item.");
//! assert_eq!(tr!("items-found", "count" => 5), "Found 5 items.");
//!
//! set_global_locale("ru");
//! assert_eq!(tr!("items-found", "count" => 5), "Naydeno 5 elementov.");
//! ```
//!
//! ---
//!
//! ## 🧭 Multi-Tier Locale Resolution Hierarchy
//!
//! When resolving a translation key, `mooni18n` queries five priority tiers in descending order:
//!
//! ```text
//! 1. Synchronous Thread-Local Scope (with_thread_locale)  <-- Panic-safe stackable sync override
//!                    │
//!                    ▼ (if absent)
//! 2. Async Tokio Task-Local Scope (with_task_locale)    <-- Isolated per async task (feature `tokio`)
//!                    │
//!                    ▼ (if absent)
//! 3. Global / Engine Locale Override (set_global_locale) <-- Process or engine-wide setting
//!                    │
//!                    ▼ (if absent)
//! 4. Host OS Regional Locale (sys-locale)               <-- Discovered from OS (feature `sys-locale`)
//!                    │
//!                    ▼ (if absent or unsupported)
//! 5. Canonical Fallback Chain (e.g. "pt-BR" -> "pt" -> "en")
//! ```
//!
//! ---
//!
//! ## 🚫 Unicode BiDi Isolation Suppression
//!
//! By default, Project Fluent inserts invisible Unicode directional isolation marks (`\u{2068}` and `\u{2069}`)
//! around interpolated variables. While helpful in mixed-script desktop GUIs, they corrupt Markdown syntax,
//! break JSON/HTML payloads, and invalidate URLs. `mooni18n` disables isolation by default
//! (`use_isolating = false`), and allows toggling it at any time via [`I18nEngine::set_use_isolating`].
//!
//! ---
//!
//! ## 🧩 Feature Flags
//!
//! | Feature | Description | Default |
//! | :--- | :--- | :---: |
//! | `tokio` | Enables async Tokio task-local scoping (`TASK_LOCALE` and `with_task_locale`). | **Enabled** |
//! | `sys-locale` | Enables automatic host OS locale detection via `sys-locale`. | **Enabled** |
//! | `log` | Emits `log::warn!` / `log::error!` diagnostics for FTL syntax and formatting issues. | **Enabled** |
//!
//! ---
//!
//! ## 🗺️ Module Overview
//!
//! - [`args`]: Typed argument conversion ([`IntoFluentValue`]) preserving numbers for CLDR pluralization;
//! - [`engine`]: Core [`I18nEngine`], [`I18nBuilder`], and [`MissingKeyPolicy`];
//! - [`error`]: Centralized [`I18nError`] enum and [`Result`] alias;
//! - [`locale`]: BCP-47 parsing, canonical normalization, and candidate fallback chain generation;
//! - [`registry`]: Process-wide singleton [`I18nEngine`] and ergonomic free functions;
//! - [`scope`]: Synchronous thread-local and optional asynchronous Tokio task-local scoping.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

pub mod args;
pub mod engine;
pub mod error;
pub mod locale;
pub mod registry;
pub mod scope;

// Re-exports of core Fluent types for downstream macros and callers
pub use fluent::{FluentArgs, FluentValue, fluent_args};
pub use unic_langid::LanguageIdentifier;

// Re-exports of primary mooni18n types and functions
pub use args::IntoFluentValue;
pub use engine::{FluentFunction, I18nBuilder, I18nEngine, MissingKeyPolicy};
pub use error::{I18nError, Result};
pub use locale::{DEFAULT_LOCALE, normalize_language_code, normalize_locale, parse_locale, system_locale};
pub use registry::{
    available_locales, clear_global_locale, current_locale, global, has_key, has_key_in, load_dir,
    load_file, missing_keys, register_function, register_resource, register_resources,
    set_fallback_locale, set_fallback_locales, set_global_locale, set_missing_key_policy,
    translate, translate_attr, translate_in, try_register_resource, try_translate,
    try_translate_attr, try_translate_in,
};
pub use scope::with_thread_locale;

#[cfg(feature = "tokio")]
pub use scope::{TASK_LOCALE, with_task_locale};

/// Builds [`FluentArgs`] from `$name => $val` pairs using autoref specialization so numeric
/// primitives remain [`FluentValue::Number`] while arbitrary [`std::fmt::Display`] types still work.
#[doc(hidden)]
#[macro_export]
macro_rules! __build_fluent_args {
    ($($name:expr => $val:expr),+ $(,)?) => {{
        #[allow(unused_imports)]
        use $crate::args::{__DisplayFluentArg as _, __NativeFluentArg as _};
        let mut args = $crate::FluentArgs::new();
        $(
            let __arg_val = &$val;
            args.set($name, (&$crate::args::__ArgTag(__arg_val)).__to_fluent_value());
        )+
        args
    }};
}

/// Translates and formats a localized message from the global [`registry`].
///
/// Supports both plain message keys (`"err-network"`) and dot-separated message attributes
/// (`"login-input.placeholder"`). Numeric arguments preserve CLDR pluralization semantics while
/// any [`std::fmt::Display`] type is accepted seamlessly.
///
/// # Examples
///
/// ```rust
/// use mooni18n::{register_resource, tr};
///
/// register_resource("en", "hello-user = Hello, {$name} (#{$id})!");
/// let msg = tr!("hello-user", "name" => "Alice", "id" => 42);
/// assert_eq!(msg, "Hello, Alice (#42)!");
/// ```
#[macro_export]
macro_rules! tr {
    ($key:expr $(,)?) => {
        $crate::registry::translate($key, ::core::option::Option::None)
    };
    ($key:expr, $($name:expr => $val:expr),+ $(,)?) => {{
        let args = $crate::__build_fluent_args!($($name => $val),+);
        $crate::registry::translate($key, ::core::option::Option::Some(&args))
    }};
}

/// Attempts to translate a localized message from the global [`registry`], returning [`Option`]<[`String`]>.
///
/// Returns [`None`] instead of a fallback placeholder when `key` is absent across all bundles.
///
/// # Example
///
/// ```rust
/// use mooni18n::{register_resource, try_tr};
///
/// register_resource("en", "opt-key = Present");
/// assert_eq!(try_tr!("opt-key"), Some("Present".to_string()));
/// assert_eq!(try_tr!("definitely-missing-key"), None);
/// ```
#[macro_export]
macro_rules! try_tr {
    ($key:expr $(,)?) => {
        $crate::registry::try_translate($key, ::core::option::Option::None)
    };
    ($key:expr, $($name:expr => $val:expr),+ $(,)?) => {{
        let args = $crate::__build_fluent_args!($($name => $val),+);
        $crate::registry::try_translate($key, ::core::option::Option::Some(&args))
    }};
}

/// Translates a localized message in an explicit `locale` on the global [`registry`] without altering thread/global state.
///
/// # Example
///
/// ```rust
/// use mooni18n::{register_resource, tr_in};
///
/// register_resource("en", "bye = Goodbye, {$name}!");
/// register_resource("es", "bye = Adios, {$name}!");
/// assert_eq!(tr_in!("es", "bye", "name" => "Bob"), "Adios, Bob!");
/// ```
#[macro_export]
macro_rules! tr_in {
    ($locale:expr, $key:expr $(,)?) => {
        $crate::registry::translate_in($locale, $key, ::core::option::Option::None)
    };
    ($locale:expr, $key:expr, $($name:expr => $val:expr),+ $(,)?) => {{
        let args = $crate::__build_fluent_args!($($name => $val),+);
        $crate::registry::translate_in($locale, $key, ::core::option::Option::Some(&args))
    }};
}

/// Translates a Fluent message attribute (`key.attr`) on the global [`registry`].
///
/// # Example
///
/// ```rust
/// use mooni18n::{register_resource, tr_attr};
///
/// register_resource("en", "search-box = Search\n    .placeholder = Type {$hint}...");
/// assert_eq!(tr_attr!("search-box", "placeholder", "hint" => "anime"), "Type anime...");
/// ```
#[macro_export]
macro_rules! tr_attr {
    ($key:expr, $attr:expr $(,)?) => {
        $crate::registry::translate_attr($key, $attr, ::core::option::Option::None)
    };
    ($key:expr, $attr:expr, $($name:expr => $val:expr),+ $(,)?) => {{
        let args = $crate::__build_fluent_args!($($name => $val),+);
        $crate::registry::translate_attr($key, $attr, ::core::option::Option::Some(&args))
    }};
}

/// Translates a localized message using an explicit [`I18nEngine`] instance.
///
/// # Example
///
/// ```rust
/// use mooni18n::{I18nEngine, tr_with};
///
/// let engine = I18nEngine::builder()
///     .with_default_locale("en")
///     .with_resource("en", "ping = Pong #{$n}")
///     .build();
///
/// assert_eq!(tr_with!(engine, "ping", "n" => 7), "Pong #7");
/// ```
#[macro_export]
macro_rules! tr_with {
    ($engine:expr, $key:expr $(,)?) => {
        $engine.translate($key, ::core::option::Option::None)
    };
    ($engine:expr, $key:expr, $($name:expr => $val:expr),+ $(,)?) => {{
        let args = $crate::__build_fluent_args!($($name => $val),+);
        $engine.translate($key, ::core::option::Option::Some(&args))
    }};
}
