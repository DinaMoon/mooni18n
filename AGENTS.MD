# AGENTS.MD: Architectural Manifesto & Developer Guide for `mooni18n`

This document is the primary source of context for developers and AI agents working on `mooni18n`.
It defines the project vision, crate layout, technology stack, safety invariants, documentation standards, and testing rules.

---

## 1. Project Concept and Vision

**`mooni18n`** is a thread-safe, zero-unsafe, ergonomic **Project Fluent** internationalization (`i18n`) and localization (`l10n`) engine for Rust libraries, CLI applications, and asynchronous services on **Rust (Edition 2024)**.

### Development Philosophy
- **Idiomatic Safe Rust (`#![forbid(unsafe_code)]`)**: All library and test code strictly forbids `unsafe`.
- **Zero-Overhead Modularity & Optional Features**: Core translation, BCP-47 fallback chains, typed numeric pluralization, and synchronous thread-local scopes work with `--no-default-features`. Asynchronous Tokio task-local scoping (`tokio`), host OS locale discovery (`sys-locale`), and diagnostic logging (`log`) are opt-in via Cargo features (enabled by default).
- **Isolated Engines + Global Registry**: Supports both independent [`I18nEngine`] instances (for tests, multi-tenant apps, or isolated subsystems) and a process-wide lazy [`registry`] singleton so multi-crate dependency trees can contribute `.ftl` bundles into one unified lookup pool.
- **5-Tier Locale Resolution Hierarchy**:
  `with_thread_locale` (sync) > `with_task_locale` / `TASK_LOCALE` (async Tokio) > `set_locale` / `set_global_locale` > `sys-locale` (OS) > canonical fallback chain (e.g. `pt-BR` → `pt` → `en`).
- **BiDi Isolation Suppression by Default**: Disables Project Fluent's invisible `\u{2068}` / `\u{2069}` directional markers by default (`use_isolating = false`) so Markdown, JSON, HTML, and URLs remain uncorrupted, while allowing opt-in toggling at runtime.

### Local References (Strictly Read-Only)
- `G:\Dev\Rust\crates\moonclient` — origin of the initial Project Fluent localization engine, license files, and English/Russian README conventions.
- `G:\Dev\Rust\MCP\anilibria_mcp\AGENTS.MD` — structural template for `AGENTS.MD`.

---

## 2. Project Structure and Responsibility Boundaries

```text
mooni18n/
├── Cargo.toml                  # Crate manifest (Edition 2024, optional tokio/sys-locale/log features, [profile.dev])
├── AGENTS.MD                   # This document (architectural manifesto and developer rules)
├── README.md                   # Primary user documentation (English)
├── README.ru.md                # Russian user documentation (Russian)
├── LICENSE-APACHE              # Apache-2.0 license
├── LICENSE-MIT                 # MIT license
├── src/
│   ├── lib.rs                  # Public facade, lints (#![forbid(unsafe_code)], #![warn(missing_docs)], #![deny(rustdoc::broken_intra_doc_links)]), macros (tr!, try_tr!, tr_in!, tr_attr!, tr_with!)
│   ├── error.rs                # Centralized I18nError enum and Result<T> alias
│   ├── locale.rs               # BCP-47 parsing, canonical normalization, OS locale discovery, fallback candidate chains
│   ├── scope.rs                # Panic-safe sync thread-local scopes and optional Tokio TASK_LOCALE / with_task_locale
│   ├── args.rs                 # Typed IntoFluentValue trait & autoref dispatch preserving numeric CLDR pluralization
│   ├── engine.rs               # Thread-safe I18nEngine, I18nBuilder, MissingKeyPolicy, directory loader, and parity auditing
│   └── registry.rs             # Process-wide LazyLock<I18nEngine> singleton and ergonomic free functions
└── tests/
    └── integration_test.rs     # Comprehensive integration tests (plurals, attributes, BCP-47 chains, sync/async scopes, dir loading, concurrency)
```

### Architectural Rules
1. **No Panics in Production Paths**: Never call `.unwrap()` or `.expect()` on user-supplied locale strings, `.ftl` files, filesystem paths, or lock guards. Fallible operations return `Result<T>` (`I18nError`), and `RwLock` accesses recover cleanly from poisoning via `.unwrap_or_else(|e| e.into_inner())`.
2. **Lenient vs. Strict Registration**: `register_resource` logs syntax errors (when `log` is enabled) and recovers valid entries; `try_register_resource`, `load_file`, and `load_dir` perform strict validation and return `I18nError` without mutating engine state on failure.
3. **Typed Argument Semantics**: The formatting macros (`tr!`, `try_tr!`, `tr_in!`, `tr_attr!`, `tr_with!`) preserve numeric primitives as `FluentValue::Number` for CLDR plural selectors while seamlessly falling back to `std::fmt::Display` for arbitrary types.

---

## 3. Tech Stack and Dependency Policy

- **Language**: Rust, **Edition 2024**, current stable toolchain.
- **Core Dependencies**:
  - `fluent = "0.17"`, `fluent-syntax = "0.12"`, `intl-memoizer = "0.5"`, `unic-langid = "0.9"` — Project Fluent parsing, concurrent memoized formatting, AST key extraction, and BCP-47 identifiers.
  - `thiserror = "2.0"` — structured error derivation.
  - `tokio` (`rt`, optional, enabled by default) — async `TASK_LOCALE`.
  - `sys-locale = "0.3"` (optional, enabled by default) — host OS locale discovery.
  - `log = "0.4"` (optional, enabled by default) — diagnostic warnings/errors.
  - `pretty_assertions = "1.4"` (in `[dev-dependencies]`) — clear assertion diffs in tests.

### Build Profile and Mandatory Quality Gates
`Cargo.toml` enables dependency optimization in dev builds:
```toml
[profile.dev]
opt-level = 0
debug = 1

[profile.dev.package."*"]
opt-level = 3
```
Before completing any task, the crate must pass with zero warnings across all feature combinations:
- `cargo test --all-targets`
- `cargo test --all-targets --no-default-features`
- `cargo test --all-targets --all-features`
- `cargo test --doc` and `cargo test --doc --no-default-features`
- `cargo clippy --all-targets -- -D warnings`
- `cargo clippy --all-targets --no-default-features -- -D warnings`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` (and with `--no-default-features` and `--all-features`)

---

## 4. Documentation and Commenting Standards

1. **Language**: All crate documentation (`//!`, `///`), inline code comments (`//`), error messages, `AGENTS.MD`, and `README.md` are written in **English**. `README.ru.md` is maintained alongside `README.md` as the Russian translation.
2. **Mandatory Doc Comments**:
   - Every module begins with `//!` documentation describing its purpose and a compilable `### Quick Start` example.
   - All public structs, enums, variants, fields, constants, traits, functions, and macros must have `///` documentation (`#![warn(missing_docs)]` is enforced).
3. **Active Intra-Doc Links**:
   - In `//!` and `///` comments, link Rust types, traits, modules, and primitives where appropriate (e.g., ``[`Option`]``, ``[`Some`]``, ``[`None`]``, ``[`Result`]``, ``[`String`]``, ``[`str`]``, ``[`bool`]``, ``[`usize`]``, ``[`Path`]``, ``[`PathBuf`]``, ``[`BTreeSet`]``, ``[`I18nEngine`]``, ``[`I18nError`]``).
   - `#![deny(rustdoc::broken_intra_doc_links)]` is enabled in `src/lib.rs`.
   - **Feature-gated items rule**: Unconditional doc comments must never create intra-doc links to items gated behind `#[cfg(feature = "tokio")]` (such as `TASK_LOCALE` or `with_task_locale`), so `cargo doc --no-deps --no-default-features` builds without broken-link errors.
4. **Concise Inline Comments (`//`)**: Explain non-obvious invariants (e.g., POSIX tag sanitization, candidate chain precedence, panic-safe stack unwinding, lock-poison recovery).

---

## 5. Testing Principles and Isolation

- **Testing Layers**:
  1. **Doctests** in `lib.rs`, `error.rs`, `locale.rs`, `scope.rs`, `args.rs`, `engine.rs`, and `registry.rs`.
  2. **Integration tests** in `tests/integration_test.rs` using `pretty_assertions::assert_eq!`:
     - Typed numeric CLDR plurals (`en` and `ru`) and mixed `Display` fallback arguments.
     - Message attributes via both `translate_attr` and dot syntax (`"msg.attr"`).
     - BCP-47 normalization (`ru_RU.UTF-8`, `zh_hans_cn`, `sr_rs@latin`) and regional fallback chains (`pt-BR` → `pt` → `en`).
     - Synchronous `with_thread_locale` nesting and panic unwind restoration.
     - Asynchronous `with_task_locale` / `TASK_LOCALE` concurrent isolation (`#[cfg(feature = "tokio")]`).
     - `MissingKeyPolicy` variants, BiDi isolation toggling, newline unescaping, custom Fluent functions, `load_dir` + `missing_keys` parity auditing, strict error cases, and multi-threaded read/write concurrency.
- **Strict Prohibition on `unsafe` in Tests (Edition 2024)**:
  - Calling `std::env::set_var` or `std::env::remove_var` is `unsafe` in Rust Edition 2024 and is strictly forbidden (`#![forbid(unsafe_code)]`).
  - Isolate tests using dedicated `I18nEngine` instances, `with_thread_locale`, or `with_task_locale`.
