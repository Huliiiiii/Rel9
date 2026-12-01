#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Not,
    IsNull,
    IsNotNull,
    IsTrue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add,
    Sub,
    And,
    Or,
    Eq,
    IsNotDistinctFrom,
    EqAny,
    EqAll,
    Gt,
    GtAny,
    GtAll,
    Gte,
    GteAny,
    GteAll,
    Like,
    LikeAny,
    LikeAll,
}
