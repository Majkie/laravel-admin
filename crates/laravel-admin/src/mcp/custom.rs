use std::future::Future;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::http::Request;
use laravel::validation::{InvalidInput, ValidatesRequest};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::grant::Grant;
use super::protocol::RpcError;
use crate::access::tokens::AccessToken;
use crate::panel::Panel;
use crate::panel::navigation::AdminUser;
use crate::resource::BoxFuture;

pub struct McpContext {
    pub(crate) request: Arc<Request>,
    pub(crate) grant: Grant,
    pub(crate) panel: Arc<Panel>,
}

impl McpContext {
    #[must_use]
    pub fn request(&self) -> &Request {
        &self.request
    }

    #[must_use]
    pub fn token(&self) -> Option<&AccessToken> {
        self.grant.token()
    }

    pub async fn user(&self) -> laravel::Result<Option<AdminUser>> {
        self.panel.current_user(&self.request).await
    }

    #[must_use]
    pub fn tenant<T: crate::Tenant>(&self) -> Option<&T> {
        T::current(&self.request)
    }
}

#[derive(Debug, Clone)]
pub struct ToolSchema {
    properties: Map<String, Value>,
    required: Vec<String>,
}

impl ToolSchema {
    #[must_use]
    pub fn object() -> Self {
        Self {
            properties: Map::new(),
            required: Vec::new(),
        }
    }

    #[must_use]
    pub fn string(self, name: &str, description: &str) -> Self {
        self.property(name, "string", description)
    }

    #[must_use]
    pub fn integer(self, name: &str, description: &str) -> Self {
        self.property(name, "integer", description)
    }

    #[must_use]
    pub fn number(self, name: &str, description: &str) -> Self {
        self.property(name, "number", description)
    }

    #[must_use]
    pub fn boolean(self, name: &str, description: &str) -> Self {
        self.property(name, "boolean", description)
    }

    #[must_use]
    pub fn one_of<S: Into<String>>(
        mut self,
        name: &str,
        values: impl IntoIterator<Item = S>,
        description: &str,
    ) -> Self {
        let values: Vec<String> = values.into_iter().map(Into::into).collect();
        self.properties.insert(
            name.to_owned(),
            json!({ "type": "string", "enum": values, "description": description }),
        );
        self
    }

    #[must_use]
    pub fn property_schema(mut self, name: &str, schema: Value) -> Self {
        self.properties.insert(name.to_owned(), schema);
        self
    }

    #[must_use]
    pub fn required<S: Into<String>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.required.extend(names.into_iter().map(Into::into));
        self
    }

    fn property(mut self, name: &str, kind: &str, description: &str) -> Self {
        self.properties
            .insert(name.to_owned(), json!({ "type": kind, "description": description }));
        self
    }

    pub(crate) fn check(&self, arguments: &Map<String, Value>) -> Result<(), InvalidInput> {
        let mut invalid = InvalidInput::new();
        let mut failed = false;
        for name in &self.required {
            if arguments.get(name).is_none_or(Value::is_null) {
                invalid = invalid.with(name.as_str(), "This field is required.");
                failed = true;
            }
        }
        for (name, property) in &self.properties {
            let Some(value) = arguments.get(name).filter(|value| !value.is_null()) else {
                continue;
            };
            if let Some(message) = mismatch(property, value) {
                invalid = invalid.with(name.as_str(), message);
                failed = true;
            }
        }
        if failed { Err(invalid) } else { Ok(()) }
    }

    pub(crate) fn to_value(&self) -> Value {
        let mut schema = json!({ "type": "object", "properties": self.properties });
        if !self.required.is_empty() {
            schema["required"] = json!(self.required);
        }
        schema
    }
}

fn mismatch(property: &Value, value: &Value) -> Option<String> {
    if let Some(options) = property.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        let listed: Vec<String> = options
            .iter()
            .map(|option| option.as_str().map_or_else(|| option.to_string(), str::to_owned))
            .collect();
        return Some(format!("Must be one of: {}.", listed.join(", ")));
    }
    let fits = match property.get("type").and_then(Value::as_str)? {
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => true,
    };
    (!fits).then(|| format!("Must be of type {}.", property["type"].as_str().unwrap_or_default()))
}

pub(crate) type Handler = Arc<dyn Fn(McpContext) -> BoxFuture<'static, laravel::Result<Value>> + Send + Sync>;

#[derive(Clone)]
pub struct McpTool {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) schema: ToolSchema,
    pub(crate) writes: bool,
    pub(crate) tenant_scoped: bool,
    pub(crate) handler: Option<Handler>,
}

impl McpTool {
    pub fn make(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            schema: ToolSchema::object(),
            writes: true,
            tenant_scoped: true,
            handler: None,
        }
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    #[must_use]
    pub fn schema(mut self, schema: ToolSchema) -> Self {
        self.schema = schema;
        self
    }

    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.writes = false;
        self
    }

    #[must_use]
    pub fn without_tenant(mut self) -> Self {
        self.tenant_scoped = false;
        self
    }

    #[must_use]
    pub fn input<T: DeserializeOwned + ValidatesRequest + Send + 'static>(self) -> TypedTool<T> {
        TypedTool {
            tool: self,
            input: PhantomData,
        }
    }

    #[must_use]
    pub fn handler<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(McpContext, Map<String, Value>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Value>> + Send + 'static,
    {
        let handler = Arc::new(handler);
        self.handler = Some(Arc::new(move |cx| {
            let handler = Arc::clone(&handler);
            Box::pin(async move {
                let arguments: Map<String, Value> = cx.request.parse()?;
                handler(cx, arguments).await
            })
        }));
        self
    }

    /// Runs `handler` with the arguments deserialized into `T`, after the [`schema`](Self::schema) checked
    /// them: the schema is the one place that says what the tool takes, both advertised and enforced.
    #[must_use]
    pub fn typed_handler<T, F, Fut>(mut self, handler: F) -> Self
    where
        T: DeserializeOwned + Send + 'static,
        F: Fn(McpContext, T) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Value>> + Send + 'static,
    {
        let handler = Arc::new(handler);
        self.handler = Some(Arc::new(move |cx| {
            let handler = Arc::clone(&handler);
            Box::pin(async move {
                let arguments: Map<String, Value> = cx.request.parse()?;
                let input = serde_json::from_value(Value::Object(arguments))
                    .map_err(|error| InvalidInput::new().with("arguments", error.to_string()))?;
                handler(cx, input).await
            })
        }));
        self
    }
}

pub struct TypedTool<T> {
    tool: McpTool,
    input: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned + ValidatesRequest + Send + 'static> TypedTool<T> {
    #[must_use]
    pub fn schema(mut self, schema: ToolSchema) -> Self {
        self.tool = self.tool.schema(schema);
        self
    }

    #[must_use]
    pub fn handler<F, Fut>(self, handler: F) -> McpTool
    where
        F: Fn(McpContext, T) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Value>> + Send + 'static,
    {
        let mut tool = self.tool;
        let handler = Arc::new(handler);
        tool.handler = Some(Arc::new(move |cx| {
            let handler = Arc::clone(&handler);
            Box::pin(async move {
                let input = cx.request.validate::<T>().await?;
                handler(cx, input).await
            })
        }));
        tool
    }
}

pub(crate) fn unknown_tool(name: &str) -> RpcError {
    RpcError::invalid_params(format!("Unknown tool: {name}"))
}
