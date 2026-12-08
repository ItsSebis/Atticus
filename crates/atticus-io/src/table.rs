//! Shared parser for whitespace/comma/semicolon separated numeric tables:
//! frequency, value, optional third column.

use crate::error::{Error, ParseErrorKind};

/// A validated table: strictly increasing positive frequencies, finite values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Table {
    pub freq_hz: Vec<f64>,
    pub values: Vec<f64>,
    pub third: Option<Vec<f64>>,
}

/// Parse options that differ between formats.
pub(crate) struct Options {
    /// Highest accepted column count (2 or 3).
    pub max_columns: usize,
    /// Reject negative values in column 2 (impedance in Ω).
    pub non_negative_values: bool,
}

fn is_comment(line: &str) -> bool {
    line.starts_with('*') || line.starts_with('#') || line.starts_with('"')
}

/// Split one data line into tokens. Accepts whitespace, `;` or `,` separators.
///
/// Commas are separators in plain CSV (`100,80,1`, `100, 80, 1`). When the columns are
/// separated by whitespace or `;`, a comma inside a number is a decimal comma, as in
/// European-locale exports (`1000,5;85,2`).
fn tokenize(line: &str) -> Vec<String> {
    let coarse: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|t| !t.is_empty())
        .collect();
    if coarse.len() == 1 && !line.contains(';') {
        // Pure CSV without spaces: "100,80,1".
        return coarse[0]
            .split(',')
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
    }
    coarse
        .iter()
        // "100, 80, 1": a trailing comma is a separator.
        .map(|tok| tok.trim_end_matches(','))
        .filter(|t| !t.is_empty())
        .map(|t| t.replace(',', "."))
        .collect()
}

fn number(token: &str) -> Result<f64, ParseErrorKind> {
    let v: f64 = token.parse().map_err(|_| ParseErrorKind::NotANumber {
        token: token.to_string(),
    })?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(ParseErrorKind::NonFinite)
    }
}

/// Parse `text`. Lines before the first data row that are not numbers are treated as an
/// uncommented header and skipped; after that, every non-comment line must be data.
pub(crate) fn parse(text: &str, opts: &Options) -> Result<Table, Error> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut freq_hz = Vec::new();
    let mut values = Vec::new();
    let mut third = Vec::new();
    let mut columns: Option<usize> = None;

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let err = |kind| Error::Parse {
            line: line_no,
            kind,
        };
        let line = raw.trim();
        if line.is_empty() || is_comment(line) {
            continue;
        }
        let tokens = tokenize(line);
        let first = match tokens.first() {
            Some(t) => t.as_str(),
            None => continue,
        };
        if columns.is_none() && first.parse::<f64>().is_err() {
            continue; // uncommented header line, e.g. "Freq(Hz) SPL(dB) Phase(deg)"
        }
        let nums = tokens
            .iter()
            .map(|t| number(t))
            .collect::<Result<Vec<f64>, _>>()
            .map_err(err)?;
        let n = nums.len();
        match columns {
            None => {
                if n < 2 || n > opts.max_columns {
                    return Err(err(ParseErrorKind::UnsupportedColumnCount(n)));
                }
                columns = Some(n);
            }
            Some(expected) if expected != n => {
                return Err(err(ParseErrorKind::ColumnCount { expected, found: n }));
            }
            Some(_) => {}
        }
        let f = nums[0];
        if f <= 0.0 {
            return Err(err(ParseErrorKind::FrequencyNotPositive));
        }
        if freq_hz.last().is_some_and(|&prev| f <= prev) {
            return Err(err(ParseErrorKind::FrequencyNotIncreasing));
        }
        if opts.non_negative_values && nums[1] < 0.0 {
            return Err(err(ParseErrorKind::NegativeMagnitude));
        }
        freq_hz.push(f);
        values.push(nums[1]);
        if let Some(&p) = nums.get(2) {
            third.push(p);
        }
    }

    match columns {
        None => Err(Error::Empty),
        Some(n) => Ok(Table {
            freq_hz,
            values,
            third: (n == 3).then_some(third),
        }),
    }
}

/// Validate data built in code (same rules as parsing).
pub(crate) fn validate(
    freq_hz: &[f64],
    values: &[f64],
    third: Option<&[f64]>,
    non_negative_values: bool,
) -> Result<(), Error> {
    let bad = |m: &str| Err(Error::InvalidData(m.to_string()));
    if freq_hz.is_empty() {
        return bad("no data points");
    }
    if values.len() != freq_hz.len() || third.is_some_and(|t| t.len() != freq_hz.len()) {
        return bad("columns have different lengths");
    }
    let all = freq_hz
        .iter()
        .chain(values)
        .chain(third.unwrap_or_default());
    if all.clone().any(|v| !v.is_finite()) {
        return bad("NaN or infinite value");
    }
    if freq_hz[0] <= 0.0 {
        return bad("frequency must be greater than 0 Hz");
    }
    if freq_hz.windows(2).any(|w| w[1] <= w[0]) {
        return bad("frequency must be strictly increasing");
    }
    if non_negative_values && values.iter().any(|&v| v < 0.0) {
        return bad("negative magnitude");
    }
    Ok(())
}

/// Format rows with Rust's shortest round-trip float printing, so write → read is lossless.
pub(crate) fn format(
    header: &[&str],
    freq_hz: &[f64],
    values: &[f64],
    third: Option<&[f64]>,
) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for h in header {
        s.push_str("* ");
        s.push_str(h);
        s.push('\n');
    }
    for (i, (f, v)) in freq_hz.iter().zip(values).enumerate() {
        // Writing to a String cannot fail.
        let _ = match third.and_then(|t| t.get(i)) {
            Some(p) => writeln!(s, "{f} {v} {p}"),
            None => writeln!(s, "{f} {v}"),
        };
    }
    s
}
