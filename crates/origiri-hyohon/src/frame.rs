//! A captured frame: one specimen under one combination of conditions.

use std::path::Path;

use slint::{LogicalSize, Rgb8Pixel};

use crate::element::ElementSnapshot;
use crate::specimen::Specimen;
use crate::stage::Stage;

/// An RGB frame buffer.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<Rgb8Pixel>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pixels({}x{})", self.width, self.height)
    }
}

/// Result of comparing two frame buffers of the same size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelDiff {
    pub differing: usize,
    pub total: usize,
    pub max_channel_delta: u8,
}

impl Pixels {
    /// Compares two buffers; `None` when the dimensions differ.
    pub fn diff(&self, other: &Pixels) -> Option<PixelDiff> {
        if (self.width, self.height) != (other.width, other.height) {
            return None;
        }
        let mut differing = 0;
        let mut max_channel_delta = 0;
        for (a, b) in self.data.iter().zip(&other.data) {
            if a != b {
                differing += 1;
                max_channel_delta = max_channel_delta
                    .max(a.r.abs_diff(b.r))
                    .max(a.g.abs_diff(b.g))
                    .max(a.b.abs_diff(b.b));
            }
        }
        Some(PixelDiff {
            differing,
            total: self.data.len(),
            max_channel_delta,
        })
    }

    /// A visual diff: differing pixels in red over a dimmed grayscale copy
    /// of `self`. Both buffers must have the same size.
    pub fn diff_image(&self, other: &Pixels) -> Pixels {
        let data = self
            .data
            .iter()
            .zip(&other.data)
            .map(|(a, b)| {
                if a == b {
                    let luma = (u16::from(a.r) * 3 + u16::from(a.g) * 6 + u16::from(a.b)) / 10;
                    let dim = (luma / 3) as u8;
                    Rgb8Pixel::new(dim, dim, dim)
                } else {
                    Rgb8Pixel::new(255, 0, 64)
                }
            })
            .collect();
        Pixels {
            width: self.width,
            height: self.height,
            data,
        }
    }

    /// Encodes the buffer as an 8-bit RGB PNG.
    pub fn encode_png(&self) -> Result<Vec<u8>, String> {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        let raw: Vec<u8> = self.data.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        writer.write_image_data(&raw).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(png)
    }

    /// Decodes a PNG (any bit depth; grayscale is expanded to RGB, alpha dropped).
    pub fn decode_png(bytes: &[u8]) -> Result<Pixels, String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; reader.output_buffer_size().ok_or("png too large")?];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let channels = info.color_type.samples();
        let data = buf[..info.buffer_size()]
            .chunks_exact(channels)
            .map(|px| match channels {
                1 | 2 => Rgb8Pixel::new(px[0], px[0], px[0]),
                _ => Rgb8Pixel::new(px[0], px[1], px[2]),
            })
            .collect();
        Ok(Pixels {
            width: info.width,
            height: info.height,
            data,
        })
    }

    /// Writes the buffer to `path` as a plain PNG file (not a golden: see
    /// [`crate::golden_file`] for those).
    pub fn write_png(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.encode_png()?).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// One specimen captured under one combination of conditions.
pub struct Frame<'a> {
    pub specimen: &'a Specimen,
    /// Labels of the applied conditions (empty labels omitted; an edge case
    /// adds its `arg=label` segment last).
    pub conditions: Vec<String>,
    /// Set on edge-case frames (see [`EdgeCases`](crate::EdgeCases)).
    pub edge_case: Option<crate::EdgeCaseInfo>,
    /// The probe's label on probe frames (see `Hyohon::probes`).
    pub probe: Option<String>,
    /// The first matrix combination with no edge case or probe: the frame
    /// to draw combination-independent conclusions from (a11y, hit targets).
    pub primary: bool,
    /// Key of the frame this one varies: the same combination without the
    /// edge case or probe (equals `key` for matrix frames).
    pub base_key: String,
    /// Stable identity: `Specimen` or `Specimen@cond+cond`.
    pub key: String,
    pub size: LogicalSize,
    pub scale: f32,
    pub pixels: Pixels,
    pub elements: Vec<ElementSnapshot>,
    pub(crate) stage: &'a Stage,
}

impl Frame<'_> {
    /// The live stage, e.g. to render again or dispatch further events.
    pub fn stage(&self) -> &Stage {
        self.stage
    }

    /// A finding key scoped to this frame: `<frame key>/<subject>`.
    pub fn key_for(&self, subject: &str) -> String {
        format!("{}/{subject}", self.key)
    }
}

pub(crate) fn frame_key(specimen: &str, conditions: &[String]) -> String {
    if conditions.is_empty() {
        specimen.to_string()
    } else {
        format!("{specimen}@{}", conditions.join("+"))
    }
}
