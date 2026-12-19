//! Synchronous thread-local and asynchronous Tokio task-local locale scoping.
//!
//! Enables isolated, concurrent multi-locale execution without mutating global process state:
//! - [`with_thread_locale`] provides stackable, panic-safe thread-local scopes for synchronous code and unit tests.
//! - When the `tokio` Cargo feature is enabled, `TASK_LOCALE` and `with_task_locale` provide
//!   task-isolated asynchronous scopes across `.await` points.
//!
//! ### Quick Start
//!
//! ```rust
//! use mooni18n::{set_global_locale, tr, with_thread_locale};
//!
//! mooni18n::register_resource("en", "hello = Hello!");
//! mooni18n::register_resource("es", "hello = Hola!");
//!
//! set_global_locale("en");
//! let inside = with_thread_locale("es", || tr!("hello"));
//! assert_eq!(inside, "Hola!");
//! assert_eq!(tr!("hello"), "Hello!");
//! ```

use std::cell::RefCell;

thread_local! {
    /// Stack of active synchronous thread-local locale overrides.
    static THREAD_LOCALES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// RAII guard guaranteeing the pushed thread-local locale is popped even when unwinding from a panic.
struct ThreadLocaleGuard;

impl Drop for ThreadLocaleGuard {
    fn drop(&mut self) {
        THREAD_LOCALES.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

/// Executes a synchronous [`FnOnce`] closure `f` with a thread-local locale override active.
///
/// Accepts any locale value implementing [`AsRef`]<[`str`]>. Scopes may be arbitrarily nested;
/// the previous locale (or global/OS locale) is automatically restored when `f` returns or unwinds on panic.
///
/// Thread-local scopes have the highest resolution priority (above Tokio task-local, global,
/// and host OS locales).
///
/// # Examples
///
/// ```rust
/// use mooni18n::{register_resource, tr, with_thread_locale};
///
/// register_resource("en", "scope-msg = English");
/// register_resource("fr", "scope-msg = Français");
///
/// let out = with_thread_locale("fr", || {
///     let outer = tr!("scope-msg");
///     let inner = with_thread_locale("en", || tr!("scope-msg"));
///     (outer, inner)
/// });
/// assert_eq!(out, ("Français".to_string(), "English".to_string()));
/// ```
pub fn with_thread_locale<R>(locale: impl AsRef<str>, f: impl FnOnce() -> R) -> R {
    let trimmed = locale.as_ref().trim().to_string();
    THREAD_LOCALES.with(|stack| {
        stack.borrow_mut().push(trimmed);
    });
    let _guard = ThreadLocaleGuard;
    f()
}

/// Returns the active thread-local locale override as an [`Option`]<[`String`]>, if any non-empty override is currently scoped.
pub(crate) fn current_thread_locale() -> Option<String> {
    THREAD_LOCALES.with(|stack| {
        stack
            .borrow()
            .last()
            .filter(|s| !s.is_empty())
            .cloned()
    })
}

#[cfg(feature = "tokio")]
tokio::task_local! {
    /// Asynchronous Tokio task-local [`String`] storage for isolating locale resolution per async task.
    ///
    /// Allows multi-user async services (bots, HTTP servers, MCP servers) to handle concurrent
    /// requests in different languages without cross-task interference.
    ///
    /// # Example
    ///
    /// ```rust
    /// use mooni18n::{TASK_LOCALE, register_resource, tr};
    ///
    /// # #[tokio::main]
    /// # async fn main() {
    /// register_resource("es", "task-hi = Hola!");
    ///
    /// let msg = TASK_LOCALE
    ///     .scope("es".to_string(), async { tr!("task-hi") })
    ///     .await;
    /// assert_eq!(msg, "Hola!");
    /// # }
    /// ```
    pub static TASK_LOCALE: String;
}

/// Executes an asynchronous [`std::future::Future`] with a Tokio task-local locale override active.
///
/// Ergonomic wrapper over [`TASK_LOCALE::scope`](tokio::task::LocalKey::scope) that accepts
/// any string-like locale value implementing [`AsRef`]<[`str`]> (`&`[`str`], [`String`], etc.).
///
/// # Example
///
/// ```rust
/// use mooni18n::{register_resource, tr, with_task_locale};
///
/// # #[tokio::main]
/// # async fn main() {
/// register_resource("en", "async-hi = Hello!");
/// register_resource("es", "async-hi = Hola!");
///
/// let (en, es) = tokio::join!(
///     with_task_locale("en", async { tr!("async-hi") }),
///     with_task_locale("es", async { tr!("async-hi") }),
/// );
/// assert_eq!(en, "Hello!");
/// assert_eq!(es, "Hola!");
/// # }
/// ```
#[cfg(feature = "tokio")]
pub async fn with_task_locale<F: std::future::Future>(
    locale: impl AsRef<str>,
    fut: F,
) -> F::Output {
    TASK_LOCALE
        .scope(locale.as_ref().trim().to_string(), fut)
        .await
}

/// Returns the active Tokio task-local locale override as an [`Option`]<[`String`]>, if running inside a scoped task.
pub(crate) fn current_task_locale() -> Option<String> {
    #[cfg(feature = "tokio")]
    {
        TASK_LOCALE
            .try_with(|locale| locale.clone())
            .ok()
            .filter(|s| !s.is_empty())
    }
    #[cfg(not(feature = "tokio"))]
    {
        None
    }
}
