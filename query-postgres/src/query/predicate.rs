use crate::query::{Expr, comparison::Nullability};

/// A helper trait that lets `filter` accept a single condition, multiple conditions, or an optional condition.
///
/// ```
/// # use rel9::query as pg;
/// # use rel9_macro::table;
/// # #[table]
/// # struct Article { published: bool, featured: bool, author_id: i32 }
/// let published = pg::from(Article::table())
///     .filter(|article| article.published());
///
/// let published_and_featured = pg::from(Article::table())
///     .filter(|article| [article.published(), article.featured()]);
///
/// let published_articles = |author_id: Option<i32>| {
///     pg::from(Article::table())
///         .filter(|article| article.published())
///         .filter(|article| author_id.map(|id| article.author_id().eq(id)))
/// };
///
/// let all_authors = published_articles(None);
/// let by_author_42 = published_articles(Some(42));
/// ```
pub trait IntoPredicates {
    fn into_predicates(self) -> impl Iterator<Item = Expr<impl Nullability<Base = bool>>>;
}

impl<B: Nullability<Base = bool>> IntoPredicates for Expr<B> {
    fn into_predicates(self) -> impl Iterator<Item = Expr<impl Nullability<Base = bool>>> {
        std::iter::once(self)
    }
}

impl<B, I> IntoPredicates for I
where
    B: Nullability<Base = bool>,
    I: IntoIterator<Item = Expr<B>>,
{
    fn into_predicates(self) -> impl Iterator<Item = Expr<impl Nullability<Base = bool>>> {
        self.into_iter()
    }
}
