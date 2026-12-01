use std::ops::{Add, Sub};

use super::{
    Expr,
    expr::ExprNode,
    operator::BinaryOp,
    params::{ParamType, SqlType},
};

#[derive(Debug)]
pub(crate) enum Literal {
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Text(String),
    Bytes(Vec<u8>),
    Null(SqlType),
}

impl PartialEq for Literal {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::I16(left), Self::I16(right)) => left == right,
            (Self::I32(left), Self::I32(right)) => left == right,
            (Self::I64(left), Self::I64(right)) => left == right,
            // Match the rendered SQL: NaNs share a spelling, and zeros retain their sign.
            (Self::F32(left), Self::F32(right)) => {
                left.to_bits() == right.to_bits() || (left.is_nan() && right.is_nan())
            }
            (Self::F64(left), Self::F64(right)) => {
                left.to_bits() == right.to_bits() || (left.is_nan() && right.is_nan())
            }
            (Self::Text(left), Self::Text(right)) => left == right,
            (Self::Bytes(left), Self::Bytes(right)) => left == right,
            (Self::Null(left), Self::Null(right)) => left == right,
            _ => false,
        }
    }
}

impl From<bool> for Expr<bool> {
    fn from(value: bool) -> Self {
        Self::from_node(ExprNode::Boolean(value))
    }
}

impl From<&str> for Expr<String> {
    fn from(value: &str) -> Self {
        Self::from(value.to_owned())
    }
}

impl<T: ParamType> From<Option<T>> for Expr<Option<T>>
where
    Expr<T>: From<T>,
{
    fn from(value: Option<T>) -> Self {
        match value {
            Some(value) => Expr::from(value).nullable(),
            None => Self::from_node(ExprNode::Literal(Literal::Null(T::ty()))),
        }
    }
}

impl<T: Into<Literal>> From<T> for Expr<T> {
    fn from(value: T) -> Self {
        Self::from_node(ExprNode::Literal(value.into()))
    }
}

macro_rules! literals {
    ($($ty:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<$ty> for Literal {
                fn from(value: $ty) -> Self {
                    Self::$variant(value)
                }
            }
        )+
    };
}

literals!(
    i16 => I16,
    i32 => I32,
    i64 => I64,
    f32 => F32,
    f64 => F64,
    String => Text,
    Vec<u8> => Bytes,
);

macro_rules! arithmetic {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl<Rhs: Into<Expr<$ty>>> Add<Rhs> for Expr<$ty> {
                type Output = Self;

                fn add(self, rhs: Rhs) -> Self {
                    Self::binary(BinaryOp::Add, self.erase(), rhs.into().erase())
                }
            }

            impl<Rhs: Into<Expr<$ty>>> Sub<Rhs> for Expr<$ty> {
                type Output = Self;

                fn sub(self, rhs: Rhs) -> Self {
                    Self::binary(BinaryOp::Sub, self.erase(), rhs.into().erase())
                }
            }
        )+
    };
}

arithmetic!(i16, i32, i64, f32, f64);
