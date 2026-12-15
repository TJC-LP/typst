//! Build-time clock shared by every timestamp the exporter writes.
//!
//! Honors the [`SOURCE_DATE_EPOCH`](https://reproducible-builds.org/specs/source-date-epoch/)
//! convention (the same knob the `typst` CLI uses for PDF creation dates):
//! when the variable holds a Unix timestamp, every "now" — `docProps/core.xml`
//! and Typst's `datetime.today()` — resolves to that instant, so the same
//! source produces a byte-identical package. Without it, wall-clock time is
//! used, matching what users expect to see in `PowerPoint`'s file properties.

use time::OffsetDateTime;

/// The instant to stamp into generated output.
pub fn build_timestamp() -> OffsetDateTime {
    std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .as_deref()
        .and_then(source_date_epoch)
        .unwrap_or_else(OffsetDateTime::now_utc)
}

/// Parse a `SOURCE_DATE_EPOCH` value (seconds since the Unix epoch).
///
/// Returns `None` for missing, non-numeric, or out-of-range input so a bad
/// environment value falls back to the wall clock instead of failing.
pub fn source_date_epoch(value: &str) -> Option<OffsetDateTime> {
    let seconds = value.trim().parse::<i64>().ok()?;
    OffsetDateTime::from_unix_timestamp(seconds).ok()
}

/// Format as the `YYYY-MM-DDThh:mm:ssZ` form OOXML `dcterms:created` expects.
pub fn iso8601_utc(instant: OffsetDateTime) -> String {
    let instant = instant.to_offset(time::UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        instant.year(),
        u8::from(instant.month()),
        instant.day(),
        instant.hour(),
        instant.minute(),
        instant.second()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_date_epoch_parses_seconds_and_rejects_garbage() {
        let parsed = source_date_epoch("1700000000").expect("valid epoch");
        assert_eq!(iso8601_utc(parsed), "2023-11-14T22:13:20Z");
        assert_eq!(
            iso8601_utc(source_date_epoch(" 0 ").unwrap()),
            "1970-01-01T00:00:00Z"
        );
        assert!(source_date_epoch("").is_none());
        assert!(source_date_epoch("not-a-number").is_none());
        assert!(source_date_epoch("1e12").is_none());
        // Far outside the representable range.
        assert!(source_date_epoch("99999999999999999").is_none());
    }
}
