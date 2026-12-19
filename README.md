# MoonI18n 🌍

<div align="center">

[![Crates.io](https://img.shields.io/crates/v/mooni18n.svg?style=flat-square)](https://crates.io/crates/mooni18n)
[![Documentation](https://docs.rs/mooni18n/badge.svg?style=flat-square)](https://docs.rs/mooni18n)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg?style=flat-square)](LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange.svg?style=flat-square)](https://www.rust-lang.org)

**English** | [Русский](README.ru.md)

A thread-safe, ergonomic **Project Fluent** internationalization (`i18n`) and localization (`l10n`) engine with multi-tier locale resolution, BCP-47 fallback chains, typed CLDR pluralization, and sync/async scoping.

</div>

---

## 📑 Table of Contents

- [Overview](#-overview)
- [Key Features](#-key-features)
- [Installation](#-installation)
- [Quick Start](#-quick-start)
- [Core Concepts](#-core-concepts)
  - [1. Multi-Tier Locale Resolution](#1-multi-tier-locale-resolution)
  - [2. BCP-47 Normalization & Fallback Chains](#2-bcp-47-normalization--fallback-chains)
  - [3. Typed Arguments & CLDR Pluralization](#3-typed-arguments--cldr-pluralization)
  - [4. Message Attributes & Dot Syntax](#4-message-attributes--dot-syntax)
  - [5. Sync & Async Scoped Locales](#5-sync--async-scoped-locales)
  - [6. Isolated Engines, Directory Loading & Parity Auditing](#6-isolated-engines-directory-loading--parity-auditing)
  - [7. Custom Fluent Functions & Missing Key Policies](#7-custom-fluent-functions--missing-key-policies)
- [Feature Flags](#-feature-flags)
- [License](#-license)

---

## 🌟 Overview

`mooni18n` wraps Mozilla's **Project Fluent** (`fluent`, `fluent-syntax`, `intl-memoizer`, `unic-langid`) into a clean, `#![forbid(unsafe_code)]`, thread-safe localization engine. It eliminates recurring i18n boilerplate across multi-crate Rust workspaces: downstream libraries and binaries can register their own `.ftl` bundles into a unified global registry or spin up isolated `I18nEngine` instances with zero global state.

---

## ⚡ Key Features

- 🧭 **5-Tier Locale Resolution:** Thread-local sync scope ➡️ Tokio task-local async scope ➡️ Engine/global override ➡️ Host OS locale (`sys-locale`) ➡️ Canonical fallback chain.
- 🌐 **Full BCP-47 Fallback Chains:** Automatic tag normalization (`ru_ru.UTF-8` → `ru-RU`, `zh_hans_cn` → `zh-Hans-CN`) and smart per-key fallback (`pt-BR` → `pt` → `en`, `"ru"` ↔ `"ru-RU"`).
- 🔢 **Native Typed Arguments & CLDR Plurals:** Macros (`tr!`, `try_tr!`, `tr_in!`, `tr_attr!`, `tr_with!`) preserve numbers as `FluentValue::Number` for full CLDR plural rules (`one`, `few`, `many`, `other`) while supporting any `std::fmt::Display` type.
- 🏷️ **Message Attributes:** First-class support via `tr_attr!("login", "placeholder")` and dot syntax `tr!("login.placeholder")`.
- 🔒 **Sync & Async Isolation:** Panic-safe stackable `with_thread_locale` for sync code/tests and `with_task_locale` / `TASK_LOCALE` for concurrent Tokio tasks.
- 📂 **Directory Loading & Parity Auditing:** `load_dir("locales")` auto-discovers `<locale>/*.ftl` trees; `missing_keys("en-US", "ru-RU")` catches missing translations in CI.
- 🚫 **BiDi Isolation Suppression:** Disables Fluent's invisible `\u{2068}` / `\u{2069}` markers by default so Markdown, JSON, HTML, and URLs stay clean.
- 🧩 **Minimal Dependencies:** `tokio`, `sys-locale`, and `log` are optional Cargo features and can be disabled cleanly with `--no-default-features`.

---

## 📦 Installation

Add `mooni18n` to your `Cargo.toml`:

```toml
[dependencies]
mooni18n = "0.1"
```

For minimal environments without `tokio`, `sys-locale`, or `log`:

```toml
[dependencies]
mooni18n = { version = "0.1", default-features = false }
```

---

## 🚀 Quick Start

```rust
use mooni18n::{register_resource, set_global_locale, tr};

fn main() {
    register_resource(
        "en-US",
        "files-deleted = Deleted {$count ->\n    [one] {$count} file\n   *[other] {$count} files\n}.",
    );
    register_resource(
        "ru-RU",
        "files-deleted = Udaleno {$count ->\n    [one] {$count} fayl\n    [few] {$count} fayla\n    [many] {$count} faylov\n   *[other] {$count} fayla\n}.",
    );

    set_global_locale("en");
    assert_eq!(tr!("files-deleted", "count" => 1), "Deleted 1 file.");
    assert_eq!(tr!("files-deleted", "count" => 5), "Deleted 5 files.");

    set_global_locale("ru");
    assert_eq!(tr!("files-deleted", "count" => 2), "Udaleno 2 fayla.");
    assert_eq!(tr!("files-deleted", "count" => 5), "Udaleno 5 faylov.");
}
```

---

## 🧠 Core Concepts

### 1. Multi-Tier Locale Resolution

```text
1. Synchronous Thread-Local Scope (with_thread_locale)
                   │
                   ▼ (if absent)
2. Async Tokio Task-Local Scope (with_task_locale / TASK_LOCALE)
                   │
                   ▼ (if absent)
3. Global / Engine Locale Override (set_global_locale / I18nEngine::set_locale)
                   │
                   ▼ (if absent)
4. Host OS Regional Settings (sys-locale)
                   │
                   ▼ (if absent or unsupported)
5. Canonical Fallback Chain (e.g. "pt-BR" -> "pt" -> "en")
```

### 2. BCP-47 Normalization & Fallback Chains

`mooni18n` normalizes Windows/POSIX tags (`"ru_RU.UTF-8"` → `"ru-RU"`) and builds a deterministic per-key candidate chain:
- Exact tag (e.g. `"pt-BR"`) ➡️ Script tag (`"zh-Hans"`) ➡️ Primary language (`"pt"`) ➡️ Registered regional variants (`"ru"` finds `"ru-RU"`) ➡️ Configured fallback chain (`["en"]`).

### 3. Typed Arguments & CLDR Pluralization

Numeric primitives (`i8`..`i128`, `u8`..`u128`, `isize`, `usize`, `f32`, `f64`, including unsuffixed literals like `1` or `5`) automatically convert into `FluentValue::Number`, while paths (`path.display()`), errors, and custom structs fall back seamlessly to `std::fmt::Display`:

```rust
let msg = mooni18n::tr!(
    "mcp-err-env-file",
    "path" => path.display(),
    "error" => err
);
```

### 4. Message Attributes & Dot Syntax

```rust
mooni18n::register_resource("en", "search = Search\n    .placeholder = Find {$topic}...");

// Both forms are equivalent:
assert_eq!(mooni18n::tr_attr!("search", "placeholder", "topic" => "anime"), "Find anime...");
assert_eq!(mooni18n::tr!("search.placeholder", "topic" => "anime"), "Find anime...");
```

### 5. Sync & Async Scoped Locales

```rust
use mooni18n::{tr, with_thread_locale};

// Synchronous panic-safe scope
let ru_text = with_thread_locale("ru", || tr!("hello"));

// Asynchronous Tokio task-local scope (feature `tokio`)
# async fn example() {
let (en, ru) = tokio::join!(
    mooni18n::with_task_locale("en", async { tr!("hello") }),
    mooni18n::with_task_locale("ru", async { tr!("hello") }),
);
# }
```

### 6. Isolated Engines, Directory Loading & Parity Auditing

```rust
use mooni18n::{I18nEngine, tr_with};

let engine = I18nEngine::builder()
    .with_default_locale("en-US")
    .with_fallback_locales(["en-US"])
    .build();

engine.load_dir("locales")?; // loads locales/<lang>/*.ftl
let missing_in_ru = engine.missing_keys("en-US", "ru-RU");
assert!(missing_in_ru.is_empty(), "Missing Russian keys: {missing_in_ru:?}");

let text = tr_with!(engine, "welcome", "user" => "Dina");
```

### 7. Custom Fluent Functions & Missing Key Policies

```rust
use fluent::FluentValue;
use mooni18n::{I18nEngine, MissingKeyPolicy};

let engine = I18nEngine::builder()
    .with_missing_key_policy(MissingKeyPolicy::RawKey)
    .build();

engine.register_function("UPPER", |args, _| match args.first() {
    Some(FluentValue::String(s)) => FluentValue::String(s.to_uppercase().into()),
    other => other.cloned().unwrap_or(FluentValue::None),
});
```

---

## 🚩 Feature Flags

| Feature | Description | Default |
| :--- | :--- | :---: |
| `tokio` | Enables async Tokio task-local scoping (`TASK_LOCALE` and `with_task_locale`). | **Enabled** |
| `sys-locale` | Enables automatic host OS locale detection via `sys-locale`. | **Enabled** |
| `log` | Emits `log::warn!` / `log::error!` diagnostics on FTL parse and formatting errors. | **Enabled** |

---

## 📄 License

Licensed under either of:

- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- **MIT license** ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.
