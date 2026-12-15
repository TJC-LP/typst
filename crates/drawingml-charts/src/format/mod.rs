//! Excel-style number format parsing and formatting.
//!
//! This module parses Excel number format codes (e.g., `"$"#,##0`, `0.0%`)
//! and applies them to numeric values to produce formatted strings.
//!
//! ## Format Code Structure
//!
//! Excel format codes can have up to 4 sections separated by semicolons:
//! `positive;negative;zero;text`
//!
//! Common patterns:
//! - `#,##0` - Number with thousands separator
//! - `#,##0.00` - Number with 2 decimal places
//! - `"$"#,##0` - Currency prefix
//! - `0%` - Percentage (multiplies by 100)
//! - `0.0"x"` - Number with suffix

use std::fmt::Write as _;

use typst_utils::Scalar;

/// A parsed number format.
#[derive(Debug, Clone, Default)]
pub struct NumberFormat {
    /// Format for positive numbers
    pub positive: FormatSection,
    /// Format for negative numbers (defaults to positive with minus sign)
    pub negative: Option<FormatSection>,
    /// Format for zero (defaults to positive)
    pub zero: Option<FormatSection>,
    /// Format for text values
    pub text: Option<String>,
}

impl NumberFormat {
    /// Parse an Excel format code string.
    ///
    /// # Example
    /// ```ignore
    /// use drawingml_charts::format::NumberFormat;
    ///
    /// let fmt = NumberFormat::parse("\"$\"#,##0").unwrap();
    /// assert_eq!(fmt.format(1234.56), "$1,235");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if a future parser implementation rejects an invalid
    /// format string.
    pub fn parse(format_code: &str) -> Result<Self, String> {
        // TODO: Implement full parser
        // For now, store the raw format code
        Ok(Self {
            positive: FormatSection {
                format_code: format_code.to_string(),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    /// Format a number using this format.
    #[must_use]
    pub fn format(&self, value: f64) -> String {
        self.positive.format(value)
    }
}

/// A single section of a number format.
#[derive(Debug, Clone, Default)]
pub struct FormatSection {
    /// Raw format code for this section
    pub format_code: String,
    /// Prefix text (e.g., "$")
    pub prefix: Option<String>,
    /// Suffix text (e.g., "%", "x")
    pub suffix: Option<String>,
    /// Whether this is a percentage format (multiply by 100)
    pub is_percentage: bool,
    /// Number of decimal places
    pub decimal_places: u8,
    /// Whether to use thousands separator
    pub use_thousands_separator: bool,
    /// Minimum integer digits
    pub min_integer_digits: u8,
    /// Scale factor (for formats like millions)
    pub scale: f64,
}

impl FormatSection {
    /// Format a value using this section's rules.
    #[must_use]
    pub fn format(&self, value: f64) -> String {
        let mut scaled_value = value * self.scale;

        if self.is_percentage {
            scaled_value *= 100.0;
        }

        let mut result = String::new();

        // Add prefix
        if let Some(ref prefix) = self.prefix {
            result.push_str(prefix);
        }

        // Format the number
        if self.use_thousands_separator {
            result.push_str(&format_with_thousands(scaled_value, self.decimal_places));
        } else if self.decimal_places > 0 {
            write!(
                &mut result,
                "{:.prec$}",
                scaled_value,
                prec = usize::from(self.decimal_places)
            )
            .expect("writing to a String should succeed");
        } else {
            let rounded = scaled_value.round();
            write!(&mut result, "{rounded:.0}")
                .expect("writing to a String should succeed");
        }

        // Add suffix
        if let Some(ref suffix) = self.suffix {
            result.push_str(suffix);
        }

        result
    }
}

/// Format a number with thousands separators.
fn format_with_thousands(value: f64, decimal_places: u8) -> String {
    let is_negative = value < 0.0;
    let abs_value = value.abs();

    let rounded = if decimal_places > 0 {
        let factor = Scalar::new(10.0).powi(i32::from(decimal_places)).get();
        (abs_value * factor).round() / factor
    } else {
        abs_value.round()
    };

    // Format integer part with commas
    let int_str = format!("{:.0}", rounded.trunc());
    let mut with_commas = String::new();
    for (i, c) in int_str.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            with_commas.insert(0, ',');
        }
        with_commas.insert(0, c);
    }

    // Add decimal part if needed
    let result = if decimal_places > 0 {
        let frac = rounded.fract();
        let frac_str = format!("{:.prec$}", frac, prec = usize::from(decimal_places));
        // frac_str is like "0.12", we want just ".12"
        format!("{}{}", with_commas, &frac_str[1..])
    } else {
        with_commas
    };

    if is_negative { format!("-{result}") } else { result }
}

/// Common predefined formats.
pub mod presets {
    use super::NumberFormat;

    /// General format (no specific formatting)
    #[must_use]
    pub fn general() -> NumberFormat {
        NumberFormat::default()
    }

    /// Currency format: $1,234
    #[must_use]
    pub fn currency() -> NumberFormat {
        NumberFormat {
            positive: super::FormatSection {
                format_code: "\"$\"#,##0".to_string(),
                prefix: Some("$".to_string()),
                use_thousands_separator: true,
                scale: 1.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Currency with cents: $1,234.56
    #[must_use]
    pub fn currency_cents() -> NumberFormat {
        NumberFormat {
            positive: super::FormatSection {
                format_code: "\"$\"#,##0.00".to_string(),
                prefix: Some("$".to_string()),
                decimal_places: 2,
                use_thousands_separator: true,
                scale: 1.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Percentage: 12%
    #[must_use]
    pub fn percentage() -> NumberFormat {
        NumberFormat {
            positive: super::FormatSection {
                format_code: "0%".to_string(),
                suffix: Some("%".to_string()),
                is_percentage: true,
                scale: 1.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Percentage with one decimal: 12.3%
    #[must_use]
    pub fn percentage_decimal() -> NumberFormat {
        NumberFormat {
            positive: super::FormatSection {
                format_code: "0.0%".to_string(),
                suffix: Some("%".to_string()),
                is_percentage: true,
                decimal_places: 1,
                scale: 1.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Number with one decimal and x suffix: 1.2x
    #[must_use]
    pub fn multiple() -> NumberFormat {
        NumberFormat {
            positive: super::FormatSection {
                format_code: "0.0\"x\"".to_string(),
                suffix: Some("x".to_string()),
                decimal_places: 1,
                scale: 1.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_with_thousands() {
        assert_eq!(format_with_thousands(1234.0, 0), "1,234");
        assert_eq!(format_with_thousands(1_234_567.89, 2), "1,234,567.89");
        assert_eq!(format_with_thousands(-1234.0, 0), "-1,234");
    }

    #[test]
    fn test_currency_preset() {
        let fmt = presets::currency();
        assert_eq!(fmt.format(1234.0), "$1,234");
        assert_eq!(fmt.format(1_234_567.89), "$1,234,568");
    }

    #[test]
    fn test_percentage_preset() {
        let fmt = presets::percentage();
        assert_eq!(fmt.format(0.125), "13%"); // Rounds to nearest
    }

    #[test]
    fn test_percentage_decimal_preset() {
        let fmt = presets::percentage_decimal();
        assert_eq!(fmt.format(0.125), "12.5%");
    }

    #[test]
    fn test_multiple_preset() {
        let fmt = presets::multiple();
        assert_eq!(fmt.format(2.34), "2.3x");
    }
}
