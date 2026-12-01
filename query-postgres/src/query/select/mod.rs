mod dsl;
mod join;
#[cfg(test)]
mod tests;

pub use super::{Parameterize, predicate, query, source};
pub use join::{FullJoin, Join, LeftJoin, RightJoin};

use std::{marker::PhantomData, sync::Arc};

use super::{
    Expr, Projection,
    ast::{SelectAst, SelectBody},
    compile,
    params::InputScope,
    relation::Relation,
    source::Source,
    template::{Rows, Template},
};

#[derive_where::derive_where(Debug; Projection: std::fmt::Debug)]
pub struct Select<Projection, Input: ?Sized = ()> {
    pub(crate) body: SelectBody,
    pub(crate) projection: Projection,
    pub(crate) input_scope: Option<InputScope>,
    pub(crate) _input: PhantomData<fn(&Input)>,
}

pub fn from<T>(source: impl Into<Source<T>>) -> Select<T> {
    let Source {
        relation,
        projection,
    } = source.into();

    Select {
        body: SelectBody::new(relation),
        projection,
        input_scope: None,
        _input: PhantomData,
    }
}

impl<P> Parameterize for Select<P> {
    type Parameterized<I: ?Sized> = Select<P, I>;

    fn parameterized<I: ?Sized>(self, input_scope: InputScope) -> Select<P, I> {
        Select {
            body: self.body,
            projection: self.projection,
            input_scope: Some(input_scope),
            _input: PhantomData,
        }
    }
}

impl<P: Projection, Input: ?Sized> Select<P, Input> {
    /// # Panics
    ///
    /// Panics if an expression references a column outside its scope or a parameter from outside this query's input.
    pub fn compile(self) -> Template<Rows<P>, Input> {
        let Self {
            body,
            projection,
            input_scope,
            _input: _,
        } = self;

        let statement = compile::select(
            SelectAst {
                body,
                projection: projection.to_exprs(),
            },
            input_scope,
        );
        Template::new(statement, Rows(Arc::new(projection)))
    }
}

impl<P: Projection> From<Select<P, ()>> for Source<P> {
    fn from(query: Select<P, ()>) -> Self {
        let Select {
            body, projection, ..
        } = query;
        let mut exprs = Vec::new();
        projection.visit_fields(&mut |expr: Expr| exprs.push(expr));

        let ast = SelectAst {
            body,
            projection: exprs,
        };

        let relation = Relation::derived_table(Box::new(ast));
        let projection = relation.bind_at(&projection, 0);

        Self {
            relation,
            projection,
        }
    }
}
