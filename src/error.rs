//! Centralized error types for the `mooni18n` localization engine.
//!
//! Defines [`I18nError`] and the convenient [`Result`] type alias used across
//! strict resource parsing, BCP-47 locale validation, and filesystem loading.
//!
//! ### Quick Start
//!
//! ```rust
//! use mooni18n::error::{I18nError, Result};
//! use mooni18n::locale::parse_locale;
//!
//! fn check_tag(tag: &str) -> Result<String> {
//!     let id = parse_locale(tag)?;
//!     Ok(id.to_string())
//! }
//!
//! assert_eq!(check_tag("ru_RU").unwrap(), "ru-RU");
//! assert!(matches!(check_tag("invalid_tag_123456"), Err(I18nError::InvalidLocale { .. })));
//! ```

use std::path::PathBuf;

use thiserror::Error;

/// Primary error type returned by fallible `mooni18n` operations.
#[derive(Debug, Error)]
pub enum I18nError {
    /// Provided BCP-47 language identifier tag is malformed.
    #[error("invalid locale identifier '{tag}': {source}")]
    InvalidLocale {
        /// Original raw language tag [`String`].
        tag: String,
        /// Underlying parser error from [`unic_langid::LanguageIdentifierError`].
        #[source]
        source: unic_langid::LanguageIdentifierError,
    },

    /// One or more FTL syntax errors were encountered while parsing a resource strictly.
    #[error("failed to parse FTL resource for locale '{locale}': {}", errors.join("; "))]
    Parse {
        /// Canonical or requested locale tag [`String`] associated with the resource.
        locale: String,
        /// Human-readable descriptions ([`Vec`]<[`String`]>) of every syntax error reported by the parser.
        errors: Vec<String>,
    },

    /// Standard filesystem I/O failure while reading an `.ftl` file or directory.
    #[error("I/O error at '{}': {source}", path.display())]
    Io {
        /// Filesystem path involved in the failed operation ([`PathBuf`]).
        path: PathBuf,
        /// Underlying [`std::io::Error`].
        #[source]
        source: std::io::Error,
    },

    /// Expected a directory [`PathBuf`] when loading localization files, but found something else.
    #[error("expected directory path at '{}'", .0.display())]
    InvalidDirectory(PathBuf),

    /// Attempted to register a duplicate custom Fluent function in strict mode.
    #[error("custom Fluent function '{name}' is already registered")]
    DuplicateFunction {
        /// Conflicting function identifier [`String`].
        name: String,
    },
}

/// Convenient [`std::result::Result`] alias using [`I18nError`].
pub type Result<T> = std::result::Result<T, I18nError>;
