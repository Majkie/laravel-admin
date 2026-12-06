use laravel::db::{Value as Db, Values, col};
use laravel::model::{__delete, Model};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::form::choice::{record, to_db};
use crate::tenancy;

pub(crate) use crate::table::soft_deletes;

pub(crate) const COLUMN: &str = "deleted_at";

pub(crate) fn is_trashed(record: &Map<String, Value>) -> bool {
    record.get(COLUMN).is_some_and(|deleted_at| !deleted_at.is_null())
}

pub(crate) fn trashed_model<M: Model + Serialize>(model: &M) -> bool {
    soft_deletes::<M>() && is_trashed(&record(model))
}

pub(crate) async fn trash<M: Model + Serialize>(model: &M) -> laravel::Result<()> {
    mark(model, Some(Timestamp::now())).await
}

pub(crate) async fn restore<M: Model + Serialize>(model: &M) -> laravel::Result<()> {
    mark(model, None).await
}

pub(crate) async fn force_delete<M: Model>(model: M) -> laravel::Result<()> {
    __delete(model).await?;
    Ok(())
}

async fn mark<M: Model + Serialize>(model: &M, at: Option<Timestamp>) -> laravel::Result<()> {
    let key = M::META.key.name();
    let id = record(model).get(key).cloned().unwrap_or(Value::Null);
    tenancy::query::<M>()
        .filter(col(key).eq(to_db(&id)))
        .update_values(Values::new().set(COLUMN, Db::Timestamp(at)))
        .await?;
    Ok(())
}
