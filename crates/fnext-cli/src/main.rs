use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use calamine::{Data, Reader, open_workbook_auto};
use fnext_engine::{CellAddress, Workbook};
use rust_xlsxwriter::{Format, Note, Workbook as XlsxWorkbook};
use serde::{Deserialize, Serialize};

const MAX_CELLS_PER_REQUEST: usize = 100_000;
const MAX_IMPORTED_CELLS: usize = 100_000;
const MAX_EXPORTED_CELLS: usize = 100_000;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CellUpdate {
    address: String,
    input: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchRequest {
    id: u64,
    cells: Vec<CellUpdate>,
}

#[derive(Debug, Serialize)]
struct CalculatedCell {
    address: String,
    value: String,
}

#[derive(Debug, Serialize)]
struct BatchResponse {
    id: u64,
    values: Vec<CalculatedCell>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct ImportedCell {
    address: String,
    input: String,
}

#[derive(Debug, Serialize)]
struct ImportedSheet {
    name: String,
    cells: Vec<ImportedCell>,
}

#[derive(Debug, Serialize)]
struct ImportedWorkbook {
    sheets: Vec<ImportedSheet>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportWorkbook {
    version: u8,
    #[serde(rename = "activeSheetId")]
    active_sheet_id: Option<String>,
    sheets: Vec<ExportSheet>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportSheet {
    id: String,
    name: String,
    cells: Vec<ExportCell>,
    pivots: Vec<serde_json::Value>,
    charts: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportCell {
    address: String,
    input: String,
    bold: Option<bool>,
    italic: Option<bool>,
    comment: Option<String>,
}

fn main() -> ExitCode {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if arguments.first().is_some_and(|command| command == "serve") {
        return match serve(io::stdin().lock(), io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("fnext worker: {error}");
                ExitCode::from(2)
            }
        };
    }
    match run(arguments) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("fnext: {error}");
            eprintln!("usage: fnext calc '=SUM(A1:A2)' --set A1=2 --set A2=3");
            eprintln!("       fnext import workbook.xls[x|b]");
            eprintln!("       fnext export-xlsx output.xlsx < workbook.json");
            eprintln!("       fnext serve  # newline-delimited JSON worker protocol");
            ExitCode::from(2)
        }
    }
}

fn run(arguments: Vec<String>) -> Result<String, String> {
    let Some(command) = arguments.first().map(String::as_str) else {
        return Err("missing command".to_owned());
    };
    if command == "import" {
        let path = arguments.get(1).ok_or("missing workbook path")?;
        return import_workbook(path);
    }
    if command == "export-xlsx" {
        let path = arguments.get(1).ok_or("missing destination .xlsx path")?;
        return export_xlsx(path, &mut io::stdin().lock());
    }
    if command != "calc" {
        return Err(format!("unknown command '{command}'"));
    }
    let formula = arguments.get(1).ok_or("missing formula")?;
    let mut workbook = Workbook::new();
    let mut index = 2;
    while index < arguments.len() {
        if arguments[index] != "--set" {
            return Err(format!("expected --set, found '{}'", arguments[index]));
        }
        let assignment = arguments
            .get(index + 1)
            .ok_or("missing A1=value after --set")?;
        let (address, input) = assignment
            .split_once('=')
            .ok_or("expected A1=value after --set")?;
        let address = CellAddress::parse(address)
            .ok_or_else(|| format!("invalid cell address '{address}'"))?;
        workbook
            .set_cell(0, address, input)
            .map_err(|error| error.to_string())?;
        index += 2;
    }
    let target = CellAddress::parse("A1048576").expect("known valid address");
    workbook
        .set_cell(0, target, formula)
        .map_err(|error| error.to_string())?;
    workbook
        .value(0, target)
        .map(|value| value.to_string())
        .map_err(|error| error.to_string())
}

fn import_workbook(path: &str) -> Result<String, String> {
    let mut workbook = open_workbook_auto(path).map_err(|error| error.to_string())?;
    let sheet_names = workbook.sheet_names().to_owned();
    if sheet_names.is_empty() {
        return Err("workbook has no worksheets".to_owned());
    }
    let mut imported_cells = 0_usize;
    let mut sheets = Vec::with_capacity(sheet_names.len());
    for name in sheet_names {
        let values = workbook
            .worksheet_range(&name)
            .map_err(|error| format!("could not read '{name}': {error}"))?;
        let formulas = workbook.worksheet_formula(&name).ok();
        let start = values.start().unwrap_or((0, 0));
        let mut cells = Vec::new();
        for (relative_row, relative_column, value) in values.cells() {
            let absolute_row =
                start.0 + u32::try_from(relative_row).map_err(|_| "row is too large")?;
            let absolute_column =
                start.1 + u32::try_from(relative_column).map_err(|_| "column is too large")?;
            let formula = formulas
                .as_ref()
                .and_then(|range| range.get_value((absolute_row, absolute_column)))
                .filter(|formula| !formula.is_empty());
            let Some(input) = formula
                .map(normalize_formula)
                .or_else(|| value_to_input(value))
            else {
                continue;
            };
            imported_cells += 1;
            if imported_cells > MAX_IMPORTED_CELLS {
                return Err(format!(
                    "legacy import is limited to {MAX_IMPORTED_CELLS} non-empty cells"
                ));
            }
            cells.push(ImportedCell {
                address: cell_address(absolute_row, absolute_column)?,
                input,
            });
        }
        sheets.push(ImportedSheet { name, cells });
    }
    serde_json::to_string(&ImportedWorkbook { sheets }).map_err(|error| error.to_string())
}

fn export_xlsx(path: &str, input: &mut impl Read) -> Result<String, String> {
    if Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_none_or(|extension| !extension.eq_ignore_ascii_case("xlsx"))
    {
        return Err("Excel export requires a .xlsx destination".to_owned());
    }
    let mut serialized = String::new();
    input
        .read_to_string(&mut serialized)
        .map_err(|error| error.to_string())?;
    let document: ExportWorkbook =
        serde_json::from_str(&serialized).map_err(|error| format!("invalid Fnext workbook: {error}"))?;
    if document.version != 2 || document.sheets.is_empty() || document.sheets.len() > 255 {
        return Err("Excel export needs a version 2 Fnext workbook with 1–255 sheets".to_owned());
    }
    if let Some(active_sheet_id) = &document.active_sheet_id {
        if !document.sheets.iter().any(|sheet| &sheet.id == active_sheet_id) {
            return Err("the Fnext workbook has an invalid active worksheet".to_owned());
        }
    }
    let mut total_cells = 0_usize;
    let mut names = std::collections::HashSet::new();
    for sheet in &document.sheets {
        validate_export_sheet(sheet)?;
        if !names.insert(sheet.name.to_ascii_uppercase()) {
            return Err("Excel export cannot use duplicate worksheet names".to_owned());
        }
        total_cells += sheet.cells.len();
        if total_cells > MAX_EXPORTED_CELLS {
            return Err(format!(
                "Excel export is limited to {MAX_EXPORTED_CELLS} non-empty cells"
            ));
        }
    }
    let mut workbook = XlsxWorkbook::new();
    for sheet in &document.sheets {
        let worksheet = workbook
            .add_worksheet()
            .set_name(&sheet.name)
            .map_err(|error| error.to_string())?;
        let mut cells = sheet.cells.iter().collect::<Vec<_>>();
        cells.sort_by_key(|cell| CellAddress::parse(&cell.address));
        for cell in cells {
            let address = CellAddress::parse(&cell.address)
                .ok_or_else(|| format!("invalid cell address '{}'", cell.address))?;
            let mut format = Format::new();
            if cell.bold.unwrap_or(false) {
                format = format.set_bold();
            }
            if cell.italic.unwrap_or(false) {
                format = format.set_italic();
            }
            if let Some(formula) = cell.input.strip_prefix('=') {
                worksheet
                    .write_formula_with_format(address.row, address.column, formula, &format)
                    .map_err(|error| error.to_string())?;
            } else if cell.input.eq_ignore_ascii_case("TRUE") || cell.input.eq_ignore_ascii_case("FALSE") {
                worksheet
                    .write_boolean_with_format(
                        address.row,
                        address.column,
                        cell.input.eq_ignore_ascii_case("TRUE"),
                        &format,
                    )
                    .map_err(|error| error.to_string())?;
            } else if let Ok(number) = cell.input.parse::<f64>() {
                worksheet
                    .write_number_with_format(address.row, address.column, number, &format)
                    .map_err(|error| error.to_string())?;
            } else {
                worksheet
                    .write_string_with_format(address.row, address.column, &cell.input, &format)
                    .map_err(|error| error.to_string())?;
            }
            if let Some(comment) = cell.comment.as_deref().filter(|comment| !comment.is_empty()) {
                worksheet
                    .insert_note(address.row, address.column, &Note::new(comment))
                    .map_err(|error| error.to_string())?;
            }
        }
    }
    workbook.save(path).map_err(|error| error.to_string())?;
    verify_xlsx_export(path, &document)?;
    Ok("Excel workbook exported and verified".to_owned())
}

fn validate_export_sheet(sheet: &ExportSheet) -> Result<(), String> {
    if sheet.id.is_empty()
        || sheet.id.len() > 64
        || sheet.name.is_empty()
        || sheet.name.chars().count() > 31
        || sheet
            .name
            .chars()
            .any(|character| matches!(character, ':' | '\\' | '/' | '?' | '*' | '[' | ']'))
    {
        return Err("the Fnext workbook has an invalid worksheet name".to_owned());
    }
    if !sheet.pivots.is_empty() || !sheet.charts.is_empty() {
        return Err("Excel export cannot yet preserve Fnext chart or PivotTable layout metadata. Remove those objects or save as .fnext to preserve them.".to_owned());
    }
    let mut addresses = std::collections::HashSet::new();
    for cell in &sheet.cells {
        if CellAddress::parse(&cell.address).is_none()
            || cell.input.len() > 32_767
            || cell.comment.as_ref().is_some_and(|comment| comment.len() > 2_000)
            || !addresses.insert(cell.address.to_ascii_uppercase())
        {
            return Err("the Fnext workbook has an invalid cell for Excel export".to_owned());
        }
    }
    Ok(())
}

fn verify_xlsx_export(path: &str, document: &ExportWorkbook) -> Result<(), String> {
    let mut workbook = open_workbook_auto(path).map_err(|error| error.to_string())?;
    let sheet_names = workbook.sheet_names().to_owned();
    if sheet_names.len() != document.sheets.len()
        || sheet_names
            .iter()
            .zip(&document.sheets)
            .any(|(actual, expected)| actual != &expected.name)
    {
        return Err("Excel verification failed: worksheet names changed during export".to_owned());
    }
    for sheet in &document.sheets {
        let formulas = workbook
            .worksheet_formula(&sheet.name)
            .map_err(|error| error.to_string())?;
        for cell in sheet.cells.iter().filter(|cell| cell.input.starts_with('=')) {
            let address = CellAddress::parse(&cell.address).expect("validated export address");
            let saved = formulas
                .get_value((address.row, address.column))
                .ok_or_else(|| format!("Excel verification failed: {} is missing", cell.address))?;
            if saved.trim_start_matches('=') != cell.input.trim_start_matches('=') {
                return Err(format!(
                    "Excel verification failed: formula {} changed during export",
                    cell.address
                ));
            }
        }
    }
    Ok(())
}

fn normalize_formula(formula: &String) -> String {
    if formula.starts_with('=') {
        formula.clone()
    } else {
        format!("={formula}")
    }
}

fn value_to_input(value: &Data) -> Option<String> {
    match value {
        Data::Empty => None,
        Data::Bool(value) => Some(if *value { "TRUE" } else { "FALSE" }.to_owned()),
        value => Some(value.to_string()),
    }
}

fn cell_address(row: u32, column: u32) -> Result<String, String> {
    if row >= 1_048_576 || column >= 16_384 {
        return Err("legacy workbook contains a cell outside Fnext's grid limits".to_owned());
    }
    let mut column_number = column + 1;
    let mut letters = String::new();
    while column_number > 0 {
        let remainder = (column_number - 1) % 26;
        letters.insert(
            0,
            char::from_u32(u32::from(b'A') + remainder).expect("ASCII letter"),
        );
        column_number = (column_number - 1) / 26;
    }
    Ok(format!("{letters}{}", row + 1))
}

fn serve(input: impl BufRead, mut output: impl Write) -> Result<(), String> {
    for line in input.lines() {
        let line = line.map_err(|error| error.to_string())?;
        let response = match serde_json::from_str::<BatchRequest>(&line) {
            Ok(request) => calculate_batch(request),
            Err(error) => BatchResponse {
                id: 0,
                values: Vec::new(),
                error: Some(format!("invalid request: {error}")),
            },
        };
        serde_json::to_writer(&mut output, &response).map_err(|error| error.to_string())?;
        output.write_all(b"\n").map_err(|error| error.to_string())?;
        output.flush().map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn calculate_batch(request: BatchRequest) -> BatchResponse {
    let id = request.id;
    let result = (|| -> Result<Vec<CalculatedCell>, String> {
        if request.cells.len() > MAX_CELLS_PER_REQUEST {
            return Err(format!(
                "a request may contain at most {MAX_CELLS_PER_REQUEST} cells"
            ));
        }
        let mut workbook = Workbook::new();
        for update in &request.cells {
            if update.input.len() > 32_767 {
                return Err(format!(
                    "{} exceeds the maximum cell input length",
                    update.address
                ));
            }
            let address = CellAddress::parse(&update.address)
                .ok_or_else(|| format!("invalid cell address '{}'", update.address))?;
            workbook
                .set_cell(0, address, &update.input)
                .map_err(|error| error.to_string())?;
        }
        Ok(workbook
            .calculated_cells(0)
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|(address, value)| CalculatedCell {
                address: address.to_string(),
                value: value.to_string(),
            })
            .collect())
    })();
    match result {
        Ok(values) => BatchResponse {
            id,
            values,
            error: None,
        },
        Err(error) => BatchResponse {
            id,
            values: Vec::new(),
            error: Some(error),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{BatchRequest, CellUpdate, calculate_batch, cell_address, normalize_formula};

    #[test]
    fn batches_a_complete_workbook_in_one_request() {
        let response = calculate_batch(BatchRequest {
            id: 7,
            cells: vec![
                CellUpdate {
                    address: "A1".to_owned(),
                    input: "3".to_owned(),
                },
                CellUpdate {
                    address: "B1".to_owned(),
                    input: "=A1*2".to_owned(),
                },
            ],
        });
        assert_eq!(response.id, 7);
        assert_eq!(response.error, None);
        assert_eq!(response.values[1].address, "B1");
        assert_eq!(response.values[1].value, "6");
    }

    #[test]
    fn renders_legacy_cell_coordinates_and_formulas() {
        assert_eq!(cell_address(0, 0).unwrap(), "A1");
        assert_eq!(cell_address(9, 26).unwrap(), "AA10");
        assert_eq!(normalize_formula(&"SUM(A1:A2)".to_owned()), "=SUM(A1:A2)");
    }
}
