#[path = "support/connection.rs"]
mod connection;

use std::collections::HashMap;

use rel9::{Expr, ProjectionExt, query as pg};
use rel9_macro::{QueryInput, table};
use rel9_tokio_postgres::{Error, ExecError, Executor};
use ruxl::Request;
use tokio_postgres::error::SqlState;

#[table(name = "documents", derive(Debug, PartialEq))]
struct Document {
    id: i32,
    title: Option<String>,
    revision: i32,
}

#[derive(QueryInput)]
struct DocumentTitle {
    id: i32,
    title: Option<String>,
}

async fn document_executor() -> Result<Executor, Error> {
    let executor = connection::executor().await?;
    executor
        .batch_execute(
            r#"
CREATE TEMP TABLE documents (
    id integer PRIMARY KEY,
    title text DEFAULT 'untitled',
    revision integer NOT NULL DEFAULT 1
);
"#,
        )
        .await?;
    Ok(executor)
}

#[tokio::test]
async fn inserting_rows_applies_the_title_default_only_to_omitted_titles() -> Result<(), ExecError>
{
    let executor = document_executor().await?;
    let insert = pg::query::<DocumentTitle, _>(|input| {
        pg::insert(Document::table())
            .values([
                Document {
                    id: Some(3.into()),
                    ..Default::default()
                },
                Document {
                    id: Some(2.into()),
                    title: Some(None.into()),
                    ..Default::default()
                },
            ])
            .value(Document {
                id: Some(input.id.into()),
                title: Some(input.title.into()),
                ..Default::default()
            })
    })
    .returning(|document| (document.id, document.title, document.revision))
    .compile();

    let row = DocumentTitle {
        id: 1,
        title: Some("First".to_owned()),
    };
    let mut documents = executor.run(insert.bind(&row)).await?;
    documents.sort_unstable_by_key(|(id, _, _)| *id);
    assert_eq!(
        documents,
        [
            (1, Some("First".to_owned()), 1),
            (2, None, 1),
            (3, Some("untitled".to_owned()), 1),
        ]
    );
    Ok(())
}

#[tokio::test]
async fn inserting_without_returning_reports_the_number_of_rows_added() -> Result<(), ExecError> {
    let executor = document_executor().await?;
    let empty = pg::insert(Document::table()).values([]).compile();
    assert_eq!(executor.run(empty).await?, 0);

    let insert = pg::insert(Document::table())
        .value(Document {
            id: Some(7.into()),
            ..Default::default()
        })
        .compile();

    assert_eq!(executor.run(insert).await?, 1);
    Ok(())
}

#[tokio::test]
async fn insert_from_unnest_preserves_defaults_and_nulls() -> Result<(), ExecError> {
    let executor = document_executor().await?;
    let source = pg::query::<[DocumentTitle], _>(|rows| {
        pg::from(rows.unnest()).map(|row| Document {
            id: Some(row.id),
            title: Some(row.title),
            ..Default::default()
        })
    });
    let insert = pg::insert(Document::table())
        .from(source)
        .returning(|document| document)
        .compile();

    assert!(executor.run(insert.bind(&[])).await?.is_empty());
    let mut documents = executor
        .run(insert.bind(&[
            DocumentTitle {
                id: 20,
                title: Some("Second".to_owned()),
            },
            DocumentTitle {
                id: 10,
                title: None,
            },
        ]))
        .await?;
    documents.sort_unstable_by_key(|document| document.id);

    assert_eq!(
        documents,
        [
            Document {
                id: 10,
                title: None,
                revision: 1,
            },
            Document {
                id: 20,
                title: Some("Second".to_owned()),
                revision: 1,
            },
        ]
    );
    Ok(())
}

#[tokio::test]
async fn update_from_unnest_modifies_and_counts_matching_rows() -> Result<(), ExecError> {
    let executor = document_executor().await?;
    executor
        .batch_execute("INSERT INTO documents (id, title) VALUES (1, 'old'), (2, 'keep')")
        .await?;

    let update = pg::query::<[DocumentTitle], _>(|rows| {
        pg::update(Document::table())
            .from(rows.unnest())
            .filter(|(document, row)| document.id().eq(row.id()))
            .set(|(_, row)| Document {
                title: Some(row.title()),
                ..Default::default()
            })
    })
    .compile();

    let affected = executor
        .run(update.bind(&[
            DocumentTitle { id: 1, title: None },
            DocumentTitle {
                id: 99,
                title: Some("missing".to_owned()),
            },
        ]))
        .await?;
    assert_eq!(affected, 1);

    let documents = pg::from(Document::table()).order_by(|document| document.id().asc());
    assert_eq!(
        executor.run(documents).await?,
        [
            Document {
                id: 1,
                title: None,
                revision: 1,
            },
            Document {
                id: 2,
                title: Some("keep".to_owned()),
                revision: 1,
            },
        ]
    );
    Ok(())
}

#[tokio::test]
async fn batch_update_returns_the_new_revision_for_each_matching_request() -> Result<(), ExecError>
{
    #[derive(QueryInput, Clone, Debug, PartialEq, Eq, Hash)]
    struct AdvanceRevision {
        id: i32,
    }

    impl Request for AdvanceRevision {
        type Output = Option<i32>;
    }

    let executor = document_executor().await?;
    executor
        .batch_execute("INSERT INTO documents (id, revision) VALUES (1, 10), (2, 20), (3, 30)")
        .await?;

    let update = pg::query::<[AdvanceRevision], _>(|rows| {
        pg::update(Document::table())
            .from(rows.unnest())
            .filter(|(document, row)| document.id().eq(row.id()))
            .set(|(document, _)| Document {
                revision: Some(document.revision() + 1_i32),
                ..Default::default()
            })
            .returning(|document| {
                (document.id, document.revision)
                    .map_value(|(id, revision)| (AdvanceRevision { id }, revision))
            })
    })
    .compile();

    let first = AdvanceRevision { id: 1 };
    let third = AdvanceRevision { id: 3 };
    let missing = AdvanceRevision { id: 99 };
    let revisions = executor
        .fetch_batch(&update, [&third, &missing, &first])
        .await?;
    assert_eq!(
        revisions,
        HashMap::from([(first, Some(11)), (third, Some(31)), (missing, None)])
    );

    let documents = pg::from(Document::table())
        .order_by(|document| document.id().asc())
        .map(|document| (document.id, document.revision));
    assert_eq!(executor.run(documents).await?, [(1, 11), (2, 20), (3, 31)]);
    Ok(())
}

#[tokio::test]
async fn write_template_can_bind_separately_borrowed_inputs() -> Result<(), ExecError> {
    #[derive(QueryInput)]
    struct Rename<'a> {
        title: &'a String,
    }

    let executor = document_executor().await?;
    executor
        .batch_execute("INSERT INTO documents (id) VALUES (1)")
        .await?;

    let rename = pg::query::<Rename<'static>, _>(|input| {
        pg::update(Document::table())
            .set(|_| Document {
                title: Some(Expr::from(input.title).nullable()),
                ..Default::default()
            })
            .returning(|doc| doc.title)
    })
    .compile();

    for title in ["First title", "Second title"] {
        let title = title.to_owned();
        let input = Rename { title: &title };
        assert_eq!(executor.run(rename.bind(&input)).await?, [Some(title)]);
    }
    Ok(())
}

#[tokio::test]
async fn invalid_update_assignments_report_postgres_errors() -> Result<(), Error> {
    let executor = document_executor().await?;
    let empty = pg::update(Document::table()).compile();
    let duplicate = pg::update(Document::table())
        .set(|_| Document {
            revision: Some(1.into()),
            ..Default::default()
        })
        .set(|_| Document {
            revision: Some(2.into()),
            ..Default::default()
        })
        .compile();

    assert!(empty.statement().sql().ends_with(" SET"));
    assert_eq!(
        duplicate
            .statement()
            .sql()
            .matches(r#""revision" ="#)
            .count(),
        2
    );

    for (case, update) in [("empty SET", empty), ("duplicate assignment", duplicate)] {
        let result = executor.run(update).await;
        let Err(ExecError::Executor(Error::Executor(error))) = result else {
            panic!("expected PostgreSQL to reject {case}, got {result:?}");
        };
        assert_eq!(error.code(), Some(&SqlState::SYNTAX_ERROR), "{case}");
    }
    Ok(())
}

#[tokio::test]
async fn compare_and_set_advances_only_matching_versions() -> Result<(), ExecError> {
    use pg::{
        columns::{Columns, Rebind},
        mode,
    };

    trait Versioned: Rebind {
        fn version(&self) -> Expr<i32>;
        fn version_assignment(next: Expr<i32>) -> Self::Rebound<mode::Assignment>;
    }

    impl Versioned for Document<mode::Expr> {
        fn version(&self) -> Expr<i32> {
            self.revision.clone()
        }

        fn version_assignment(next: Expr<i32>) -> Document<mode::Assignment> {
            Document {
                revision: Some(next),
                ..Default::default()
            }
        }
    }

    trait OptimisticLock<S>: Sized {
        fn optimistic_lock(self, expected: impl FnOnce(&S) -> Expr<i32>) -> Self;
    }

    impl<T: Versioned, S, I: ?Sized> OptimisticLock<S> for pg::Update<T, S, I>
    where
        T::Rebound<mode::Assignment>: Columns<mode::Assignment>,
    {
        fn optimistic_lock(self, expected: impl FnOnce(&S) -> Expr<i32>) -> Self {
            let current = self.target().version();

            self.filter(|scope| current.clone().eq(expected(scope)))
                .set(|_| T::version_assignment(current + 1_i32))
        }
    }

    #[derive(QueryInput)]
    struct VersionMatch {
        id: i32,
        revision: i32,
    }

    #[derive(QueryInput)]
    struct EditDocument {
        id: i32,
        revision: i32,
        title: Option<String>,
    }

    let executor = document_executor().await?;
    executor
        .batch_execute("INSERT INTO documents (id, revision) VALUES (1, 10), (2, 20), (3, 30)")
        .await?;

    let title = r"O'Brien\docs";
    let update = pg::query::<[VersionMatch], _>(|rows| {
        pg::update(Document::table())
            .from(rows.unnest())
            .filter(|(document, row)| document.id().eq(row.id()))
            .optimistic_lock(|(_, row)| row.revision())
            .set(|_| Document {
                title: Some(Expr::<String>::from(title).nullable()),
                ..Default::default()
            })
            .returning(|document| (document.id, document.revision))
    })
    .compile();

    let versions = [
        VersionMatch {
            id: 2,
            revision: 19,
        },
        VersionMatch {
            id: 1,
            revision: 10,
        },
    ];
    assert_eq!(executor.run(update.bind(&versions)).await?, [(1, 11)]);
    assert!(executor.run(update.bind(&versions)).await?.is_empty());

    let edit = pg::query::<EditDocument, _>(|input| {
        pg::update(Document::table())
            .filter(|document| document.id().eq(input.id))
            .optimistic_lock(|_| input.revision.into())
            .set(|_| Document {
                title: Some(input.title.into()),
                ..Default::default()
            })
            .returning(|document| (document.id, document.revision))
    })
    .compile();
    let input = EditDocument {
        id: 3,
        revision: 30,
        title: Some("Single edit".to_owned()),
    };
    assert_eq!(executor.run(edit.bind(&input)).await?, [(3, 31)]);
    assert!(executor.run(edit.bind(&input)).await?.is_empty());

    let documents = pg::from(Document::table()).order_by(|document| document.id().asc());
    assert_eq!(
        executor.run(documents).await?,
        [
            Document {
                id: 1,
                title: Some(title.to_owned()),
                revision: 11,
            },
            Document {
                id: 2,
                title: Some("untitled".to_owned()),
                revision: 20,
            },
            Document {
                id: 3,
                title: input.title,
                revision: 31,
            },
        ]
    );
    Ok(())
}
