//! SVG to PNG and PDF, plus the small image codecs the canvas shim needs.
//!
//! PNG: resvg draws the SVG with [`Fonts`] as its font resolver, so text is
//! drawn with the faces plotly.js measured.
//!
//! PDF: the SVG is first parsed by usvg with the same fonts, which turns text
//! into outlines; the flattened SVG is then handed to svg2pdf. Text in the
//! PDF is therefore vector outlines (exact, but not selectable). svg2pdf is
//! built without its own text support so it does not load a second font
//! database.

use std::sync::Arc;

use base64::Engine;
use resvg::{tiny_skia, usvg};

use crate::error::Error;
use crate::fonts::Fonts;

/// Output format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// SVG text, as plotly.js writes it.
    Svg,
    /// PNG raster, drawn by resvg.
    Png,
    /// PDF with text as outlines, made by svg2pdf.
    Pdf,
}

impl Format {
    /// Guesses the format from a file extension.
    pub fn from_extension(ext: &str) -> Option<Format> {
        match ext.to_ascii_lowercase().as_str() {
            "svg" => Some(Format::Svg),
            "png" => Some(Format::Png),
            "pdf" => Some(Format::Pdf),
            _ => None,
        }
    }

    /// The usual file extension.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Svg => "svg",
            Format::Png => "png",
            Format::Pdf => "pdf",
        }
    }
}

impl std::str::FromStr for Format {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        Format::from_extension(s)
            .ok_or_else(|| Error::Options(format!("unknown format '{s}' (svg, png, pdf)")))
    }
}

fn parse_tree(svg: &str, fonts: &Arc<Fonts>) -> Result<usvg::Tree, Error> {
    let opts = usvg::Options {
        font_family: fonts.config().sans_serif.clone(),
        ..Default::default()
    };
    let resolvers = usvg::Resolvers {
        font: fonts.as_ref(),
        ..Default::default()
    };
    usvg::Tree::from_str(svg, &opts, &resolvers).map_err(|e| Error::Svg(e.to_string()))
}

/// Largest PNG we allocate: 2^28 pixels (1 GiB of RGBA). A 16384 x 16384
/// image fits; anything bigger is almost always a units mistake.
pub const MAX_PNG_PIXELS: u64 = 1 << 28;

/// Rasterises an SVG. `scale` multiplies the SVG's own size (2.0 for a
/// "retina" image).
pub fn svg_to_png(svg: &str, scale: f32, fonts: &Arc<Fonts>) -> Result<Vec<u8>, Error> {
    if !(scale.is_finite() && scale > 0.0) {
        return Err(Error::Options(format!(
            "scale must be a positive number, got {scale}"
        )));
    }
    let tree = parse_tree(svg, fonts)?;
    let size = tree.size();
    let (wf, hf) = (
        (size.width() * scale).ceil() as f64,
        (size.height() * scale).ceil() as f64,
    );
    if wf * hf > MAX_PNG_PIXELS as f64 {
        return Err(Error::Options(format!(
            "output would be {wf} x {hf} px, more than the {MAX_PNG_PIXELS} pixel limit; lower --scale or the figure size"
        )));
    }
    let (w, h) = (wf as u32, hf as u32);
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))
        .ok_or_else(|| Error::Svg(format!("cannot allocate a {w}x{h} image")))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|e| Error::Svg(format!("png encoding: {e}")))
}

/// Converts an SVG to a single-page PDF. The page is the SVG size with
/// 1 CSS px = 1 pt (svg2pdf's convention; Chrome prints 1 px = 0.75 pt).
pub fn svg_to_pdf(svg: &str, fonts: &Arc<Fonts>) -> Result<Vec<u8>, Error> {
    // text to outlines with our fonts
    let tree = parse_tree(svg, fonts)?;
    let flat = tree.to_string(&usvg::WriteOptions::default());
    let old = svg2pdf::usvg::Tree::from_str(&flat, &svg2pdf::usvg::Options::default())
        .map_err(|e| Error::Svg(format!("pdf: {e}")))?;
    svg2pdf::to_pdf(
        &old,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions::default(),
    )
    .map_err(|e| Error::Svg(format!("pdf: {e}")))
}

/// Encodes straight (not premultiplied) RGBA8 pixels as PNG.
pub fn encode_rgba_png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, Error> {
    let expected = (w as usize) * (h as usize) * 4;
    if rgba.len() != expected {
        return Err(Error::Svg(format!(
            "pixel buffer is {} bytes, expected {expected}",
            rgba.len()
        )));
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().map_err(|e| Error::Svg(e.to_string()))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| Error::Svg(e.to_string()))?;
    }
    Ok(out)
}

/// Decodes a `data:image/png;base64,...` URI to RGBA8. Other image types
/// return `None` for now (week 1: only PNG sources are supported in the
/// image trace's canvas path).
pub fn decode_data_uri_rgba(uri: &str) -> Option<(u32, u32, Vec<u8>)> {
    let rest = uri.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    if !meta.ends_with(";base64") || !meta.starts_with("image/png") {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .ok()?;
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let (w, h) = (info.width, info.height);
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Rgb => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_roundtrip() {
        let px = vec![255, 0, 0, 255, 0, 255, 0, 128];
        let png = encode_rgba_png(2, 1, &px).unwrap();
        let uri = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        let (w, h, back) = decode_data_uri_rgba(&uri).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(back, px);
    }

    #[test]
    fn rejects_wrong_buffer_size() {
        assert!(encode_rgba_png(2, 2, &[0; 4]).is_err());
    }

    #[test]
    fn format_from_extension() {
        assert_eq!(Format::from_extension("PNG"), Some(Format::Png));
        assert_eq!(Format::from_extension("jpg"), None);
    }
}
