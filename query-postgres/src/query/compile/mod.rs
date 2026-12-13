mod lower;
mod render;
mod scope;

use crate::Statement;

use super::{ast::SelectAst, params::InputScope};
use lower::Lower;
use render::Renderer;

pub(super) fn select(ast: SelectAst, input_scope: Option<InputScope>) -> Statement {
    let ast = Lower::default().fold_select(ast);
    let mut renderer = Renderer::new(input_scope);
    renderer.render_select(&ast, None);
    renderer.finish()
}
