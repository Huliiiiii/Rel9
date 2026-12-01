mod lower;
mod render;
mod scope;

use crate::Statement;

use super::{ast::SelectAst, params::InputScope};
use lower::lower_select;
use render::Renderer;

pub(super) fn select(ast: SelectAst, input_scope: Option<InputScope>) -> Statement {
    let ast = lower_select(ast, Vec::new());
    let mut renderer = Renderer::new(input_scope);
    renderer.render_select(&ast, None);
    renderer.finish()
}
