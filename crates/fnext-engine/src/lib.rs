//! Headless, deterministic spreadsheet primitives.
//!
//! The crate deliberately has no UI, filesystem, network, or unsafe-code
//! dependency. It can be embedded in a desktop process, a CLI, or compiled to
//! WebAssembly once the public API is stable.

mod address;
mod csv;
mod formula;
mod value;
mod workbook;

pub use address::{CellAddress, CellRange};
pub use csv::{CsvOptions, export_csv, import_csv};
pub use formula::{Formula, FormulaError};
pub use value::{ArrayValue, CellError, CellValue};
pub use workbook::{Cell, CellInput, Sheet, Workbook, WorkbookError};
