mod ast;
mod insert;
#[cfg(test)]
mod tests;
mod update;

pub use super::ast::{InsertSource, SelectSource, Values};
pub use insert::{Insert, InsertInto, insert};
pub use update::{Update, update};

use std::{marker::PhantomData, sync::Arc};

use super::{
    Parameterize, Projection,
    params::InputScope,
    template::{Rows, Template},
};
use ast::WriteAst;

pub struct Returning<P, I: ?Sized = ()> {
    ast: WriteAst,
    projection: P,
    input_scope: Option<InputScope>,
    input: PhantomData<fn(&I)>,
}

impl<P> Parameterize for Returning<P> {
    type Parameterized<I: ?Sized> = Returning<P, I>;

    fn parameterized<I: ?Sized>(self, input_scope: InputScope) -> Self::Parameterized<I> {
        Returning {
            ast: self.ast,
            projection: self.projection,
            input_scope: Some(input_scope),
            input: PhantomData,
        }
    }
}

impl<P: Projection, I: ?Sized> Returning<P, I> {
    /// # Panics
    ///
    /// Panics if an expression references a column outside its scope or a parameter from outside this query's input.
    pub fn compile(self) -> Template<Rows<P>, I> {
        let statement = self
            .ast
            .compile(&self.projection.to_exprs(), self.input_scope);
        Template::new(statement, Rows(Arc::new(self.projection)))
    }
}
