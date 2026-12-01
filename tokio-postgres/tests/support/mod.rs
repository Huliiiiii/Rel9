pub mod connection;
pub mod schema;

use rel9_tokio_postgres::{Error, Executor};

pub async fn seeded_executor() -> Result<Executor, Error> {
    let executor = connection::executor().await?;
    executor
        .batch_execute(
            r#"
CREATE TEMP TABLE users (
    id integer PRIMARY KEY,
    name text NOT NULL,
    email text NOT NULL
);

INSERT INTO users (id, name, email) VALUES
    (1, 'Ada', 'ada@example.test'),
    (2, 'Ben', 'ben@example.test'),
    (3, 'Cyd', 'cyd@example.test'),
    (7, 'Mio', 'mio@example.test');
"#,
        )
        .await?;

    Ok(executor)
}
