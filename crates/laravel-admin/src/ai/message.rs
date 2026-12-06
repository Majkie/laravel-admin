use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "role", rename_all = "snake_case")]
pub(crate) enum Message {
    User {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<String>,
    },
    Assistant {
        text: String,
        #[serde(default)]
        calls: Vec<Call>,
        provider: String,
        raw: Value,
    },
    Tool {
        results: Vec<ToolResult>,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub id: String,
    pub name: String,
    pub input: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub(crate) struct ToolResult {
    pub id: String,
    pub name: String,
    pub output: Value,
    #[serde(default)]
    pub error: bool,
}

pub(super) fn wire_text(text: &str, context: Option<&str>) -> String {
    match context {
        Some(context) => format!("{text}\n\n<page_context>\n{context}\n</page_context>"),
        None => text.to_owned(),
    }
}
