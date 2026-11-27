use std::fmt;

/// A zero-indexed grid coordinate.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CellAddress {
    pub row: u32,
    pub column: u32,
}

impl CellAddress {
    pub const MAX_ROWS: u32 = 1_048_576;
    pub const MAX_COLUMNS: u32 = 16_384;

    pub const fn new(row: u32, column: u32) -> Self {
        Self { row, column }
    }

    /// Parses an A1 reference. `$` markers are accepted but ignored because an
    /// address identifies a cell independently from formula copy semantics.
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        let mut letters = String::new();
        let mut digits = String::new();
        for character in input.chars() {
            if character == '$' {
                continue;
            }
            if character.is_ascii_alphabetic() && digits.is_empty() {
                letters.push(character.to_ascii_uppercase());
            } else if character.is_ascii_digit() && !letters.is_empty() {
                digits.push(character);
            } else {
                return None;
            }
        }
        if letters.is_empty() || digits.is_empty() {
            return None;
        }
        let mut column = 0_u32;
        for letter in letters.bytes() {
            column = column.checked_mul(26)? + u32::from(letter - b'A' + 1);
        }
        let row = digits.parse::<u32>().ok()?;
        if row == 0 || row > Self::MAX_ROWS || column == 0 || column > Self::MAX_COLUMNS {
            return None;
        }
        Some(Self::new(row - 1, column - 1))
    }

    pub fn column_name(column: u32) -> String {
        let mut column = column + 1;
        let mut output = String::new();
        while column > 0 {
            let remainder = (column - 1) % 26;
            output.insert(
                0,
                char::from_u32(u32::from(b'A') + remainder).expect("ASCII letter"),
            );
            column = (column - 1) / 26;
        }
        output
    }
}

impl fmt::Display for CellAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}{}",
            Self::column_name(self.column),
            self.row + 1
        )
    }
}

/// An inclusive rectangular cell range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellRange {
    pub start: CellAddress,
    pub end: CellAddress,
}

impl CellRange {
    pub fn new(first: CellAddress, second: CellAddress) -> Self {
        Self {
            start: CellAddress::new(first.row.min(second.row), first.column.min(second.column)),
            end: CellAddress::new(first.row.max(second.row), first.column.max(second.column)),
        }
    }

    pub fn cells(self) -> impl Iterator<Item = CellAddress> {
        (self.start.row..=self.end.row).flat_map(move |row| {
            (self.start.column..=self.end.column).map(move |column| CellAddress::new(row, column))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::CellAddress;

    #[test]
    fn parses_excel_boundaries() {
        assert_eq!(CellAddress::parse("A1"), Some(CellAddress::new(0, 0)));
        assert_eq!(
            CellAddress::parse("$XFD$1048576"),
            Some(CellAddress::new(1_048_575, 16_383))
        );
        assert_eq!(CellAddress::parse("XFE1"), None);
        assert_eq!(CellAddress::parse("A0"), None);
        assert_eq!(CellAddress::new(0, 16_383).to_string(), "XFD1");
    }
}
