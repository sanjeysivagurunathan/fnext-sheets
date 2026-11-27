use std::fmt;

/// Spreadsheet error values. Errors are data: they propagate through formulas
/// instead of being represented as runtime failures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellError {
    Div0,
    Name,
    NotAvailable,
    Num,
    Ref,
    Spill,
    Value,
    Cycle,
}

impl fmt::Display for CellError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Div0 => "#DIV/0!",
            Self::Name => "#NAME?",
            Self::NotAvailable => "#N/A",
            Self::Num => "#NUM!",
            Self::Ref => "#REF!",
            Self::Spill => "#SPILL!",
            Self::Value => "#VALUE!",
            Self::Cycle => "#CYCLE!",
        };
        formatter.write_str(text)
    }
}

/// Values stored in and returned from worksheet cells.
#[derive(Clone, Debug, PartialEq)]
pub enum CellValue {
    Blank,
    Number(f64),
    Text(String),
    Boolean(bool),
    Error(CellError),
    Array(ArrayValue),
}

/// A rectangular, row-major dynamic-array value.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayValue {
    values: Vec<CellValue>,
    rows: usize,
    columns: usize,
}

impl ArrayValue {
    /// Creates an array when its dimensions exactly match its contents.
    pub fn new(rows: usize, columns: usize, values: Vec<CellValue>) -> Result<Self, CellError> {
        if rows == 0 || columns == 0 || rows.checked_mul(columns) != Some(values.len()) {
            return Err(CellError::Value);
        }
        Ok(Self {
            values,
            rows,
            columns,
        })
    }

    /// Creates a vertical one-column array.
    pub fn column(values: Vec<CellValue>) -> Self {
        Self {
            rows: values.len().max(1),
            columns: 1,
            values,
        }
    }

    /// Number of rows in the array.
    pub const fn rows(&self) -> usize {
        self.rows
    }

    /// Number of columns in the array.
    pub const fn columns(&self) -> usize {
        self.columns
    }

    /// Values in row-major order.
    pub fn values(&self) -> &[CellValue] {
        &self.values
    }

    /// Returns the value at a zero-indexed array coordinate.
    pub fn get(&self, row: usize, column: usize) -> Option<&CellValue> {
        (row < self.rows && column < self.columns)
            .then(|| &self.values[row * self.columns + column])
    }
}

impl CellValue {
    pub fn number(&self) -> Result<f64, CellError> {
        match self {
            Self::Number(value) => Ok(*value),
            Self::Boolean(value) => Ok(if *value { 1.0 } else { 0.0 }),
            Self::Blank => Ok(0.0),
            Self::Text(value) => value.trim().parse().map_err(|_| CellError::Value),
            Self::Error(error) => Err(*error),
            Self::Array(_) => Err(CellError::Value),
        }
    }

    pub fn boolean(&self) -> Result<bool, CellError> {
        match self {
            Self::Boolean(value) => Ok(*value),
            Self::Number(value) => Ok(*value != 0.0),
            Self::Blank => Ok(false),
            Self::Text(value) => Ok(!value.is_empty()),
            Self::Error(error) => Err(*error),
            Self::Array(_) => Err(CellError::Value),
        }
    }

    pub fn text(&self) -> Result<String, CellError> {
        match self {
            Self::Blank => Ok(String::new()),
            Self::Number(value) => Ok(format_number(*value)),
            Self::Text(value) => Ok(value.clone()),
            Self::Boolean(value) => Ok(if *value { "TRUE" } else { "FALSE" }.to_owned()),
            Self::Error(error) => Err(*error),
            Self::Array(_) => Err(CellError::Value),
        }
    }

    pub fn is_blank(&self) -> bool {
        matches!(self, Self::Blank)
    }
}

impl fmt::Display for CellValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blank => Ok(()),
            Self::Number(value) => formatter.write_str(&format_number(*value)),
            Self::Text(value) => formatter.write_str(value),
            Self::Boolean(value) => formatter.write_str(if *value { "TRUE" } else { "FALSE" }),
            Self::Error(error) => write!(formatter, "{error}"),
            Self::Array(array) => {
                let strings = array
                    .values()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>();
                formatter.write_str(&strings.join(","))
            }
        }
    }
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}
