use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt;

use crate::{ArrayValue, CellAddress, CellError, CellRange, CellValue};

/// A parsed formula, independent from a workbook or UI.
#[derive(Clone, Debug)]
pub struct Formula {
    expression: Expression,
}

/// A syntax error with a byte offset suitable for formula-bar feedback.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormulaError {
    pub message: String,
    pub position: usize,
}

impl fmt::Display for FormulaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} at character {}",
            self.message,
            self.position + 1
        )
    }
}

impl std::error::Error for FormulaError {}

/// The workbook services an evaluator needs. Keeping this narrow makes the
/// formula module portable to WASM and testable without a workbook.
pub trait EvaluationContext {
    fn cell(&mut self, address: CellAddress) -> CellValue;
    fn range(&mut self, range: CellRange) -> Vec<CellValue>;
    fn spill(&mut self, address: CellAddress) -> Option<CellValue>;
}

#[derive(Clone, Debug)]
enum Expression {
    Literal(CellValue),
    Reference(CellAddress),
    SpillReference(CellAddress),
    Range(CellRange),
    Unary {
        operator: UnaryOperator,
        right: Box<Expression>,
    },
    Binary {
        left: Box<Expression>,
        operator: BinaryOperator,
        right: Box<Expression>,
    },
    Call {
        name: String,
        arguments: Vec<Expression>,
    },
}

#[derive(Clone, Copy, Debug)]
enum UnaryOperator {
    Plus,
    Minus,
}

#[derive(Clone, Copy, Debug)]
enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Concat,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl Formula {
    /// Parses an Excel-style formula. The leading `=` is optional for callers
    /// that already know a cell contains a formula.
    pub fn parse(source: &str) -> Result<Self, FormulaError> {
        let source = source.trim();
        let source = source.strip_prefix('=').unwrap_or(source);
        let tokens = Lexer::new(source).tokenize()?;
        let expression = Parser::new(tokens).parse()?;
        Ok(Self { expression })
    }

    pub fn evaluate(&self, context: &mut impl EvaluationContext) -> CellValue {
        evaluate(&self.expression, context)
    }

    /// Collects every cell a formula reads. Range references are expanded only
    /// when requested by the workbook dependency graph, keeping parsing cheap.
    pub fn references(&self) -> BTreeSet<CellAddress> {
        let mut references = BTreeSet::new();
        collect_references(&self.expression, &mut references);
        references
    }
}

fn collect_references(expression: &Expression, references: &mut BTreeSet<CellAddress>) {
    match expression {
        Expression::Reference(address) => {
            references.insert(*address);
        }
        Expression::SpillReference(address) => {
            references.insert(*address);
        }
        Expression::Range(range) => references.extend(range.cells()),
        Expression::Unary { right, .. } => collect_references(right, references),
        Expression::Binary { left, right, .. } => {
            collect_references(left, references);
            collect_references(right, references);
        }
        Expression::Call { arguments, .. } => {
            for argument in arguments {
                collect_references(argument, references);
            }
        }
        Expression::Literal(_) => {}
    }
}

fn evaluate(expression: &Expression, context: &mut impl EvaluationContext) -> CellValue {
    match expression {
        Expression::Literal(value) => value.clone(),
        Expression::Reference(address) => context.cell(*address),
        Expression::SpillReference(address) => context
            .spill(*address)
            .unwrap_or(CellValue::Error(CellError::Ref)),
        Expression::Range(range) => CellValue::Array(
            ArrayValue::new(
                (range.end.row - range.start.row + 1) as usize,
                (range.end.column - range.start.column + 1) as usize,
                context.range(*range),
            )
            .expect("a cell range always has valid dimensions"),
        ),
        Expression::Unary { operator, right } => {
            let value = evaluate(right, context);
            let number = match value.number() {
                Ok(value) => value,
                Err(error) => return CellValue::Error(error),
            };
            CellValue::Number(match operator {
                UnaryOperator::Plus => number,
                UnaryOperator::Minus => -number,
            })
        }
        Expression::Binary {
            left,
            operator,
            right,
        } => {
            let left = evaluate(left, context);
            let right = evaluate(right, context);
            binary(*operator, left, right)
        }
        Expression::Call { name, arguments } => call(name, arguments, context),
    }
}

fn binary(operator: BinaryOperator, left: CellValue, right: CellValue) -> CellValue {
    use BinaryOperator as Operator;
    match operator {
        Operator::Concat => match (left.text(), right.text()) {
            (Ok(left), Ok(right)) => CellValue::Text(format!("{left}{right}")),
            (Err(error), _) | (_, Err(error)) => CellValue::Error(error),
        },
        Operator::Equal
        | Operator::NotEqual
        | Operator::Less
        | Operator::LessEqual
        | Operator::Greater
        | Operator::GreaterEqual => {
            let ordering = compare(&left, &right);
            match ordering {
                Err(error) => CellValue::Error(error),
                Ok(ordering) => {
                    let result = match operator {
                        Operator::Equal => ordering.is_eq(),
                        Operator::NotEqual => !ordering.is_eq(),
                        Operator::Less => ordering.is_lt(),
                        Operator::LessEqual => ordering.is_le(),
                        Operator::Greater => ordering.is_gt(),
                        Operator::GreaterEqual => ordering.is_ge(),
                        _ => unreachable!(),
                    };
                    CellValue::Boolean(result)
                }
            }
        }
        _ => {
            let left = match left.number() {
                Ok(value) => value,
                Err(error) => return CellValue::Error(error),
            };
            let right = match right.number() {
                Ok(value) => value,
                Err(error) => return CellValue::Error(error),
            };
            match operator {
                Operator::Add => CellValue::Number(left + right),
                Operator::Subtract => CellValue::Number(left - right),
                Operator::Multiply => CellValue::Number(left * right),
                Operator::Divide if right == 0.0 => CellValue::Error(CellError::Div0),
                Operator::Divide => CellValue::Number(left / right),
                Operator::Power => CellValue::Number(left.powf(right)),
                _ => unreachable!(),
            }
        }
    }
}

fn compare(left: &CellValue, right: &CellValue) -> Result<std::cmp::Ordering, CellError> {
    match (left, right) {
        (CellValue::Error(error), _) | (_, CellValue::Error(error)) => Err(*error),
        (CellValue::Number(left), CellValue::Number(right)) => Ok(left.total_cmp(right)),
        _ => Ok(left
            .text()?
            .to_ascii_uppercase()
            .cmp(&right.text()?.to_ascii_uppercase())),
    }
}

fn call(name: &str, arguments: &[Expression], context: &mut impl EvaluationContext) -> CellValue {
    let name = name.to_ascii_uppercase();
    if name == "IF" {
        if !(2..=3).contains(&arguments.len()) {
            return CellValue::Error(CellError::Value);
        }
        return match evaluate(&arguments[0], context).boolean() {
            Ok(true) => evaluate(&arguments[1], context),
            Ok(false) if arguments.len() == 3 => evaluate(&arguments[2], context),
            Ok(false) => CellValue::Boolean(false),
            Err(error) => CellValue::Error(error),
        };
    }
    if name == "IFERROR" {
        if arguments.len() != 2 {
            return CellValue::Error(CellError::Value);
        }
        let first = evaluate(&arguments[0], context);
        return if matches!(first, CellValue::Error(_)) {
            evaluate(&arguments[1], context)
        } else {
            first
        };
    }
    let values = arguments
        .iter()
        .map(|argument| evaluate(argument, context))
        .collect::<Vec<_>>();
    let flat = flatten(&values);
    match name.as_str() {
        "SUM" => numeric_aggregate(&flat, 0.0, |sum, value| sum + value),
        "PRODUCT" => numeric_aggregate(&flat, 1.0, |product, value| product * value),
        "AVERAGE" => {
            let numbers = numeric_values(&flat);
            if numbers.is_empty() {
                CellValue::Error(CellError::Div0)
            } else {
                CellValue::Number(numbers.iter().sum::<f64>() / numbers.len() as f64)
            }
        }
        "MIN" => aggregate_min_max(&flat, f64::min),
        "MAX" => aggregate_min_max(&flat, f64::max),
        "COUNT" => CellValue::Number(
            flat.iter()
                .filter(|value| matches!(value, CellValue::Number(_)))
                .count() as f64,
        ),
        "COUNTA" => CellValue::Number(flat.iter().filter(|value| !value.is_blank()).count() as f64),
        "AND" => logical_aggregate(&flat, true, |left, right| left && right),
        "OR" => logical_aggregate(&flat, false, |left, right| left || right),
        "NOT" if values.len() == 1 => match values[0].boolean() {
            Ok(value) => CellValue::Boolean(!value),
            Err(error) => CellValue::Error(error),
        },
        "ABS" if values.len() == 1 => number_unary(&values[0], f64::abs),
        "SQRT" if values.len() == 1 => match values[0].number() {
            Ok(value) if value >= 0.0 => CellValue::Number(value.sqrt()),
            Ok(_) => CellValue::Error(CellError::Num),
            Err(error) => CellValue::Error(error),
        },
        "POWER" if values.len() == 2 => number_binary(&values[0], &values[1], f64::powf),
        "MOD" if values.len() == 2 => match (values[0].number(), values[1].number()) {
            (Ok(_), Ok(0.0)) => CellValue::Error(CellError::Div0),
            (Ok(left), Ok(right)) => CellValue::Number(left % right),
            (Err(error), _) | (_, Err(error)) => CellValue::Error(error),
        },
        "ROUND" if values.len() == 2 => round_value(&values[0], &values[1], RoundMode::Nearest),
        "ROUNDUP" if values.len() == 2 => round_value(&values[0], &values[1], RoundMode::Up),
        "ROUNDDOWN" if values.len() == 2 => round_value(&values[0], &values[1], RoundMode::Down),
        "LEN" if values.len() == 1 => match values[0].text() {
            Ok(value) => CellValue::Number(value.chars().count() as f64),
            Err(error) => CellValue::Error(error),
        },
        "LOWER" if values.len() == 1 => text_unary(&values[0], |value| value.to_lowercase()),
        "UPPER" if values.len() == 1 => text_unary(&values[0], |value| value.to_uppercase()),
        "TRIM" if values.len() == 1 => text_unary(&values[0], |value| {
            value.split_whitespace().collect::<Vec<_>>().join(" ")
        }),
        "CONCAT" | "CONCATENATE" => concatenate(&flat),
        "LEFT" => take_text(&values, true),
        "RIGHT" => take_text(&values, false),
        "INDEX" if values.len() >= 2 => index(&values),
        "MATCH" if values.len() >= 2 => match_value(&values),
        "XLOOKUP" if (3..=4).contains(&values.len()) => xlookup(&values),
        "SEQUENCE" if (1..=4).contains(&values.len()) => sequence(&values),
        "FILTER" if (2..=3).contains(&values.len()) => filter(&values),
        "UNIQUE" if values.len() == 1 => unique(&values[0]),
        "SORT" if values.len() == 1 => sort(&values[0]),
        "TAKE" if values.len() == 2 => take(&values),
        "DROP" if values.len() == 2 => drop(&values),
        "VSTACK" => vstack(&values),
        "HSTACK" => hstack(&values),
        "TRANSPOSE" if values.len() == 1 => transpose(&values[0]),
        "TOCOL" if values.len() == 1 => to_column(&values[0]),
        "TOROW" if values.len() == 1 => to_row(&values[0]),
        "GROUPBY" if values.len() == 2 => groupby(&values),
        "PIVOTBY" if values.len() == 3 || values.len() == 5 => pivotby(&values),
        "FORECAST.LINEAR" if values.len() == 3 => forecast_linear(&values),
        _ => CellValue::Error(CellError::Name),
    }
}

fn flatten(values: &[CellValue]) -> Vec<CellValue> {
    values
        .iter()
        .flat_map(|value| match value {
            CellValue::Array(array) => array.values().to_vec(),
            value => vec![value.clone()],
        })
        .collect()
}

fn numeric_values(values: &[CellValue]) -> Vec<f64> {
    values
        .iter()
        .filter_map(|value| match value {
            CellValue::Number(value) => Some(*value),
            CellValue::Error(_) => None,
            _ => None,
        })
        .collect()
}

fn numeric_aggregate(
    values: &[CellValue],
    initial: f64,
    operation: impl Fn(f64, f64) -> f64,
) -> CellValue {
    if let Some(error) = values.iter().find_map(|value| {
        if let CellValue::Error(error) = value {
            Some(*error)
        } else {
            None
        }
    }) {
        return CellValue::Error(error);
    }
    CellValue::Number(numeric_values(values).into_iter().fold(initial, operation))
}

fn aggregate_min_max(values: &[CellValue], operation: impl Fn(f64, f64) -> f64) -> CellValue {
    if let Some(error) = values.iter().find_map(|value| {
        if let CellValue::Error(error) = value {
            Some(*error)
        } else {
            None
        }
    }) {
        return CellValue::Error(error);
    }
    let numbers = numeric_values(values);
    match numbers.split_first() {
        Some((first, rest)) => CellValue::Number(rest.iter().copied().fold(*first, operation)),
        None => CellValue::Number(0.0),
    }
}

fn logical_aggregate(
    values: &[CellValue],
    initial: bool,
    operation: impl Fn(bool, bool) -> bool,
) -> CellValue {
    let mut result = initial;
    for value in values {
        match value.boolean() {
            Ok(value) => result = operation(result, value),
            Err(error) => return CellValue::Error(error),
        }
    }
    CellValue::Boolean(result)
}

fn number_unary(value: &CellValue, operation: impl Fn(f64) -> f64) -> CellValue {
    match value.number() {
        Ok(value) => CellValue::Number(operation(value)),
        Err(error) => CellValue::Error(error),
    }
}

fn number_binary(
    left: &CellValue,
    right: &CellValue,
    operation: impl Fn(f64, f64) -> f64,
) -> CellValue {
    match (left.number(), right.number()) {
        (Ok(left), Ok(right)) => CellValue::Number(operation(left, right)),
        (Err(error), _) | (_, Err(error)) => CellValue::Error(error),
    }
}

fn text_unary(value: &CellValue, operation: impl Fn(String) -> String) -> CellValue {
    match value.text() {
        Ok(value) => CellValue::Text(operation(value)),
        Err(error) => CellValue::Error(error),
    }
}

enum RoundMode {
    Nearest,
    Up,
    Down,
}

fn round_value(value: &CellValue, digits: &CellValue, mode: RoundMode) -> CellValue {
    match (value.number(), digits.number()) {
        (Ok(value), Ok(digits)) => {
            let scale = 10_f64.powf(digits.trunc());
            let scaled = value * scale;
            let rounded = match mode {
                RoundMode::Nearest => scaled.round(),
                RoundMode::Up => scaled.abs().ceil().copysign(scaled),
                RoundMode::Down => scaled.abs().floor().copysign(scaled),
            };
            CellValue::Number(rounded / scale)
        }
        (Err(error), _) | (_, Err(error)) => CellValue::Error(error),
    }
}

fn concatenate(values: &[CellValue]) -> CellValue {
    let mut output = String::new();
    for value in values {
        match value.text() {
            Ok(value) => output.push_str(&value),
            Err(error) => return CellValue::Error(error),
        }
    }
    CellValue::Text(output)
}

fn take_text(values: &[CellValue], from_start: bool) -> CellValue {
    let length = if values.len() == 2 {
        match values[1].number() {
            Ok(value) if value >= 0.0 => value.trunc() as usize,
            Ok(_) => return CellValue::Error(CellError::Value),
            Err(error) => return CellValue::Error(error),
        }
    } else {
        1
    };
    let text = match values.first().and_then(|value| value.text().ok()) {
        Some(value) => value,
        None => return CellValue::Error(CellError::Value),
    };
    let characters = text.chars().collect::<Vec<_>>();
    let selected = if from_start {
        characters.iter().take(length).collect()
    } else {
        characters
            .iter()
            .skip(characters.len().saturating_sub(length))
            .collect()
    };
    CellValue::Text(selected)
}

fn index(values: &[CellValue]) -> CellValue {
    let array = match &values[0] {
        CellValue::Array(array) => array,
        _ => return CellValue::Error(CellError::Value),
    };
    let row = match values[1].number() {
        Ok(value) if value >= 1.0 => value as usize - 1,
        _ => return CellValue::Error(CellError::Value),
    };
    let column = match values.get(2) {
        Some(value) => match value.number() {
            Ok(value) if value >= 1.0 => value as usize - 1,
            _ => return CellValue::Error(CellError::Value),
        },
        None => 0,
    };
    array
        .get(row, column)
        .cloned()
        .unwrap_or(CellValue::Error(CellError::Ref))
}

fn match_value(values: &[CellValue]) -> CellValue {
    let array = match &values[1] {
        CellValue::Array(array) => array.values(),
        _ => return CellValue::Error(CellError::NotAvailable),
    };
    for (index, value) in array.iter().enumerate() {
        if matches!(compare(&values[0], value), Ok(std::cmp::Ordering::Equal)) {
            return CellValue::Number((index + 1) as f64);
        }
    }
    CellValue::Error(CellError::NotAvailable)
}

fn xlookup(values: &[CellValue]) -> CellValue {
    let lookup = match &values[1] {
        CellValue::Array(array) => array.values(),
        _ => return CellValue::Error(CellError::Value),
    };
    let result = match &values[2] {
        CellValue::Array(array) => array.values(),
        _ => return CellValue::Error(CellError::Value),
    };
    for (index, value) in lookup.iter().enumerate() {
        if matches!(compare(&values[0], value), Ok(std::cmp::Ordering::Equal)) {
            return result
                .get(index)
                .cloned()
                .unwrap_or(CellValue::Error(CellError::Ref));
        }
    }
    values
        .get(3)
        .cloned()
        .unwrap_or(CellValue::Error(CellError::NotAvailable))
}

fn sequence(values: &[CellValue]) -> CellValue {
    let rows = match sequence_argument(&values[0]) {
        Ok(value) if value > 0 => value,
        _ => return CellValue::Error(CellError::Value),
    };
    let columns = match values.get(1) {
        Some(value) => match sequence_argument(value) {
            Ok(value) if value > 0 => value,
            _ => return CellValue::Error(CellError::Value),
        },
        None => 1,
    };
    let start = match values.get(2) {
        Some(value) => match value.number() {
            Ok(value) => value,
            Err(error) => return CellValue::Error(error),
        },
        None => 1.0,
    };
    let step = match values.get(3) {
        Some(value) => match value.number() {
            Ok(value) => value,
            Err(error) => return CellValue::Error(error),
        },
        None => 1.0,
    };
    let count = match rows.checked_mul(columns) {
        Some(count) if count <= 1_048_576 => count,
        _ => return CellValue::Error(CellError::Spill),
    };
    CellValue::Array(
        ArrayValue::new(
            rows,
            columns,
            (0..count)
                .map(|index| CellValue::Number(start + step * index as f64))
                .collect(),
        )
        .expect("sequence dimensions were validated"),
    )
}

fn sequence_argument(value: &CellValue) -> Result<usize, CellError> {
    let value = value.number()?;
    if value.fract() != 0.0 || value > usize::MAX as f64 {
        return Err(CellError::Value);
    }
    Ok(value as usize)
}

fn array_values(value: &CellValue) -> Vec<CellValue> {
    match value {
        CellValue::Array(array) => array.values().to_vec(),
        value => vec![value.clone()],
    }
}

fn as_array(value: &CellValue) -> ArrayValue {
    match value {
        CellValue::Array(array) => array.clone(),
        value => ArrayValue::new(1, 1, vec![value.clone()]).expect("a scalar is a 1x1 array"),
    }
}

fn vstack(values: &[CellValue]) -> CellValue {
    if values.is_empty() {
        return CellValue::Error(CellError::Value);
    }
    let arrays = values.iter().map(as_array).collect::<Vec<_>>();
    let rows = arrays.iter().map(ArrayValue::rows).sum();
    let columns = arrays.iter().map(ArrayValue::columns).max().unwrap_or(1);
    let mut output = Vec::with_capacity(rows * columns);
    for array in arrays {
        for row in 0..array.rows() {
            for column in 0..columns {
                output.push(
                    array
                        .get(row, column)
                        .cloned()
                        .unwrap_or(CellValue::Error(CellError::NotAvailable)),
                );
            }
        }
    }
    CellValue::Array(ArrayValue::new(rows, columns, output).expect("stack dimensions are valid"))
}

fn hstack(values: &[CellValue]) -> CellValue {
    if values.is_empty() {
        return CellValue::Error(CellError::Value);
    }
    let arrays = values.iter().map(as_array).collect::<Vec<_>>();
    let rows = arrays.iter().map(ArrayValue::rows).max().unwrap_or(1);
    let columns = arrays.iter().map(ArrayValue::columns).sum();
    let mut output = Vec::with_capacity(rows * columns);
    for row in 0..rows {
        for array in &arrays {
            for column in 0..array.columns() {
                output.push(
                    array
                        .get(row, column)
                        .cloned()
                        .unwrap_or(CellValue::Error(CellError::NotAvailable)),
                );
            }
        }
    }
    CellValue::Array(ArrayValue::new(rows, columns, output).expect("stack dimensions are valid"))
}

fn transpose(value: &CellValue) -> CellValue {
    let array = as_array(value);
    let mut output = Vec::with_capacity(array.values().len());
    for row in 0..array.columns() {
        for column in 0..array.rows() {
            output.push(
                array
                    .get(column, row)
                    .expect("matrix coordinate is valid")
                    .clone(),
            );
        }
    }
    CellValue::Array(
        ArrayValue::new(array.columns(), array.rows(), output)
            .expect("transpose dimensions are valid"),
    )
}

fn to_column(value: &CellValue) -> CellValue {
    let array = as_array(value);
    CellValue::Array(
        ArrayValue::new(array.values().len(), 1, array.values().to_vec())
            .expect("non-empty arrays have valid column dimensions"),
    )
}

fn to_row(value: &CellValue) -> CellValue {
    let array = as_array(value);
    CellValue::Array(
        ArrayValue::new(1, array.values().len(), array.values().to_vec())
            .expect("non-empty arrays have valid row dimensions"),
    )
}

fn groupby(values: &[CellValue]) -> CellValue {
    let keys = array_values(&values[0]);
    let measures = array_values(&values[1]);
    if keys.len() != measures.len() {
        return CellValue::Error(CellError::Value);
    }
    let mut groups = BTreeMap::<String, (CellValue, f64)>::new();
    for (key, measure) in keys.into_iter().zip(measures) {
        let number = match measure.number() {
            Ok(value) => value,
            Err(error) => return CellValue::Error(error),
        };
        let normalized = key.to_string().to_ascii_uppercase();
        let entry = groups.entry(normalized).or_insert((key, 0.0));
        entry.1 += number;
    }
    let mut output = Vec::with_capacity(groups.len() * 2);
    for (_, (key, sum)) in groups {
        output.push(key);
        output.push(CellValue::Number(sum));
    }
    CellValue::Array(
        ArrayValue::new(output.len() / 2, 2, output).expect("grouped output has two columns"),
    )
}

fn pivotby(values: &[CellValue]) -> CellValue {
    let row_keys = array_values(&values[0]);
    let column_keys = array_values(&values[1]);
    let measures = array_values(&values[2]);
    if row_keys.len() != column_keys.len() || row_keys.len() != measures.len() {
        return CellValue::Error(CellError::Value);
    }
    let slicer_values = values.get(3).map(array_values);
    if slicer_values
        .as_ref()
        .is_some_and(|slicer_values| slicer_values.len() != row_keys.len())
    {
        return CellValue::Error(CellError::Value);
    }
    let selected_slicer_value = values.get(4);
    let mut row_labels = BTreeMap::<String, CellValue>::new();
    let mut column_labels = BTreeMap::<String, CellValue>::new();
    let mut aggregates = BTreeMap::<(String, String), f64>::new();
    for (index, ((row, column), measure)) in row_keys
        .into_iter()
        .zip(column_keys)
        .zip(measures)
        .enumerate()
    {
        if let (Some(slicer_values), Some(selected_value)) = (&slicer_values, selected_slicer_value)
        {
            match compare(&slicer_values[index], selected_value) {
                Ok(std::cmp::Ordering::Equal) => {}
                Ok(_) => continue,
                Err(error) => return CellValue::Error(error),
            }
        }
        let number = match measure.number() {
            Ok(value) => value,
            Err(error) => return CellValue::Error(error),
        };
        let row_key = row.to_string().to_ascii_uppercase();
        let column_key = column.to_string().to_ascii_uppercase();
        row_labels.entry(row_key.clone()).or_insert(row);
        column_labels.entry(column_key.clone()).or_insert(column);
        *aggregates.entry((row_key, column_key)).or_insert(0.0) += number;
    }
    let rows = row_labels.len() + 1;
    let columns = column_labels.len() + 1;
    let mut output = Vec::with_capacity(rows * columns);
    output.push(CellValue::Blank);
    output.extend(column_labels.values().cloned());
    for (row_key, row_label) in &row_labels {
        output.push(row_label.clone());
        for column_key in column_labels.keys() {
            output.push(CellValue::Number(
                aggregates
                    .get(&(row_key.clone(), column_key.clone()))
                    .copied()
                    .unwrap_or(0.0),
            ));
        }
    }
    CellValue::Array(
        ArrayValue::new(rows, columns, output).expect("pivot output dimensions are valid"),
    )
}

/// Returns a least-squares linear forecast. This is the calculation behind a
/// simple Forecast Sheet and deliberately lives in the engine so UI consumers
/// get the same result as formula cells.
fn forecast_linear(values: &[CellValue]) -> CellValue {
    let known_y = array_values(&values[1]);
    let known_x = array_values(&values[2]);
    if known_y.len() != known_x.len() || known_y.len() < 2 {
        return CellValue::Error(CellError::Value);
    }
    let mut pairs = Vec::with_capacity(known_y.len());
    for (y, x) in known_y.into_iter().zip(known_x) {
        match (x.number(), y.number()) {
            (Ok(x), Ok(y)) => pairs.push((x, y)),
            (Err(error), _) | (_, Err(error)) => return CellValue::Error(error),
        }
    }
    let count = pairs.len() as f64;
    let mean_x = pairs.iter().map(|(x, _)| x).sum::<f64>() / count;
    let mean_y = pairs.iter().map(|(_, y)| y).sum::<f64>() / count;
    let (numerator, denominator) = pairs.iter().fold((0.0, 0.0), |(num, den), (x, y)| {
        let x_delta = x - mean_x;
        (num + x_delta * (y - mean_y), den + x_delta.powi(2))
    });
    if denominator == 0.0 {
        return CellValue::Error(CellError::Div0);
    }
    let slope = numerator / denominator;
    let targets = array_values(&values[0]);
    let mut forecasts = Vec::with_capacity(targets.len());
    for target in targets {
        let target = match target.number() {
            Ok(value) => value,
            Err(error) => return CellValue::Error(error),
        };
        forecasts.push(CellValue::Number(mean_y + slope * (target - mean_x)));
    }
    if matches!(values[0], CellValue::Array(_)) {
        CellValue::Array(ArrayValue::column(forecasts))
    } else {
        forecasts
            .into_iter()
            .next()
            .expect("a scalar target is present")
    }
}

fn filter(values: &[CellValue]) -> CellValue {
    let source = array_values(&values[0]);
    let include = array_values(&values[1]);
    if source.len() != include.len() {
        return CellValue::Error(CellError::Value);
    }
    let mut output = Vec::new();
    for (value, include) in source.into_iter().zip(include) {
        match include.boolean() {
            Ok(true) => output.push(value),
            Ok(false) => {}
            Err(error) => return CellValue::Error(error),
        }
    }
    if output.is_empty() {
        values
            .get(2)
            .cloned()
            .unwrap_or(CellValue::Error(CellError::NotAvailable))
    } else {
        CellValue::Array(ArrayValue::column(output))
    }
}

fn unique(value: &CellValue) -> CellValue {
    let mut seen = BTreeSet::new();
    let values = array_values(value)
        .into_iter()
        .filter(|value| seen.insert(value.to_string().to_ascii_uppercase()))
        .collect();
    CellValue::Array(ArrayValue::column(values))
}

fn sort(value: &CellValue) -> CellValue {
    let mut values = array_values(value);
    values.sort_by(|left, right| compare(left, right).unwrap_or(std::cmp::Ordering::Equal));
    CellValue::Array(ArrayValue::column(values))
}

fn take(values: &[CellValue]) -> CellValue {
    let source = array_values(&values[0]);
    let signed_count = match values[1].number() {
        Ok(value) if value.fract() == 0.0 && value != 0.0 => value as isize,
        Ok(_) => return CellValue::Error(CellError::Value),
        Err(error) => return CellValue::Error(error),
    };
    let count = signed_count.unsigned_abs().min(source.len());
    let source_length = source.len();
    let output = if signed_count > 0 {
        source.into_iter().take(count).collect()
    } else {
        source
            .into_iter()
            .skip(source_length.saturating_sub(count))
            .collect()
    };
    CellValue::Array(ArrayValue::column(output))
}

fn drop(values: &[CellValue]) -> CellValue {
    let source = array_values(&values[0]);
    let count = match values[1].number() {
        Ok(value) if value.fract() == 0.0 => value as isize,
        Err(error) => return CellValue::Error(error),
        _ => return CellValue::Error(CellError::Value),
    };
    let amount = count.unsigned_abs().min(source.len());
    let source_length = source.len();
    let output = if count >= 0 {
        source.into_iter().skip(amount).collect()
    } else {
        source
            .into_iter()
            .take(source_length.saturating_sub(amount))
            .collect()
    };
    CellValue::Array(ArrayValue::column(output))
}

#[derive(Clone, Debug)]
enum TokenKind {
    Number(f64),
    Text(String),
    Identifier(String),
    Reference(CellAddress),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Ampersand,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    LeftParen,
    RightParen,
    Comma,
    Colon,
    Hash,
    End,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    position: usize,
}

struct Lexer<'a> {
    source: &'a str,
    offset: usize,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str) -> Self {
        Self { source, offset: 0 }
    }

    fn tokenize(mut self) -> Result<Vec<Token>, FormulaError> {
        let mut tokens = Vec::new();
        while self.offset < self.source.len() {
            let start = self.offset;
            let character = self.peek().expect("offset checked");
            if character.is_ascii_whitespace() {
                self.bump();
                continue;
            }
            let kind = match character {
                '0'..='9' | '.'
                    if self.peek_next().is_some_and(|next| next.is_ascii_digit())
                        || character.is_ascii_digit() =>
                {
                    self.number()?
                }
                '"' => self.string()?,
                '$' | 'A'..='Z' | 'a'..='z' | '_' => self.word_or_reference()?,
                '+' => {
                    self.bump();
                    TokenKind::Plus
                }
                '-' => {
                    self.bump();
                    TokenKind::Minus
                }
                '*' => {
                    self.bump();
                    TokenKind::Star
                }
                '/' => {
                    self.bump();
                    TokenKind::Slash
                }
                '^' => {
                    self.bump();
                    TokenKind::Caret
                }
                '&' => {
                    self.bump();
                    TokenKind::Ampersand
                }
                '(' => {
                    self.bump();
                    TokenKind::LeftParen
                }
                ')' => {
                    self.bump();
                    TokenKind::RightParen
                }
                ',' => {
                    self.bump();
                    TokenKind::Comma
                }
                ':' => {
                    self.bump();
                    TokenKind::Colon
                }
                '#' => {
                    self.bump();
                    TokenKind::Hash
                }
                '=' => {
                    self.bump();
                    TokenKind::Equal
                }
                '<' => {
                    self.bump();
                    if self.consume('=') {
                        TokenKind::LessEqual
                    } else if self.consume('>') {
                        TokenKind::NotEqual
                    } else {
                        TokenKind::Less
                    }
                }
                '>' => {
                    self.bump();
                    if self.consume('=') {
                        TokenKind::GreaterEqual
                    } else {
                        TokenKind::Greater
                    }
                }
                _ => return Err(self.error("unexpected character", start)),
            };
            tokens.push(Token {
                kind,
                position: start,
            });
        }
        tokens.push(Token {
            kind: TokenKind::End,
            position: self.offset,
        });
        Ok(tokens)
    }

    fn number(&mut self) -> Result<TokenKind, FormulaError> {
        let start = self.offset;
        let mut seen_exponent = false;
        let mut seen_dot = false;
        while let Some(character) = self.peek() {
            if character.is_ascii_digit() {
                self.bump();
            } else if character == '.' && !seen_dot && !seen_exponent {
                seen_dot = true;
                self.bump();
            } else if (character == 'e' || character == 'E') && !seen_exponent {
                seen_exponent = true;
                self.bump();
                if self.peek() == Some('+') || self.peek() == Some('-') {
                    self.bump();
                }
            } else {
                break;
            }
        }
        self.source[start..self.offset]
            .parse()
            .map(TokenKind::Number)
            .map_err(|_| self.error("invalid number", start))
    }

    fn string(&mut self) -> Result<TokenKind, FormulaError> {
        let start = self.offset;
        self.bump();
        let mut output = String::new();
        while let Some(character) = self.bump() {
            if character == '"' {
                if self.peek() == Some('"') {
                    self.bump();
                    output.push('"');
                } else {
                    return Ok(TokenKind::Text(output));
                }
            } else {
                output.push(character);
            }
        }
        Err(self.error("unterminated string", start))
    }

    fn word_or_reference(&mut self) -> Result<TokenKind, FormulaError> {
        let start = self.offset;
        while self.peek().is_some_and(|character| {
            character.is_ascii_alphanumeric()
                || character == '_'
                || character == '$'
                || character == '.'
        }) {
            self.bump();
        }
        let word = &self.source[start..self.offset];
        if let Some(address) = CellAddress::parse(word) {
            Ok(TokenKind::Reference(address))
        } else if word
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_digit())
        {
            Err(self.error("invalid reference", start))
        } else {
            Ok(TokenKind::Identifier(word.to_ascii_uppercase()))
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.offset..].chars().next()
    }
    fn peek_next(&self) -> Option<char> {
        let mut characters = self.source[self.offset..].chars();
        characters.next()?;
        characters.next()
    }
    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.offset += character.len_utf8();
        Some(character)
    }
    fn consume(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn error(&self, message: &str, position: usize) -> FormulaError {
        FormulaError {
            message: message.to_owned(),
            position,
        }
    }
}

struct Parser {
    tokens: Vec<Token>,
    current: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, current: 0 }
    }
    fn parse(mut self) -> Result<Expression, FormulaError> {
        let expression = self.comparison()?;
        if !matches!(self.token().kind, TokenKind::End) {
            return Err(self.error("unexpected token"));
        }
        Ok(expression)
    }
    fn comparison(&mut self) -> Result<Expression, FormulaError> {
        self.left_associative(Self::concat, |kind| match kind {
            TokenKind::Equal => Some(BinaryOperator::Equal),
            TokenKind::NotEqual => Some(BinaryOperator::NotEqual),
            TokenKind::Less => Some(BinaryOperator::Less),
            TokenKind::LessEqual => Some(BinaryOperator::LessEqual),
            TokenKind::Greater => Some(BinaryOperator::Greater),
            TokenKind::GreaterEqual => Some(BinaryOperator::GreaterEqual),
            _ => None,
        })
    }
    fn concat(&mut self) -> Result<Expression, FormulaError> {
        self.left_associative(Self::additive, |kind| {
            if matches!(kind, TokenKind::Ampersand) {
                Some(BinaryOperator::Concat)
            } else {
                None
            }
        })
    }
    fn additive(&mut self) -> Result<Expression, FormulaError> {
        self.left_associative(Self::multiplicative, |kind| match kind {
            TokenKind::Plus => Some(BinaryOperator::Add),
            TokenKind::Minus => Some(BinaryOperator::Subtract),
            _ => None,
        })
    }
    fn multiplicative(&mut self) -> Result<Expression, FormulaError> {
        self.left_associative(Self::power, |kind| match kind {
            TokenKind::Star => Some(BinaryOperator::Multiply),
            TokenKind::Slash => Some(BinaryOperator::Divide),
            _ => None,
        })
    }
    fn power(&mut self) -> Result<Expression, FormulaError> {
        let left = self.unary()?;
        if matches!(self.token().kind, TokenKind::Caret) {
            self.advance();
            let right = self.power()?;
            Ok(Expression::Binary {
                left: Box::new(left),
                operator: BinaryOperator::Power,
                right: Box::new(right),
            })
        } else {
            Ok(left)
        }
    }
    fn unary(&mut self) -> Result<Expression, FormulaError> {
        let operator = match self.token().kind {
            TokenKind::Plus => Some(UnaryOperator::Plus),
            TokenKind::Minus => Some(UnaryOperator::Minus),
            _ => None,
        };
        if let Some(operator) = operator {
            self.advance();
            Ok(Expression::Unary {
                operator,
                right: Box::new(self.unary()?),
            })
        } else {
            self.primary()
        }
    }
    fn primary(&mut self) -> Result<Expression, FormulaError> {
        match self.token().kind.clone() {
            TokenKind::Number(value) => {
                self.advance();
                Ok(Expression::Literal(CellValue::Number(value)))
            }
            TokenKind::Text(value) => {
                self.advance();
                Ok(Expression::Literal(CellValue::Text(value)))
            }
            TokenKind::Reference(first) => {
                self.advance();
                if matches!(self.token().kind, TokenKind::Colon) {
                    self.advance();
                    match self.token().kind.clone() {
                        TokenKind::Reference(second) => {
                            self.advance();
                            Ok(Expression::Range(CellRange::new(first, second)))
                        }
                        _ => Err(self.error("expected a cell reference after ':'")),
                    }
                } else if matches!(self.token().kind, TokenKind::Hash) {
                    self.advance();
                    Ok(Expression::SpillReference(first))
                } else {
                    Ok(Expression::Reference(first))
                }
            }
            TokenKind::Identifier(name) if name == "TRUE" || name == "FALSE" => {
                self.advance();
                Ok(Expression::Literal(CellValue::Boolean(name == "TRUE")))
            }
            TokenKind::Identifier(name) => {
                self.advance();
                self.expect(TokenKind::LeftParen, "expected '(' after function name")?;
                let mut arguments = Vec::new();
                if !matches!(self.token().kind, TokenKind::RightParen) {
                    loop {
                        arguments.push(self.comparison()?);
                        if !matches!(self.token().kind, TokenKind::Comma) {
                            break;
                        }
                        self.advance();
                    }
                }
                self.expect(
                    TokenKind::RightParen,
                    "expected ')' after function arguments",
                )?;
                Ok(Expression::Call { name, arguments })
            }
            TokenKind::LeftParen => {
                self.advance();
                let expression = self.comparison()?;
                self.expect(TokenKind::RightParen, "expected ')'")?;
                Ok(expression)
            }
            _ => Err(self.error("expected a value, reference, or function")),
        }
    }
    fn left_associative(
        &mut self,
        next: fn(&mut Self) -> Result<Expression, FormulaError>,
        operator: impl Fn(&TokenKind) -> Option<BinaryOperator>,
    ) -> Result<Expression, FormulaError> {
        let mut expression = next(self)?;
        while let Some(operator) = operator(&self.token().kind) {
            self.advance();
            let right = next(self)?;
            expression = Expression::Binary {
                left: Box::new(expression),
                operator,
                right: Box::new(right),
            };
        }
        Ok(expression)
    }
    fn expect(&mut self, expected: TokenKind, message: &str) -> Result<(), FormulaError> {
        if std::mem::discriminant(&self.token().kind) == std::mem::discriminant(&expected) {
            self.advance();
            Ok(())
        } else {
            Err(self.error(message))
        }
    }
    fn token(&self) -> &Token {
        &self.tokens[self.current]
    }
    fn advance(&mut self) {
        self.current += 1;
    }
    fn error(&self, message: &str) -> FormulaError {
        FormulaError {
            message: message.to_owned(),
            position: self.token().position,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EvaluationContext, Formula};
    use crate::{CellAddress, CellRange, CellValue};

    struct Context;
    impl EvaluationContext for Context {
        fn cell(&mut self, address: CellAddress) -> CellValue {
            if address == CellAddress::parse("A1").unwrap() {
                CellValue::Number(3.0)
            } else {
                CellValue::Blank
            }
        }
        fn range(&mut self, range: CellRange) -> Vec<CellValue> {
            range.cells().map(|address| self.cell(address)).collect()
        }
        fn spill(&mut self, address: CellAddress) -> Option<CellValue> {
            Some(self.cell(address))
        }
    }

    #[test]
    fn evaluates_operators_references_ranges_and_functions() {
        let mut context = Context;
        assert_eq!(
            Formula::parse("=A1^2 + SUM(2, 4)")
                .unwrap()
                .evaluate(&mut context),
            CellValue::Number(15.0)
        );
        assert_eq!(
            Formula::parse("=IF(A1>2, \"yes\", \"no\")")
                .unwrap()
                .evaluate(&mut context),
            CellValue::Text("yes".to_owned())
        );
        assert_eq!(
            Formula::parse("=SUM(A1:A3)")
                .unwrap()
                .evaluate(&mut context),
            CellValue::Number(3.0)
        );
    }

    #[test]
    fn reports_formula_errors_without_panicking() {
        assert!(Formula::parse("=SUM(").is_err());
        assert!(Formula::parse("=A0").is_err());
    }
}
