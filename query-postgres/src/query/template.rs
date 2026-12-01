use std::{marker::PhantomData, sync::Arc};

use crate::Statement;

pub struct Rows<P>(pub(super) Arc<P>);

impl<P> Clone for Rows<P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

pub struct Template<Result, Input: ?Sized = ()> {
    statement: Arc<Statement>,
    result: Result,
    input: PhantomData<fn() -> Input>,
}

impl<Result: Clone, Input: ?Sized> Clone for Template<Result, Input> {
    fn clone(&self) -> Self {
        Self {
            statement: self.statement.clone(),
            result: self.result.clone(),
            input: PhantomData,
        }
    }
}

impl<Result, Input: ?Sized> Template<Result, Input> {
    pub(super) fn new(statement: Statement, result: Result) -> Self {
        Self {
            statement: Arc::new(statement),
            result,
            input: PhantomData,
        }
    }

    pub fn statement(&self) -> &Arc<Statement> {
        &self.statement
    }
}

impl<P, Input: ?Sized> Template<Rows<P>, Input> {
    pub fn projection(&self) -> &P {
        &self.result.0
    }
}

pub struct BoundTemplate<'a, Result, Input: ?Sized> {
    pub template: Template<Result, Input>,
    pub params: &'a Input,
}

impl<Result: Clone, Input: ?Sized> Template<Result, Input> {
    pub fn bind<'a>(&self, params: &'a Input) -> BoundTemplate<'a, Result, Input> {
        BoundTemplate {
            template: self.clone(),
            params,
        }
    }
}
