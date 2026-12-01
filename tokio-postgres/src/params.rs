use rel9::Statement;
use tokio_postgres::types::ToSql;

pub trait BindParams {
    /// Returns the parameter at the zero-based index in the input's field order.
    ///
    /// # Panics
    ///
    /// Panics if the index is out of bounds.
    fn param(&self, index: usize) -> &(dyn ToSql + Sync);
}

macro_rules! tuple_param {
    ($index:expr; $($receiver:ident.$field:tt),* $(,)?) => {
        match $index {
            $($field => &$receiver.$field,)*
            _ => panic!("parameter index must refer to an input field"),
        }
    };
}

fortuples::fortuples! {
    #[tuples::min_size(0)]
    #[tuples::max_size(21)]
    impl BindParams for #Tuple
    where #(#Member: ToSql + Sync),* {
        fn param(&self, index: usize) -> &(dyn ToSql + Sync) {
            tuple_param!(index; #(#self),*)
        }
    }
}

pub(crate) fn ordered_params<'a>(
    statement: &'a Statement,
    bound_values: &'a impl BindParams,
) -> impl ExactSizeIterator<Item = &'a (dyn ToSql + Sync)> {
    statement
        .params()
        .iter()
        .map(move |param| bound_values.param(param.index))
}
