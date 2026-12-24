//! Clean-room reader for uncompressed ARRIRAW: the `.ari` file header and 12-bit packing
//! (SMPTE RDD 30), the processing to ARRI Wide Gamut and a logarithmic encoding (RDD 31) and the
//! labels and element layout of the MXF mapping (RDD 54). Read only; HDE (RDD 51) and ARRICORE
//! (RDD 61) are not handled.
//!
//! The code is written from the public structure of the documents; no standard text or sample
//! file is included. The crate depends on no other CFA4 crate (layer L0): the demosaicer is
//! passed to [`develop`] by the caller, and MXF frames come from the MXF demuxer through
//! [`photosites_from_element`].
//!
//! Every input is hostile: a bad field is an [`Error`], allocation is bounded by
//! [`MAX_PHOTOSITES`], and arithmetic is checked.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod error;
mod frame;
mod header;
mod linearize;
pub mod mxf;
mod process;
mod tables;
mod unpack;

pub use error::{Error, Result};
pub use frame::{Cfa, Photosites, decode_ari, photosites_from_packed};
pub use header::{CameraDevice, ClipInfo, HEADER_LEN, Header, ImageContent, ImageData, LensData, MAX_SIDE, Rect, Timecode, is_arriraw, parse_header};
pub use linearize::{BLACK_LEVEL, linear_table, linearize};
pub use mxf::{Coding, photosites_from_element};
pub use process::{Image, ProcessParams, develop, log_encode, log_params, matrix_for_cct};
pub use unpack::{MAX_PHOTOSITES, Packing, unpack};
