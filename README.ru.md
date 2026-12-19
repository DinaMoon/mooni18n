# MoonI18n 🌍

<div align="center">

[![Crates.io](https://img.shields.io/crates/v/mooni18n.svg?style=flat-square)](https://crates.io/crates/mooni18n)
[![Documentation](https://docs.rs/mooni18n/badge.svg?style=flat-square)](https://docs.rs/mooni18n)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg?style=flat-square)](LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange.svg?style=flat-square)](https://www.rust-lang.org)

[English](README.md) | **Русский**

Потокобезопасный, эргономичный движок интернационализации (`i18n`) и локализации (`l10n`) на базе **Project Fluent** с многоуровневым определением локали, цепочками фолбэков BCP-47, типизированной плюрализацией CLDR и sync/async областями видимости.

</div>

---

## 📑 Оглавление

- [Обзор](#-обзор)
- [Ключевые возможности](#-ключевые-возможности)
- [Установка](#-установка)
- [Быстрый старт](#-быстрый-старт)
- [Ключевые концепции](#-ключевые-концепции)
  - [1. Многоуровневая иерархия определения локали](#1-многоуровневая-иерархия-определения-локали)
  - [2. Нормализация BCP-47 и цепочки фолбэков](#2-нормализация-bcp-47-и-цепочки-фолбэков)
  - [3. Типизированные аргументы и плюрализация CLDR](#3-типизированные-аргументы-и-плюрализация-cldr)
  - [4. Атрибуты сообщений и точечный синтаксис](#4-атрибуты-сообщений-и-точечный-синтаксис)
  - [5. Синхронная и асинхронная изоляция локали](#5-синхронная-и-асинхронная-изоляция-локали)
  - [6. Изолированные движки, загрузка директорий и аудит паритета](#6-изолированные-движки-загрузка-директорий-и-аудит-паритета)
  - [7. Пользовательские функции Fluent и политики отсутствующих ключей](#7-пользовательские-функции-fluent-и-политики-отсутствующих-ключей)
- [Флаги компиляции (Features)](#-флаги-компиляции-features)
- [Лицензия](#-лицензия)

---

## 🌟 Обзор

`mooni18n` оборачивает **Project Fluent** (`fluent`, `fluent-syntax`, `intl-memoizer`, `unic-langid`) в чистый, безопасный (`#![forbid(unsafe_code)]`) и потокобезопасный движок локализации. Крейт полностью устраняет рутину при работе с переводами в многомодульных проектах Rust: сторонние библиотеки и бинарники могут регистрировать свои `.ftl`-словари в общем глобальном реестре или создавать полностью изолированные экземпляры `I18nEngine`.

---

## ⚡ Ключевые возможности

- 🧭 **5-уровневая иерархия локалей:** Синхронный `thread-local` ➡️ Асинхронный `Tokio task-local` ➡️ Глобальное переопределение ➡️ Язык ОС (`sys-locale`) ➡️ Каноническая цепочка фолбэков.
- 🌐 **Умная нормализация BCP-47 и фолбэки:** Автоматическое приведение системных тегов (`ru_ru.UTF-8` → `ru-RU`, `zh_hans_cn` → `zh-Hans-CN`) и поключевой фолбэк (`pt-BR` → `pt` → `en`, `"ru"` ↔ `"ru-RU"`).
- 🔢 **Нативная типизация чисел и плюрализация CLDR:** Макросы (`tr!`, `try_tr!`, `tr_in!`, `tr_attr!`, `tr_with!`) сохраняют числа как `FluentValue::Number` для точных правил множественного числа (`one`, `few`, `many`, `other`), прозрачно поддерживая любые типы с `std::fmt::Display`.
- 🏷️ **Атрибуты сообщений:** Удобный доступ через `tr_attr!("login", "placeholder")` или через точку `tr!("login.placeholder")`.
- 🔒 **Sync & Async изоляция:** Защищённый от паник стек `with_thread_locale` для синхронного кода/тестов и `with_task_locale` / `TASK_LOCALE` для конкурентных задач Tokio.
- 📂 **Загрузка директорий и аудит паритета:** `load_dir("locales")` автоматически загружает дерево `<locale>/*.ftl`, а `missing_keys("en-US", "ru-RU")` находит забытые переводы в тестах и CI.
- 🚫 **Подавление BiDi-маркеров:** По умолчанию отключает невидимые символы `\u{2068}` / `\u{2069}` (`use_isolating = false`), чтобы не ломать Markdown, JSON, HTML и URL.
- 🧩 **Лёгкий граф зависимостей:** `tokio`, `sys-locale` и `log` вынесены в опциональные фичи и легко отключаются через `--no-default-features`.

---

## 📦 Установка

Добавьте `mooni18n` в ваш `Cargo.toml`:

```toml
[dependencies]
mooni18n = "0.1"
```

Для минимальной сборки без `tokio`, `sys-locale` и `log`:

```toml
[dependencies]
mooni18n = { version = "0.1", default-features = false }
```

---

## 🚀 Быстрый старт

```rust
use mooni18n::{register_resource, set_global_locale, tr};

fn main() {
    register_resource(
        "en-US",
        "files-deleted = Deleted {$count ->\n    [one] {$count} file\n   *[other] {$count} files\n}.",
    );
    register_resource(
        "ru-RU",
        "files-deleted = Удалено {$count ->\n    [one] {$count} файл\n    [few] {$count} файла\n    [many] {$count} файлов\n   *[other] {$count} файла\n}.",
    );

    set_global_locale("en");
    assert_eq!(tr!("files-deleted", "count" => 1), "Deleted 1 file.");
    assert_eq!(tr!("files-deleted", "count" => 5), "Deleted 5 files.");

    set_global_locale("ru");
    assert_eq!(tr!("files-deleted", "count" => 2), "Удалено 2 файла.");
    assert_eq!(tr!("files-deleted", "count" => 5), "Удалено 5 файлов.");
}
```

---

## 🧠 Ключевые концепции

### 1. Многоуровневая иерархия определения локали

```text
1. Синхронный Thread-Local контекст (with_thread_locale)
                   │
                   ▼ (если не задан)
2. Асинхронный Tokio Task-Local контекст (with_task_locale / TASK_LOCALE)
                   │
                   ▼ (если не задан)
3. Глобальное переопределение (set_global_locale / I18nEngine::set_locale)
                   │
                   ▼ (если не задано)
4. Региональные настройки ОС (sys-locale)
                   │
                   ▼ (если не определены или не поддерживаются)
5. Каноническая цепочка фолбэков (например, "pt-BR" -> "pt" -> "en")
```

### 2. Нормализация BCP-47 и цепочки фолбэков

`mooni18n` автоматически очищает системные теги (`"ru_RU.UTF-8"` → `"ru-RU"`) и строит детерминированную цепочку кандидатов для каждого ключа:
- Точный тег (`"pt-BR"`) ➡️ Скрипт (`"zh-Hans"`) ➡️ Базовый язык (`"pt"`) ➡️ Зарегистрированные региональные варианты (`"ru"` находит `"ru-RU"`) ➡️ Цепочка фолбэков (`["en"]`).

### 3. Типизированные аргументы и плюрализация CLDR

Числовые примитивы (`i8`..`i128`, `u8`..`u128`, `isize`, `usize`, `f32`, `f64`, включая нетипизированные литералы вроде `1` или `5`) преобразуются в `FluentValue::Number`, а пути (`path.display()`), ошибки и пользовательские типы прозрачно форматируются через `std::fmt::Display`:

```rust
let msg = mooni18n::tr!(
    "mcp-err-env-file",
    "path" => path.display(),
    "error" => err
);
```

### 4. Атрибуты сообщений и точечный синтаксис

```rust
mooni18n::register_resource("en", "search = Search\n    .placeholder = Find {$topic}...");

// Оба способа эквивалентны:
assert_eq!(mooni18n::tr_attr!("search", "placeholder", "topic" => "anime"), "Find anime...");
assert_eq!(mooni18n::tr!("search.placeholder", "topic" => "anime"), "Find anime...");
```

### 5. Синхронная и асинхронная изоляция локали

```rust
use mooni18n::{tr, with_thread_locale};

// Синхронный контекст с защитой от паник
let ru_text = with_thread_locale("ru", || tr!("hello"));

// Асинхронный контекст Tokio (фича `tokio`)
# async fn example() {
let (en, ru) = tokio::join!(
    mooni18n::with_task_locale("en", async { tr!("hello") }),
    mooni18n::with_task_locale("ru", async { tr!("hello") }),
);
# }
```

### 6. Изолированные движки, загрузка директорий и аудит паритета

```rust
use mooni18n::{I18nEngine, tr_with};

let engine = I18nEngine::builder()
    .with_default_locale("en-US")
    .with_fallback_locales(["en-US"])
    .build();

engine.load_dir("locales")?; // загружает locales/<lang>/*.ftl
let missing_in_ru = engine.missing_keys("en-US", "ru-RU");
assert!(missing_in_ru.is_empty(), "Отсутствующие ключи: {missing_in_ru:?}");

let text = tr_with!(engine, "welcome", "user" => "Dina");
```

### 7. Пользовательские функции Fluent и политики отсутствующих ключей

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

## 🚩 Флаги компиляции (Features)

| Флаг | Описание | По умолчанию |
| :--- | :--- | :---: |
| `tokio` | Включает асинхронную изоляцию локали по задачам Tokio (`TASK_LOCALE` и `with_task_locale`). | **Включён** |
| `sys-locale` | Включает автоматическое определение системной локали ОС через `sys-locale`. | **Включён** |
| `log` | Включает диагностическое логирование `log::warn!` / `log::error!` при ошибках разбора или форматирования FTL. | **Включён** |

---

## 📄 Лицензия

Лицензируется по вашему выбору под:

- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE) или <http://www.apache.org/licenses/LICENSE-2.0>)
- **MIT license** ([LICENSE-MIT](LICENSE-MIT) или <http://opensource.org/licenses/MIT>)
