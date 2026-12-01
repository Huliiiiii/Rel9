mod input;
mod project;
mod query_input;
mod row;
mod table;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

/// Constructs a projection that decodes query results.
///
/// The following queries are equivalent:
///
/// ```
/// use rel9::query::{ProjectionExt, select as pg};
/// use rel9_macro::{project, table};
///
/// #[table]
/// struct User { id: i32, name: String }
///
/// struct UserName { id: i32, name: String }
///
/// let a = pg::from(User::table())
///     .map(|user| project!(UserName { id: user.id, name: user.name }))
///     .compile();
///
/// let b = pg::from(User::table())
///     .map(|user| {
///         ProjectionExt::map_value((user.id, user.name), |(id, name)| UserName { id, name })
///     })
///     .compile();
/// ```
#[proc_macro]
pub fn project(input: TokenStream) -> TokenStream {
    match project::expand(parse_macro_input!(input as syn::ExprStruct)) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}

/// Defines a query row.
///
/// Only available on named fields structs.
///
/// # Attributes
/// - `derive`: forwards the derives to the generated row struct.
///
/// ```
/// use rel9::query::{mode, select as pg};
/// use rel9_macro::{row, table};
///
/// #[table]
/// struct User { id: i32, name: String }
///
/// #[row]
/// struct UserName { name: String }
///
/// let query = pg::from(User::table())
///     .map(|user| UserName::<mode::Expr> { name: user.name })
///     .compile();
///
/// assert_eq!(query.statement().sql(), r#"SELECT t0."name" FROM "user" AS t0"#);
/// ```
#[proc_macro_attribute]
pub fn row(args: TokenStream, input: TokenStream) -> TokenStream {
    let mut options = row::Args::default();
    let parser = syn::meta::parser(|meta| options.parse(meta));
    parse_macro_input!(args with parser);
    match row::expand(options, parse_macro_input!(input as DeriveInput)) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}

/// Defines a query row of a database table.
///
/// # Attributes
/// - name: overrides the table name (default: struct name in snake case).
/// - `derive`: forwards the derives to the generated row struct.
///
/// # Associated functions
/// - `table()`: returns the table schema.
///
/// ```
/// use rel9::query::select as pg;
/// use rel9_macro::table;
///
/// #[table(name = "users")]
/// struct User { id: i32 }
///
/// let query = pg::from(User::table()).compile();
/// assert_eq!(query.statement().sql(), r#"SELECT t0."id" FROM "users" AS t0"#);
/// ```
#[proc_macro_attribute]
pub fn table(args: TokenStream, input: TokenStream) -> TokenStream {
    let mut options = table::Args::default();
    let parser = syn::meta::parser(|meta| options.parse(meta));
    parse_macro_input!(args with parser);
    match table::expand(options, parse_macro_input!(input as DeriveInput)) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}

/// Derives typed query parameters for a unit or named-field struct.
///
/// Type and const parameters are not supported yet.
///
/// ```
/// use rel9::query::select as pg;
/// use rel9_macro::{QueryInput, table};
///
/// #[table]
/// struct User { name: String }
///
/// #[derive(QueryInput)]
/// struct ByRef<'a> { name: &'a String }
///
/// let query = pg::query::<ByRef<'_>, _>(|input| {
///     pg::from(User::table()).filter(|user| user.name().eq(input.name))
/// }).compile();
///
/// let name = "alice".to_owned();
/// let input = ByRef { name: &name };
/// let bound = query.bind(&input);
///
/// assert_eq!(bound.template.statement().sql(), r#"SELECT t0."name" FROM "user" AS t0 WHERE t0."name" = $1"#);
/// ```
#[proc_macro_derive(QueryInput)]
pub fn derive_query_input(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    match query_input::expand(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}
