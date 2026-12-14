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

/// How hard the PNG encoder compresses. The pixels are the same; only file
/// size and time change. An image whose pixels are all opaque is written as
/// RGB, anything else as RGBA. Measured on the 113 native realistic figures
/// (2026-12-14, `bench/results/phase4/d8_png.md`), PNG step median per
/// figure: fast 0.76 ms (29.7 KB), balanced 2.54 ms (17.8 KB), high
/// 15.4 ms (16.0 KB).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PngCompression {
    /// The fast setting: fdeflate with adaptive filters, for opaque and
    /// transparent images alike; files about 1.7 times `Balanced`'s.
    Fast,
    /// The default: zlib level 5 with filter Up for opaque images, about
    /// half the time of phase 3's default (zlib level 6, adaptive filters,
    /// still used for images with transparency) with smaller files.
    #[default]
    Balanced,
    /// Smallest files, slowest: zlib level 9, writing an opaque image with
    /// no filter and with adaptive filters and keeping the smaller (adaptive
    /// filters only for images with transparency).
    High,
}

impl PngCompression {
    /// Lowercase name, as in reports.
    pub fn as_str(self) -> &'static str {
        match self {
            PngCompression::Fast => "fast",
            PngCompression::Balanced => "balanced",
            PngCompression::High => "high",
        }
    }
}

impl std::str::FromStr for PngCompression {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        match s.to_ascii_lowercase().as_str() {
            "fast" => Ok(PngCompression::Fast),
            "balanced" | "default" => Ok(PngCompression::Balanced),
            "high" | "best" => Ok(PngCompression::High),
            _ => Err(Error::Options(format!(
                "unknown PNG compression '{s}' (fast, balanced, high)"
            ))),
        }
    }
}

/// Time spent in each step of [`svg_to_png_timed`].
#[derive(Clone, Copy, Debug, Default)]
pub struct PngTimings {
    /// usvg parse (includes text layout and font lookups).
    pub parse: std::time::Duration,
    /// resvg rasterisation.
    pub raster: std::time::Duration,
    /// Copying the pixels (un-premultiplying them when not every pixel is
    /// opaque) and PNG encoding.
    pub png: std::time::Duration,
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
    svg_to_png_timed(svg, scale, fonts, PngCompression::default()).map(|(b, _)| b)
}

/// [`svg_to_png`] with a compression level, returning the time of each step.
pub fn svg_to_png_timed(
    svg: &str,
    scale: f32,
    fonts: &Arc<Fonts>,
    compression: PngCompression,
) -> Result<(Vec<u8>, PngTimings), Error> {
    use std::time::Instant;
    if !(scale.is_finite() && scale > 0.0) {
        return Err(Error::Options(format!(
            "scale must be a positive number, got {scale}"
        )));
    }
    let t0 = Instant::now();
    let tree = parse_tree(svg, fonts)?;
    let parse = t0.elapsed();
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
    let t1 = Instant::now();
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))
        .ok_or_else(|| Error::Svg(format!("cannot allocate a {w}x{h} image")))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let raster = t1.elapsed();
    let t2 = Instant::now();
    let bytes = encode_pixmap(&pixmap, compression)?;
    Ok((
        bytes,
        PngTimings {
            parse,
            raster,
            png: t2.elapsed(),
        },
    ))
}

/// Deflate level for opaque images under [`PngCompression::Balanced`]
/// (filter Up). Chosen in phase 4 (D8): about half the phase-3 default's
/// time with smaller files at the median and in total, and no figure more
/// than 15% larger (level 2 was faster still but grew some figures by up
/// to 24%); numbers in `bench/results/phase4/d8_png.md`.
const BALANCED_OPAQUE_LEVEL: u8 = 5;

/// Encodes a premultiplied pixmap as an 8-bit PNG with a chosen compression.
///
/// When every pixel is opaque (alpha 255), premultiplied and straight
/// colour are the same, so the alpha channel is dropped and an RGB PNG is
/// written with settings measured for opaque charts (phase 4, D8). The
/// check is fused with the RGB copy, one row at a time, and stops at the
/// first row with a transparent pixel. Otherwise the pixels are
/// demultiplied into an RGBA PNG as `tiny_skia::Pixmap::encode_png` does.
fn encode_pixmap(
    pixmap: &tiny_skia::Pixmap,
    compression: PngCompression,
) -> Result<Vec<u8>, Error> {
    let (w, h) = (pixmap.width(), pixmap.height());
    if let Some(rgb) = opaque_rgb(pixmap.data(), w as usize) {
        return encode_opaque(w, h, &rgb, compression);
    }
    let mut rgba = Vec::with_capacity(pixmap.data().len());
    for p in pixmap.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    let simple = match compression {
        PngCompression::Fast => png::Compression::Fast,
        PngCompression::Balanced => png::Compression::Balanced,
        PngCompression::High => png::Compression::High,
    };
    write_png(w, h, png::ColorType::Rgba, &rgba, |enc| {
        enc.set_compression(simple)
    })
}

/// The RGB bytes of premultiplied RGBA8 `data` if every alpha is 255.
fn opaque_rgb(data: &[u8], width: usize) -> Option<Vec<u8>> {
    let row = width * 4;
    let mut rgb = vec![0u8; data.len() / 4 * 3];
    if row == 0 {
        return Some(rgb);
    }
    for (src, dst) in data.chunks_exact(row).zip(rgb.chunks_exact_mut(width * 3)) {
        let mut alpha = 255u8;
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(3)) {
            d.copy_from_slice(&s[..3]);
            alpha &= s[3];
        }
        if alpha != 255 {
            return None;
        }
    }
    Some(rgb)
}

/// Encodes opaque RGB8 pixels. Settings measured on the realistic corpus
/// (phase 4, D8): `Fast` is fdeflate with adaptive filters (filter Up was
/// faster but doubled the file size);
/// `Balanced` is zlib level [`BALANCED_OPAQUE_LEVEL`] with filter Up;
/// `High` writes level 9 with no filter and level 9 with adaptive filters
/// and keeps the smaller (no filter wins on scatter plots, adaptive on
/// large flat areas such as bars and heatmaps).
fn encode_opaque(
    w: u32,
    h: u32,
    rgb: &[u8],
    compression: PngCompression,
) -> Result<Vec<u8>, Error> {
    let with = |deflate: png::DeflateCompression, filter: png::Filter| {
        write_png(w, h, png::ColorType::Rgb, rgb, |enc| {
            enc.set_deflate_compression(deflate);
            enc.set_filter(filter);
        })
    };
    match compression {
        PngCompression::Fast => with(
            png::DeflateCompression::FdeflateUltraFast,
            png::Filter::Adaptive,
        ),
        PngCompression::Balanced => with(
            png::DeflateCompression::Level(BALANCED_OPAQUE_LEVEL),
            png::Filter::Up,
        ),
        PngCompression::High => {
            let plain = with(png::DeflateCompression::Level(9), png::Filter::NoFilter)?;
            let adaptive = with(png::DeflateCompression::Level(9), png::Filter::Adaptive)?;
            Ok(if adaptive.len() < plain.len() {
                adaptive
            } else {
                plain
            })
        }
    }
}

/// Writes one 8-bit PNG image after `configure` sets its compression.
fn write_png(
    w: u32,
    h: u32,
    color: png::ColorType,
    data: &[u8],
    configure: impl FnOnce(&mut png::Encoder<&mut Vec<u8>>),
) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        configure(&mut enc);
        let mut writer = enc
            .write_header()
            .map_err(|e| Error::Svg(format!("png encoding: {e}")))?;
        writer
            .write_image_data(data)
            .map_err(|e| Error::Svg(format!("png encoding: {e}")))?;
    }
    Ok(out)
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
/// return `None` for now (phase 1: only PNG sources are supported in the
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

    /// Decodes a PNG to its colour type and straight RGBA8 pixels.
    fn decode(png_bytes: &[u8]) -> (png::ColorType, Vec<u8>) {
        let mut dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
        dec.set_transformations(png::Transformations::IDENTITY);
        let mut reader = dec.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        let rgba = match info.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::Rgb => buf
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            t => panic!("unexpected colour type {t:?}"),
        };
        (info.color_type, rgba)
    }

    fn pixmap(w: u32, h: u32, alpha_at: Option<usize>) -> tiny_skia::Pixmap {
        let mut pm = tiny_skia::Pixmap::new(w, h).unwrap();
        for (i, p) in pm.pixels_mut().iter_mut().enumerate() {
            let a = if Some(i) == alpha_at { 128 } else { 255 };
            let c = tiny_skia::ColorU8::from_rgba((i * 7) as u8, (i * 13) as u8, (i * 29) as u8, a);
            *p = c.premultiply();
        }
        pm
    }

    const ALL: [PngCompression; 3] = [
        PngCompression::Fast,
        PngCompression::Balanced,
        PngCompression::High,
    ];

    #[test]
    fn opaque_pixmap_is_written_as_rgb_with_same_pixels() {
        let pm = pixmap(37, 11, None);
        for c in ALL {
            let (ct, rgba) = decode(&encode_pixmap(&pm, c).unwrap());
            assert_eq!(ct, png::ColorType::Rgb, "{c:?}");
            assert_eq!(rgba, pm.data(), "{c:?}");
        }
    }

    #[test]
    fn transparent_pixel_keeps_rgba_and_demultiplies() {
        // first pixel of the last row, so the opacity check runs to the end
        let pm = pixmap(37, 11, Some(37 * 10));
        let expected: Vec<u8> = pm
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect();
        for c in ALL {
            let (ct, rgba) = decode(&encode_pixmap(&pm, c).unwrap());
            assert_eq!(ct, png::ColorType::Rgba, "{c:?}");
            assert_eq!(rgba, expected, "{c:?}");
        }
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
