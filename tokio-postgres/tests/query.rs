mod support;

use rel9::{
    Expr,
    query::{all, any, select as pg},
};
use rel9_macro::{QueryInput, table};
use rel9_tokio_postgres::{Error, ExecError, Executor};

use support::{schema::User, seeded_executor};

#[table(name = "user_labels")]
struct UserLabel {
    user_id: i32,
    label: Option<String>,
}

#[tokio::test]
async fn literal_projections_decode_to_their_original_values() -> Result<(), ExecError> {
    let executor = seeded_executor().await?;
    let text = "O'Brien\\東京".to_owned();
    let bytes = vec![0x00, 0x1f, 0xff];
    let query = pg::from(User::table()).limit(1).map(|_| {
        (
            Expr::from(i16::MIN),
            Expr::from(7i64),
            Expr::from(f32::NEG_INFINITY),
            Expr::from(-0.0f64),
            Expr::from(None::<i16>),
            Expr::from(text.clone()),
            Expr::from(bytes.clone()),
        )
    });

    let rows = executor.run(query).await?;
    assert_eq!(
        rows,
        [(i16::MIN, 7, f32::NEG_INFINITY, -0.0, None, text, bytes)]
    );
    assert!(rows[0].3.is_sign_negative());
    Ok(())
}

async fn user_label_executor() -> Result<Executor, Error> {
    let executor = support::connection::executor().await?;
    executor
        .batch_execute(
            "CREATE TEMP TABLE user_labels (user_id integer, label text);
             INSERT INTO user_labels VALUES (1, NULL), (2, 'primary'), (3, 'other');",
        )
        .await?;
    Ok(executor)
}

#[tokio::test]
async fn only_null_safe_equality_matches_two_nulls() -> Result<(), ExecError> {
    #[derive(QueryInput)]
    struct Filter {
        label: Option<String>,
    }

    let executor = user_label_executor().await?;
    let query = pg::query::<Filter, _>(|input| {
        pg::from(UserLabel::table())
            .order_by(|row| row.user_id().asc())
            .map(|row| {
                (
                    row.label().eq(input.label),
                    row.label.is_not_distinct_from(input.label),
                )
            })
    })
    .compile();

    let missing = Filter { label: None };
    let primary = Filter {
        label: Some("primary".to_owned()),
    };
    assert_eq!(
        executor.run(query.bind(&missing)).await?,
        [(None, true), (None, false), (None, false)]
    );
    assert_eq!(
        executor.run(query.bind(&primary)).await?,
        [(None, false), (Some(true), true), (Some(false), false)]
    );
    Ok(())
}

#[tokio::test]
async fn null_elements_can_make_any_and_all_unknown() -> Result<(), ExecError> {
    #[derive(QueryInput)]
    struct Filter {
        ids: Vec<Option<i32>>,
    }

    let executor = seeded_executor().await?;
    let query = pg::query::<Filter, _>(|input| {
        pg::from(User::table())
            .order_by(|user| user.id().asc())
            .limit(2)
            .map(|user| (user.id().eq(any(input.ids)), user.id.eq(all(input.ids))))
    })
    .compile();

    let filter = Filter {
        ids: vec![None, Some(1)],
    };
    assert_eq!(
        executor.run(query.bind(&filter)).await?,
        [(Some(true), None), (None, Some(false))]
    );
    Ok(())
}

#[tokio::test]
async fn combining_a_label_match_with_an_id_check_can_yield_unknown() -> Result<(), ExecError> {
    let executor = user_label_executor().await?;
    let query = pg::from(UserLabel::table())
        .order_by(|row| row.user_id().asc())
        .map(|row| {
            let matches = row.label().like("p%");
            (
                matches.clone().and(row.user_id().eq(1)),
                row.user_id.eq(3).or(matches),
            )
        });

    assert_eq!(
        executor.run(query).await?,
        [
            (None, None),
            (Some(false), Some(true)),
            (Some(false), Some(true)),
        ]
    );
    Ok(())
}

#[tokio::test]
async fn filtering_for_equality_with_null_returns_no_rows() -> Result<(), ExecError> {
    let executor = user_label_executor().await?;
    let query = pg::from(UserLabel::table())
        .filter(|row| row.label().eq(None))
        .map(|row| row.user_id);

    assert!(executor.run(query).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn negating_after_is_true_includes_unknown_rows() -> Result<(), ExecError> {
    let executor = user_label_executor().await?;
    let labels = pg::from(UserLabel::table())
        .order_by(|row| row.user_id().asc())
        .map(|row| (row.user_id, row.label.gte("primary")));
    let is_false = labels
        .clone()
        .filter(|(_, predicate)| predicate.clone().not().is_true());
    let is_not_true = labels.filter(|(_, predicate)| predicate.clone().is_true().not());

    assert_eq!(executor.run(is_false).await?, [(3, Some(false))]);
    assert_eq!(
        executor.run(is_not_true).await?,
        [(1, None), (3, Some(false))]
    );
    Ok(())
}

#[tokio::test]
async fn only_null_safe_equality_joins_two_null_labels() -> Result<(), ExecError> {
    let executor = user_label_executor().await?;
    let equal = pg::from(UserLabel::table())
        .join(UserLabel::table())
        .on(|left, right| left.label().eq(right.label()))
        .order_by(|(left, _)| left.user_id().asc())
        .map(|(left, right)| (left.user_id, right.user_id));
    let null_safe = pg::from(UserLabel::table())
        .join(UserLabel::table())
        .on(|left, right| left.label().is_not_distinct_from(right.label()))
        .order_by(|(left, _)| left.user_id().asc())
        .map(|(left, right)| (left.user_id, right.user_id));

    assert_eq!(executor.run(equal).await?, [(2, 2), (3, 3)]);
    assert_eq!(executor.run(null_safe).await?, [(1, 1), (2, 2), (3, 3)]);
    Ok(())
}

#[tokio::test]
async fn optional_map_preserves_null_and_missing() -> Result<(), ExecError> {
    let executor = seeded_executor().await?;
    executor
        .batch_execute(
            r#"
CREATE TEMP TABLE user_labels (
    user_id integer NOT NULL,
    label text
);

INSERT INTO user_labels (user_id, label) VALUES
    (1, NULL),
    (2, 'primary');
"#,
        )
        .await?;

    let query = pg::from(User::table())
        .left_join(UserLabel::table())
        .on(|user, label| user.id().eq(label.user_id()))
        .order_by(|(user, _)| user.id().asc())
        .limit(3)
        .map(|(_, labels)| labels.map(|label| label.label));

    assert_eq!(
        executor.run(query).await?,
        [Some(None), Some(Some("primary".to_owned())), None]
    );
    Ok(())
}

#[tokio::test]
async fn nested_optional_mapping_preserves_column_alignment() -> Result<(), ExecError> {
    let executor = seeded_executor().await?;
    let query = pg::from(User::table())
        .left_join_lateral(|outer| {
            pg::from(
                pg::from(User::table())
                    .filter(|middle| middle.id().gt(outer.id()))
                    .order_by(|middle| middle.id().asc())
                    .limit(1),
            )
            .left_join_lateral(|middle| {
                pg::from(User::table())
                    .filter(|inner| inner.id().gt(middle.id()))
                    .order_by(|inner| inner.id().asc())
                    .limit(1)
            })
            .on_true()
        })
        .on_true()
        .order_by(|(outer, _)| outer.id().desc())
        .limit(3)
        .map(|(outer, middle)| {
            (
                middle.map(|(_, inner)| inner.map(|inner| inner.id)),
                outer.id,
            )
        });

    assert_eq!(
        executor.run(query).await?,
        [(None, 7), (Some(None), 3), (Some(Some(7)), 2)]
    );
    Ok(())
}
