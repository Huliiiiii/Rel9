use std::{fmt::Write, num::NonZeroUsize};

use rel9_core::types::ParamId;

use crate::{
    query::{
        Expr, Ident, OrderExpr,
        ast::{InsertAst, InsertSource, JoinKind, SelectAst, UpdateAst, Values},
        expr::ExprNode,
        literal::Literal,
        operator::{BinaryOp, UnaryOp},
        params::{InputScope, SqlType},
        relation::{Relation, RelationNode, Table},
    },
    statement::{Param, Statement},
};

use super::scope::{Binding, BoundJoin, Scope};

pub(super) struct Renderer {
    sql: String,
    params: Vec<Param>,
    placeholder_indices: Vec<Option<NonZeroUsize>>,
    next_alias: usize,
    input_scope: Option<InputScope>,
}

impl Renderer {
    pub(super) fn new(input_scope: Option<InputScope>) -> Self {
        Self {
            sql: String::new(),
            params: Vec::new(),
            placeholder_indices: Vec::new(),
            next_alias: 0,
            input_scope,
        }
    }

    pub(super) fn finish(self) -> Statement {
        Statement {
            sql: self.sql,
            params: self.params,
        }
    }

    fn allocate_alias(&mut self) -> usize {
        let alias = self.next_alias;
        self.next_alias += 1;
        alias
    }

    fn bind_relation<'a>(&mut self, relation: &'a Relation) -> Binding<'a> {
        Binding {
            relation,
            alias: self.allocate_alias(),
        }
    }

    #[inline(always)]
    fn render_list<T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        prefix: &str,
        separator: &str,
        suffix: &str,
        mut render: impl FnMut(&mut Self, T),
    ) {
        let mut items = items.into_iter();
        let Some(first) = items.next() else {
            return;
        };

        self.sql.push_str(prefix);
        render(self, first);
        for item in items {
            self.sql.push_str(separator);
            render(self, item);
        }
        self.sql.push_str(suffix);
    }

    #[inline(always)]
    fn render_ident(&mut self, ident: &str) {
        self.sql.push('"');
        for character in ident.chars() {
            if character == '"' {
                self.sql.push('"');
            }
            self.sql.push(character);
        }
        self.sql.push('"');
    }

    fn render_param(&mut self, param_id: ParamId, sql_type: &SqlType) {
        assert!(
            self.input_scope
                .is_some_and(|scope| scope == param_id.scope),
            "parameter refers to a different query input scope",
        );

        let input_index = usize::from(param_id.index);
        if self.placeholder_indices.len() <= input_index {
            self.placeholder_indices.resize(input_index + 1, None);
        }

        let placeholder_index = self.placeholder_indices[input_index].get_or_insert_with(|| {
            self.params.push(Param {
                index: input_index,
                ty: sql_type.clone(),
            });
            NonZeroUsize::new(self.params.len())
                .expect("inserting a parameter makes the list nonempty")
        });
        write!(self.sql, "${placeholder_index}").unwrap();
    }

    #[inline(always)]
    fn render_operand(&mut self, expr: &Expr, scope: &Scope<'_>) {
        match &*expr.0 {
            ExprNode::Binary { .. } | ExprNode::Unary { .. } => {
                self.sql.push('(');
                self.render_expr(expr, scope);
                self.sql.push(')');
            }
            _ => self.render_expr(expr, scope),
        }
    }

    #[inline(always)]
    fn render_infix(&mut self, operator: &str, left: &Expr, right: &Expr, scope: &Scope<'_>) {
        self.render_operand(left, scope);
        self.sql.push_str(operator);
        self.render_operand(right, scope);
    }

    #[inline(always)]
    fn render_logical(&mut self, operator: &str, left: &Expr, right: &Expr, scope: &Scope<'_>) {
        self.sql.push('(');
        self.render_expr(left, scope);
        self.sql.push_str(operator);
        self.render_expr(right, scope);
        self.sql.push(')');
    }

    #[inline(always)]
    fn render_quantified_comparison(
        &mut self,
        operator: &str,
        quantifier: &str,
        left: &Expr,
        right: &Expr,
        scope: &Scope<'_>,
    ) {
        self.render_operand(left, scope);
        self.sql.push_str(operator);
        write!(self.sql, "{quantifier}(").unwrap();
        self.render_operand(right, scope);
        self.sql.push(')');
    }

    fn render_integer_literal(&mut self, value: i64, ty: SqlType) {
        write!(self.sql, "({value})::{ty}").unwrap();
    }

    fn render_text_literal(&mut self, value: &str) {
        self.sql.push_str("E'");
        let mut start = 0;
        for (index, character) in value.char_indices() {
            let escaped = match character {
                '\\' => "\\\\",
                '\'' => "''",
                '\0' => "\\000",
                _ => continue,
            };
            self.sql.push_str(&value[start..index]);
            self.sql.push_str(escaped);
            start = index + character.len_utf8();
        }
        self.sql.push_str(&value[start..]);
        self.sql.push_str("'::text");
    }

    fn render_literal(&mut self, literal: &Literal) {
        match literal {
            Literal::I16(value) => self.render_integer_literal(i64::from(*value), SqlType::Int2),
            Literal::I32(value) => self.render_integer_literal(i64::from(*value), SqlType::Int4),
            Literal::I64(value) => self.render_integer_literal(*value, SqlType::Int8),
            Literal::F32(value) => write!(self.sql, "'{value}'::{}", SqlType::Float4).unwrap(),
            Literal::F64(value) => write!(self.sql, "'{value}'::{}", SqlType::Float8).unwrap(),
            Literal::Text(value) => self.render_text_literal(value),
            Literal::Bytes(value) => {
                self.sql.push_str("E'\\\\x");
                for byte in value {
                    write!(self.sql, "{byte:02x}").unwrap();
                }
                self.sql.push_str("'::bytea");
            }
            Literal::Null(ty) => write!(self.sql, "NULL::{ty}").unwrap(),
        }
    }

    fn render_expr(&mut self, expr: &Expr, scope: &Scope<'_>) {
        match &*expr.0 {
            ExprNode::Boolean(value) => self.sql.push_str(if *value { "TRUE" } else { "FALSE" }),
            ExprNode::Literal(literal) => self.render_literal(literal),
            ExprNode::Column {
                relation: relation_id,
                field,
            } => {
                let binding = scope
                    .resolve(*relation_id)
                    .expect("the column source should be visible in this scope");
                write!(self.sql, "t{}.", binding.alias).unwrap();
                match &binding.relation.node {
                    RelationNode::Table(table) => {
                        let name = table
                            .fields
                            .get(usize::from(*field))
                            .expect("the table should contain the referenced column");
                        self.render_ident(name);
                    }
                    RelationNode::DerivedTable(_) | RelationNode::Projection { .. } => {
                        write!(self.sql, "c{field}").unwrap();
                    }
                    RelationNode::Unnest(fields) => {
                        let column = fields
                            .get(usize::from(*field))
                            .expect("the UNNEST source should contain the referenced column");
                        self.render_ident(column.name);
                    }
                }
            }
            ExprNode::Param { param_id, sql_type } => self.render_param(*param_id, sql_type),
            ExprNode::Unary { op, expr } => match op {
                UnaryOp::Not => {
                    self.sql.push_str("NOT (");
                    self.render_expr(expr, scope);
                    self.sql.push(')');
                }
                UnaryOp::IsNull => {
                    self.render_operand(expr, scope);
                    self.sql.push_str(" IS NULL");
                }
                UnaryOp::IsNotNull => {
                    self.render_operand(expr, scope);
                    self.sql.push_str(" IS NOT NULL");
                }
                UnaryOp::IsTrue => {
                    self.render_operand(expr, scope);
                    self.sql.push_str(" IS TRUE");
                }
            },
            ExprNode::Binary { op, left, right } => match op {
                BinaryOp::Add => self.render_infix(" + ", left, right, scope),
                BinaryOp::Sub => self.render_infix(" - ", left, right, scope),
                BinaryOp::Eq => self.render_infix(" = ", left, right, scope),
                BinaryOp::IsNotDistinctFrom => {
                    self.render_infix(" IS NOT DISTINCT FROM ", left, right, scope)
                }
                BinaryOp::Gt => self.render_infix(" > ", left, right, scope),
                BinaryOp::Gte => self.render_infix(" >= ", left, right, scope),
                BinaryOp::Like => self.render_infix(" LIKE ", left, right, scope),

                BinaryOp::And => self.render_logical(" AND ", left, right, scope),
                BinaryOp::Or => self.render_logical(" OR ", left, right, scope),

                BinaryOp::EqAny => {
                    self.render_quantified_comparison(" = ", "ANY", left, right, scope)
                }
                BinaryOp::EqAll => {
                    self.render_quantified_comparison(" = ", "ALL", left, right, scope)
                }
                BinaryOp::GtAny => {
                    self.render_quantified_comparison(" > ", "ANY", left, right, scope)
                }
                BinaryOp::GtAll => {
                    self.render_quantified_comparison(" > ", "ALL", left, right, scope)
                }
                BinaryOp::GteAny => {
                    self.render_quantified_comparison(" >= ", "ANY", left, right, scope)
                }
                BinaryOp::GteAll => {
                    self.render_quantified_comparison(" >= ", "ALL", left, right, scope)
                }
                BinaryOp::LikeAny => {
                    self.render_quantified_comparison(" LIKE ", "ANY", left, right, scope)
                }
                BinaryOp::LikeAll => {
                    self.render_quantified_comparison(" LIKE ", "ALL", left, right, scope)
                }
            },
        }
    }

    #[inline(always)]
    fn render_projection(&mut self, projection: &[Expr], scope: &Scope<'_>) {
        self.render_list(projection, " ", ", ", "", |renderer, expr| {
            renderer.render_expr(expr, scope);
        });
    }

    #[inline(always)]
    fn render_filters(&mut self, filters: &[Expr], scope: &Scope<'_>) {
        self.render_list(filters, " WHERE ", " AND ", "", |renderer, predicate| {
            renderer.render_expr(predicate, scope);
        });
    }

    #[inline(always)]
    fn render_orders(&mut self, orders: &[OrderExpr], scope: &Scope<'_>) {
        self.render_list(orders, " ORDER BY ", ", ", "", |renderer, order| {
            renderer.render_expr(&order.expr, scope);
            if order.descending {
                renderer.sql.push_str(" DESC");
            }
        });
    }

    #[inline(always)]
    fn render_limit(&mut self, limit: Option<u64>) {
        if let Some(limit) = limit {
            write!(self.sql, " LIMIT {limit}").unwrap();
        }
    }

    fn render_table(&mut self, table: &Table, alias: usize) {
        self.render_ident(&table.name);
        write!(self.sql, " AS t{alias}").unwrap();
    }

    fn render_source(&mut self, binding: Binding<'_>, parent: Option<&Scope<'_>>) {
        let alias = binding.alias;
        match &binding.relation.node {
            RelationNode::Table(table) => self.render_table(table, alias),
            RelationNode::Unnest(columns) => {
                self.sql.push_str("unnest(");
                self.render_list(columns.iter(), "", ", ", "", |renderer, column| {
                    renderer.render_param(column.param_id, &column.sql_type);
                    write!(renderer.sql, "::{}", column.sql_type).unwrap();
                });
                write!(self.sql, ") AS t{alias}(").unwrap();
                self.render_list(columns.iter(), "", ", ", "", |renderer, column| {
                    renderer.render_ident(column.name);
                });
                self.sql.push(')');
            }
            RelationNode::DerivedTable(query) => {
                self.sql.push('(');
                self.render_select(query, parent);
                write!(self.sql, ") AS t{alias}").unwrap();
                self.render_list(
                    0..query.projection.len(),
                    "(",
                    ", ",
                    ")",
                    |renderer, index| {
                        write!(renderer.sql, "c{index}").unwrap();
                    },
                );
            }
            RelationNode::Projection { .. } => unreachable!("projection should be lowered"),
        }
    }

    fn render_joins(&mut self, scope: &Scope<'_>) {
        let mut visible = Scope {
            joins: &[],
            ..*scope
        };
        for (index, BoundJoin { join, binding }) in scope.joins.iter().enumerate() {
            let keyword = match join.kind {
                JoinKind::Cross => " CROSS JOIN ",
                JoinKind::Inner => " INNER JOIN ",
                JoinKind::Left => " LEFT JOIN ",
                JoinKind::Right => " RIGHT JOIN ",
                JoinKind::Full => " FULL JOIN ",
            };
            self.sql.push_str(keyword);
            if join.lateral {
                self.sql.push_str("LATERAL ");
            }
            let parent = if join.lateral {
                Some(&visible)
            } else {
                scope.parent
            };
            self.render_source(*binding, parent);

            visible.joins = &scope.joins[..=index];
            if let Some(on) = &join.on {
                self.sql.push_str(" ON ");
                self.render_expr(on, &visible);
            }
        }
    }

    pub(super) fn render_select(&mut self, select: &SelectAst, parent: Option<&Scope<'_>>) {
        let body = &select.body;
        let source = self.bind_relation(&body.from.source);
        let joins: Vec<_> = body
            .from
            .joins
            .iter()
            .map(|join| BoundJoin {
                join,
                binding: self.bind_relation(&join.relation),
            })
            .collect();
        let scope = Scope {
            parent,
            bindings: &[source],
            joins: &joins,
        };

        self.sql.push_str("SELECT");
        self.render_projection(&select.projection, &scope);
        self.sql.push_str(" FROM ");
        self.render_source(source, parent);

        self.render_joins(&scope);

        self.render_filters(&body.filters, &scope);
        self.render_orders(&body.orders, &scope);
        self.render_limit(body.limit);
    }

    fn render_returning(&mut self, returning: Option<&[Expr]>, target: Binding<'_>) {
        let Some(projection) = returning else {
            return;
        };
        self.sql.push_str(" RETURNING");
        if projection.is_empty() {
            self.sql.push_str(" 1");
            return;
        }
        let scope = Scope {
            bindings: &[target],
            ..Default::default()
        };
        self.render_projection(projection, &scope);
    }

    fn render_insert_columns(&mut self, columns: &[Ident]) {
        self.render_list(columns, "(", ", ", ") ", |renderer, column| {
            renderer.render_ident(column);
        });
    }

    fn render_values(&mut self, fields: &[Ident], values: Values) {
        if values.rows.is_empty() || fields.is_empty() {
            write!(
                self.sql,
                "SELECT FROM generate_series(1, {})",
                values.rows.len()
            )
            .unwrap();
            return;
        }

        self.render_insert_columns(fields);
        let scope = Scope::default();
        self.render_list(values.rows, "VALUES ", ", ", "", |renderer, row| {
            renderer.render_list(row, "(", ", ", ")", |renderer, field| match field {
                Some(expr) => renderer.render_expr(&expr, &scope),
                None => renderer.sql.push_str("DEFAULT"),
            });
        });
    }

    pub(super) fn render_insert(
        &mut self,
        InsertAst { target, source }: InsertAst,
        returning: Option<&[Expr]>,
    ) {
        let alias = self.allocate_alias();
        self.sql.push_str("INSERT INTO ");
        self.render_table(&target.table, alias);
        self.sql.push(' ');

        match source {
            InsertSource::Select(source) => {
                self.render_insert_columns(&source.columns);
                self.render_select(&source.query, None);
            }
            InsertSource::Values(values) => self.render_values(target.fields(), values),
        }

        let relation = target.into();
        self.render_returning(
            returning,
            Binding {
                relation: &relation,
                alias,
            },
        );
    }

    pub(super) fn render_update(
        &mut self,
        UpdateAst {
            target,
            assignments,
            source,
            filters,
        }: UpdateAst,
        returning: Option<&[Expr]>,
    ) {
        let relation = target.into();
        let target = self.bind_relation(&relation);
        let source = source.as_ref().map(|relation| self.bind_relation(relation));
        let scope = Scope {
            bindings: match source {
                Some(source) => &[target, source],
                None => &[target],
            },
            ..Default::default()
        };

        self.sql.push_str("UPDATE ");
        self.render_source(target, None);
        self.sql.push_str(" SET");
        self.render_list(&assignments, " ", ", ", "", |renderer, (column, expr)| {
            renderer.render_ident(column);
            renderer.sql.push_str(" = ");
            renderer.render_expr(expr, &scope);
        });
        if let Some(source) = source {
            self.sql.push_str(" FROM ");
            self.render_source(source, None);
        }
        self.render_filters(&filters, &scope);
        self.render_returning(returning, target);
    }
}
