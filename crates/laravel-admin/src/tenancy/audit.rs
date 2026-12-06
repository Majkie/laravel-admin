use std::sync::{Mutex, Once};

use super::{Ownership, active};

static VIOLATIONS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();

pub struct TenantQueryAudit;

impl TenantQueryAudit {
    pub fn start() {
        INSTALL.call_once(|| laravel::db::listen(|query| inspect(&query.sql)));
        Self::reset();
    }

    pub fn reset() {
        VIOLATIONS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    #[must_use]
    pub fn violations() -> Vec<String> {
        VIOLATIONS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn assert_clean() {
        let violations = Self::violations();
        assert!(
            violations.is_empty(),
            "queries of tenant-owned tables ran without the tenant scope:\n{}",
            violations.join("\n")
        );
    }
}

fn inspect(sql: &str) {
    let Some(active) = active() else { return };
    let lower = sql.to_lowercase();
    if !["select", "update", "delete"]
        .iter()
        .any(|verb| lower.starts_with(verb))
    {
        return;
    }
    let by_key =
        !lower.starts_with("select") && !lower.contains(" and ") && !lower.contains(" or ") && lower.ends_with(" = ?");
    if by_key {
        return;
    }
    for (table, ownership) in &active.tables {
        let column = match ownership {
            Ownership::Column(column) | Ownership::Through { column, .. } => column.to_lowercase(),
            Ownership::Auto | Ownership::Unscoped => continue,
        };
        let table = table.to_lowercase();
        let touched = ["from", "update", "join"].iter().any(|keyword| {
            ["`", "\"", ""]
                .iter()
                .any(|quote| lower.contains(&format!("{keyword} {quote}{table}{quote}")))
        });
        if touched && !lower.contains(&column) {
            VIOLATIONS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(sql.to_owned());
        }
    }
}
