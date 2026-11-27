use crate::{CellAddress, CellInput, CellValue, Workbook, WorkbookError};

/// CSV interchange behaviour. Formula protection is enabled by default because
/// a CSV received from another system must not gain executable meaning merely
/// by being opened in a spreadsheet application.
#[derive(Clone, Copy, Debug)]
pub struct CsvOptions {
    pub delimiter: char,
    pub protect_formula_injection: bool,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            delimiter: ',',
            protect_formula_injection: true,
        }
    }
}

pub fn import_csv(source: &str, options: CsvOptions) -> Result<Workbook, WorkbookError> {
    let records = parse_records(source, options.delimiter);
    let mut workbook = Workbook::new();
    for (row, record) in records.into_iter().enumerate() {
        for (column, mut field) in record.into_iter().enumerate() {
            if row >= CellAddress::MAX_ROWS as usize || column >= CellAddress::MAX_COLUMNS as usize
            {
                continue;
            }
            if options.protect_formula_injection && field.starts_with(['=', '+', '-', '@']) {
                field.insert(0, '\'');
            }
            workbook.set_cell_input(
                0,
                CellAddress::new(row as u32, column as u32),
                CellInput::Value(parse_csv_value(field)),
            )?;
        }
    }
    Ok(workbook)
}

pub fn export_csv(
    workbook: &Workbook,
    sheet_index: usize,
    delimiter: char,
) -> Result<String, WorkbookError> {
    let sheet = workbook
        .sheets()
        .get(sheet_index)
        .ok_or_else(|| WorkbookError::SheetNotFound(sheet_index.to_string()))?;
    let Some((last_address, _)) = sheet.non_empty_cells().last() else {
        return Ok(String::new());
    };
    let last_row = last_address.row;
    let last_column = sheet
        .non_empty_cells()
        .map(|(address, _)| address.column)
        .max()
        .unwrap_or(0);
    let mut records = Vec::new();
    for row in 0..=last_row {
        let mut record = Vec::new();
        for column in 0..=last_column {
            let field = match sheet.cell(CellAddress::new(row, column)) {
                Some(cell) => match &cell.input {
                    CellInput::Formula(formula) => formula.clone(),
                    CellInput::Value(value) => value.to_string(),
                },
                None => String::new(),
            };
            record.push(escape_field(&field, delimiter));
        }
        records.push(record.join(&delimiter.to_string()));
    }
    Ok(records.join("\r\n"))
}

fn parse_csv_value(value: String) -> CellValue {
    if value.is_empty() {
        CellValue::Blank
    } else if value.eq_ignore_ascii_case("TRUE") {
        CellValue::Boolean(true)
    } else if value.eq_ignore_ascii_case("FALSE") {
        CellValue::Boolean(false)
    } else if let Ok(number) = value.parse() {
        CellValue::Number(number)
    } else {
        CellValue::Text(value)
    }
}

fn parse_records(source: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut records = vec![Vec::new()];
    let mut field = String::new();
    let mut quoted = false;
    let mut characters = source.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            character if character == delimiter && !quoted => {
                records
                    .last_mut()
                    .expect("always has a row")
                    .push(std::mem::take(&mut field));
            }
            '\n' if !quoted => {
                if field.ends_with('\r') {
                    field.pop();
                }
                records
                    .last_mut()
                    .expect("always has a row")
                    .push(std::mem::take(&mut field));
                records.push(Vec::new());
            }
            character => field.push(character),
        }
    }
    if !field.is_empty() || records.last().is_some_and(|record| !record.is_empty()) {
        records.last_mut().expect("always has a row").push(field);
    }
    if records.last().is_some_and(Vec::is_empty) {
        records.pop();
    }
    records
}

fn escape_field(value: &str, delimiter: char) -> String {
    if value.contains(delimiter)
        || value.contains('"')
        || value.contains('\r')
        || value.contains('\n')
    {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::{CsvOptions, import_csv};
    use crate::{CellAddress, CellValue};

    #[test]
    fn import_quotes_and_formula_like_values_safely() {
        let mut workbook = import_csv(
            "name,note\r\nAda,\"hello, world\"\r\nBob,=1+1",
            CsvOptions::default(),
        )
        .unwrap();
        assert_eq!(
            workbook
                .value(0, CellAddress::parse("B2").unwrap())
                .unwrap(),
            CellValue::Text("hello, world".to_owned())
        );
        assert_eq!(
            workbook
                .value(0, CellAddress::parse("B3").unwrap())
                .unwrap(),
            CellValue::Text("'=1+1".to_owned())
        );
    }
}
