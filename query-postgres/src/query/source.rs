use crate::query::{
    Expr, Projection,
    ast::FromClause,
    columns::{Columns, Rebind},
    mode,
    relation::{Relation, TableRelation},
    table::TableSchema,
};

/// A typed source for a query's `FROM` or `JOIN` clause.
pub struct Source<P> {
    pub(crate) relation: Relation,
    pub(crate) projection: P,
}

impl<P: Projection> Source<P> {
    pub(super) fn project(from: FromClause, projection: P) -> Self {
        let mut exprs = Vec::new();
        projection.visit_fields(&mut |expr: Expr| exprs.push(expr));

        let relation = Relation::project(from, exprs);
        let projection = relation.bind(&projection);
        Self {
            relation,
            projection,
        }
    }

    pub(super) fn with_maybe_tag(self) -> (Self, Expr<bool>) {
        let Source {
            relation,
            projection: (tag, projection),
        } = Source::project(
            FromClause::new(self.relation),
            (Expr::true_literal(), self.projection),
        );
        (
            Self {
                relation,
                projection,
            },
            tag,
        )
    }
}

impl<C: Columns<mode::Name>> From<TableSchema<C>> for Source<<C as Rebind>::Rebound<mode::Expr>> {
    fn from(table: TableSchema<C>) -> Self {
        let (relation, projection) = TableRelation::from_schema(table);

        Self {
            relation: relation.into(),
            projection,
        }
    }
}
