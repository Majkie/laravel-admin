use laravel::model::model;
use laravel::numeric::Decimal;
use laravel::time::{Timestamp, civil};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub website: Option<String>,
    pub description: Option<String>,
    pub price: Decimal,
    pub stock: i64,
    #[default]
    pub is_active: bool,
    #[default]
    pub status: String,
    pub released_on: Option<civil::Date>,
    pub available_at: Option<Timestamp>,
    pub specs: Option<serde_json::Value>,
    pub color: Option<String>,
    pub photo_path: Option<String>,
    pub author_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
