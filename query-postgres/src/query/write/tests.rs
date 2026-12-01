use rel9_macro::{QueryInput, table};

use crate::query::{self as pg, mode};

#[table(derive(Default))]
struct Document {
    id: i32,
    revision: i32,
    title: String,
    note: Option<String>,
}

#[derive(QueryInput)]
struct DocumentChange {
    id: i32,
    title: String,
}

#[test]
fn update_from_preserves_existing_target_assignments_and_filters() {
    let write = pg::query::<[DocumentChange], _>(|changes| {
        pg::update(Document::table())
            .filter(|doc| doc.revision().gte(0))
            .set(|doc| Document {
                revision: Some(doc.revision() + 1),
                ..Default::default()
            })
            .from(changes.unnest())
            .filter(|(doc, change)| doc.id().eq(change.id()))
            .set(|(_, change)| Document {
                title: Some(change.title()),
                note: Some(None.into()),
                ..Default::default()
            })
            .returning(|doc| (doc.id, doc.revision))
    })
    .compile();

    assert_eq!(
        write.statement().sql(),
        concat!(
            r#"UPDATE "document" AS t0 SET "revision" = t0."revision" + (1)::integer, "title" = t1."title", "note" = NULL::text "#,
            r#"FROM unnest($1::integer[], $2::text[]) AS t1("id", "title") "#,
            r#"WHERE t0."revision" >= (0)::integer AND t0."id" = t1."id" RETURNING t0."id", t0."revision""#,
        ),
    );
}

#[test]
fn update_from_uses_the_join_projection_and_reuses_the_title_parameter() {
    let write = pg::query::<DocumentChange, _>(|change| {
        let source = pg::from(Document::table())
            .right_join(Document::table())
            .on(|older, newer| older.revision().gt(newer.revision()))
            .filter(|(_, newer)| newer.title().eq(change.title))
            .map(|(_, newer)| (newer.id, newer.title));

        pg::update(Document::table())
            .from(source)
            .filter(|(doc, (id, _))| doc.id().eq(id.clone()).and(doc.title().eq(change.title)))
            .set(|(_, (_, title))| Document {
                title: Some(title.clone()),
                ..Default::default()
            })
    })
    .compile();
    let statement = write.statement();

    assert_eq!(
        statement.sql(),
        concat!(
            r#"UPDATE "document" AS t0 SET "title" = t1.c1 FROM (SELECT t3."id", t3."title" "#,
            r#"FROM (SELECT TRUE, t4."id", t4."revision", t4."title", t4."note" "#,
            r#"FROM "document" AS t4) AS t2(c0, c1, c2, c3, c4) RIGHT JOIN "document" AS t3 "#,
            r#"ON t2.c2 > t3."revision" WHERE t3."title" = $1) AS t1(c0, c1) "#,
            r#"WHERE (t0."id" = t1.c0 AND t0."title" = $1)"#,
        ),
    );
    assert_eq!(statement.params().len(), 1);
    assert_eq!(statement.params()[0].index, 1);
}

#[test]
fn inserting_a_row_distinguishes_omitted_values_from_explicit_nulls() {
    let write = pg::insert(Document::table())
        .value(Document {
            id: Some(7.into()),
            note: Some(None.into()),
            ..Default::default()
        })
        .compile();

    assert_eq!(
        write.statement().sql(),
        r#"INSERT INTO "document" AS t0 ("id", "revision", "title", "note") VALUES ((7)::integer, DEFAULT, DEFAULT, NULL::text)"#,
    );
}

#[test]
fn appending_rows_preserves_their_order_and_fills_missing_values_with_default() {
    let write = pg::insert(Document::table())
        .value(Document {
            id: Some(7.into()),
            ..Default::default()
        })
        .values([4, 2].into_iter().map(|id| Document {
            id: Some(id.into()),
            revision: Some(8.into()),
            ..Default::default()
        }))
        .values([])
        .value(Default::default())
        .values([Document {
            note: Some(None.into()),
            ..Default::default()
        }])
        .compile();

    assert_eq!(
        write.statement().sql(),
        concat!(
            r#"INSERT INTO "document" AS t0 ("id", "revision", "title", "note") VALUES "#,
            "((7)::integer, DEFAULT, DEFAULT, DEFAULT), ",
            "((4)::integer, (8)::integer, DEFAULT, DEFAULT), ",
            "((2)::integer, (8)::integer, DEFAULT, DEFAULT), ",
            "(DEFAULT, DEFAULT, DEFAULT, DEFAULT), ",
            "(DEFAULT, DEFAULT, DEFAULT, NULL::text)",
        ),
    );
}

#[test]
fn inserting_multiple_default_rows_preserves_the_row_count() {
    let write = pg::insert(Document::table())
        .values([Document::default(), Document::default()])
        .compile();

    assert_eq!(
        write.statement().sql(),
        concat!(
            r#"INSERT INTO "document" AS t0 ("id", "revision", "title", "note") VALUES "#,
            "(DEFAULT, DEFAULT, DEFAULT, DEFAULT), (DEFAULT, DEFAULT, DEFAULT, DEFAULT)",
        ),
    );
}

#[test]
fn insert_select_keeps_source_projection_and_limit() {
    let source = pg::from(Document::table())
        .filter(|doc| doc.revision().gt(0))
        .order_by(|doc| doc.id().asc())
        .limit(2)
        .map(|doc| (doc.title, doc.id));

    let rows = pg::from(source).map(|(title, id)| Document {
        id: Some(id),
        title: Some(title),
        ..Default::default()
    });
    let write = pg::insert(Document::table())
        .from(rows)
        .returning(|doc| doc.id)
        .compile();

    assert_eq!(
        write.statement().sql(),
        concat!(
            r#"INSERT INTO "document" AS t0 ("id", "title") SELECT t1.c1, t1.c0 "#,
            r#"FROM (SELECT t2."title", t2."id" FROM "document" AS t2 WHERE t2."revision" > (0)::integer "#,
            r#"ORDER BY t2."id" LIMIT 2) AS t1(c0, c1) RETURNING t0."id""#,
        ),
    );
}

#[test]
fn omitting_all_insert_columns_keeps_the_source_filter_and_limit() {
    let write = pg::query::<[DocumentChange], _>(|changes| {
        let rows = pg::from(changes.unnest())
            .filter(|row| row.id().gt(0))
            .limit(2)
            .map(|_| Document::<mode::Assignment>::default());
        pg::insert(Document::table()).from(rows).returning(|_| ())
    })
    .compile();

    assert_eq!(
        write.statement().sql(),
        concat!(
            r#"INSERT INTO "document" AS t0 SELECT FROM unnest($1::integer[], $2::text[]) AS t1("id", "title") "#,
            r#"WHERE t1."id" > (0)::integer LIMIT 2 RETURNING 1"#,
        ),
    );
}
