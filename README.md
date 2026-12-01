# Rel9 and Ruxl

Rel9 and Ruxl are libraries for querying databases and composing data fetches.

They draw on [Rel8](https://github.com/circuithub/rel8), [Haxl](https://github.com/facebook/Haxl) and [sofetch](https://github.com/iand675/sofetch).

## Schema

The following examples will use the schema below:

```rust
use rel9_macro::{QueryInput, row, table};
use rel9::{ProjectionExt, query as pg};

#[table(derive(Clone))]
pub struct User {
    pub id: i32,
    pub name: String,
}

#[table(derive(Clone, Debug))]
pub struct Post {
    pub id: i32,
    pub author_id: i32,
    pub title: String,
    pub body: String,
}

#[table]
pub struct Tag {
    pub id: i32,
    pub name: String,
}

#[table]
pub struct PostTag {
    pub post_id: i32,
    pub tag_id: i32,
}
```

## Queries

### Select

```rust
let all_posts = pg::from(Post::table()).compile();
```

```sql
SELECT t0."id", t0."author_id", t0."title", t0."body" FROM "post" AS t0
```

### Partial select

```rust
#[row(derive(Clone, Debug))]
pub struct PostCard {
    pub id: i32,
    pub title: String,
}

let all_post_cards = pg::from(Post::table())
    .map(|post| PostCard {
        id: post.id,
        title: post.title,
    })
    .compile();
```

Only the columns used by the projection are selected:

```sql
SELECT t0."id", t0."title" FROM "post" AS t0
```

### Join

```rust
#[row(derive(Clone, Debug))]
pub struct PostWithAuthor {
    pub title: String,
    pub body: String,
    pub author_id: i32,
    pub author_name: String,
}

let posts_with_authors = pg::from(Post::table())
    .join(User::table())
    .on(|post, author| {
        author.id().eq(post.author_id())
    })
    .map(|(post, author)| PostWithAuthor {
        title: post.title,
        body: post.body,
        author_id: post.author_id,
        author_name: author.name,
    });
```

```sql
SELECT t0."title", t0."body", t0."author_id", t1."name"
FROM "post" AS t0
INNER JOIN "user" AS t1 ON t1."id" = t0."author_id"
```

`join` can be chained, making it similar to `zip`.

```rust
#[row(derive(Clone, Debug))]
pub struct TaggedPost {
    pub title: String,
    pub tag_name: String,
}

let tagged_posts = pg::from(Post::table())
    .join(PostTag::table())
    .on(|post, post_tag| {
        post_tag.post_id().eq(post.id())
    })
    .join(Tag::table())
    .on(|(_, post_tag), tag| {
        tag.id().eq(post_tag.tag_id())
    })
    .map(|((post, _), tag)| TaggedPost {
        title: post.title,
        tag_name: tag.name,
    })
    .compile();
```

```sql
SELECT t0."title", t2."name"
FROM "post" AS t0
INNER JOIN "post_tag" AS t1 ON t1."post_id" = t0."id"
INNER JOIN "tag" AS t2 ON t2."id" = t1."tag_id"
```

#### Outer joins

`left_join` preserves the left input and returns `(left, OptionalRow<right>)`.
`right_join` preserves the right input and returns `(OptionalRow<left>, right)`.

Use `OptionalRow::map` to select fields from the optional side.

```rust
let authors_with_posts = pg::from(User::table())
    .left_join(Post::table())
    .on(|author, post| {
        post.author_id().eq(author.id())
    })
    .map(|(author, post)| (author.name, post.map(|post| (post.id, post.title))))
    .compile();
```

```sql
SELECT t0."name", t1.c0, t1.c1, t1.c3
FROM "user" AS t0
LEFT JOIN (
    SELECT TRUE, t2."id", t2."author_id", t2."title", t2."body"
    FROM "post" AS t2
) AS t1(c0, c1, c2, c3, c4) ON t1.c2 = t0."id"
```

Execution returns `Vec<(String, Option<(i32, String)>)>`.

```rust
let posts_right_join_authors = pg::from(Post::table())
    .right_join(User::table())
    .on(|post, author| {
        post.author_id().eq(author.id())
    })
    .map(|(post, author)| (post.map(|post| (post.id, post.title)), author.name))
    .compile();
```

```sql
SELECT t0.c0, t0.c1, t0.c3, t1."name"
FROM (
    SELECT TRUE, t2."id", t2."author_id", t2."title", t2."body"
    FROM "post" AS t2
) AS t0(c0, c1, c2, c3, c4)
RIGHT JOIN "user" AS t1 ON t0.c2 = t1."id"
```

Execution returns `Vec<(Option<(i32, String)>, String)>`

#### Lateral joins

```rust
#[row(derive(Clone, Debug))]
pub struct LatestPost {
    pub title: String,
}

let authors_with_latest_post = pg::from(User::table())
    .left_join_lateral(|author| {
        pg::from(Post::table())
            .filter(|post| post.author_id().eq(author.id()))
            .order_by(|post| post.id().desc())
            .limit(1)
            .map(|post| LatestPost { title: post.title })
    })
    .on_true()
    .map(|(author, latest_post)| (author.name, latest_post))
    .compile();
```

```sql
SELECT t0."name", t1.c0, t1.c1
FROM "user" AS t0
LEFT JOIN LATERAL (
    SELECT TRUE, t2.c0
    FROM (
        SELECT t3."title"
        FROM "post" AS t3
        WHERE t3."author_id" = t0."id"
        ORDER BY t3."id" DESC
        LIMIT 1
    ) AS t2(c0)
) AS t1(c0, c1) ON TRUE
```

### Subqueries

`pg::from` accepts another query as a subquery.

```rust
let post_titles = pg::from(posts_with_authors.clone())
    .order_by(|post| post.title().asc())
    .map(|post| post.title)
    .compile();
```

```sql
SELECT t0.c0
FROM (
    SELECT t1."title", t1."body", t1."author_id", t2."name"
    FROM "post" AS t1
    INNER JOIN "user" AS t2 ON t2."id" = t1."author_id"
) AS t0(c0, c1, c2, c3)
ORDER BY t0.c0
```

#### Expressions

Use `Select::map` to transform SQL expressions.

```rust
use rel9::query::mode;

#[derive(QueryInput)]
pub struct ListPosts {
    pub viewer_id: i32,
}

#[row]
pub struct PostListItem {
    pub title: String,
    pub author: String,
    pub is_mine: bool,
}

let post_list = pg::query::<ListPosts, _>(|input| {
    pg::from(posts_with_authors.clone())
        .map(|post| PostListItem::<mode::Expr> {
            title: post.title,
            author: post.author_name,
            is_mine: post.author_id.eq(input.viewer_id),
        })
        .order_by(|post| post.title().asc())
})
.compile();
```

```sql
SELECT t0.c0, t0.c3, t0.c2 = $1
FROM (
    SELECT t1."title", t1."body", t1."author_id", t2."name"
    FROM "post" AS t1
    INNER JOIN "user" AS t2 ON t2."id" = t1."author_id"
) AS t0(c0, c1, c2, c3)
ORDER BY t0.c0
```

#### Values

Use `project!` to select SQL expressions and map the decoded values into a plain Rust struct.
It is shorthand for projecting a tuple and calling `map_value` on it.

```rust
use rel9_macro::project;

#[derive(Debug)]
struct PostHeading {
    title: String,
    author: String,
}

let headings = pg::from(posts_with_authors.clone())
    .map(|post| project!(PostHeading {
        title: post.title,
        author: post.author_name,
    }))
    .compile();
```

The same query without `project!` is:

```rust
let headings = pg::from(posts_with_authors.clone())
    .map(|post| {
        (post.title, post.author_name)
            .map_value(|(title, author)| PostHeading { title, author })
    })
    .compile();
```

When the query already returns a complete row, call `map_value` on that row:

```rust
#[derive(Debug)]
pub struct PostView {
    pub title: String,
    pub author: String,
    pub preview: String,
    pub reading_minutes: usize,
}

let post_views = pg::from(posts_with_authors.clone())
    .order_by(|post| post.title().asc())
    .map(|post| {
        post.map_value(|post: PostWithAuthor| PostView {
            title: post.title,
            author: post.author_name,
            preview: post.body.chars().take(160).collect(),
            reading_minutes: post.body.split_whitespace().count().div_ceil(200),
        })
    })
    .compile();
```

```sql
SELECT t0.c0, t0.c1, t0.c2, t0.c3
FROM (
    SELECT t1."title", t1."body", t1."author_id", t2."name"
    FROM "post" AS t1
    INNER JOIN "user" AS t2 ON t2."id" = t1."author_id"
) AS t0(c0, c1, c2, c3)
ORDER BY t0.c0
```

### Parameters

```rust
#[derive(QueryInput)]
pub struct PostsByAuthor {
    pub author_id: i32,
}

let posts_by_author = pg::query::<PostsByAuthor, _>(|input| {
    pg::from(Post::table()).filter(|post| post.author_id().eq(input.author_id))
})
.compile();
```

```sql
SELECT t0."id", t0."author_id", t0."title", t0."body"
FROM "post" AS t0
WHERE t0."author_id" = $1
```

### Insert

Use `.value()` or `.values()` to append rows from an iterator.

```rust
let insert_tags = pg::insert(Tag::table())
    .value(Tag {
        id: Some(7.into()),
        name: Some("rust".into()),
    })
    .values([(8, "sql"), (9, "postgres")].map(|(id, name)| Tag {
        id: Some(id.into()),
        name: Some(name.into()),
    }))
    .compile();
```

```sql
INSERT INTO "tag" AS t0 ("id", "name")
VALUES ((7)::integer, E'rust'::text),
       ((8)::integer, E'sql'::text),
       ((9)::integer, E'postgres'::text)
```

Use `.from()` to insert the results of a query.

```rust
let tag_post = pg::insert(PostTag::table())
    .from(
        pg::from(Tag::table())
            .filter(|tag| tag.name().eq("rust"))
            .map(|tag| PostTag {
                post_id: Some(42.into()),
                tag_id: Some(tag.id),
            }),
    )
    .compile();
```

```sql
INSERT INTO "post_tag" AS t0 ("post_id", "tag_id")
SELECT (42)::integer, t1."id"
FROM "tag" AS t1
WHERE t1."name" = E'rust'::text
```

### Update

```rust
let rename_post = pg::update(Post::table())
    .filter(|post| post.id().eq(42))
    .set(|_| Post {
        title: Some("Getting started with Rust".into()),
        ..Default::default()
    })
    .returning(|post| (post.id, post.title))
    .compile();
```

```sql
UPDATE "post" AS t0
SET "title" = E'Getting started with Rust'::text
WHERE t0."id" = (42)::integer
RETURNING t0."id", t0."title"
```

### Batch queries with UNNEST

Use `pg::query::<[T], _>` to create array parameters, then use `unnest()` to convert them into rows:

```rust
#[derive(QueryInput, Clone, PartialEq, Eq, Hash)]
pub struct PostsByTag {
    pub tag_id: i32,
}

let tag_posts = pg::query::<[PostsByTag], _>(|reqs| {
    pg::from(reqs.unnest())
        .join(PostTag::table())
        .on(|req, post_tag| {
            post_tag.tag_id().eq(req.tag_id())
        })
        .join(Post::table())
        .on(|(_, post_tag), post| {
            post.id().eq(post_tag.post_id())
        })
        .order_by(|(_, post)| post.id().asc())
        .map(|((req, _), post)| (req, post))
})
.compile();
```

```sql
SELECT t0."tag_id", t2."id", t2."author_id", t2."title", t2."body"
FROM unnest($1::integer[]) AS t0("tag_id")
INNER JOIN "post_tag" AS t1 ON t1."tag_id" = t0."tag_id"
INNER JOIN "post" AS t2 ON t2."id" = t1."post_id"
ORDER BY t2."id"
```

### Batch inserts and updates

```rust
#[derive(QueryInput)]
struct TagInput {
    id: i32,
    name: String,
}

let rows = pg::query::<[TagInput], _>(|tags| {
    pg::from(tags.unnest()).map(|tag| Tag {
        id: Some(tag.id),
        name: Some(tag.name),
    })
});

let insert_tags = pg::insert(Tag::table()).from(rows).compile();
let inserted: u64 = executor.run(insert_tags.bind(&new_tags)).await?;
```

```sql
INSERT INTO "tag" AS t0 ("id", "name")
SELECT t1."id", t1."name"
FROM unnest($1::integer[], $2::text[]) AS t1("id", "name")
```

```rust
let rename_tags = pg::query::<[TagInput], _>(|tags| {
    pg::update(Tag::table())
        .from(tags.unnest())
        .filter(|(tag, input)| tag.id().eq(input.id()))
        .set(|(_, input)| Tag {
            name: Some(input.name()),
            ..Default::default()
        })
        .returning(|tag| (tag.id, tag.name))
})
.compile();

let renamed: Vec<(i32, String)> = executor.run(rename_tags.bind(&changes)).await?;
```

```sql
UPDATE "tag" AS t0
SET "name" = t1."name"
FROM unnest($1::integer[], $2::text[]) AS t1("id", "name")
WHERE t0."id" = t1."id"
RETURNING t0."id", t0."name"
```

## Ruxl

Ruxl is a scheduler similar to [Haxl](https://github.com/meta/Haxl).
The scheduler runtime will automatically batches and deduplicates requests and caches results by keys for a single run.

### API reference

```rust
pub async fn run<E: Env, A>(
    env: &E,
    computation: impl for<'a> AsyncFnOnce(&'a Cx<E>) -> A,
) -> A;

pub fn traverse<T, U, E, F>(
    items: impl IntoIterator<Item = T>,
    f: impl FnMut(T) -> F,
) -> impl Future<Output = Result<Vec<U>, E>>
where
    F: Future<Output = Result<U, E>>;

impl<E: Env> Cx<E> {
    pub fn fetch<R>(
        &self,
        req: R,
    ) -> impl Future<Output = Result<R::Output, FetchError<E::Error>>> + Send + '_
    where
        E: DataSource<R>,
        R: Request + 'static,
        R::Output: Clone + Send + 'static;
}
```

```rust
use futures_util::try_join;
use rel9_tokio_postgres::{Error, Executor};
use ruxl::{Cx, FetchError, Request};

impl Request for PostsByTag {
    type Output = Vec<Post>;
}

#[derive(QueryInput, Clone, PartialEq, Eq, Hash)]
pub struct UserById {
    pub id: i32,
}

impl Request for UserById {
    type Output = User;
}

pub struct FeedPost {
    pub post: Post,
    pub author: User,
}

async fn feed_posts(cx: &Cx<Executor>) -> Result<Vec<FeedPost>, FetchError<Error>> {
    let posts = cx.fetch(PostsByTag { tag_id: 1 }).await?;
    ruxl::traverse(posts, async |post| {
        let author = cx.fetch(UserById { id: post.author_id }).await?;
        Ok(FeedPost { post, author })
    }).await
}

pub struct TagFeed {
    pub viewer: User,
    pub posts: Vec<FeedPost>,
}

let tag_feed = ruxl::run(&executor, async |cx| {
    let (viewer, posts) = try_join!(
        cx.fetch(UserById { id: 42 }),
        feed_posts(cx),
    )?;
    Ok::<_, FetchError<Error>>(TagFeed { viewer, posts })
}).await?;
```

For example, if tag 1 has four posts and the author IDs of the posts are `[6, 7, 42, 7]`, the following pseudocode illustrates the request flow:

```text
// Ruxl dispatches the viewer and posts requests as independent batches.
batch(UserById, [42])
batch(PostsByTag, [1])  // run concurrently with UserById

posts = result(PostsByTag(1))  // [p1, p2, p3, p4]

// traverse requests one author for each post.
request(UserById(6), UserById(7), UserById(42), UserById(7))

// Ruxl reuses the pending or cached user and deduplicates UserById(7).
reuse(UserById(42))
batch(UserById, [6, 7])

// Once the lookups complete, the computation returns the feed.
TagFeed {
  viewer: User(42),
  posts: [FeedPost(p1, User(6)),  FeedPost(p2, User(7)),
          FeedPost(p3, User(42)),  FeedPost(p4, User(7))]
}
```

## Interpreting with tokio-postgres

Implement `ruxl::DataSource` for the `rel9_tokio_postgres::Executor`, 
you use the same connection to executre direct queries or run `Ruxl` requests.

```rust
use std::collections::HashMap;
use rel9_tokio_postgres::{Error, Executor};
use ruxl::DataSource;
use tokio_postgres::NoTls;

impl DataSource<PostsByTag> for Executor {
    async fn fetch<'a>(
        &self,
        reqs: impl IntoIterator<Item = &'a PostsByTag>,
    ) -> Result<HashMap<PostsByTag, Vec<Post>>, Error> {
        let posts_by_tags = pg::query::<[PostsByTag], _>(|reqs| {
            pg::from(reqs.unnest())
                .join(PostTag::table())
                .on(|req, post_tag| {
                    post_tag.tag_id().eq(req.tag_id())
                })
                .join(Post::table())
                .on(|(_, post_tag), post| {
                    post.id().eq(post_tag.post_id())
                })
                .order_by(|(_, post)| post.id().asc())
                .map(|((req, _), post)| (req, post))
        })
        .compile();

        self.fetch_batch(&posts_by_tags, reqs).await
    }
}

// ...
let (client, connection) = tokio_postgres::connect(&database_url, NoTls).await?;
// ...
let executor = Executor::new(client);

let all_posts = pg::from(Post::table()).compile();
let posts: Vec<Post> = executor.run(all_posts).await?;

let posts_by_tag: Vec<Vec<Post>> = ruxl::run(&executor, async |cx| {
    ruxl::traverse([1, 2], |tag_id| cx.fetch(PostsByTag { tag_id })).await
}).await?;
```
