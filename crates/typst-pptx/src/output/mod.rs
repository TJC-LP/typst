//! Output generation: PPTX and potentially other formats

pub(crate) mod ir;
/// Typed OOXML element builders. Internal; hidden from the documented API.
#[doc(hidden)]
pub mod ooxml;
pub mod pptx;
