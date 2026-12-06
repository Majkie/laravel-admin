use serde_json::{Map, Value, json};

pub(crate) const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub(crate) const PARSE_ERROR: i64 = -32700;
pub(crate) const INVALID_REQUEST: i64 = -32600;
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
pub(crate) const INVALID_PARAMS: i64 = -32602;

#[derive(Debug)]
pub(crate) struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(INVALID_PARAMS, message)
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

#[derive(Debug)]
pub(crate) enum Message {
    Request { id: Value, method: String, params: Value },
    Notification,
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Message, RpcError> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|error| RpcError::new(PARSE_ERROR, format!("Parse error: {error}")))?;
    let Value::Object(mut object) = value else {
        return Err(RpcError::new(
            INVALID_REQUEST,
            "Send one JSON-RPC request object per POST; batches are not supported.",
        ));
    };
    if object.get("jsonrpc") != Some(&Value::String("2.0".into())) {
        return Err(RpcError::new(INVALID_REQUEST, "`jsonrpc` must be \"2.0\"."));
    }
    let Some(Value::String(method)) = object.remove("method") else {
        return Ok(Message::Notification);
    };
    let params = object.remove("params").unwrap_or_else(|| Value::Object(Map::new()));
    match object.remove("id") {
        None | Some(Value::Null) => Ok(Message::Notification),
        Some(id @ (Value::String(_) | Value::Number(_))) => Ok(Message::Request { id, method, params }),
        Some(_) => Err(RpcError::new(INVALID_REQUEST, "`id` must be a string or a number.")),
    }
}

pub(crate) fn success(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

pub(crate) fn failure(id: &Value, error: &RpcError) -> Value {
    let mut body = json!({ "code": error.code, "message": error.message });
    if let Some(data) = &error.data {
        body["data"] = data.clone();
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": body })
}

pub(crate) fn negotiate(requested: Option<&str>) -> &'static str {
    requested
        .and_then(|requested| VERSIONS.into_iter().find(|version| *version == requested))
        .unwrap_or(VERSIONS[0])
}
