use super::Expr;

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
