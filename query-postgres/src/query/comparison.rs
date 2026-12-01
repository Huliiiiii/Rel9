use super::Expr;

/// A marker trait for types that represent non-nullable SQL values.
///
/// You must implement this trait manually for custom non-nullable types because stable Rust does not support trait specialization.
pub trait NotNull {}

impl NotNull for bool {}
impl NotNull for i16 {}
impl NotNull for i32 {}
impl NotNull for i64 {}
impl NotNull for f32 {}
impl NotNull for f64 {}
impl NotNull for String {}
impl<T> NotNull for Vec<T> {}

pub trait Nullability {
    /// The type of the non-null value.
    type Base;
    /// Propagates the nullability of `Self` to `T`.
    type Lift<T: Nullability>: Nullability<Base = T::Base>;
}

impl<A: NotNull> Nullability for A {
    type Base = Self;
    type Lift<B: Nullability> = B;
}

impl<A> Nullability for Option<A> {
    type Base = A;
    type Lift<B: Nullability> = Option<B::Base>;
}

/// Makes `T` nullable if either `L` or `R` is nullable.
pub type NullLift2<T, L, R> = <L as Nullability>::Lift<<R as Nullability>::Lift<T>>;

#[doc(hidden)]
pub enum ComparisonArg<R> {
    Scalar(Expr<R>),
    Any(Expr<Vec<R>>),
    All(Expr<Vec<R>>),
}

pub struct Any<T>(Expr<Vec<T>>);

pub struct All<T>(Expr<Vec<T>>);

impl<T> Any<T> {
    pub(crate) fn new(values: impl Into<Expr<Vec<T>>>) -> Self {
        Self(values.into())
    }
}

impl<T> All<T> {
    pub(crate) fn new(values: impl Into<Expr<Vec<T>>>) -> Self {
        Self(values.into())
    }
}

impl<R, U: Into<Expr<R>>> From<U> for ComparisonArg<R> {
    fn from(value: U) -> Self {
        Self::Scalar(value.into())
    }
}

impl<T> From<Any<T>> for ComparisonArg<T> {
    fn from(any: Any<T>) -> Self {
        Self::Any(any.0)
    }
}

impl<T> From<All<T>> for ComparisonArg<T> {
    fn from(all: All<T>) -> Self {
        Self::All(all.0)
    }
}
