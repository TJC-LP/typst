//! Table style parsing for `ppt/tableStyles.xml`.
//!
//! `PowerPoint` stores reusable table styles in `tableStyles.xml`, keyed by a
//! `styleId` GUID that a table references through `<a:tblPr><a:tableStyleId>`.
//! Each style defines text/fill properties for a set of *conditional* parts —
//! the whole table, banded rows/columns, the first/last row/column, and the
//! four corner cells. A cell's effective styling is the cascade of every part
//! that applies to its position.
//!
//! This module parses the **text** side of each part (`<a:tcTxStyle>`: font
//! reference, color, bold/italic) and resolves the per-cell cascade. Fills and
//! borders (`<a:tcStyle>`) are intentionally out of scope: this module
//! targets cell *text* defaults lost on import.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::types::{ColorModifiers, PlaceholderColor};
use crate::util::{capture_color_modifier, get_attr, parse_hex_color};

/// Text styling captured from a single `<a:tcTxStyle>` part. Every field is
/// optional — an unset field means "inherit from the lower part of the cascade".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableCellTextStyle {
    /// Text color (`<a:schemeClr>` / `<a:srgbClr>` child of `tcTxStyle`).
    pub color: Option<PlaceholderColor>,
    /// Raw `<a:fontRef idx="...">` value (e.g. `"minor"` / `"major"`), passed
    /// through unchanged so it matches the shape-path font-ref convention.
    pub font_ref_idx: Option<String>,
    /// `b` attribute on `<a:tcTxStyle>`.
    pub bold: Option<bool>,
    /// `i` attribute on `<a:tcTxStyle>`.
    pub italic: Option<bool>,
}

impl TableCellTextStyle {
    /// Overlay `other` on top of `self`: any field set on `other` wins.
    fn overlay(&mut self, other: &Self) {
        if other.color.is_some() {
            self.color.clone_from(&other.color);
        }
        if other.font_ref_idx.is_some() {
            self.font_ref_idx.clone_from(&other.font_ref_idx);
        }
        if other.bold.is_some() {
            self.bold = other.bold;
        }
        if other.italic.is_some() {
            self.italic = other.italic;
        }
    }
}

/// All conditional parts of one `<a:tblStyle>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableStyle {
    /// `a:wholeTbl`: base part applied to every cell.
    pub whole_tbl: TableCellTextStyle,
    /// `a:band1H`: first, third, ... row band (rows counted after the header row when it is enabled).
    pub band1h: TableCellTextStyle,
    /// `a:band2H`: second, fourth, ... row band.
    pub band2h: TableCellTextStyle,
    /// `a:band1V`: first, third, ... column band (columns counted after the first column when it is enabled).
    pub band1v: TableCellTextStyle,
    /// `a:band2V`: second, fourth, ... column band.
    pub band2v: TableCellTextStyle,
    /// `a:firstRow`: header row; applied when `TableStyleFlags::first_row` is set.
    pub first_row: TableCellTextStyle,
    /// `a:lastRow`: total row; applied when `TableStyleFlags::last_row` is set.
    pub last_row: TableCellTextStyle,
    /// `a:firstCol`: first column; applied when `TableStyleFlags::first_col` is set.
    pub first_col: TableCellTextStyle,
    /// `a:lastCol`: last column; applied when `TableStyleFlags::last_col` is set.
    pub last_col: TableCellTextStyle,
    /// `a:nwCell`: top-left corner cell (first row and first column).
    pub nw_cell: TableCellTextStyle,
    /// `a:neCell`: top-right corner cell (first row and last column).
    pub ne_cell: TableCellTextStyle,
    /// `a:swCell`: bottom-left corner cell (last row and first column).
    pub sw_cell: TableCellTextStyle,
    /// `a:seCell`: bottom-right corner cell (last row and last column).
    pub se_cell: TableCellTextStyle,
}

/// Which conditional formats a table has enabled, from `<a:tblPr>` attributes.
#[allow(clippy::struct_excessive_bools)] // mirrors the OOXML tblPr flag bits
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableStyleFlags {
    /// `firstRow`: apply the `a:firstRow` part to row 0.
    pub first_row: bool,
    /// `lastRow`: apply the `a:lastRow` part to the final row.
    pub last_row: bool,
    /// `firstCol`: apply the `a:firstCol` part to column 0.
    pub first_col: bool,
    /// `lastCol`: apply the `a:lastCol` part to the final column.
    pub last_col: bool,
    /// `bandRow`: alternate `a:band1H`/`a:band2H` across the rows not covered by first/last row.
    pub band_row: bool,
    /// `bandCol`: alternate `a:band1V`/`a:band2V` across the columns not covered by first/last column.
    pub band_col: bool,
}

/// A cell's position within the table grid (column index already expanded for
/// `gridSpan`, so it is the true grid column).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableCellPosition {
    /// 0-based row index.
    pub row: usize,
    /// 0-based grid column index (merge continuation cells keep their own slot).
    pub col: usize,
    /// Total number of rows in the table.
    pub n_rows: usize,
    /// Total number of grid columns in the table.
    pub n_cols: usize,
}

/// Map of `styleId` GUID -> parsed [`TableStyle`].
pub type TableStyleMap = HashMap<String, TableStyle>;

/// Parse `ppt/tableStyles.xml` into a [`TableStyleMap`].
#[must_use]
pub fn parse_table_styles(xml: &str) -> TableStyleMap {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut styles = TableStyleMap::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"tblStyle" => {
                if let Some(id) = get_attr(&e, b"styleId") {
                    styles.insert(id, parse_one_table_style(&mut reader));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    styles
}

/// Parse the body of one `<a:tblStyle>` (reader is positioned just after the
/// start tag) up to its matching end tag.
fn parse_one_table_style(reader: &mut Reader<&[u8]>) -> TableStyle {
    let mut style = TableStyle::default();
    let mut buf = Vec::new();
    let mut depth = 1;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                depth += 1;
                if let Some(slot) = part_slot(&mut style, e.local_name().as_ref()) {
                    *slot = parse_table_part(reader);
                    depth -= 1; // parse_table_part consumed through the part end tag
                }
            }
            Ok(Event::End(_)) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    style
}

/// Return the mutable slot for a conditional-part tag, or `None` if the tag is
/// not a recognized part (e.g. `<a:tblBg>`, which we skip).
const fn part_slot<'s>(
    style: &'s mut TableStyle,
    tag: &[u8],
) -> Option<&'s mut TableCellTextStyle> {
    Some(match tag {
        b"wholeTbl" => &mut style.whole_tbl,
        b"band1H" => &mut style.band1h,
        b"band2H" => &mut style.band2h,
        b"band1V" => &mut style.band1v,
        b"band2V" => &mut style.band2v,
        b"firstRow" => &mut style.first_row,
        b"lastRow" => &mut style.last_row,
        b"firstCol" => &mut style.first_col,
        b"lastCol" => &mut style.last_col,
        b"nwCell" => &mut style.nw_cell,
        b"neCell" => &mut style.ne_cell,
        b"swCell" => &mut style.sw_cell,
        b"seCell" => &mut style.se_cell,
        _ => return None,
    })
}

/// Parse a conditional-part element (reader positioned after its start tag),
/// extracting the `<a:tcTxStyle>` text properties and skipping `<a:tcStyle>`.
fn parse_table_part(reader: &mut Reader<&[u8]>) -> TableCellTextStyle {
    let mut text = TableCellTextStyle::default();
    let mut buf = Vec::new();
    let mut depth = 1;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                depth += 1;
                if e.local_name().as_ref() == b"tcTxStyle" {
                    text = parse_tc_tx_style(reader, &e);
                    depth -= 1; // parse_tc_tx_style consumed through its end tag
                }
            }
            Ok(Event::Empty(e)) if e.local_name().as_ref() == b"tcTxStyle" => {
                text = parse_tc_tx_style_attrs(&e);
            }
            Ok(Event::End(_)) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    text
}

/// Parse a `<a:tcTxStyle>` element (reader positioned after its start tag).
///
/// The color is the `<a:schemeClr>`/`<a:srgbClr>` that is a direct descendant
/// of `tcTxStyle` but *not* nested inside the `<a:fontRef>` element (whose color
/// child describes the font reference, not the cell text color).
fn parse_tc_tx_style(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> TableCellTextStyle {
    let mut style = parse_tc_tx_style_attrs(start);
    let mut buf = Vec::new();
    let mut depth = 1;
    let mut in_font_ref = false;
    let mut current_scheme: Option<String> = None;
    let mut current_mods = ColorModifiers::default();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                depth += 1;
                match e.local_name().as_ref() {
                    b"fontRef" => {
                        in_font_ref = true;
                        style.font_ref_idx = get_attr(&e, b"idx");
                    }
                    b"schemeClr" if !in_font_ref && style.color.is_none() => {
                        current_scheme = get_attr(&e, b"val");
                        current_mods = ColorModifiers::default();
                    }
                    b"srgbClr" => set_rgb_color_if_unset(&mut style, &e, in_font_ref),
                    name if !in_font_ref && current_scheme.is_some() => {
                        capture_color_modifier(&mut current_mods, name, &e);
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"fontRef" => style.font_ref_idx = get_attr(&e, b"idx"),
                b"schemeClr" => {
                    if !in_font_ref
                        && style.color.is_none()
                        && let Some(val) = get_attr(&e, b"val")
                    {
                        style.color = Some(PlaceholderColor::Scheme(
                            val,
                            ColorModifiers::default(),
                        ));
                    }
                }
                b"srgbClr" => set_rgb_color_if_unset(&mut style, &e, in_font_ref),
                name if !in_font_ref && current_scheme.is_some() => {
                    capture_color_modifier(&mut current_mods, name, &e);
                }
                _ => {}
            },
            Ok(Event::End(e)) => {
                let local = e.local_name();
                if local.as_ref() == b"schemeClr"
                    && !in_font_ref
                    && style.color.is_none()
                    && let Some(name) = current_scheme.take()
                {
                    style.color = Some(PlaceholderColor::Scheme(
                        name,
                        std::mem::take(&mut current_mods),
                    ));
                }
                if local.as_ref() == b"fontRef" {
                    in_font_ref = false;
                }
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    style
}

fn parse_tc_tx_style_attrs(start: &BytesStart<'_>) -> TableCellTextStyle {
    TableCellTextStyle {
        bold: bool_attr(start, b"b"),
        italic: bool_attr(start, b"i"),
        ..Default::default()
    }
}

fn set_rgb_color_if_unset(
    style: &mut TableCellTextStyle,
    e: &BytesStart<'_>,
    in_font_ref: bool,
) {
    if in_font_ref || style.color.is_some() {
        return;
    }
    if let Some(rgb) = get_attr(e, b"val").and_then(|v| parse_hex_color(&v)) {
        style.color = Some(PlaceholderColor::Rgb(rgb));
    }
}

/// Parse an OOXML boolean attribute (`on`/`true`/`1` -> true, `off`/`false`/`0`
/// -> false), returning `None` when the attribute is absent.
fn bool_attr(e: &BytesStart<'_>, name: &[u8]) -> Option<bool> {
    get_attr(e, name).map(|v| matches!(v.as_str(), "1" | "true" | "on"))
}

/// Resolve the effective text style for a cell by applying every conditional
/// part that covers its position, lowest precedence first.
///
/// Order follows ECMA-376 §17.7.6: whole table, column bands, row bands, last
/// column, first column, last row, first row, then the corner cells (most
/// specific). Each step overlays only the fields it sets.
#[must_use]
pub fn effective_cell_text_style(
    style: &TableStyle,
    pos: TableCellPosition,
    flags: TableStyleFlags,
) -> TableCellTextStyle {
    let is_first_col = flags.first_col && pos.col == 0;
    let is_last_col = flags.last_col && pos.col + 1 == pos.n_cols;
    let is_first_row = flags.first_row && pos.row == 0;
    let is_last_row = flags.last_row && pos.row + 1 == pos.n_rows;

    let mut out = style.whole_tbl.clone();

    // Column banding (skipped on the first/last column, which have their own parts).
    if flags.band_col && !is_first_col && !is_last_col {
        let banded = pos.col - usize::from(flags.first_col);
        out.overlay(if banded.is_multiple_of(2) { &style.band1v } else { &style.band2v });
    }
    // Row banding (skipped on the first/last row).
    if flags.band_row && !is_first_row && !is_last_row {
        let banded = pos.row - usize::from(flags.first_row);
        out.overlay(if banded.is_multiple_of(2) { &style.band1h } else { &style.band2h });
    }

    if is_last_col {
        out.overlay(&style.last_col);
    }
    if is_first_col {
        out.overlay(&style.first_col);
    }
    if is_last_row {
        out.overlay(&style.last_row);
    }
    if is_first_row {
        out.overlay(&style.first_row);
    }

    // Corner cells override both their row and column parts.
    if is_first_row && is_first_col {
        out.overlay(&style.nw_cell);
    }
    if is_first_row && is_last_col {
        out.overlay(&style.ne_cell);
    }
    if is_last_row && is_first_col {
        out.overlay(&style.sw_cell);
    }
    if is_last_row && is_last_col {
        out.overlay(&style.se_cell);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ColorTransform;
    use crate::types::Rgb;

    const STYLE_XML: &str = r#"<?xml version="1.0"?>
    <a:tblStyleLst def="{GUID-DEF}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
      <a:tblStyle styleId="{GUID-1}" styleName="Demo">
        <a:wholeTbl>
          <a:tcTxStyle>
            <a:fontRef idx="minor"/>
            <a:schemeClr val="tx1"/>
          </a:tcTxStyle>
          <a:tcStyle>
            <a:fill><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:fill>
          </a:tcStyle>
        </a:wholeTbl>
        <a:firstRow>
          <a:tcTxStyle b="on">
            <a:fontRef idx="major"/>
            <a:srgbClr val="FFFFFF"/>
          </a:tcTxStyle>
        </a:firstRow>
      </a:tblStyle>
    </a:tblStyleLst>"#;

    #[test]
    fn parses_whole_tbl_and_first_row() {
        let styles = parse_table_styles(STYLE_XML);
        let style = styles.get("{GUID-1}").expect("style present");

        assert_eq!(style.whole_tbl.font_ref_idx.as_deref(), Some("minor"));
        assert_eq!(
            style.whole_tbl.color,
            Some(PlaceholderColor::Scheme("tx1".to_string(), ColorModifiers::default()))
        );

        assert_eq!(style.first_row.bold, Some(true));
        assert_eq!(style.first_row.font_ref_idx.as_deref(), Some("major"));
        assert_eq!(
            style.first_row.color,
            Some(PlaceholderColor::Rgb(Rgb(255, 255, 255)))
        );
    }

    #[test]
    fn parses_self_closing_tc_tx_style_attrs() {
        let xml = r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
          <a:tblStyle styleId="{S}">
            <a:firstRow>
              <a:tcTxStyle b="1" i="on"/>
            </a:firstRow>
          </a:tblStyle>
        </a:tblStyleLst>"#;

        let styles = parse_table_styles(xml);
        let first_row = &styles.get("{S}").expect("style present").first_row;

        assert_eq!(first_row.bold, Some(true));
        assert_eq!(first_row.italic, Some(true));
    }

    #[test]
    fn parses_scheme_color_modifiers_in_tc_tx_style() {
        let xml = r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
          <a:tblStyle styleId="{S}">
            <a:wholeTbl>
              <a:tcTxStyle>
                <a:schemeClr val="accent1">
                  <a:tint val="40000"/>
                  <a:lumMod val="75000"/>
                </a:schemeClr>
              </a:tcTxStyle>
            </a:wholeTbl>
          </a:tblStyle>
        </a:tblStyleLst>"#;

        let styles = parse_table_styles(xml);
        let whole = &styles.get("{S}").expect("style present").whole_tbl;

        assert_eq!(
            whole.color,
            Some(PlaceholderColor::Scheme(
                "accent1".to_string(),
                ColorModifiers {
                    tint: Some(40000),
                    lum_mod: Some(75000),
                    transforms: vec![
                        ColorTransform::Tint(40000),
                        ColorTransform::LumMod(75000),
                    ],
                    ..ColorModifiers::default()
                }
            ))
        );
    }

    #[test]
    fn parses_long_form_scheme_color_modifiers_in_tc_tx_style() {
        let xml = r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
          <a:tblStyle styleId="{S}">
            <a:wholeTbl>
              <a:tcTxStyle>
                <a:schemeClr val="accent1">
                  <a:tint val="40000"></a:tint>
                  <a:lumMod val="75000"></a:lumMod>
                </a:schemeClr>
              </a:tcTxStyle>
            </a:wholeTbl>
          </a:tblStyle>
        </a:tblStyleLst>"#;

        let styles = parse_table_styles(xml);
        let whole = &styles.get("{S}").expect("style present").whole_tbl;

        assert_eq!(
            whole.color,
            Some(PlaceholderColor::Scheme(
                "accent1".to_string(),
                ColorModifiers {
                    tint: Some(40000),
                    lum_mod: Some(75000),
                    transforms: vec![
                        ColorTransform::Tint(40000),
                        ColorTransform::LumMod(75000),
                    ],
                    ..ColorModifiers::default()
                }
            ))
        );
    }

    #[test]
    fn parses_shade_and_lum_off_scheme_color_modifiers_in_tc_tx_style() {
        let xml = r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
          <a:tblStyle styleId="{S}">
            <a:wholeTbl>
              <a:tcTxStyle>
                <a:schemeClr val="accent1">
                  <a:shade val="30000"/>
                  <a:lumOff val="20000"/>
                </a:schemeClr>
              </a:tcTxStyle>
            </a:wholeTbl>
          </a:tblStyle>
        </a:tblStyleLst>"#;

        let styles = parse_table_styles(xml);
        let whole = &styles.get("{S}").expect("style present").whole_tbl;

        assert_eq!(
            whole.color,
            Some(PlaceholderColor::Scheme(
                "accent1".to_string(),
                ColorModifiers {
                    shade: Some(30000),
                    lum_off: Some(20000),
                    transforms: vec![
                        ColorTransform::Shade(30000),
                        ColorTransform::LumOff(20000),
                    ],
                    ..ColorModifiers::default()
                }
            ))
        );
    }

    #[test]
    fn preserves_scheme_color_modifier_source_order_in_tc_tx_style() {
        let xml = r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
          <a:tblStyle styleId="{S}">
            <a:wholeTbl>
              <a:tcTxStyle>
                <a:schemeClr val="accent1">
                  <a:lumOff val="20000"/>
                  <a:lumMod val="50000"/>
                </a:schemeClr>
              </a:tcTxStyle>
            </a:wholeTbl>
          </a:tblStyle>
        </a:tblStyleLst>"#;

        let styles = parse_table_styles(xml);
        let whole = &styles.get("{S}").expect("style present").whole_tbl;

        assert_eq!(
            whole.color,
            Some(PlaceholderColor::Scheme(
                "accent1".to_string(),
                ColorModifiers {
                    lum_mod: Some(50000),
                    lum_off: Some(20000),
                    transforms: vec![
                        ColorTransform::LumOff(20000),
                        ColorTransform::LumMod(50000),
                    ],
                    ..ColorModifiers::default()
                }
            ))
        );
    }

    #[test]
    fn first_row_overrides_whole_tbl() {
        let styles = parse_table_styles(STYLE_XML);
        let style = &styles["{GUID-1}"];
        let flags = TableStyleFlags { first_row: true, ..Default::default() };

        // Header cell picks up first_row color/font/bold.
        let header = effective_cell_text_style(
            style,
            TableCellPosition { row: 0, col: 0, n_rows: 3, n_cols: 2 },
            flags,
        );
        assert_eq!(header.color, Some(PlaceholderColor::Rgb(Rgb(255, 255, 255))));
        assert_eq!(header.font_ref_idx.as_deref(), Some("major"));
        assert_eq!(header.bold, Some(true));

        // Body cell falls back to whole_tbl.
        let body = effective_cell_text_style(
            style,
            TableCellPosition { row: 1, col: 0, n_rows: 3, n_cols: 2 },
            flags,
        );
        assert_eq!(
            body.color,
            Some(PlaceholderColor::Scheme("tx1".to_string(), ColorModifiers::default()))
        );
        assert_eq!(body.font_ref_idx.as_deref(), Some("minor"));
        assert_eq!(body.bold, None);
    }

    #[test]
    fn font_ref_color_child_is_not_text_color() {
        // A color nested inside <a:fontRef> must not be mistaken for the cell
        // text color.
        let xml = r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
          <a:tblStyle styleId="{S}">
            <a:wholeTbl>
              <a:tcTxStyle>
                <a:fontRef idx="minor">
                  <a:schemeClr val="accent1">
                    <a:tint val="40000"/>
                  </a:schemeClr>
                </a:fontRef>
                <a:srgbClr val="123456"/>
              </a:tcTxStyle>
            </a:wholeTbl>
          </a:tblStyle>
        </a:tblStyleLst>"#;
        let styles = parse_table_styles(xml);
        let whole = &styles["{S}"].whole_tbl;
        assert_eq!(whole.color, Some(PlaceholderColor::Rgb(Rgb(0x12, 0x34, 0x56))));
        assert_eq!(whole.font_ref_idx.as_deref(), Some("minor"));
    }

    #[test]
    fn empty_for_unknown_style_id() {
        let styles = parse_table_styles(STYLE_XML);
        assert!(!styles.contains_key("{NOPE}"));
    }
}
