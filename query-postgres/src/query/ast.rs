use crate::query::{
    Expr, Ident, OrderExpr,
    relation::{Relation, TableRelation},
};

#[derive(Clone, Copy, Debug)]
pub(crate) enum JoinKind {
    Cross,
    Inner,
    Left,
    Right,
    Full,
}

#[derive(Debug)]
pub(crate) struct Join<R = Relation> {
    pub(crate) kind: JoinKind,
    pub(crate) lateral: bool,
    pub(crate) relation: R,
    pub(crate) on: Option<Expr>,
}

#[derive(Debug)]
pub(crate) struct FromClause {
    pub(crate) source: Relation,
    pub(crate) joins: Vec<Join>,
}

impl FromClause {
    pub(crate) fn new(source: Relation) -> Self {
        Self {
            source,
            joins: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct SelectBody {
    pub(crate) from: FromClause,
    pub(crate) filters: Vec<Expr>,
    pub(crate) orders: Vec<OrderExpr>,
    pub(crate) limit: Option<u64>,
}

impl SelectBody {
    pub(crate) fn new(from: Relation) -> Self {
        Self {
            from: FromClause::new(from),
            filters: Vec::new(),
            orders: Vec::new(),
            limit: None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct SelectAst {
    pub(crate) body: SelectBody,
    pub(crate) projection: Vec<Expr>,
}

pub struct Values {
    pub(super) rows: Vec<Vec<Option<Expr>>>,
}

pub struct SelectSource {
    pub(super) columns: Vec<Ident>,
    pub(super) query: SelectAst,
}

pub enum InsertSource {
    Values(Values),
    Select(SelectSource),
}

impl From<Values> for InsertSource {
    fn from(values: Values) -> Self {
        Self::Values(values)
    }
}

impl From<SelectSource> for InsertSource {
    fn from(source: SelectSource) -> Self {
        Self::Select(source)
    }
}

impl InsertSource {
    pub(super) fn map_select(self, map: impl FnOnce(SelectAst) -> SelectAst) -> Self {
        match self {
            Self::Values(_) => self,
            Self::Select(source) => Self::Select(SelectSource {
                query: map(source.query),
                ..source
            }),
        }
    }
}

pub(super) struct InsertAst<S = InsertSource> {
    pub(super) target: TableRelation,
    pub(super) source: S,
}

impl<S: Into<InsertSource>> InsertAst<S> {
    pub(super) fn erase(self) -> InsertAst {
        InsertAst {
            target: self.target,
            source: self.source.into(),
        }
    }
}

pub(super) struct UpdateAst {
    pub(super) target: TableRelation,
    pub(super) assignments: Vec<(Ident, Expr)>,
    pub(super) source: Option<Relation>,
    pub(super) filters: Vec<Expr>,
}
