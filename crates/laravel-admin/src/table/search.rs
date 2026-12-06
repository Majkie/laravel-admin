//! Table search beyond `LIKE`: [`FullTextSearch`] for the database's own full-text index, and the
//! plumbing for [`Table::search_using`](crate::Table::search_using).

use std::fmt;
use std::sync::Arc;

use laravel::db::{self, Condition, Driver, col};
use laravel::model::Model;

use crate::form::choice::{BoxFuture, has_column};

/// The most words of a search term that reach the database.
const MAX_WORDS: usize = 16;

/// How a table searches. `LIKE` over the searchable columns unless the table opts in to another way.
#[derive(Debug, Clone, Default)]
pub(crate) enum TableSearch {
    #[default]
    Columns,
    FullText(FullTextSearch),
    Custom(CustomSearch),
}

type Search = dyn Fn(String) -> BoxFuture<Condition> + Send + Sync;

/// Turns the search term into a condition, with whatever async work that takes.
#[derive(Clone)]
pub(crate) struct CustomSearch(Arc<Search>);

impl CustomSearch {
    pub fn new<F, Fut>(search: F) -> Self
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Condition>> + Send + 'static,
    {
        Self(Arc::new(move |term| Box::pin(search(term))))
    }

    pub async fn condition(&self, term: &str) -> laravel::Result<Condition> {
        (self.0)(term.to_owned()).await
    }
}

impl fmt::Debug for CustomSearch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CustomSearch")
    }
}

/// A search through the database's full-text index instead of `LIKE '%term%'`, which reads every row.
///
/// The request's term is matched as words, with the last word of each part also matching as a prefix
/// where the database supports it. Every database gets its own flavor, chosen from the model's
/// connection:
///
/// - SQLite searches the FTS5 table named with [`fts5`](Self::fts5), whose `rowid` is the model's key.
///   Each word is quoted for FTS5 and given a trailing `*`, so punctuation and operators such as `AND`,
///   `-`, or `"` in the term are searched as text and never raise a syntax error.
/// - PostgreSQL searches [`columns`](Self::columns) with `to_tsvector(..) @@ plainto_tsquery(..)`, which
///   takes any text, or `websearch_to_tsquery` after [`websearch`](Self::websearch). It needs a GIN index on
///   that same expression to be fast: `table.full_text(columns)` creates it.
/// - MySQL and MariaDB search [`columns`](Self::columns) with `MATCH (..) AGAINST (..)` in natural language
///   mode, and need a `FULLTEXT` index on exactly those columns (`table.full_text(columns)`).
///
/// ```ignore
/// table.full_text_search(FullTextSearch::columns(["title", "body"]).fts5("posts_fts"))
/// ```
///
/// Only the SQLite flavor is exercised by this crate's tests; the PostgreSQL and MySQL flavors build the
/// framework's `db::search` condition.
#[derive(Debug, Clone)]
pub struct FullTextSearch {
    columns: Vec<String>,
    fts5: Option<String>,
    language: Option<String>,
    websearch: bool,
}

impl FullTextSearch {
    /// Searches these columns of the model on PostgreSQL and MySQL; they must have a full-text index.
    pub fn columns<C: Into<String>>(columns: impl IntoIterator<Item = C>) -> Self {
        Self {
            columns: columns.into_iter().map(Into::into).collect(),
            fts5: None,
            language: None,
            websearch: false,
        }
    }

    /// The SQLite FTS5 table to search. Its `rowid` must be the model's key, such as an external-content
    /// table with `content_rowid='id'`, kept in sync with the model by triggers.
    #[must_use]
    pub fn fts5(mut self, table: impl Into<String>) -> Self {
        self.fts5 = Some(table.into());
        self
    }

    /// The PostgreSQL text search configuration, `english` by default. Use the language the index was built with.
    #[must_use]
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// On PostgreSQL, reads the term as a web search: quotes for a phrase, `or`, and `-` to exclude a word.
    #[must_use]
    pub fn websearch(mut self) -> Self {
        self.websearch = true;
        self
    }

    /// The condition that keeps the rows of `M` matching `term`.
    pub(crate) fn condition<M: Model>(&self, term: &str) -> laravel::Result<Condition> {
        match driver::<M>()? {
            Driver::Sqlite => self.fts5_condition::<M>(term),
            Driver::Postgres | Driver::MySql | Driver::MariaDb => self.index_condition::<M>(term),
        }
    }

    fn fts5_condition<M: Model>(&self, term: &str) -> laravel::Result<Condition> {
        let table = self.fts5.as_deref().ok_or_else(|| {
            laravel::Error::msg("`full_text_search` needs `FullTextSearch::fts5(table)` to search SQLite")
        })?;
        if table.is_empty() || !table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(laravel::Error::msg(format!(
                "`{table}` is not a table name `FullTextSearch::fts5` can search"
            )));
        }
        let Some(query) = fts5_query(term) else {
            return Ok(db::raw!("1 = 0").into());
        };
        let matches = db::table(table).select(["rowid"]).filter(col(table).eq(query));
        Ok(col(format!("{}.{}", M::META.table, M::META.key.name())).is_in(matches))
    }

    fn index_condition<M: Model>(&self, term: &str) -> laravel::Result<Condition> {
        if self.columns.is_empty() {
            return Err(laravel::Error::msg(
                "`FullTextSearch::columns` needs at least one column",
            ));
        }
        if let Some(unknown) = self.columns.iter().find(|column| !has_column::<M>(column)) {
            return Err(laravel::Error::msg(format!(
                "`{unknown}` is not a column of `{}`, so `FullTextSearch` cannot search it",
                M::META.name
            )));
        }
        let mut search = db::search(
            self.columns.iter().map(|column| format!("{}.{column}", M::META.table)),
            term,
        );
        if let Some(language) = &self.language {
            search = search.language(language.as_str());
        }
        if self.websearch && self.postgres::<M>()? {
            search = search.websearch();
        }
        Ok(search.into())
    }

    fn postgres<M: Model>(&self) -> laravel::Result<bool> {
        Ok(driver::<M>()? == Driver::Postgres)
    }
}

/// The SQL dialect of the model's connection.
fn driver<M: Model>() -> laravel::Result<Driver> {
    Ok(match M::META.connection {
        Some(name) => db::connection(name)?.driver(),
        None => db::default_connection()?.driver(),
    })
}

/// An FTS5 query that matches every word of `term` as a prefix, or none when the term has no words.
///
/// Each whitespace-separated word becomes a quoted string, so FTS5's own syntax (`AND`, `NOT`, `-`,
/// `col:`, `^`, parentheses) is plain text, and a `"` is doubled. Words without a letter or digit are
/// dropped, since FTS5 would tokenize them to nothing.
fn fts5_query(term: &str) -> Option<String> {
    let words: Vec<String> = term
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .take(MAX_WORDS)
        .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::fts5_query;

    #[test]
    fn words_become_quoted_prefixes() {
        assert_eq!(fts5_query("hello wor").as_deref(), Some(r#""hello"* "wor"*"#));
    }

    #[test]
    fn operators_and_punctuation_are_text() {
        assert_eq!(
            fts5_query(r#"a AND "b" -c title:d (e*"#).as_deref(),
            Some(r#""a"* "AND"* """b"""* "-c"* "title:d"* "(e*"*"#)
        );
    }

    #[test]
    fn words_without_letters_are_dropped() {
        assert_eq!(fts5_query(r#"" * - ()"#), None);
        assert_eq!(fts5_query("   "), None);
        assert_eq!(fts5_query("%").as_deref(), None);
    }

    #[test]
    fn long_terms_are_capped() {
        let term = (0..40).map(|n| format!("w{n}")).collect::<Vec<_>>().join(" ");
        assert_eq!(fts5_query(&term).unwrap().matches('*').count(), 16);
    }
}
