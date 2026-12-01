use std::{fmt, marker::PhantomData, sync::Arc};

use rel9_core::types::ParamId;

use super::{
    Erased,
    comparison::{ComparisonArg, NullLift2, Nullability},
    literal::Literal,
    operator::{BinaryOp, UnaryOp},
    params::{Param, ParamType, SqlType},
    relation::RelationId,
};

#[derive(Debug, PartialEq)]
pub(crate) enum ExprNode {
    Boolean(bool),
    Literal(Literal),
    Column {
        relation: RelationId,
        field: u16,
    },
    Param {
        param_id: ParamId,
        sql_type: SqlType,
    },
    Unary {
        op: UnaryOp,
        expr: Expr,
    },
    Binary {
        op: BinaryOp,
        left: Expr,
        right: Expr,
    },
}

#[derive_where::derive_where(Clone, PartialEq)]
pub struct Expr<T = Erased>(pub(crate) Arc<ExprNode>, PhantomData<fn() -> T>);

impl<T> fmt::Debug for Expr<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> Expr<T> {
    pub(crate) fn from_node(node: ExprNode) -> Self {
        Self(Arc::new(node), PhantomData)
    }

    pub(super) fn erase(self) -> Expr {
        self.cast()
    }

    pub(crate) fn cast<U>(self) -> Expr<U> {
        Expr(self.0, PhantomData)
    }

    pub(crate) fn binary(op: BinaryOp, left: Expr, right: Expr) -> Self {
        Self::from_node(ExprNode::Binary { op, left, right })
    }

    pub(crate) fn map_columns(
        self,
        map: &mut (impl FnMut(RelationId, u16) -> (RelationId, u16) + ?Sized),
    ) -> Self {
        let node = match &*self.0 {
            ExprNode::Boolean(_) | ExprNode::Literal(_) => return self,
            ExprNode::Column {
                relation: relation_id,
                field,
            } => {
                let (relation, field) = map(*relation_id, *field);
                ExprNode::Column { relation, field }
            }
            ExprNode::Param { .. } => return self,
            ExprNode::Unary { op, expr } => ExprNode::Unary {
                op: op.clone(),
                expr: expr.clone().map_columns(map),
            },
            ExprNode::Binary { op, left, right } => ExprNode::Binary {
                op: op.clone(),
                left: left.clone().map_columns(map),
                right: right.clone().map_columns(map),
            },
        };
        Self::from_node(node)
    }
}

impl<L: Nullability> Expr<L> {
    fn compare<R: Nullability<Base = L::Base>>(
        self,
        scalar: BinaryOp,
        any: BinaryOp,
        all: BinaryOp,
        right: impl Into<ComparisonArg<R>>,
    ) -> Expr<NullLift2<bool, L, R>> {
        let (op, right): (BinaryOp, Expr) = match right.into() {
            ComparisonArg::Scalar(right) => (scalar, right.erase()),
            ComparisonArg::Any(right) => (any, right.erase()),
            ComparisonArg::All(right) => (all, right.erase()),
        };
        Expr::binary(op, self.erase(), right)
    }

    /// Compares values with SQL `=`.
    ///
    /// Use [`is_null`](Self::is_null) to test for `NULL`.
    /// Use [`is_not_distinct_from`](Self::is_not_distinct_from) to treat two nulls as equal.
    pub fn eq<R: Nullability<Base = L::Base>>(
        self,
        right: impl Into<ComparisonArg<R>>,
    ) -> Expr<NullLift2<bool, L, R>> {
        self.compare(BinaryOp::Eq, BinaryOp::EqAny, BinaryOp::EqAll, right)
    }

    /// Compares values with SQL `IS NOT DISTINCT FROM`.
    pub fn is_not_distinct_from<R: Nullability<Base = L::Base>>(
        self,
        right: impl Into<Expr<R>>,
    ) -> Expr<bool> {
        Expr::binary(
            BinaryOp::IsNotDistinctFrom,
            self.erase(),
            right.into().erase(),
        )
    }

    /// Compares values with SQL `>`.
    pub fn gt<R: Nullability<Base = L::Base>>(
        self,
        right: impl Into<ComparisonArg<R>>,
    ) -> Expr<NullLift2<bool, L, R>> {
        self.compare(BinaryOp::Gt, BinaryOp::GtAny, BinaryOp::GtAll, right)
    }

    /// Compares values with SQL `>=`.
    pub fn gte<R: Nullability<Base = L::Base>>(
        self,
        right: impl Into<ComparisonArg<R>>,
    ) -> Expr<NullLift2<bool, L, R>> {
        self.compare(BinaryOp::Gte, BinaryOp::GteAny, BinaryOp::GteAll, right)
    }
}

impl<T> Expr<T> {
    pub fn nullable(self) -> Expr<Option<T>> {
        self.cast()
    }

    /// Tests a value with SQL `IS NULL`.
    pub fn is_null(self) -> Expr<bool> {
        self.unary(UnaryOp::IsNull)
    }

    /// Tests a value with SQL `IS NOT NULL`.
    pub fn is_not_null(self) -> Expr<bool> {
        self.unary(UnaryOp::IsNotNull)
    }

    fn unary<U>(self, op: UnaryOp) -> Expr<U> {
        Expr::from_node(ExprNode::Unary {
            op,
            expr: self.erase(),
        })
    }
}

impl Expr<bool> {
    pub(crate) fn true_literal() -> Self {
        Self::from_node(ExprNode::Boolean(true))
    }
}

impl<L: Nullability<Base = bool>> Expr<L> {
    pub fn and<R: Nullability<Base = bool>>(self, right: Expr<R>) -> Expr<NullLift2<bool, L, R>> {
        Expr::binary(BinaryOp::And, self.erase(), right.erase())
    }

    pub fn or<R: Nullability<Base = bool>>(self, right: Expr<R>) -> Expr<NullLift2<bool, L, R>> {
        Expr::binary(BinaryOp::Or, self.erase(), right.erase())
    }

    pub fn not(self) -> Self {
        self.unary(UnaryOp::Not)
    }

    /// Tests a boolean expression with SQL `IS TRUE`.
    pub fn is_true(self) -> Expr<bool> {
        self.unary(UnaryOp::IsTrue)
    }
}

impl<L: Nullability<Base = String>> Expr<L> {
    /// Compares text against a pattern with SQL `LIKE`.
    pub fn like<R: Nullability<Base = String>>(
        self,
        pattern: impl Into<ComparisonArg<R>>,
    ) -> Expr<NullLift2<bool, L, R>> {
        self.compare(
            BinaryOp::Like,
            BinaryOp::LikeAny,
            BinaryOp::LikeAll,
            pattern,
        )
    }
}

impl<T: ParamType> From<Param<T>> for Expr<T> {
    fn from(param: Param<T>) -> Self {
        Self::from_node(ExprNode::Param {
            param_id: param.id,
            sql_type: T::ty(),
        })
    }
}
