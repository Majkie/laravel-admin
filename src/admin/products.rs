use laravel::numeric::Decimal;
use laravel::time::{Timestamp, civil};
use laravel::validation::Sometimes;
use laravel_admin::{
    BadgeColumn, BooleanEntry, ColorColumn, ColorEntry, ColorPicker, DateColumn, DatePicker, DateTimePicker, Form,
    ImageColumn, ImageEntry, ImageUpload, Infolist, KeyValue, KeyValueEntry, NumberInput, Resource, Select, Table,
    TextColumn, TextEntry, TextInput, Textarea, Toggle, ToggleColumn,
};

use crate::models::{Author, Product};

pub struct ProductResource;

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct ProductInput {
    pub name: String,
    pub sku: String,
    pub website: Option<String>,
    pub description: Option<String>,
    pub price: Decimal,
    pub stock: i64,
    pub is_active: Sometimes<bool>,
    pub status: String,
    pub released_on: Option<civil::Date>,
    pub available_at: Option<Timestamp>,
    pub specs: Option<serde_json::Value>,
    pub color: Option<String>,
    pub photo_path: Option<String>,
    pub author_id: Option<i64>,
}

const STATUS_OPTIONS: [(&str, &str); 1] = [("draft", "Draft")];

impl Resource for ProductResource {
    type Model = Product;
    type Input = ProductInput;

    fn scoped_to_tenant() -> bool {
        false
    }

    fn has_view() -> bool {
        true
    }

    fn infolist(infolist: Infolist) -> Infolist {
        infolist
            .columns(2)
            .entry(TextEntry::make("name"))
            .entry(TextEntry::make("sku"))
            .entry(TextEntry::make("website").copyable())
            .entry(TextEntry::make("description").column_span_full())
            .entry(TextEntry::make("price"))
            .entry(TextEntry::make("stock"))
            .entry(BooleanEntry::make("is_active"))
            .entry(TextEntry::make("status").badge())
            .entry(TextEntry::make("released_on").date())
            .entry(TextEntry::make("available_at").date_time())
            .entry(KeyValueEntry::make("specs").column_span_full())
            .entry(ColorEntry::make("color"))
            .entry(ImageEntry::make("photo_path").disk("public").size(160))
            .entry(TextEntry::make("author_id").label("Author"))
            .entry(TextEntry::make("created_at").label("Created").since())
    }

    fn form(form: Form) -> Form {
        form.columns(2)
            .field(TextInput::make("name").required().max_length(120))
            .field(TextInput::make("sku").required().max_length(255))
            .field(TextInput::make("website").url().max_length(255))
            .field(Textarea::make("description").rows(4).column_span_full())
            .field(NumberInput::make("price").required())
            .field(NumberInput::make("stock").integer().required())
            .field(Toggle::make("is_active"))
            .field(Select::make("status").required().options(STATUS_OPTIONS))
            .field(DatePicker::make("released_on"))
            .field(DateTimePicker::make("available_at"))
            .field(KeyValue::make("specs").column_span_full())
            .field(ColorPicker::make("color"))
            .field(ImageUpload::make("photo_path").directory("products").column_span_full())
            .field(Select::make("author_id").label("Author").relationship::<Author>("name"))
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("id").label("ID").sortable())
            .column(TextColumn::make("name").sortable().searchable())
            .column(TextColumn::make("sku").sortable())
            .column(TextColumn::make("website").sortable())
            .column(TextColumn::make("price").sortable())
            .column(TextColumn::make("stock").sortable())
            .column(ToggleColumn::make("is_active"))
            .column(BadgeColumn::make("status"))
            .column(DateColumn::make("released_on").date().sortable().toggleable())
            .column(DateColumn::make("available_at").date_time().sortable().toggleable())
            .column(ColorColumn::make("color").copyable())
            .column(ImageColumn::make("photo_path").disk("public").size(40))
            .column(
                TextColumn::make("author_id")
                    .label("Author")
                    .relationship::<Author>("name")
                    .sortable(),
            )
            .column(
                DateColumn::make("created_at")
                    .label("Created")
                    .since()
                    .sortable()
                    .toggleable(),
            )
    }
}
