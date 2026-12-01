use std::marker::PhantomData;

use crate::query::{
    Parameterize, Projection,
    ast::{InsertAst, InsertSource, SelectAst, SelectSource, Values},
    columns::{Columns, Rebind},
    compile, mode,
    params::InputScope,
    relation::TableRelation,
    select::Select,
    table::TableSchema,
    template::Template,
};

use super::{Returning, ast::WriteAst};

pub struct InsertInto<C> {
    table: TableSchema<C>,
}

pub struct Insert<T, S, I: ?Sized = ()> {
    ast: InsertAst<S>,
    target: T,
    input_scope: Option<InputScope>,
    input: PhantomData<fn(&I)>,
}

pub fn insert<C>(table: TableSchema<C>) -> InsertInto<C> {
    InsertInto { table }
}

impl<C: Columns<mode::Name>> InsertInto<C>
where
    C::Rebound<mode::Assignment>: Columns<mode::Assignment>,
{
    pub fn value(
        self,
        row: C::Rebound<mode::Assignment>,
    ) -> Insert<C::Rebound<mode::Expr>, Values> {
        self.values([row])
    }

    pub fn values(
        self,
        rows: impl IntoIterator<Item = C::Rebound<mode::Assignment>>,
    ) -> Insert<C::Rebound<mode::Expr>, Values> {
        let (relation, target) = TableRelation::from_schema(self.table);
        let mut source = Values { rows: Vec::new() };
        source.extend(rows);
        Insert {
            ast: InsertAst {
                target: relation,
                source,
            },
            target,
            input_scope: None,
            input: PhantomData,
        }
    }

    pub fn from<I: ?Sized>(
        self,
        query: Select<C::Rebound<mode::Assignment>, I>,
    ) -> Insert<C::Rebound<mode::Expr>, SelectSource, I> {
        let (relation, target) = TableRelation::from_schema(self.table);
        let mut columns = Vec::new();
        let mut projection = Vec::new();
        relation.visit_assignments(&query.projection, |column, expr| {
            columns.push(column);
            projection.push(expr);
        });
        let query_ast = SelectAst {
            body: query.body,
            projection,
        };
        Insert {
            ast: InsertAst {
                target: relation,
                source: SelectSource {
                    columns,
                    query: query_ast,
                },
            },
            target,
            input_scope: query.input_scope,
            input: PhantomData,
        }
    }
}

impl<T, S> Parameterize for Insert<T, S> {
    type Parameterized<I: ?Sized> = Insert<T, S, I>;

    fn parameterized<I: ?Sized>(self, input_scope: InputScope) -> Insert<T, S, I> {
        Insert {
            ast: self.ast,
            target: self.target,
            input_scope: Some(input_scope),
            input: PhantomData,
        }
    }
}

impl<T: Rebind, I: ?Sized> Insert<T, Values, I>
where
    T::Rebound<mode::Assignment>: Columns<mode::Assignment>,
{
    /// Appends one row to the `VALUES` list.
    pub fn value(self, row: T::Rebound<mode::Assignment>) -> Self {
        self.values([row])
    }

    /// Appends rows in iteration order.
    pub fn values(mut self, rows: impl IntoIterator<Item = T::Rebound<mode::Assignment>>) -> Self {
        self.ast.source.extend(rows);
        self
    }
}

impl<T, S: Into<InsertSource>, I: ?Sized> Insert<T, S, I> {
    pub fn returning<P: Projection>(self, project: impl FnOnce(T) -> P) -> Returning<P, I> {
        Returning {
            ast: WriteAst::Insert(self.ast.erase()),
            projection: project(self.target),
            input_scope: self.input_scope,
            input: PhantomData,
        }
    }

    /// # Panics
    ///
    /// Panics if an expression references a column outside its scope or a parameter from outside this query's input.
    pub fn compile(self) -> Template<(), I> {
        let statement = compile::insert(self.ast.erase(), None, self.input_scope);
        Template::new(statement, ())
    }
}
