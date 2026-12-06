use laravel::db::{self, Condition, col};
use laravel::model::Model;

use super::{Table, qualified};
use crate::form::choice::has_column;
use crate::table::search::TableSearch;

impl Table {
    pub(crate) async fn search_condition<M: Model>(&self, term: &str) -> laravel::Result<Option<Condition>> {
        let mut conditions = Vec::new();
        match &self.search {
            TableSearch::FullText(search) => conditions.push(search.condition::<M>(term)?),
            TableSearch::Custom(search) => conditions.push(search.condition(term).await?),
            TableSearch::Columns => {}
        }
        let like = matches!(self.search, TableSearch::Columns);
        conditions.extend(
            self.columns
                .iter()
                .filter(|column| column.searchable && has_column::<M>(&column.name))
                .filter_map(|column| match &column.parents {
                    Some(parents) => parents.search(&qualified::<M>(&column.name), term),
                    None => like.then(|| col(&column.name).contains(term)),
                }),
        );
        Ok((!conditions.is_empty()).then(|| db::any(conditions)))
    }

    pub(crate) fn searchable_columns<M: Model>(&self) -> Vec<(String, String)> {
        self.columns
            .iter()
            .filter(|column| column.searchable && has_column::<M>(&column.name) && column.parents.is_none())
            .map(|column| (column.name.clone(), column.label.clone()))
            .collect()
    }
}
