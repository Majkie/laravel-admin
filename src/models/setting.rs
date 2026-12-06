use laravel::model::{model, row};
use laravel::time::Timestamp;
use serde_json::{Map, Value};

#[model]
pub struct Setting {
    pub id: i64,
    pub name: String,
    pub value: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Setting {
    pub async fn values() -> laravel::Result<Map<String, Value>> {
        Ok(Self::all()
            .await?
            .into_iter()
            .map(|setting| (setting.name, setting.value.map_or(Value::Null, Value::String)))
            .collect())
    }

    pub async fn put_many(values: impl IntoIterator<Item = (&'static str, Option<String>)>) -> laravel::Result<()> {
        let rows = values.into_iter().map(|(name, value)| row!(Setting { name, value }));
        Self::upsert(rows, [Self::name], [Self::value]).await?;
        Ok(())
    }

    pub async fn put(name: &'static str, value: Option<String>) -> laravel::Result<()> {
        Self::put_many([(name, value)]).await
    }

    pub async fn forget_all() -> laravel::Result<()> {
        Self::query().delete().await?;
        Ok(())
    }
}
