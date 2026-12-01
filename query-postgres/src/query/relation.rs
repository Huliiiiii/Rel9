use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use rel9_core::types::{Ident, ParamId};

use super::{
    Expr,
    ast::{FromClause, SelectAst, rebind},
    columns::{Columns, FieldTransformer, Rebind},
    expr::ExprNode,
    mode::{self, Mode},
    params::{ArrayElement, Param, SqlType},
    table::TableSchema,
};

#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnnestColumn {
    pub(crate) name: &'static str,
    pub(crate) param_id: ParamId,
    pub(crate) sql_type: SqlType,
}

impl UnnestColumn {
    #[doc(hidden)]
    pub fn new<T: ArrayElement>(name: &'static str, param: Param<Vec<T>>) -> Self {
        Self {
            name,
            param_id: param.id,
            sql_type: SqlType::Array(Box::new(T::ty())),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Table {
    pub(super) name: Ident,
    pub(super) fields: Arc<[Ident]>,
}

#[derive(Debug)]
pub(crate) enum RelationNode {
    Table(Table),
    Unnest(Arc<[UnnestColumn]>),
    DerivedTable(Box<SelectAst>),
    Projection {
        from: Box<FromClause>,
        exprs: Vec<Expr>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RelationId(u64);

impl RelationId {
    pub(crate) fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);

        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }

    fn column<T>(self, field: u16) -> Expr<T> {
        Expr::from_node(ExprNode::Column {
            relation: self,
            field,
        })
    }
}

struct BindColumns {
    relation: RelationId,
    index: usize,
}

impl<M: Mode> FieldTransformer<M, mode::Expr> for BindColumns {
    fn transform<T>(&mut self, _: &M::Field<T>) -> Expr<T> {
        let column = self
            .relation
            .column(u16::try_from(self.index).expect("column index should fit in u16"));

        self.index += 1;

        column
    }
}

impl RelationId {
    fn bind_at<M: Mode, C: Columns<M>>(self, columns: &C, index: usize) -> C::Rebound<mode::Expr> {
        columns.map_fields(&mut BindColumns {
            relation: self,
            index,
        })
    }
}

#[derive(Debug)]
pub struct Relation {
    pub(crate) id: RelationId,
    pub(crate) node: RelationNode,
}

impl From<TableRelation> for Relation {
    fn from(TableRelation { id, table }: TableRelation) -> Self {
        Self {
            id,
            node: RelationNode::Table(table),
        }
    }
}

impl Relation {
    pub(crate) fn unnest(columns: Vec<UnnestColumn>) -> Self {
        Self {
            id: RelationId::new(),
            node: RelationNode::Unnest(columns.into()),
        }
    }

    pub(crate) fn derived_table(query: Box<SelectAst>) -> Self {
        Self {
            id: RelationId::new(),
            node: RelationNode::DerivedTable(query),
        }
    }

    pub(crate) fn project(from: FromClause, exprs: Vec<Expr>) -> Self {
        Self {
            id: RelationId::new(),
            node: RelationNode::Projection {
                from: Box::new(from),
                exprs,
            },
        }
    }

    /// References one of this relation's output columns by position.
    #[doc(hidden)]
    pub fn column<T>(&self, field: u16) -> Expr<T> {
        self.id.column(field)
    }

    pub(crate) fn bind_at<M: Mode, C: Columns<M>>(
        &self,
        columns: &C,
        index: usize,
    ) -> <C as Rebind>::Rebound<mode::Expr> {
        self.id.bind_at(columns, index)
    }

    pub(crate) fn freshen(&self, bindings: &mut Vec<(RelationId, RelationId)>) -> Self {
        let node = match &self.node {
            RelationNode::DerivedTable(query) => {
                RelationNode::DerivedTable(Box::new(query.freshen(bindings.clone()).0))
            }
            RelationNode::Projection { from, exprs } => {
                let from = from.freshen(bindings);
                let exprs = exprs
                    .iter()
                    .map(|expr| rebind(expr.clone(), bindings))
                    .collect();
                RelationNode::Projection {
                    from: Box::new(from),
                    exprs,
                }
            }
            RelationNode::Table(table) => RelationNode::Table(table.clone()),
            RelationNode::Unnest(columns) => RelationNode::Unnest(columns.clone()),
        };

        let id = RelationId::new();
        // Push new binding to replace all references to this relation with the new relation id.
        bindings.push((self.id, id));
        Self { id, node }
    }
}

impl PartialEq for Relation {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Relation {}

pub(crate) struct TableRelation {
    pub(crate) id: RelationId,
    table: Table,
}

impl TableRelation {
    pub(crate) fn bind<M: Mode, C: Columns<M>>(&self, columns: &C) -> C::Rebound<mode::Expr> {
        self.id.bind_at(columns, 0)
    }

    pub(crate) fn from_schema<C: Columns<mode::Name>>(
        table: TableSchema<C>,
    ) -> (Self, C::Rebound<mode::Expr>) {
        let mut fields = Vec::new();
        table
            .columns
            .visit_fields(&mut |name: &Ident| fields.push(name.clone()));

        let relation = Self {
            id: RelationId::new(),
            table: Table {
                name: table.name,
                fields: fields.into(),
            },
        };
        let projection = relation.bind(&table.columns);
        (relation, projection)
    }
}
