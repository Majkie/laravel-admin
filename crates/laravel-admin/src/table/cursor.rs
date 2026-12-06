//! Keyset pagination for tables: each page starts after the row the previous page ended with.
//!
//! The framework's `cursor_paginate` orders by plain columns that are never NULL, so it cannot page through
//! a table sorted by a nullable column, a parent's label, or a child count. This module pages by any sort
//! expression instead, with the primary key as the tiebreak.
//!
//! A cursor holds only the key of the boundary row and the direction to read from it. The boundary row's
//! sort value is read by a subquery in the page's own query, so the cursor needs no value types of its
//! own, and the query stays one statement with no `COUNT`. NULL sort values come last, in both directions.

use laravel::db::{self, Builder, Condition, Direction, Expr, IntoExpr, col, expr};
use laravel::model::Model;
use serde::Serialize;
use serde_json::Value;

use crate::form::choice::{normalize_key, record, to_db};

/// What a page is sorted by, ahead of the primary key.
pub(crate) struct Sort {
    pub expr: Expr,
    pub direction: Direction,
    /// False when the expression can never be NULL, which keeps the page's condition simple.
    pub nullable: bool,
}

pub(crate) struct Page<M> {
    pub items: Vec<M>,
    pub next: Option<String>,
    pub previous: Option<String>,
}

/// The page after `requested`, or before it for a cursor that points backwards. A cursor that is not one of
/// this table's, or whose row no longer exists, reads as the first page. Without a `sort`, newest key first.
pub(crate) async fn fetch<M: Model + Serialize>(
    query: Builder<M>,
    sort: Option<&Sort>,
    per_page: u64,
    requested: Option<&str>,
) -> laravel::Result<Page<M>> {
    let per_page = per_page.max(1);
    if let Some(cursor) = requested.and_then(Cursor::decode::<M>) {
        let page = run(query.clone(), sort, per_page, Some(&cursor)).await?;
        if !page.items.is_empty() {
            return Ok(page);
        }
    }
    run(query, sort, per_page, None).await
}

async fn run<M: Model + Serialize>(
    query: Builder<M>,
    sort: Option<&Sort>,
    per_page: u64,
    cursor: Option<&Cursor>,
) -> laravel::Result<Page<M>> {
    let reversed = cursor.is_some_and(|cursor| !cursor.forward);
    let mut query = query;
    if let Some(cursor) = cursor {
        query = query.filter(past::<M>(sort, &cursor.key, reversed));
    }
    if let Some(sort) = sort {
        if sort.nullable {
            let nulls = expr(sort.expr.clone().is_null());
            query = query.order_by(nulls.order(if reversed { Direction::Desc } else { Direction::Asc }));
        }
        query = query.order_by(sort.expr.clone().order(if reversed {
            opposite(sort.direction)
        } else {
            sort.direction
        }));
    }
    query = query.order_by(match key_direction(sort, reversed) {
        Direction::Asc => M::META.key.asc(),
        Direction::Desc => M::META.key.desc(),
    });

    let mut items = query.limit(per_page + 1).get().await?;
    let extra = items.len() as u64 > per_page;
    items.truncate(usize::try_from(per_page).unwrap_or(usize::MAX));
    if reversed {
        items.reverse();
    }
    let (has_next, has_previous) = match cursor {
        None => (extra, false),
        Some(cursor) if cursor.forward => (extra, true),
        Some(_) => (true, extra),
    };
    let edge = |model: Option<&M>, forward: bool| {
        let key = record(model?).remove(M::META.key.name())?;
        Some(Cursor { forward, key }.encode())
    };
    Ok(Page {
        next: has_next.then(|| edge(items.last(), true)).flatten(),
        previous: has_previous.then(|| edge(items.first(), false)).flatten(),
        items,
    })
}

/// The direction of the key tiebreak: ascending behind a sort, newest first without one.
fn key_direction(sort: Option<&Sort>, reversed: bool) -> Direction {
    let forward = if sort.is_some() {
        Direction::Asc
    } else {
        Direction::Desc
    };
    if reversed { opposite(forward) } else { forward }
}

fn opposite(direction: Direction) -> Direction {
    match direction {
        Direction::Asc => Direction::Desc,
        Direction::Desc => Direction::Asc,
    }
}

fn beyond(expr: Expr, direction: Direction, value: impl IntoExpr) -> Condition {
    match direction {
        Direction::Asc => expr.gt(value),
        Direction::Desc => expr.lt(value),
    }
}

/// The rows after the boundary row in the page's order, or in the opposite order when `reversed`.
fn past<M: Model>(sort: Option<&Sort>, boundary: &Value, reversed: bool) -> Condition {
    let key = format!("{}.{}", M::META.table, M::META.key.name());
    let boundary_key = to_db(boundary);
    let after_key = beyond(col(&key), key_direction(sort, reversed), boundary_key.clone());
    let Some(sort) = sort else { return after_key };

    let boundary = db::table(M::META.table)
        .select([sort.expr.clone()])
        .filter(col(&key).eq(boundary_key));
    let boundary = match crate::tenancy::table_condition(M::META.table) {
        Some(tenant) => boundary.filter(tenant),
        None => boundary,
    };
    let value = expr(boundary);
    let by = sort.expr.clone();
    let direction = if reversed {
        opposite(sort.direction)
    } else {
        sort.direction
    };
    let nulls_after = !reversed;

    let mut after_value =
        beyond(by.clone(), direction, value.clone()) | (by.clone().eq(value.clone()) & after_key.clone());
    if !sort.nullable {
        return after_value;
    }
    if nulls_after {
        after_value |= by.clone().is_null();
    }
    let after_null = if nulls_after {
        by.is_null() & after_key
    } else {
        by.is_not_null() | after_key
    };
    (value.clone().is_not_null() & after_value) | (value.is_null() & after_null)
}

struct Cursor {
    /// True for the page after the row, false for the page before it.
    forward: bool,
    key: Value,
}

impl Cursor {
    fn encode(&self) -> String {
        let direction = if self.forward { "n" } else { "p" };
        base64url(serde_json::json!([direction, self.key]).to_string().as_bytes())
    }

    /// The cursor, if `text` is one with a key that fits `M`.
    fn decode<M: Model>(text: &str) -> Option<Self> {
        let bytes = unbase64url(text)?;
        let Value::Array(parts) = serde_json::from_slice(&bytes).ok()? else {
            return None;
        };
        let [direction, key] = <[Value; 2]>::try_from(parts).ok()?;
        let forward = match direction.as_str()? {
            "n" => true,
            "p" => false,
            _ => return None,
        };
        if !matches!(key, Value::Number(_) | Value::String(_)) {
            return None;
        }
        Some(Self {
            forward,
            key: normalize_key::<M>(&key)?,
        })
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// URL-safe base64 without padding.
fn base64url(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = chunk.iter().fold(0_u32, |group, byte| group << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for index in 0..=chunk.len() {
            text.push(char::from(ALPHABET[((group >> (18 - 6 * index)) & 63) as usize]));
        }
    }
    text
}

fn unbase64url(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.as_bytes().chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let mut group = 0_u32;
        for byte in chunk {
            let sextet = ALPHABET.iter().position(|letter| letter == byte)?;
            group = group << 6 | u32::try_from(sextet).ok()?;
        }
        group <<= 6 * (4 - chunk.len());
        for index in 0..chunk.len() - 1 {
            bytes.push((group >> (16 - 8 * index)) as u8);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{base64url, unbase64url};

    #[test]
    fn base64url_round_trips_every_length() {
        for length in 0..40_u8 {
            let bytes: Vec<u8> = (0..length)
                .map(|byte| byte.wrapping_mul(37).wrapping_add(250))
                .collect();
            let text = base64url(&bytes);
            assert!(!text.contains(['=', '+', '/']));
            assert_eq!(unbase64url(&text), Some(bytes));
        }
    }

    #[test]
    fn base64url_rejects_foreign_text() {
        assert_eq!(unbase64url("a"), None);
        assert_eq!(unbase64url("ab cd"), None);
        assert_eq!(unbase64url("+/=="), None);
    }
}
