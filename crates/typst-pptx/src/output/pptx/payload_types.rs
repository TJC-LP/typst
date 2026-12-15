//! Exporter-local payload types for staged media and charts.
//!
//! These payloads exist only to support PPTX package assembly and should not
//! be treated as cross-stage semantic contracts.

use drawingml_charts::{ChartSpace, serialize_chart_xml};
use drawingml_core::{SpecChartSpace, serialize_chart_xml as serialize_spec_chart_xml};

/// Image bytes staged for a `ppt/media/` part, tagged by encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Media {
    /// PNG-encoded image.
    Png(Vec<u8>),
    /// JPEG-encoded image.
    Jpeg(Vec<u8>),
    /// Any other media type, kept with its original extension.
    Other {
        /// Lower-case file extension without the dot (e.g. `gif`, `emf`).
        ext: String,
        /// Raw file contents.
        bytes: Vec<u8>,
    },
}

impl Media {
    /// File extension used for the part name: `png`, `jpeg`, or the stored extension.
    #[must_use]
    pub const fn extension(&self) -> &str {
        match self {
            Self::Png(_) => "png",
            Self::Jpeg(_) => "jpeg",
            Self::Other { ext, .. } => ext.as_str(),
        }
    }

    /// The encoded bytes, regardless of variant.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Png(bytes) | Self::Jpeg(bytes) | Self::Other { bytes, .. } => bytes,
        }
    }
}

/// Typed chart document carried through export until the PPTX writer emits XML.
#[derive(Clone, Debug)]
pub enum ExactOoxmlChart {
    /// Parsed OOXML chart content.
    Parsed(Box<SpecChartSpace>),
    /// Raw OOXML chart bytes preserved verbatim for exact passthrough.
    Raw(Vec<u8>),
}

impl ExactOoxmlChart {
    /// Serialize the exact chart document into `ppt/charts/chartN.xml` bytes.
    ///
    /// # Errors
    ///
    /// Returns an error if the parsed chart AST cannot be serialized.
    pub fn to_xml_bytes(&self) -> Result<Vec<u8>, String> {
        match self {
            Self::Parsed(chart) => {
                serialize_spec_chart_xml(chart).map(String::into_bytes)
            }
            Self::Raw(bytes) => Ok(bytes.clone()),
        }
    }
}

/// Typed chart payload staged until the PPTX writer emits XML.
#[derive(Clone, Debug)]
pub enum ChartData {
    /// Native `DrawingML` chart content for authored charts.
    DrawingMl(Box<ChartSpace>),
    /// Exact OOXML chart content for import or passthrough paths.
    Ooxml(ExactOoxmlChart),
}

impl ChartData {
    /// Serialize the chart document into `ppt/charts/chartN.xml` bytes.
    ///
    /// # Errors
    ///
    /// Returns an error if the chart AST cannot be serialized.
    pub fn to_xml_bytes(&self) -> Result<Vec<u8>, String> {
        match self {
            Self::DrawingMl(chart) => serialize_chart_xml(chart),
            Self::Ooxml(chart) => chart.to_xml_bytes(),
        }
    }
}

impl PartialEq for ChartData {
    fn eq(&self, other: &Self) -> bool {
        match (self.to_xml_bytes(), other.to_xml_bytes()) {
            (Ok(lhs), Ok(rhs)) => lhs == rhs,
            _ => false,
        }
    }
}
