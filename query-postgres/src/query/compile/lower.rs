use crate::query::{
    ast::{SelectAst, SelectBody},
    fold::{Column, ScopedFold},
    relation::{Relation, RelationNode},
};

#[derive(Default)]
pub(super) struct Lower(Vec<(Column, Column)>);

fn rebind_column(column: Column, bindings: &[(Column, Column)]) -> Column {
    bindings
        .iter()
        .rev()
        .find_map(|(original, replacement)| (*original == column).then_some(*replacement))
        .unwrap_or(column)
}

impl Lower {
    pub(super) fn fold_select(&mut self, query: SelectAst) -> SelectAst {
        let body = query.body;
        let from = self.fold_from(body.from.source, body.from.joins.into_iter());
        SelectAst {
            body: self.fold_clauses(
                from,
                body.filters.into_iter(),
                body.orders.into_iter(),
                body.limit,
            ),
            projection: query
                .projection
                .into_iter()
                .map(|expr| self.fold_expr(expr))
                .collect(),
        }
    }
}

impl ScopedFold<Relation> for Lower {
    fn binding_count(&self) -> usize {
        self.0.len()
    }

    fn fold_column(&self, column: Column) -> Column {
        rebind_column(column, &self.0)
    }

    fn fold_relation(&mut self, relation: Relation, visible: usize) -> Relation {
        let node = match relation.node {
            RelationNode::Projection { from, exprs } => {
                let mut inner = Lower(self.0[..visible].to_vec());
                let from = inner.fold_from(from.source, from.joins.into_iter());
                let mut exprs: Vec<_> = exprs
                    .into_iter()
                    .map(|expr| inner.fold_expr(expr))
                    .collect();

                // Keep the typed projection prefix stable; hidden columns follow it.
                let mut exports = Vec::new();
                let rels = std::iter::once(&from.source)
                    .chain(from.joins.iter().map(|join| &join.relation));
                for rel in rels {
                    let columns = match &rel.node {
                        RelationNode::Table(table) => table.fields.len(),
                        RelationNode::Unnest(columns) => columns.len(),
                        RelationNode::DerivedTable(query) => query.projection.len(),
                        RelationNode::Projection { .. } => {
                            unreachable!("projection should be lowered")
                        }
                    };
                    for index in 0..columns {
                        let field = u16::try_from(index).expect("column index should fit in u16");
                        let column = rel.column(field);
                        let index = exprs
                            .iter()
                            .position(|expr| *expr == column)
                            .unwrap_or_else(|| {
                                let index = exprs.len();
                                exprs.push(column);
                                index
                            });
                        let output = u16::try_from(index).expect("column index should fit in u16");
                        exports.push(((rel.id, field), (relation.id, output)));
                    }
                }

                for (_, column) in &mut inner.0[visible..] {
                    *column = rebind_column(*column, &exports);
                }
                self.0.extend(inner.0.into_iter().skip(visible));
                self.0.extend(exports);

                let query = SelectAst {
                    body: SelectBody {
                        from,
                        filters: Vec::new(),
                        orders: Vec::new(),
                        limit: None,
                    },
                    projection: exprs,
                };
                RelationNode::DerivedTable(Box::new(query))
            }
            RelationNode::DerivedTable(query) => {
                let mut inner = Lower(self.0[..visible].to_vec());
                RelationNode::DerivedTable(Box::new(inner.fold_select(*query)))
            }
            node => node,
        };

        Relation { node, ..relation }
    }
}
