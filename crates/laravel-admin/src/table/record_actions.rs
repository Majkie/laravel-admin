use laravel::http::Request;
use laravel::model::Model;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Table, describe, permitted};
use crate::action::{Placement, RowAction};
use crate::form::choice::{record, text};

impl Table {
    pub(crate) async fn record_actions<M: Model + Serialize>(
        &self,
        request: &Request,
        model: &M,
    ) -> laravel::Result<Value> {
        let mut usable = Vec::new();
        for action in permitted(self.actions.as_deref(), request).await? {
            let allowed = action.builtin().is_none()
                && action.bound_to::<M>()
                && action.is_visible_for(model)
                && action.permitted_for(request, model).await?;
            if allowed {
                usable.push(action);
            }
        }
        let record = record(model);
        let key = text(record.get(M::META.key.name()).unwrap_or(&Value::Null));
        let row: Vec<RowAction> = usable
            .iter()
            .filter_map(|action| {
                let url = action.link_for(&key, None);
                (!action.is_link() || url.is_some()).then(|| RowAction {
                    name: action.name().to_owned(),
                    url,
                    values: action.dialog_values(&record, model),
                })
            })
            .collect();
        let usable: Vec<_> = usable
            .into_iter()
            .filter(|action| row.iter().any(|shown| shown.name == action.name()))
            .collect();
        let actions = describe(
            &usable,
            Placement::Row,
            &self.labels(),
            self.actions_url.as_deref(),
            &self.columns,
            super::trashed::soft_deletes::<M>(),
        )
        .await?;
        Ok(json!({
            "actionsUrl": self.actions_url,
            "actions": actions,
            "row": { "key": key, "actions": row },
        }))
    }
}
