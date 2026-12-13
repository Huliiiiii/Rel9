use crate::query::{Expr, OrderExpr, relation::Relation};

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
