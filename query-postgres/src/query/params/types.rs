#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SqlType {
    Bool,
    Int2,
    Int4,
    Int8,
    Float4,
    Float8,
    Text,
    Bytea,
    Array(Box<Self>),
}

impl std::fmt::Display for SqlType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool => f.write_str("boolean"),
            Self::Int2 => f.write_str("smallint"),
            Self::Int4 => f.write_str("integer"),
            Self::Int8 => f.write_str("bigint"),
            Self::Float4 => f.write_str("real"),
            Self::Float8 => f.write_str("double precision"),
            Self::Text => f.write_str("text"),
            Self::Bytea => f.write_str("bytea"),
            Self::Array(element) => write!(f, "{element}[]"),
        }
    }
}

mod sealed {
    pub trait Sealed {}
}

pub(in crate::query) trait ParamType: sealed::Sealed {
    fn ty() -> SqlType;
}

pub(in crate::query) trait ArrayElement: ParamType {}

impl<T: ArrayElement> sealed::Sealed for Vec<T> {}

impl<T: ArrayElement> ParamType for Vec<T> {
    fn ty() -> SqlType {
        SqlType::Array(Box::new(T::ty()))
    }
}

macro_rules! sql_params {
    ($($ty:ty => $sql:expr;)+) => {
        $(
            impl sealed::Sealed for $ty {}

            impl ParamType for $ty {
                fn ty() -> SqlType {
                    $sql
                }
            }

            impl ArrayElement for $ty {}

            impl sealed::Sealed for Option<$ty> {}

            impl ParamType for Option<$ty> {
                fn ty() -> SqlType {
                    $sql
                }
            }

            impl ArrayElement for Option<$ty> {}
        )+
    };
}

sql_params! {
    bool => SqlType::Bool;
    i16 => SqlType::Int2;
    i32 => SqlType::Int4;
    i64 => SqlType::Int8;
    f32 => SqlType::Float4;
    f64 => SqlType::Float8;
    String => SqlType::Text;
    Vec<u8> => SqlType::Bytea;
}
