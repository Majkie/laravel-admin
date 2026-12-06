use crate::access::activity::NewActivity;
use crate::access::tokens::AccessToken;

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Grant {
    Token(AccessToken),
    Assistant(Assistant),
}

#[derive(Debug, Clone)]
pub(crate) struct Assistant {
    pub user_id: Option<String>,
    pub panel: String,
    pub read_only: bool,
}

impl Grant {
    pub(crate) fn can_write(&self) -> bool {
        match self {
            Self::Token(token) => token.can_write(),
            Self::Assistant(assistant) => !assistant.read_only,
        }
    }

    pub(crate) fn allows_resource(&self, slug: &str) -> bool {
        match self {
            Self::Token(token) => token.allows_resource(slug),
            Self::Assistant(_) => true,
        }
    }

    pub(crate) fn token(&self) -> Option<&AccessToken> {
        match self {
            Self::Token(token) => Some(token),
            Self::Assistant(_) => None,
        }
    }

    pub(crate) fn activity(&self, resource: impl Into<String>, operation: impl Into<String>) -> NewActivity {
        match self {
            Self::Token(token) => NewActivity::mcp(token, resource, operation),
            Self::Assistant(assistant) => {
                NewActivity::ai(assistant.panel.clone(), assistant.user_id.clone(), resource, operation)
            }
        }
    }
}
