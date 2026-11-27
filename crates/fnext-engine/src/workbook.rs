use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

use crate::formula::EvaluationContext;
use crate::{CellAddress, CellError, CellRange, CellValue, Formula, FormulaError};

/// A user-entered cell value or formula.
#[derive(Clone, Debug, PartialEq)]
pub enum CellInput {
    Value(CellValue),
    Formula(String),
}

/// One sparse cell record. Styles are an opaque identifier today so that the
/// engine can evolve independently from OOXML style-table representation.
#[derive(Clone, Debug)]
pub struct Cell {
    pub input: CellInput,
    pub style_id: u32,
    formula: Option<Formula>,
    cached_value: Option<CellValue>,
}

impl Cell {
    fn from_input(input: CellInput) -> Self {
        let formula = match &input {
            CellInput::Formula(source) => Formula::parse(source).ok(),
            CellInput::Value(_) => None,
        };
        Self {
            input,
            style_id: 0,
            formula,
            cached_value: None,
        }
    }
}

/// A worksheet and its sparse cell storage.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub name: String,
    cells: BTreeMap<CellAddress, Cell>,
    dependents: HashMap<CellAddress, BTreeSet<CellAddress>>,
    spilled_values: BTreeMap<CellAddress, CellValue>,
}

impl Sheet {
    fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cells: BTreeMap::new(),
            dependents: HashMap::new(),
            spilled_values: BTreeMap::new(),
        }
    }

    pub fn cell(&self, address: CellAddress) -> Option<&Cell> {
        self.cells.get(&address)
    }
    pub fn non_empty_cells(&self) -> impl Iterator<Item = (&CellAddress, &Cell)> {
        self.cells.iter()
    }

    fn rebuild_dependencies(&mut self) {
        self.dependents.clear();
        for (dependent, cell) in &self.cells {
            if let Some(formula) = &cell.formula {
                for precedent in formula.references() {
                    self.dependents
                        .entry(precedent)
                        .or_default()
                        .insert(*dependent);
                }
            }
        }
    }

    fn invalidate(&mut self, address: CellAddress) {
        let mut pending = VecDeque::from([address]);
        let mut seen = HashSet::new();
        while let Some(current) = pending.pop_front() {
            if !seen.insert(current) {
                continue;
            }
            if let Some(cell) = self.cells.get_mut(&current) {
                cell.cached_value = None;
            }
            if let Some(dependents) = self.dependents.get(&current) {
                pending.extend(dependents.iter().copied());
            }
        }
    }
}

/// A workbook containing one or more worksheets and workbook-level names.
#[derive(Clone, Debug)]
pub struct Workbook {
    sheets: Vec<Sheet>,
    named_ranges: HashMap<String, CellRange>,
    active_sheet: usize,
}

#[derive(Debug)]
pub enum WorkbookError {
    InvalidSheetName,
    DuplicateSheetName,
    SheetNotFound(String),
    Formula(FormulaError),
}

impl fmt::Display for WorkbookError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSheetName => {
                formatter.write_str("a sheet name must be non-empty and at most 31 characters")
            }
            Self::DuplicateSheetName => {
                formatter.write_str("a sheet with that name already exists")
            }
            Self::SheetNotFound(name) => write!(formatter, "sheet '{name}' was not found"),
            Self::Formula(error) => write!(formatter, "invalid formula: {error}"),
        }
    }
}

impl std::error::Error for WorkbookError {}
impl From<FormulaError> for WorkbookError {
    fn from(error: FormulaError) -> Self {
        Self::Formula(error)
    }
}

impl Default for Workbook {
    fn default() -> Self {
        Self::new()
    }
}

impl Workbook {
    pub fn new() -> Self {
        Self {
            sheets: vec![Sheet::new("Sheet1")],
            named_ranges: HashMap::new(),
            active_sheet: 0,
        }
    }
    pub fn sheets(&self) -> &[Sheet] {
        &self.sheets
    }
    pub fn active_sheet_index(&self) -> usize {
        self.active_sheet
    }
    pub fn active_sheet(&self) -> &Sheet {
        &self.sheets[self.active_sheet]
    }

    pub fn add_sheet(&mut self, name: impl Into<String>) -> Result<usize, WorkbookError> {
        let name = name.into();
        validate_sheet_name(&name)?;
        if self
            .sheets
            .iter()
            .any(|sheet| sheet.name.eq_ignore_ascii_case(&name))
        {
            return Err(WorkbookError::DuplicateSheetName);
        }
        self.sheets.push(Sheet::new(name));
        Ok(self.sheets.len() - 1)
    }

    pub fn set_active_sheet(&mut self, index: usize) -> Result<(), WorkbookError> {
        if let Some(sheet) = self.sheets.get(index) {
            self.active_sheet = index;
            let _ = sheet;
            Ok(())
        } else {
            Err(WorkbookError::SheetNotFound(index.to_string()))
        }
    }

    pub fn define_name(&mut self, name: impl Into<String>, range: CellRange) {
        self.named_ranges
            .insert(name.into().to_ascii_uppercase(), range);
    }
    pub fn named_range(&self, name: &str) -> Option<CellRange> {
        self.named_ranges.get(&name.to_ascii_uppercase()).copied()
    }

    pub fn set_cell(
        &mut self,
        sheet: usize,
        address: CellAddress,
        input: impl Into<String>,
    ) -> Result<(), WorkbookError> {
        let input = parse_input(input.into());
        self.set_cell_input(sheet, address, input)
    }

    pub fn set_cell_input(
        &mut self,
        sheet: usize,
        address: CellAddress,
        input: CellInput,
    ) -> Result<(), WorkbookError> {
        let cell = Cell::from_input(input);
        let sheet = self
            .sheets
            .get_mut(sheet)
            .ok_or_else(|| WorkbookError::SheetNotFound(sheet.to_string()))?;
        sheet.cells.insert(address, cell);
        sheet.spilled_values.clear();
        sheet.rebuild_dependencies();
        sheet.invalidate(address);
        Ok(())
    }

    pub fn clear_cell(&mut self, sheet: usize, address: CellAddress) -> Result<(), WorkbookError> {
        let sheet = self
            .sheets
            .get_mut(sheet)
            .ok_or_else(|| WorkbookError::SheetNotFound(sheet.to_string()))?;
        sheet.cells.remove(&address);
        sheet.spilled_values.clear();
        sheet.rebuild_dependencies();
        sheet.invalidate(address);
        Ok(())
    }

    pub fn value(
        &mut self,
        sheet: usize,
        address: CellAddress,
    ) -> Result<CellValue, WorkbookError> {
        if self.sheets.get(sheet).is_none() {
            return Err(WorkbookError::SheetNotFound(sheet.to_string()));
        }
        let mut visiting = HashSet::new();
        Ok(self.evaluate_cell(sheet, address, &mut visiting))
    }

    pub fn recalculate(&mut self) {
        for sheet in &mut self.sheets {
            sheet.spilled_values.clear();
            for cell in sheet.cells.values_mut() {
                cell.cached_value = None;
            }
        }
        for sheet_index in 0..self.sheets.len() {
            let addresses = self.sheets[sheet_index]
                .cells
                .keys()
                .copied()
                .collect::<Vec<_>>();
            for address in addresses {
                let mut visiting = HashSet::new();
                let value = self.evaluate_cell(sheet_index, address, &mut visiting);
                self.create_spill(sheet_index, address, &value);
            }
            // A formula can sit above the origin of a dynamic spill (for
            // example B1 reading A4 while A3 contains SEQUENCE). Re-evaluate
            // ordinary formulas after all spill values have been allocated.
            // Dynamic origins retain their result or #SPILL! collision state.
            for cell in self.sheets[sheet_index].cells.values_mut() {
                if !matches!(
                    cell.cached_value,
                    Some(CellValue::Array(_)) | Some(CellValue::Error(CellError::Spill))
                ) {
                    cell.cached_value = None;
                }
            }
            for address in self.sheets[sheet_index]
                .cells
                .keys()
                .copied()
                .collect::<Vec<_>>()
            {
                let mut visiting = HashSet::new();
                let _ = self.evaluate_cell(sheet_index, address, &mut visiting);
            }
        }
    }

    /// Recalculates every populated cell in a sheet and returns their values
    /// in grid order. This is the batch entry point used by the native worker.
    pub fn calculated_cells(
        &mut self,
        sheet: usize,
    ) -> Result<Vec<(CellAddress, CellValue)>, WorkbookError> {
        self.recalculate();
        let addresses = self
            .sheets
            .get(sheet)
            .ok_or_else(|| WorkbookError::SheetNotFound(sheet.to_string()))?
            .cells
            .keys()
            .copied()
            .collect::<Vec<_>>();
        let mut values = BTreeMap::new();
        for address in addresses {
            let value = self.value(sheet, address)?;
            let display_value = match value {
                CellValue::Array(array) => {
                    array.values().first().cloned().unwrap_or(CellValue::Blank)
                }
                value => value,
            };
            values.insert(address, display_value);
        }
        values.extend(self.sheets[sheet].spilled_values.clone());
        Ok(values.into_iter().collect())
    }

    fn evaluate_cell(
        &mut self,
        sheet: usize,
        address: CellAddress,
        visiting: &mut HashSet<(usize, CellAddress)>,
    ) -> CellValue {
        let key = (sheet, address);
        if !visiting.insert(key) {
            return CellValue::Error(CellError::Cycle);
        }
        let input = self.sheets[sheet].cells.get(&address).cloned();
        let value = match input {
            None => self.sheets[sheet]
                .spilled_values
                .get(&address)
                .cloned()
                .unwrap_or(CellValue::Blank),
            Some(cell) if cell.cached_value.is_some() => cell.cached_value.expect("checked above"),
            Some(Cell {
                input: CellInput::Value(value),
                ..
            }) => value,
            Some(Cell {
                formula: Some(formula),
                ..
            }) => {
                let mut context = WorkbookEvaluationContext {
                    workbook: self,
                    sheet,
                    visiting,
                };
                formula.evaluate(&mut context)
            }
            Some(_) => CellValue::Error(CellError::Value),
        };
        visiting.remove(&key);
        if let Some(cell) = self.sheets[sheet].cells.get_mut(&address) {
            cell.cached_value = Some(value.clone());
        }
        value
    }

    fn create_spill(&mut self, sheet_index: usize, origin: CellAddress, value: &CellValue) {
        let CellValue::Array(array) = value else {
            return;
        };
        if array.values().len() <= 1 {
            return;
        }
        let mut spill_entries = Vec::new();
        let mut is_blocked = false;
        for array_row in 0..array.rows() {
            for array_column in 0..array.columns() {
                if array_row == 0 && array_column == 0 {
                    continue;
                }
                let Some(row) = origin.row.checked_add(array_row as u32) else {
                    is_blocked = true;
                    continue;
                };
                let Some(column) = origin.column.checked_add(array_column as u32) else {
                    is_blocked = true;
                    continue;
                };
                let address = CellAddress::new(row, column);
                if address.row >= CellAddress::MAX_ROWS
                    || address.column >= CellAddress::MAX_COLUMNS
                    || self.sheets[sheet_index].cells.contains_key(&address)
                    || self.sheets[sheet_index]
                        .spilled_values
                        .contains_key(&address)
                {
                    is_blocked = true;
                    continue;
                }
                let value = array
                    .get(array_row, array_column)
                    .expect("array coordinate is in bounds")
                    .clone();
                spill_entries.push((address, value));
            }
        }
        if is_blocked {
            if let Some(cell) = self.sheets[sheet_index].cells.get_mut(&origin) {
                cell.cached_value = Some(CellValue::Error(CellError::Spill));
            }
            return;
        }
        for (address, value) in spill_entries {
            self.sheets[sheet_index]
                .spilled_values
                .insert(address, value);
        }
    }
}

struct WorkbookEvaluationContext<'workbook, 'visiting> {
    workbook: &'workbook mut Workbook,
    sheet: usize,
    visiting: &'visiting mut HashSet<(usize, CellAddress)>,
}

impl EvaluationContext for WorkbookEvaluationContext<'_, '_> {
    fn cell(&mut self, address: CellAddress) -> CellValue {
        self.workbook
            .evaluate_cell(self.sheet, address, self.visiting)
    }
    fn range(&mut self, range: CellRange) -> Vec<CellValue> {
        range.cells().map(|address| self.cell(address)).collect()
    }
    fn spill(&mut self, address: CellAddress) -> Option<CellValue> {
        let value = self.cell(address);
        matches!(&value, CellValue::Array(_)).then_some(value)
    }
}

fn parse_input(input: String) -> CellInput {
    if input.starts_with('=') {
        return CellInput::Formula(input);
    }
    if input.is_empty() {
        return CellInput::Value(CellValue::Blank);
    }
    if input.eq_ignore_ascii_case("TRUE") {
        return CellInput::Value(CellValue::Boolean(true));
    }
    if input.eq_ignore_ascii_case("FALSE") {
        return CellInput::Value(CellValue::Boolean(false));
    }
    if let Ok(number) = input.parse::<f64>() {
        return CellInput::Value(CellValue::Number(number));
    }
    CellInput::Value(CellValue::Text(input))
}

fn validate_sheet_name(name: &str) -> Result<(), WorkbookError> {
    if name.is_empty()
        || name.chars().count() > 31
        || name
            .chars()
            .any(|character| matches!(character, ':' | '\\' | '/' | '?' | '*' | '[' | ']'))
    {
        Err(WorkbookError::InvalidSheetName)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::{CellAddress, CellError, CellInput, CellValue, Workbook};

    #[test]
    fn recalculates_only_formula_dependents_after_an_edit() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "2")
            .unwrap();
        workbook
            .set_cell(0, CellAddress::parse("B1").unwrap(), "=A1*4")
            .unwrap();
        workbook
            .set_cell(0, CellAddress::parse("C1").unwrap(), "=B1+1")
            .unwrap();
        assert_eq!(
            workbook
                .value(0, CellAddress::parse("C1").unwrap())
                .unwrap(),
            CellValue::Number(9.0)
        );
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "3")
            .unwrap();
        assert_eq!(
            workbook
                .value(0, CellAddress::parse("C1").unwrap())
                .unwrap(),
            CellValue::Number(13.0)
        );
    }

    #[test]
    fn turns_circular_references_into_a_cell_error() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "=B1")
            .unwrap();
        workbook
            .set_cell(0, CellAddress::parse("B1").unwrap(), "=A1")
            .unwrap();
        assert_eq!(
            workbook
                .value(0, CellAddress::parse("A1").unwrap())
                .unwrap(),
            CellValue::Error(CellError::Cycle)
        );
    }

    #[test]
    fn calculates_a_sheet_as_a_single_batch() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "4")
            .unwrap();
        workbook
            .set_cell(0, CellAddress::parse("B1").unwrap(), "=A1*2")
            .unwrap();
        assert_eq!(
            workbook.calculated_cells(0).unwrap(),
            vec![
                (CellAddress::parse("A1").unwrap(), CellValue::Number(4.0)),
                (CellAddress::parse("B1").unwrap(), CellValue::Number(8.0)),
            ]
        );
    }

    #[test]
    fn spills_dynamic_arrays_into_empty_cells() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "=SEQUENCE(3)")
            .unwrap();
        assert_eq!(
            workbook.calculated_cells(0).unwrap(),
            vec![
                (CellAddress::parse("A1").unwrap(), CellValue::Number(1.0)),
                (CellAddress::parse("A2").unwrap(), CellValue::Number(2.0)),
                (CellAddress::parse("A3").unwrap(), CellValue::Number(3.0)),
            ]
        );
    }

    #[test]
    fn spills_two_dimensional_dynamic_arrays() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("B2").unwrap(), "=SEQUENCE(2,3)")
            .unwrap();
        assert_eq!(
            workbook.calculated_cells(0).unwrap(),
            vec![
                (CellAddress::parse("B2").unwrap(), CellValue::Number(1.0)),
                (CellAddress::parse("C2").unwrap(), CellValue::Number(2.0)),
                (CellAddress::parse("D2").unwrap(), CellValue::Number(3.0)),
                (CellAddress::parse("B3").unwrap(), CellValue::Number(4.0)),
                (CellAddress::parse("C3").unwrap(), CellValue::Number(5.0)),
                (CellAddress::parse("D3").unwrap(), CellValue::Number(6.0)),
            ]
        );
    }

    #[test]
    fn spill_operator_references_a_dynamic_array() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "=SEQUENCE(3)")
            .unwrap();
        workbook
            .set_cell(0, CellAddress::parse("C1").unwrap(), "=SUM(A1#)")
            .unwrap();
        assert_eq!(
            workbook.calculated_cells(0).unwrap(),
            vec![
                (CellAddress::parse("A1").unwrap(), CellValue::Number(1.0)),
                (CellAddress::parse("C1").unwrap(), CellValue::Number(6.0)),
                (CellAddress::parse("A2").unwrap(), CellValue::Number(2.0)),
                (CellAddress::parse("A3").unwrap(), CellValue::Number(3.0)),
            ]
        );
    }

    #[test]
    fn pivotby_creates_a_summed_dynamic_pivot() {
        let mut workbook = Workbook::new();
        for (address, value) in [
            ("A1", "East"),
            ("A2", "West"),
            ("A3", "East"),
            ("A4", "West"),
            ("B1", "Jan"),
            ("B2", "Jan"),
            ("B3", "Feb"),
            ("B4", "Feb"),
            ("C1", "5"),
            ("C2", "3"),
            ("C3", "2"),
            ("C4", "4"),
            ("D1", "=PIVOTBY(A1:A4,B1:B4,C1:C4)"),
        ] {
            workbook
                .set_cell(0, CellAddress::parse(address).unwrap(), value)
                .unwrap();
        }
        let output = workbook
            .calculated_cells(0)
            .unwrap()
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            output.get(&CellAddress::parse("D1").unwrap()),
            Some(&CellValue::Blank)
        );
        assert_eq!(
            output.get(&CellAddress::parse("E1").unwrap()),
            Some(&CellValue::Text("Feb".to_owned()))
        );
        assert_eq!(
            output.get(&CellAddress::parse("F1").unwrap()),
            Some(&CellValue::Text("Jan".to_owned()))
        );
        assert_eq!(
            output.get(&CellAddress::parse("D2").unwrap()),
            Some(&CellValue::Text("East".to_owned()))
        );
        assert_eq!(
            output.get(&CellAddress::parse("E2").unwrap()),
            Some(&CellValue::Number(2.0))
        );
        assert_eq!(
            output.get(&CellAddress::parse("F2").unwrap()),
            Some(&CellValue::Number(5.0))
        );
        workbook
            .set_cell(
                0,
                CellAddress::parse("H1").unwrap(),
                "=PIVOTBY(A1:A4,B1:B4,C1:C4,A1:A4,\"East\")",
            )
            .unwrap();
        let output = workbook
            .calculated_cells(0)
            .unwrap()
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            output.get(&CellAddress::parse("J2").unwrap()),
            Some(&CellValue::Number(5.0))
        );
    }

    #[test]
    fn forecasts_with_native_linear_regression() {
        let mut workbook = Workbook::new();
        for (address, input) in [
            ("A1", "10"),
            ("A2", "20"),
            ("B1", "1"),
            ("B2", "2"),
            ("C1", "=FORECAST.LINEAR(3,A1:A2,B1:B2)"),
        ] {
            workbook
                .set_cell(0, CellAddress::parse(address).unwrap(), input)
                .unwrap();
        }
        assert_eq!(
            workbook
                .value(0, CellAddress::parse("C1").unwrap())
                .unwrap(),
            CellValue::Number(30.0)
        );
        workbook
            .set_cell(
                0,
                CellAddress::parse("D1").unwrap(),
                "=FORECAST.LINEAR(SEQUENCE(2,1,3),A1:A2,B1:B2)",
            )
            .unwrap();
        let cells = workbook
            .calculated_cells(0)
            .unwrap()
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            cells[&CellAddress::parse("D1").unwrap()],
            CellValue::Number(30.0)
        );
        assert_eq!(
            cells[&CellAddress::parse("D2").unwrap()],
            CellValue::Number(40.0)
        );
    }

    #[test]
    fn reports_spill_collisions_without_overwriting_cells() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "=SEQUENCE(3)")
            .unwrap();
        workbook
            .set_cell(0, CellAddress::parse("A2").unwrap(), "occupied")
            .unwrap();
        assert_eq!(
            workbook.calculated_cells(0).unwrap(),
            vec![
                (
                    CellAddress::parse("A1").unwrap(),
                    CellValue::Error(CellError::Spill)
                ),
                (
                    CellAddress::parse("A2").unwrap(),
                    CellValue::Text("occupied".to_owned())
                ),
            ]
        );
    }

    #[test]
    fn formulas_above_a_spill_see_the_spilled_values() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("B1").unwrap(), "=A4*2")
            .unwrap();
        workbook
            .set_cell(0, CellAddress::parse("A3").unwrap(), "=SEQUENCE(2,1,5)")
            .unwrap();
        assert_eq!(
            workbook.calculated_cells(0).unwrap(),
            vec![
                (CellAddress::parse("B1").unwrap(), CellValue::Number(12.0)),
                (CellAddress::parse("A3").unwrap(), CellValue::Number(5.0)),
                (CellAddress::parse("A4").unwrap(), CellValue::Number(6.0)),
            ]
        );
    }

    #[test]
    fn preserves_invalid_formula_text_and_returns_a_cell_error() {
        let mut workbook = Workbook::new();
        workbook
            .set_cell(0, CellAddress::parse("A1").unwrap(), "=SUM(1,2,#)")
            .unwrap();
        assert_eq!(
            workbook.calculated_cells(0).unwrap(),
            vec![(
                CellAddress::parse("A1").unwrap(),
                CellValue::Error(CellError::Value),
            )]
        );
        assert!(matches!(
            &workbook.active_sheet().cell(CellAddress::parse("A1").unwrap()).unwrap().input,
            CellInput::Formula(source) if source == "=SUM(1,2,#)"
        ));
    }
}
