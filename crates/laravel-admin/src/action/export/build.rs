use std::borrow::Cow;

use laravel::storage::Bytes;
use rust_xlsxwriter::Workbook;
use serde_json::Value;

pub(crate) fn fail<E: ToString>(error: E) -> laravel::Error {
    laravel::Error::msg(error.to_string())
}

pub(crate) fn protect(text: &str) -> Cow<'_, str> {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        Cow::Owned(format!("'{text}"))
    } else {
        Cow::Borrowed(text)
    }
}

fn text_of(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub(crate) fn csv_chunk(header: Option<&[String]>, rows: &[Vec<Value>]) -> laravel::Result<Bytes> {
    let mut writer = csv::WriterBuilder::new().from_writer(Vec::new());
    if let Some(header) = header {
        writer
            .write_record(header.iter().map(|name| protect(name).into_owned()))
            .map_err(fail)?;
    }
    for row in rows {
        writer
            .write_record(row.iter().map(|value| match value {
                Value::String(text) => protect(text).into_owned(),
                other => text_of(other),
            }))
            .map_err(fail)?;
    }
    let bytes = writer.into_inner().map_err(fail)?;
    Ok(Bytes::from(bytes))
}

pub(crate) struct Sheet {
    workbook: Workbook,
    next_row: u32,
}

impl Sheet {
    pub fn new(header: &[String]) -> laravel::Result<Self> {
        let mut workbook = Workbook::new();
        workbook.add_worksheet_with_constant_memory().map_err(fail)?;
        let mut sheet = Self { workbook, next_row: 0 };
        let header: Vec<Value> = header.iter().cloned().map(Value::String).collect();
        sheet.push(&[header])?;
        Ok(sheet)
    }

    pub fn push(&mut self, rows: &[Vec<Value>]) -> laravel::Result<()> {
        let sheet = self.workbook.worksheet_from_index(0).map_err(fail)?;
        for row in rows {
            for (column, value) in row.iter().enumerate() {
                let column = u16::try_from(column).map_err(fail)?;
                match value {
                    Value::Null => continue,
                    Value::Number(number) => match number.as_f64() {
                        Some(number) => sheet.write_number(self.next_row, column, number),
                        None => sheet.write_string(self.next_row, column, number.to_string()),
                    },
                    Value::String(text) => sheet.write_string(self.next_row, column, protect(text)),
                    other => sheet.write_string(self.next_row, column, other.to_string()),
                }
                .map_err(fail)?;
            }
            self.next_row += 1;
        }
        Ok(())
    }

    pub fn finish(mut self) -> laravel::Result<Vec<u8>> {
        self.workbook.save_to_buffer().map_err(fail)
    }
}
