mod dsl;
mod join;
pub mod template;
#[cfg(test)]
mod tests;

pub use super::{predicate, source};
pub use join::{FullJoin, Join, LeftJoin, RightJoin};

use std::{marker::PhantomData, sync::Arc};

use super::{
    Expr, Projection,
    ast::{SelectAst, SelectBody},
    compile,
    params::{InputScope, QueryInput},
    relation::Relation,
    source::Source,
};
use template::SelectTemplate;

pub fn query<I: QueryInput + ?Sized, P>(
    build: impl FnOnce(I::Params) -> Select<P>,
) -> Select<P, I> {
    let input_scope = InputScope::new();
    let Select {
        body,
        projection,
        input_scope: _,
        _input: _,
    } = build(I::params(input_scope));

    Select {
        body,
        projection,
        input_scope: Some(input_scope),
        _input: PhantomData,
    }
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

#[derive_where::derive_where(Debug; Projection: std::fmt::Debug)]
pub struct Select<Projection, Input: ?Sized = ()> {
    pub(crate) body: SelectBody,
    pub(crate) projection: Projection,
    pub(crate) input_scope: Option<InputScope>,
    pub(crate) _input: PhantomData<fn(&Input)>,
}

impl<P: Projection, Input: ?Sized> Select<P, Input> {
    pub fn compile(self) -> SelectTemplate<P, Input> {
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
        SelectTemplate {
            statement: Arc::new(statement),
            projection: Arc::new(projection),
            _input: PhantomData,
        }
    }
}

pub struct BoundSelect<'a, Projection, Input: ?Sized> {
    pub select: SelectTemplate<Projection, Input>,
    pub params: &'a Input,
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
