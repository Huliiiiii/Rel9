use std::marker::PhantomData;

use crate::query::{
    Expr, Parameterize, Projection,
    ast::UpdateAst,
    columns::{Columns, Rebind},
    compile, mode,
    params::InputScope,
    predicate::IntoPredicates,
    relation::TableRelation,
    source::Source,
    table::TableSchema,
    template::Template,
};

use super::{Returning, ast::WriteAst};

pub struct Update<T, Scope = T, I: ?Sized = ()> {
    ast: UpdateAst,
    scope: Scope,
    target_row: fn(&Scope) -> &T,
    input_scope: Option<InputScope>,
    input: PhantomData<fn(&I)>,
}

pub fn update<C: Columns<mode::Name>>(table: TableSchema<C>) -> Update<C::Rebound<mode::Expr>> {
    let (target, projection) = TableRelation::from_schema(table);

    Update {
        ast: UpdateAst {
            target,
            assignments: Vec::new(),
            source: None,
            filters: Vec::new(),
        },
        scope: projection,
        target_row: |row| row,
        input_scope: None,
        input: PhantomData,
    }
}

impl<T, S> Parameterize for Update<T, S> {
    type Parameterized<I: ?Sized> = Update<T, S, I>;

    fn parameterized<I: ?Sized>(self, input_scope: InputScope) -> Update<T, S, I> {
        Update {
            ast: self.ast,
            scope: self.scope,
            target_row: self.target_row,
            input_scope: Some(input_scope),
            input: PhantomData,
        }
    }
}

impl<T, I: ?Sized> Update<T, T, I> {
    pub fn from<S>(self, source: impl Into<Source<S>>) -> Update<T, (T, S), I> {
        let Source {
            relation,
            projection,
        } = source.into();

        Update {
            ast: UpdateAst {
                source: Some(relation),
                ..self.ast
            },
            scope: (self.scope, projection),
            target_row: |(target, _)| target,
            input_scope: self.input_scope,
            input: PhantomData,
        }
    }
}

impl<T, S, I: ?Sized> Update<T, S, I> {
    pub fn target(&self) -> &T {
        (self.target_row)(&self.scope)
    }

    pub fn filter<P: IntoPredicates>(mut self, filter: impl FnOnce(&S) -> P) -> Self {
        self.ast
            .filters
            .extend(filter(&self.scope).into_predicates().map(Expr::erase));
        self
    }

    pub fn set(mut self, set: impl FnOnce(&S) -> T::Rebound<mode::Assignment>) -> Self
    where
        T: Rebind,
        T::Rebound<mode::Assignment>: Columns<mode::Assignment>,
    {
        let row = set(&self.scope);
        self.ast.target.visit_assignments(&row, |column, expr| {
            self.ast.assignments.push((column, expr));
        });
        self
    }

    pub fn returning<P: Projection>(self, project: impl FnOnce(T) -> P) -> Returning<P, I>
    where
        T: Columns<mode::Expr, Rebound<mode::Expr> = T>,
    {
        let target_row = self.ast.target.bind(self.target());
        Returning {
            ast: WriteAst::Update(self.ast),
            projection: project(target_row),
            input_scope: self.input_scope,
            input: PhantomData,
        }
    }

    /// # Panics
    ///
    /// Panics if an expression references a column outside its scope or a parameter from outside this query's input.
    pub fn compile(self) -> Template<(), I> {
        let statement = compile::update(self.ast, None, self.input_scope);
        Template::new(statement, ())
    }
}
