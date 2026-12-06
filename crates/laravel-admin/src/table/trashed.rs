use laravel::db::{Builder, col};
use laravel::model::Model;

use super::filters::FilterKind;
use super::{Filter, Table, qualified};
use crate::form::choice::{Choice, has_column};
use crate::support::text::humanize;
use crate::table::filters::ResolvedFilter;

pub(crate) const COLUMN: &str = "deleted_at";

pub(crate) fn soft_deletes<M: Model>() -> bool {
    has_column::<M>(COLUMN)
}

#[derive(Debug, Clone)]
pub struct TrashedFilter(Filter);

impl TrashedFilter {
    pub fn make() -> Self {
        let mut filter = Filter::of("trashed".into(), humanize("trashed"), FilterKind::Trashed);
        filter.options = Choice::list([("with", "With trashed"), ("only", "Only trashed")]);
        Self(filter)
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.0.label = label.into();
        self
    }
}

impl From<TrashedFilter> for Filter {
    fn from(filter: TrashedFilter) -> Self {
        filter.0
    }
}

impl Table {
    pub(super) fn with_trash_scope<M: Model>(&self, query: Builder<M>, resolved: &[ResolvedFilter]) -> Builder<M> {
        if !soft_deletes::<M>() {
            return query;
        }
        let asked = self
            .filters
            .iter()
            .zip(resolved)
            .any(|(filter, resolved)| matches!(filter.kind, FilterKind::Trashed) && resolved.applied.is_some());
        if asked {
            query
        } else {
            query.filter(col(qualified::<M>(COLUMN)).is_null())
        }
    }

    pub(crate) fn trashed_only<M: Model>(&self, query: Builder<M>) -> Builder<M> {
        query.filter(col(qualified::<M>(COLUMN)).is_not_null())
    }
}
