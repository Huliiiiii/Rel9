use super::{
    Expr, OrderExpr,
    ast::{FromClause, Join, SelectAst, SelectBody},
    columns::FieldTransformer,
    mode,
    relation::{Relation, RelationId, RelationNode},
};

pub(super) type Column = (RelationId, u16);

pub(super) trait ScopedFold<R> {
    fn binding_count(&self) -> usize;
    fn fold_column(&self, column: Column) -> Column;
    fn fold_relation(&mut self, relation: R, visible: usize) -> Relation;

    fn fold_expr<T>(&self, expr: Expr<T>) -> Expr<T> {
        if self.binding_count() == 0 {
            return expr;
        }
        expr.map_columns(&mut |relation, field| self.fold_column((relation, field)))
    }

    fn fold_from(&mut self, source: R, joins: impl Iterator<Item = Join<R>>) -> FromClause {
        let outer = self.binding_count();
        let source = self.fold_relation(source, outer);
        let joins = joins
            .map(|join| {
                let visible = if join.lateral {
                    self.binding_count()
                } else {
                    outer
                };
                let relation = self.fold_relation(join.relation, visible);
                Join {
                    relation,
                    on: join.on.map(|expr| self.fold_expr(expr)),
                    kind: join.kind,
                    lateral: join.lateral,
                }
            })
            .collect();
        FromClause { source, joins }
    }

    fn fold_clauses(
        &self,
        from: FromClause,
        filters: impl Iterator<Item = Expr>,
        orders: impl Iterator<Item = OrderExpr>,
        limit: Option<u64>,
    ) -> SelectBody {
        SelectBody {
            from,
            filters: filters.map(|expr| self.fold_expr(expr)).collect(),
            orders: orders
                .map(|order| OrderExpr {
                    expr: self.fold_expr(order.expr),
                    ..order
                })
                .collect(),
            limit,
        }
    }
}

#[derive(Default)]
pub(super) struct Freshen(Vec<(RelationId, RelationId)>);

impl Freshen {
    fn freshen_from(&mut self, from: &FromClause) -> FromClause {
        self.fold_from(
            &from.source,
            from.joins.iter().map(|join| Join {
                kind: join.kind,
                lateral: join.lateral,
                relation: &join.relation,
                on: join.on.clone(),
            }),
        )
    }

    pub(super) fn fold_body(&mut self, body: &SelectBody) -> SelectBody {
        let from = self.freshen_from(&body.from);
        self.fold_clauses(
            from,
            body.filters.iter().cloned(),
            body.orders.iter().cloned(),
            body.limit,
        )
    }

    fn fold_projection(&mut self, from: &FromClause, exprs: &[Expr]) -> RelationNode {
        RelationNode::Projection {
            from: Box::new(self.freshen_from(from)),
            exprs: self.fold_exprs(exprs),
        }
    }

    fn fold_exprs(&self, projection: &[Expr]) -> Vec<Expr> {
        projection
            .iter()
            .map(|expr| self.fold_expr(expr.clone()))
            .collect()
    }
}

impl ScopedFold<&Relation> for Freshen {
    fn binding_count(&self) -> usize {
        self.0.len()
    }

    fn fold_column(&self, (relation, field): Column) -> Column {
        let relation = self
            .0
            .iter()
            .rev()
            .find_map(|(original, replacement)| (*original == relation).then_some(*replacement))
            .unwrap_or(relation);
        (relation, field)
    }

    fn fold_relation(&mut self, relation: &Relation, visible: usize) -> Relation {
        let node = match &relation.node {
            RelationNode::DerivedTable(query) => {
                let mut inner = Freshen(self.0[..visible].to_vec());
                RelationNode::DerivedTable(Box::new(SelectAst {
                    body: inner.fold_body(&query.body),
                    projection: inner.fold_exprs(&query.projection),
                }))
            }
            RelationNode::Projection { from, exprs } => {
                if visible == self.0.len() {
                    self.fold_projection(from, exprs)
                } else {
                    let mut inner = Freshen(self.0[..visible].to_vec());
                    let node = inner.fold_projection(from, exprs);
                    self.0.extend(inner.0.into_iter().skip(visible));
                    node
                }
            }
            RelationNode::Table(table) => RelationNode::Table(table.clone()),
            RelationNode::Unnest(columns) => RelationNode::Unnest(columns.clone()),
        };
        let id = RelationId::new();
        // Push new binding to replace all references to this relation with the new relation id.
        self.0.push((relation.id, id));
        Relation { id, node }
    }
}

impl FieldTransformer<mode::Expr, mode::Expr> for Freshen {
    fn transform<T>(&mut self, field: &Expr<T>) -> Expr<T> {
        self.fold_expr(field.clone())
    }
}
