use crate::core::config::EMU_PER_PT;
#[cfg(test)]
use crate::core::config::POINTS_PER_INCH;

/// Convert points to EMU (English Metric Units) for OOXML
#[allow(clippy::cast_possible_truncation)]
pub fn emu_from_pt(pt: f64) -> i64 {
    (pt * EMU_PER_PT).round() as i64
}

/// Convert pixels to points using a given DPI
#[cfg(test)]
pub fn pt_from_px(px: u32, dpi: u32) -> f64 {
    f64::from(px) * POINTS_PER_INCH / f64::from(dpi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_emu_from_pt_zero() {
        assert_eq!(emu_from_pt(0.0), 0);
    }

    #[test]
    fn test_emu_from_pt_one_point() {
        // 1 point = 12700 EMU (914400 / 72)
        assert_eq!(emu_from_pt(1.0), 12700);
    }

    #[test]
    fn test_emu_from_pt_one_inch() {
        // 72 points = 1 inch = 914400 EMU
        assert_eq!(emu_from_pt(72.0), 914_400);
    }

    #[test]
    fn test_emu_from_pt_fractional() {
        // 0.5 points should round to 6350 EMU
        assert_eq!(emu_from_pt(0.5), 6350);
    }

    #[test]
    fn test_emu_from_pt_negative() {
        assert_eq!(emu_from_pt(-1.0), -12700);
    }

    #[test]
    fn test_pt_from_px_at_72_dpi() {
        // At 72 DPI, pixels = points
        assert!((pt_from_px(72, 72) - 72.0).abs() < 0.001);
    }

    #[test]
    fn test_pt_from_px_at_96_dpi() {
        // 96 pixels at 96 DPI = 72 points
        assert!((pt_from_px(96, 96) - 72.0).abs() < 0.001);
    }

    #[test]
    fn test_pt_from_px_conversion() {
        // 192 pixels at 96 DPI = 144 points
        assert!((pt_from_px(192, 96) - 144.0).abs() < 0.001);
    }
}
