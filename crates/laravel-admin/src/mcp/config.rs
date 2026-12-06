use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    List,
    Get,
    Create,
    Update,
    Delete,
    RunAction,
    RunBulkAction,
    Attach,
    Detach,
}

impl Operation {
    pub const ALL: [Self; 9] = [
        Self::List,
        Self::Get,
        Self::Create,
        Self::Update,
        Self::Delete,
        Self::RunAction,
        Self::RunBulkAction,
        Self::Attach,
        Self::Detach,
    ];

    #[must_use]
    pub const fn is_destructive(self) -> bool {
        matches!(self, Self::Delete | Self::Detach)
    }

    #[must_use]
    pub const fn is_write(self) -> bool {
        !matches!(self, Self::List | Self::Get)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Get => "get",
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
            Self::RunAction => "run_action",
            Self::RunBulkAction => "run_bulk_action",
            Self::Attach => "attach",
            Self::Detach => "detach",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Mcp {
    disabled: bool,
    only: Option<Vec<Operation>>,
    destructive: bool,
    description: Option<String>,
}

impl Mcp {
    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    #[must_use]
    pub fn only(mut self, operations: impl IntoIterator<Item = Operation>) -> Self {
        self.only = Some(operations.into_iter().collect());
        self
    }

    #[must_use]
    pub fn read_only(self) -> Self {
        self.only([Operation::List, Operation::Get])
    }

    #[must_use]
    pub fn allow_destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub(crate) fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub(crate) fn allows(&self, operation: Operation) -> bool {
        if self.disabled {
            return false;
        }
        match &self.only {
            Some(only) => only.contains(&operation),
            None => !operation.is_destructive() || self.destructive,
        }
    }

    pub(crate) fn allows_destructive_actions(&self) -> bool {
        self.destructive
    }

    pub(crate) fn about(&self) -> Option<&str> {
        self.description.as_deref()
    }

    pub(crate) fn operations(&self) -> Vec<Operation> {
        Operation::ALL
            .into_iter()
            .filter(|operation| self.allows(*operation))
            .collect()
    }
}
