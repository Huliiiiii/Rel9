use crate::{
    Statement,
    query::{
        Expr, Ident,
        ast::{InsertAst, UpdateAst, Values},
        columns::Columns,
        compile, mode,
        params::InputScope,
        relation::TableRelation,
    },
};

impl<R: Columns<mode::Assignment>> Extend<R> for Values {
    fn extend<I: IntoIterator<Item = R>>(&mut self, rows: I) {
        self.rows.extend(rows.into_iter().map(|row| {
            let mut fields = Vec::new();
            row.visit_fields(&mut |expr: Option<Expr>| fields.push(expr));
            fields
        }));
    }
}

impl TableRelation {
    pub(super) fn visit_assignments(
        &self,
        row: &impl Columns<mode::Assignment>,
        mut visit: impl FnMut(Ident, Expr),
    ) {
        let fields = self.fields();
        let mut index = 0;
        row.visit_fields(&mut |expr: Option<Expr>| {
            let column = fields
                .get(index)
                .expect("each assignment field should have a corresponding target column");
            if let Some(expr) = expr {
                visit(column.clone(), expr);
            }
            index += 1;
        });
        assert_eq!(
            index,
            fields.len(),
            "assignment row does not match the target columns"
        );
    }
}

pub(super) enum WriteAst {
    Insert(InsertAst),
    Update(UpdateAst),
}

impl WriteAst {
    pub(super) fn compile(self, returning: &[Expr], input_scope: Option<InputScope>) -> Statement {
        match self {
            Self::Insert(ast) => compile::insert(ast, Some(returning), input_scope),
            Self::Update(ast) => compile::update(ast, Some(returning), input_scope),
        }
    }
}
