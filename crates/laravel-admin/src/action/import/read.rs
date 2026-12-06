use std::io::Cursor;

use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};

use crate::action::export::fail;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Csv,
    Xlsx,
}

impl Kind {
    pub fn of(path: &str) -> Self {
        if path.to_ascii_lowercase().ends_with(".xlsx") {
            Self::Xlsx
        } else {
            Self::Csv
        }
    }
}

pub(crate) struct Sheet {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn blank(row: &[String]) -> bool {
    row.iter().all(|cell| cell.trim().is_empty())
}

fn cell(value: &Data) -> String {
    match value {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(text) => text.clone(),
        Data::Float(number) if number.fract() == 0.0 && number.abs() < 1e15 => format!("{}", *number as i64),
        Data::Float(number) => number.to_string(),
        Data::Int(number) => number.to_string(),
        Data::Bool(flag) => flag.to_string(),
        other => other.to_string(),
    }
}

fn delimiter(bytes: &[u8]) -> u8 {
    let first: &[u8] = bytes.split(|byte| *byte == b'\n').next().unwrap_or_default();
    let count = |needle: u8| first.iter().filter(|byte| **byte == needle).count();
    if count(b';') > count(b',') && count(b';') >= count(b'\t') {
        b';'
    } else if count(b'\t') > count(b',') {
        b'\t'
    } else {
        b','
    }
}

fn clean(header: &str) -> String {
    header.trim_start_matches('\u{feff}').trim().to_owned()
}

pub(crate) fn headers(bytes: &[u8], kind: Kind) -> laravel::Result<Vec<String>> {
    Ok(window(bytes, kind, 0, 0)?.headers)
}

pub(crate) fn count(bytes: &[u8], kind: Kind) -> laravel::Result<u64> {
    Ok(window(bytes, kind, 0, usize::MAX)?.rows.len() as u64)
}

pub(crate) fn window(bytes: &[u8], kind: Kind, offset: usize, limit: usize) -> laravel::Result<Sheet> {
    match kind {
        Kind::Csv => csv_window(bytes, offset, limit),
        Kind::Xlsx => xlsx_window(bytes, offset, limit),
    }
}

fn csv_window(bytes: &[u8], offset: usize, limit: usize) -> laravel::Result<Sheet> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter(bytes))
        .flexible(true)
        .from_reader(bytes);
    let headers = reader.headers().map_err(fail)?.iter().map(clean).collect();
    let mut rows = Vec::new();
    let mut seen = 0;
    for record in reader.records() {
        let row: Vec<String> = record.map_err(fail)?.iter().map(str::to_owned).collect();
        if blank(&row) {
            continue;
        }
        if seen >= offset && rows.len() < limit {
            rows.push(row);
        }
        seen += 1;
        if rows.len() >= limit {
            break;
        }
    }
    Ok(Sheet { headers, rows })
}

fn xlsx_window(bytes: &[u8], offset: usize, limit: usize) -> laravel::Result<Sheet> {
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).map_err(fail)?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| laravel::Error::msg("the workbook has no sheets"))?
        .map_err(fail)?;
    let mut lines = range.rows();
    let headers = lines
        .next()
        .map(|row| row.iter().map(|value| clean(&cell(value))).collect())
        .unwrap_or_default();
    let mut rows = Vec::new();
    let mut seen = 0;
    for line in lines {
        let row: Vec<String> = line.iter().map(cell).collect();
        if blank(&row) {
            continue;
        }
        if seen >= offset && rows.len() < limit {
            rows.push(row);
        }
        seen += 1;
        if rows.len() >= limit {
            break;
        }
    }
    Ok(Sheet { headers, rows })
}
