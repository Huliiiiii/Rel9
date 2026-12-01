mod lower;
mod render;
mod scope;

use crate::Statement;

use super::{
    Expr,
    ast::{InsertAst, SelectAst, UpdateAst},
    fold::ScopedFold,
    params::InputScope,
};
use lower::Lower;
use render::Renderer;

pub(super) fn select(ast: SelectAst, input_scope: Option<InputScope>) -> Statement {
    let ast = Lower::default().fold_select(ast);
    let mut renderer = Renderer::new(input_scope);
    renderer.render_select(&ast, None);
    renderer.finish()
}

pub(super) fn insert(
    mut ast: InsertAst,
    returning: Option<&[Expr]>,
    input_scope: Option<InputScope>,
) -> Statement {
    ast.source = ast
        .source
        .map_select(|query| Lower::default().fold_select(query));

    let mut renderer = Renderer::new(input_scope);
    renderer.render_insert(ast, returning);
    renderer.finish()
}

pub(super) fn update(
    mut ast: UpdateAst,
    returning: Option<&[Expr]>,
    input_scope: Option<InputScope>,
) -> Statement {
    let mut lower = Lower::default();
    ast.source = ast.source.map(|source| lower.fold_relation(source, 0));
    ast.assignments = ast
        .assignments
        .into_iter()
        .map(|(column, expr)| (column, lower.fold_expr(expr)))
        .collect();
    ast.filters = ast
        .filters
        .into_iter()
        .map(|expr| lower.fold_expr(expr))
        .collect();

    let mut renderer = Renderer::new(input_scope);
    renderer.render_update(ast, returning);
    renderer.finish()
}
