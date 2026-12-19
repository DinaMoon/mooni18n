//! Typed Fluent argument conversion with native numeric pluralization support.
//!
//! Unlike naive string-only interpolation, [`IntoFluentValue`] and the internal autoref
//! dispatch used by [`crate::tr!`] preserve numeric types ([`i32`], [`u64`], [`usize`], [`f64`], etc.)
//! as [`FluentValue::Number`], unlocking full CLDR plural rules (`one`, `few`, `many`, `other`)
//! and Fluent `NUMBER()` formatting while seamlessly supporting any [`std::fmt::Display`] value.
//!
//! ### Quick Start
//!
//! ```rust
//! use fluent::FluentValue;
//! use mooni18n::args::IntoFluentValue;
//!
//! assert!(matches!(42_u32.to_fluent_value(), FluentValue::Number(_)));
//! assert!(matches!("hello".to_fluent_value(), FluentValue::String(_)));
//! ```

use std::borrow::Cow;
use std::fmt;

use fluent::FluentValue;
use fluent::types::FluentNumber;

/// Trait for converting Rust values into [`FluentValue<'static>`] without losing numeric semantics.
///
/// Implemented natively for all standard integer and floating-point primitives ([`i8`]..[`i128`],
/// [`isize`], [`u8`]..[`u128`], [`usize`], [`f32`], [`f64`]), [`bool`],
/// [`str`], [`String`], [`Cow<'_, str>`], [`FluentNumber`], and [`FluentValue<'_>`].
pub trait IntoFluentValue {
    /// Converts `self` into an owned [`FluentValue<'static>`].
    fn to_fluent_value(&self) -> FluentValue<'static>;
}

// Implements IntoFluentValue for numeric primitives while preserving FluentValue::Number.
macro_rules! impl_numeric_fluent_value {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl IntoFluentValue for $ty {
                #[inline]
                fn to_fluent_value(&self) -> FluentValue<'static> {
                    FluentValue::Number(FluentNumber::from(*self))
                }
            }
        )+
    };
}

impl_numeric_fluent_value!(
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64
);

impl IntoFluentValue for bool {
    #[inline]
    fn to_fluent_value(&self) -> FluentValue<'static> {
        if *self {
            FluentValue::String(Cow::Borrowed("true"))
        } else {
            FluentValue::String(Cow::Borrowed("false"))
        }
    }
}

impl IntoFluentValue for str {
    #[inline]
    fn to_fluent_value(&self) -> FluentValue<'static> {
        FluentValue::String(Cow::Owned(self.to_owned()))
    }
}

impl IntoFluentValue for String {
    #[inline]
    fn to_fluent_value(&self) -> FluentValue<'static> {
        FluentValue::String(Cow::Owned(self.clone()))
    }
}

impl IntoFluentValue for Cow<'_, str> {
    #[inline]
    fn to_fluent_value(&self) -> FluentValue<'static> {
        FluentValue::String(Cow::Owned(self.as_ref().to_owned()))
    }
}

impl IntoFluentValue for FluentNumber {
    #[inline]
    fn to_fluent_value(&self) -> FluentValue<'static> {
        FluentValue::Number(self.clone())
    }
}

impl IntoFluentValue for FluentValue<'_> {
    #[inline]
    fn to_fluent_value(&self) -> FluentValue<'static> {
        match self {
            FluentValue::String(s) => FluentValue::String(Cow::Owned(s.as_ref().to_owned())),
            FluentValue::Number(n) => FluentValue::Number(n.clone()),
            FluentValue::Custom(_) | FluentValue::Error => {
                FluentValue::String(Cow::Owned(format!("{self:?}")))
            }
            FluentValue::None => FluentValue::None,
        }
    }
}

impl<T: IntoFluentValue + ?Sized> IntoFluentValue for &T {
    #[inline]
    fn to_fluent_value(&self) -> FluentValue<'static> {
        (*self).to_fluent_value()
    }
}

/// Internal autoref specialization wrapper used by `mooni18n` formatting macros.
#[doc(hidden)]
pub struct __ArgTag<'a, T: ?Sized>(pub &'a T);

impl<T: ?Sized> Copy for __ArgTag<'_, T> {}

impl<T: ?Sized> Clone for __ArgTag<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

/// High-priority autoref dispatch trait for types implementing [`IntoFluentValue`].
#[doc(hidden)]
pub trait __NativeFluentArg {
    /// Converts the wrapped value via [`IntoFluentValue`].
    fn __to_fluent_value(self) -> FluentValue<'static>;
}

impl<T: IntoFluentValue + ?Sized> __NativeFluentArg for &__ArgTag<'_, T> {
    #[inline]
    fn __to_fluent_value(self) -> FluentValue<'static> {
        self.0.to_fluent_value()
    }
}

/// Fallback autoref dispatch trait for arbitrary [`fmt::Display`] types.
#[doc(hidden)]
pub trait __DisplayFluentArg {
    /// Converts the wrapped value by formatting it through [`fmt::Display`].
    fn __to_fluent_value(self) -> FluentValue<'static>;
}

impl<T: fmt::Display + ?Sized> __DisplayFluentArg for __ArgTag<'_, T> {
    #[inline]
    fn __to_fluent_value(self) -> FluentValue<'static> {
        FluentValue::String(Cow::Owned(self.0.to_string()))
    }
}
