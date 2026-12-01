mod ast;
pub mod columns;
pub mod comparison;
mod compile;
mod expr;
mod fold;
mod literal;
pub mod mode;
pub(crate) mod operator;
mod order;
pub mod params;
pub mod predicate;
pub mod projection;
pub mod relation;
pub mod select;
pub mod source;
pub mod table;
pub mod template;
pub mod write;

pub use expr::Expr;
pub use order::OrderExpr;
pub use projection::{MappedProjection, OptionalRow, Projection, ProjectionExt};
pub use rel9_core::types::Ident;
pub use select::from;
pub use write::{Insert, Update, insert, update};

use params::{InputScope, QueryInput};

#[doc(hidden)]
pub trait Parameterize {
    type Parameterized<I: ?Sized>;

    fn parameterized<I: ?Sized>(self, input_scope: InputScope) -> Self::Parameterized<I>;
}

pub fn query<I: QueryInput + ?Sized, Q: Parameterize>(
    build: impl FnOnce(I::Params) -> Q,
) -> Q::Parameterized<I> {
    let input_scope = InputScope::new();
    build(I::params(input_scope)).parameterized(input_scope)
}

#[doc(hidden)]
pub enum Erased {}

pub fn any<T>(values: impl Into<Expr<Vec<T>>>) -> comparison::Any<T> {
    comparison::Any::new(values)
}

pub fn all<T>(values: impl Into<Expr<Vec<T>>>) -> comparison::All<T> {
    comparison::All::new(values)
}
