pub mod decode;
pub mod params;
mod statement_cache;

use std::{collections::HashMap, fmt, future::Future, num::NonZeroUsize, pin::pin, sync::Arc};

use futures_util::{FutureExt, Stream, StreamExt, TryStreamExt, future::lazy};
use rel9::{
    Projection,
    query::{
        params::{
            QueryInput,
            record::{ArrayFields, InputRecord},
        },
        select::Select,
        template::{BoundTemplate, Rows, Template},
    },
};
use ruxl::{Env, FetchError, Request};
use ruxl_postgres::{CardinalityError, FromRows};
use tokio_postgres::Client;

use decode::{DecodeRow, RowDecoder};
use params::{BindParams, ordered_params};
use statement_cache::StatementCache;

#[derive(Debug, Clone)]
pub enum Error {
    Executor(Arc<tokio_postgres::Error>),
    Cardinality(CardinalityError),
}

pub type ExecError = FetchError<Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Executor(error) => error.fmt(f),
            Self::Cardinality(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Executor(error) => Some(error.as_ref()),
            Self::Cardinality(error) => Some(error),
        }
    }
}

impl From<tokio_postgres::Error> for Error {
    fn from(error: tokio_postgres::Error) -> Self {
        Self::Executor(Arc::new(error))
    }
}

impl From<CardinalityError> for Error {
    fn from(error: CardinalityError) -> Self {
        Self::Cardinality(error)
    }
}

pub struct Executor {
    client: Client,
    statement_cache: StatementCache,
}

impl Executor {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            statement_cache: StatementCache::new(NonZeroUsize::new(100).unwrap()),
        }
    }

    /// Sets the maximum number of cached statements on this connection.
    ///
    /// The default capacity is 100.
    /// Eviction preserves statements that are still held by running queries.
    pub fn statement_cache_capacity(mut self, capacity: NonZeroUsize) -> Self {
        self.statement_cache.resize(capacity);
        self
    }

    /// Clears the prepared statement cache for this connection.
    pub fn clear_statement_cache(&self) {
        self.statement_cache.clear();
    }

    /// Pass sql to the internal [`tokio_postgres::Client::batch_execute`]
    pub fn batch_execute(&self, sql: impl AsRef<str>) -> impl Future<Output = Result<(), Error>> {
        let client = &self.client;
        async move {
            client
                .batch_execute(sql.as_ref())
                .await
                .map_err(Error::from)
        }
    }

    /// Executes a batch statement and groups its returned rows by request.
    ///
    /// `reqs` must be unique.
    pub async fn fetch_batch<'input, R, V>(
        &self,
        query: &Template<Rows<impl Projection<Output = (R, V), Fields: DecodeRow>>, [R]>,
        reqs: impl IntoIterator<Item = &'input R>,
    ) -> Result<HashMap<R, R::Output>, Error>
    where
        R: Request + InputRecord + 'input,
        R::Output: FromRows<V>,
        R::Fields: ArrayFields,
        <R::Fields as ArrayFields>::Arrays<'input>: BindParams,
    {
        // TODO: Remove this scope once rustc fixes https://github.com/rust-lang/rust/issues/128095
        let (mut rows_by_req, values) = {
            let reqs = reqs.into_iter();
            let mut rows_by_req = HashMap::<_, Vec<V>>::with_capacity(reqs.size_hint().0);
            let values = R::Fields::transpose(reqs.map(|req| {
                rows_by_req.insert(req.clone(), Vec::new());
                req.fields()
            }));
            (rows_by_req, values)
        };

        let mut row_stream = pin!(self.query(query, &values).await?);
        while let Some((req, value)) = row_stream.try_next().await? {
            if let Some(rows) = rows_by_req.get_mut(&req) {
                rows.push(value);
            }
        }

        rows_by_req
            .into_iter()
            .map(|(req, rows)| Ok((req, R::Output::from_rows(rows)?)))
            .collect()
    }

    /// Executes a query.
    pub fn run<R>(&self, computation: R) -> impl Future<Output = Result<R::Output, ExecError>>
    where
        R: Executable,
    {
        lazy(move |_| computation.run_on(self)).flatten()
    }

    fn query<'a, P, Input: ?Sized>(
        &self,
        template: &'a Template<Rows<P>, Input>,
        bound_values: &impl BindParams,
    ) -> impl Future<
        Output = Result<impl Stream<Item = Result<<P as Projection>::Output, Error>> + 'a, Error>,
    >
    where
        P: Projection,
        P::Fields: DecodeRow,
    {
        let client = &self.client;
        let statement_cache = &self.statement_cache;
        async move {
            let statement = template.statement();
            let parameters = ordered_params(statement, bound_values);
            let prepared = statement_cache.prepare(client, statement).await?;

            let rows = client
                .query_raw(&prepared, parameters)
                .await?
                .map_err(Error::from);

            let projection = template.projection();
            Ok(
                rows.map(move |row| -> Result<<P as Projection>::Output, Error> {
                    let row = row?;
                    let fields =
                        P::Fields::decode(&mut RowDecoder::new(&row)).map_err(Error::from)?;

                    Ok(projection.from_fields(fields))
                }),
            )
        }
    }
}

#[doc(hidden)]
pub trait Executable {
    type Output;

    fn run_on(self, executor: &Executor) -> impl Future<Output = Result<Self::Output, ExecError>>;
}

impl<P> Executable for Select<P, ()>
where
    P: Projection,
    P::Fields: DecodeRow,
{
    type Output = Vec<<P as Projection>::Output>;

    fn run_on(self, executor: &Executor) -> impl Future<Output = Result<Self::Output, ExecError>> {
        lazy(move |_| self.compile().run_on(executor)).flatten()
    }
}

impl<QueryResult> Executable for Template<QueryResult, ()>
where
    BoundTemplate<'static, QueryResult, ()>: Executable,
{
    type Output = <BoundTemplate<'static, QueryResult, ()> as Executable>::Output;

    fn run_on(self, executor: &Executor) -> impl Future<Output = Result<Self::Output, ExecError>> {
        BoundTemplate {
            template: self,
            params: &(),
        }
        .run_on(executor)
    }
}

impl<'input, P, Input: ?Sized> Executable for BoundTemplate<'input, Rows<P>, Input>
where
    P: Projection,
    Input: QueryInput,
    Input::Values<'input>: BindParams,
    P::Fields: DecodeRow,
{
    type Output = Vec<<P as Projection>::Output>;

    fn run_on(self, executor: &Executor) -> impl Future<Output = Result<Self::Output, ExecError>> {
        let BoundTemplate { template, params } = self;
        async move {
            let values = params.values();

            Ok(executor
                .query(&template, &values)
                .await?
                .try_collect()
                .await?)
        }
    }
}

impl<'input, Input: ?Sized> Executable for BoundTemplate<'input, (), Input>
where
    Input: QueryInput,
    Input::Values<'input>: BindParams,
{
    type Output = u64;

    fn run_on(self, executor: &Executor) -> impl Future<Output = Result<Self::Output, ExecError>> {
        let BoundTemplate { template, params } = self;
        async move {
            let statement = template.statement();
            let values = params.values();
            let parameters = ordered_params(statement, &values);
            let prepared = executor
                .statement_cache
                .prepare(&executor.client, statement)
                .await
                .map_err(Error::from)?;

            Ok(executor
                .client
                .execute_raw(&prepared, parameters)
                .await
                .map_err(Error::from)?)
        }
    }
}

impl Env for Executor {
    type Error = Error;
}
