//! Font database and font selection, shared by text measurement and drawing.
//!
//! plotly.js lays text out from measured widths (legend entries, tick label
//! overlap, margins). If the widths came from one font and the PNG were drawn
//! with another, labels would overlap or float. So both sides use this module:
//!
//! * [`Fonts::measure`] answers the DOM shim's `__plotkiln_measure` calls while
//!   plotly.js runs;
//! * [`Fonts`] also implements [`resvg::usvg::FontResolver`], so resvg picks
//!   exactly the same face for the same CSS font when it draws the SVG.
//!
//! Selection follows CSS: walk the `font-family` list, take the first family
//! the database has (generic families map to configured defaults), match
//! weight and style. Characters the chosen face lacks fall back, character by
//! character, to the first face in the database that has them, preferring the
//! same style.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use resvg::usvg::{self, fontdb};

/// Text metrics in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextMetrics {
    /// Advance width of the whole run.
    pub width: f64,
    /// Distance from the baseline up to the top of the em box (positive).
    pub ascent: f64,
    /// Distance from the baseline down to the bottom of the em box (positive).
    pub descent: f64,
}

/// Where to find fonts.
#[derive(Clone, Debug)]
pub struct FontConfig {
    /// Load the operating system's fonts (fontconfig directories on Linux).
    pub system_fonts: bool,
    /// Extra directories to scan recursively.
    pub dirs: Vec<PathBuf>,
    /// Family used for the CSS generic `sans-serif` (and as the last resort).
    pub sans_serif: String,
    /// Family used for `serif`.
    pub serif: String,
    /// Family used for `monospace`.
    pub monospace: String,
}

impl Default for FontConfig {
    fn default() -> Self {
        // plotly.js's default font is "Open Sans", verdana, arial, sans-serif.
        // Chrome on Linux (which made the reference images) resolves generic
        // sans-serif through fontconfig, typically to DejaVu Sans or Liberation
        // Sans; Liberation Sans is metric-compatible with Arial.
        FontConfig {
            system_fonts: true,
            dirs: Vec::new(),
            sans_serif: "Liberation Sans".into(),
            serif: "Liberation Serif".into(),
            monospace: "Liberation Mono".into(),
        }
    }
}

/// Wrapper so a shared byte buffer can be handed to usvg as font data.
struct SharedBytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Texts longer than this (bytes) are not cached.
const MAX_CACHED_TEXT: usize = 256;
/// Measurement cache entries before it is cleared (keys are at most about
/// 300 bytes, so the cache stays under roughly 100 MB).
const MAX_MEASURE_ENTRIES: usize = 200_000;
/// Fallback-choice cache entries before it is cleared.
const MAX_FALLBACK_ENTRIES: usize = 65_536;

/// Font database plus caches. Cheap to share across threads with `Arc`.
pub struct Fonts {
    db: Arc<fontdb::Database>,
    ids: Vec<fontdb::ID>,
    index_of: HashMap<fontdb::ID, usize>,
    /// Font file bytes, loaded once per face on first use.
    data: Mutex<HashMap<fontdb::ID, Arc<Vec<u8>>>>,
    /// Per-character fallback choice: (primary face, char) -> face.
    fallback: Mutex<HashMap<(fontdb::ID, char), Option<fontdb::ID>>>,
    /// Measurement results, keyed by the exact query.
    measured: Mutex<HashMap<String, TextMetrics>>,
    /// Characters each face has a glyph for, read from its cmap once.
    coverage: Mutex<HashMap<fontdb::ID, Arc<std::collections::HashSet<u32>>>>,
    /// Lower-cased family name -> the family name as stored in the database.
    /// CSS family names match case-insensitively; fontdb's query does not.
    canonical: HashMap<String, String>,
    config: FontConfig,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts")
            .field("faces", &self.ids.len())
            .field("config", &self.config)
            .finish()
    }
}

/// CSS `font-style`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// Upright.
    Normal,
    /// A true italic face, or oblique when none exists.
    Italic,
    /// A slanted face, or italic when none exists.
    Oblique,
}

impl Style {
    /// Parses a CSS `font-style` value; anything unknown is `Normal`.
    pub fn parse(s: &str) -> Style {
        match s.trim() {
            "italic" => Style::Italic,
            s if s.starts_with("oblique") => Style::Oblique,
            _ => Style::Normal,
        }
    }

    fn to_fontdb(self) -> fontdb::Style {
        match self {
            Style::Normal => fontdb::Style::Normal,
            Style::Italic => fontdb::Style::Italic,
            Style::Oblique => fontdb::Style::Oblique,
        }
    }
}

/// Parses a CSS `font-weight` value into 100..=900.
pub fn parse_weight(s: &str) -> u16 {
    match s.trim() {
        "normal" | "" => 400,
        "bold" => 700,
        "bolder" => 700,
        "lighter" => 300,
        other => other
            .parse::<f64>()
            .map(|w| w.clamp(1.0, 1000.0) as u16)
            .unwrap_or(400),
    }
}

/// Splits a CSS `font-family` list. Quotes are removed; generic names are
/// kept lower-case so they can be recognised.
pub fn parse_family_list(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, ',') => {
                push_family(&mut out, &cur);
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    push_family(&mut out, &cur);
    out
}

fn push_family(out: &mut Vec<String>, raw: &str) {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if !name.is_empty() {
        out.push(name);
    }
}

impl Fonts {
    /// Builds the database. Loading system fonts on Linux takes tens of
    /// milliseconds; do it once per process and share the result.
    pub fn new(config: FontConfig) -> Fonts {
        let mut db = fontdb::Database::new();
        if config.system_fonts {
            db.load_system_fonts();
        }
        for dir in &config.dirs {
            db.load_fonts_dir(dir);
        }
        db.set_sans_serif_family(config.sans_serif.clone());
        db.set_serif_family(config.serif.clone());
        db.set_monospace_family(config.monospace.clone());
        let ids: Vec<fontdb::ID> = db.faces().map(|f| f.id).collect();
        let index_of = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let mut canonical = HashMap::new();
        for face in db.faces() {
            for (name, _) in &face.families {
                canonical
                    .entry(name.to_lowercase())
                    .or_insert_with(|| name.clone());
            }
        }
        Fonts {
            db: Arc::new(db),
            ids,
            index_of,
            data: Mutex::new(HashMap::new()),
            fallback: Mutex::new(HashMap::new()),
            measured: Mutex::new(HashMap::new()),
            coverage: Mutex::new(HashMap::new()),
            canonical,
            config,
        }
    }

    /// Number of faces loaded.
    pub fn face_count(&self) -> usize {
        self.ids.len()
    }

    /// The configuration the database was built from.
    pub fn config(&self) -> &FontConfig {
        &self.config
    }

    /// Picks the face for a CSS font.
    ///
    /// Each named family is matched case-insensitively; a family the database
    /// lacks is replaced by its metric-compatible substitutes, as fontconfig
    /// does for Chrome on Linux (Arial -> Liberation Sans, and so on). When
    /// nothing in the list matches, the result is the serif default, which is
    /// what Chrome falls back to (its default "standard" font is serif).
    pub fn select(&self, families: &[String], weight: u16, style: Style) -> Option<fontdb::ID> {
        let mut names: Vec<String> = Vec::new();
        let mut list: Vec<fontdb::Family<'_>> = Vec::new();
        // first pass: resolve names into owned strings
        let mut plan: Vec<Result<fontdb::Family<'static>, usize>> = Vec::new();
        for f in families {
            let lower = f.to_lowercase();
            match lower.as_str() {
                "serif" => plan.push(Ok(fontdb::Family::Serif)),
                "sans-serif" => plan.push(Ok(fontdb::Family::SansSerif)),
                "monospace" => plan.push(Ok(fontdb::Family::Monospace)),
                "cursive" => plan.push(Ok(fontdb::Family::Cursive)),
                "fantasy" => plan.push(Ok(fontdb::Family::Fantasy)),
                _ => {
                    if let Some(c) = self.canonical.get(&lower) {
                        names.push(c.clone());
                        plan.push(Err(names.len() - 1));
                    } else {
                        for alias in substitutes(&lower) {
                            if let Some(c) = self.canonical.get(*alias) {
                                names.push(c.clone());
                                plan.push(Err(names.len() - 1));
                            }
                        }
                    }
                }
            }
        }
        for p in &plan {
            match p {
                Ok(f) => list.push(*f),
                Err(i) => list.push(fontdb::Family::Name(&names[*i])),
            }
        }
        list.push(fontdb::Family::Serif);
        let query = fontdb::Query {
            families: &list,
            weight: fontdb::Weight(weight),
            stretch: fontdb::Stretch::Normal,
            style: style.to_fontdb(),
        };
        self.db.query(&query).or_else(|| self.ids.first().copied())
    }

    fn bytes(&self, id: fontdb::ID) -> Option<Arc<Vec<u8>>> {
        let mut cache = self.data.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(b) = cache.get(&id) {
            return Some(b.clone());
        }
        let b = Arc::new(self.db.with_face_data(id, |data, _| data.to_vec())?);
        cache.insert(id, b.clone());
        Some(b)
    }

    fn face_index(&self, id: fontdb::ID) -> u32 {
        self.db.face(id).map(|f| f.index).unwrap_or(0)
    }

    fn has_char(&self, id: fontdb::ID, c: char) -> bool {
        self.coverage_of(id).contains(&(c as u32))
    }

    /// The set of code points a face maps to glyphs. Built once per face from
    /// its cmap, reading through fontdb's memory map instead of copying the
    /// file, so the fallback search costs one hash lookup per face per new
    /// character instead of one font parse.
    fn coverage_of(&self, id: fontdb::ID) -> Arc<std::collections::HashSet<u32>> {
        if let Some(c) = self
            .coverage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
        {
            return c.clone();
        }
        let set = self
            .db
            .with_face_data(id, |data, index| {
                let mut set = std::collections::HashSet::new();
                if let Ok(face) = rustybuzz::ttf_parser::Face::parse(data, index) {
                    if let Some(cmap) = face.tables().cmap {
                        for sub in cmap.subtables {
                            if sub.is_unicode() {
                                sub.codepoints(|cp| {
                                    if sub.glyph_index(cp).is_some_and(|g| g.0 != 0) {
                                        set.insert(cp);
                                    }
                                });
                            }
                        }
                    }
                }
                set
            })
            .unwrap_or_default();
        let set = Arc::new(set);
        self.coverage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, set.clone());
        set
    }

    /// Face to use for `c` when `primary` lacks it. Prefers faces with the
    /// same style and weight as `primary`.
    pub fn fallback_for(&self, primary: fontdb::ID, c: char) -> Option<fontdb::ID> {
        {
            let cache = self.fallback.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(hit) = cache.get(&(primary, c)) {
                return *hit;
            }
        }
        let base = self.db.face(primary);
        let mut best: Option<(u32, fontdb::ID)> = None;
        for face in self.db.faces() {
            if face.id == primary {
                continue;
            }
            // score: lower is better
            let mut score = 0u32;
            if let Some(b) = base {
                if face.style != b.style {
                    score += 4;
                }
                score += (face.weight.0 as i32 - b.weight.0 as i32).unsigned_abs() / 100;
            }
            if best.is_some_and(|(s, _)| s <= score) {
                continue;
            }
            if self.has_char(face.id, c) {
                best = Some((score, face.id));
                if score == 0 {
                    break;
                }
            }
        }
        let out = best.map(|(_, id)| id);
        let mut cache = self.fallback.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= MAX_FALLBACK_ENTRIES {
            cache.clear();
        }
        cache.insert((primary, c), out);
        out
    }

    /// Measures one line of text. `family` is a CSS family list, `weight` and
    /// `style` CSS values, `size` in px.
    pub fn measure(
        &self,
        text: &str,
        family: &str,
        size: f64,
        weight: &str,
        style: &str,
    ) -> TextMetrics {
        // Long strings are rarely measured twice and would make the cache
        // large; measure them directly.
        if text.len() > MAX_CACHED_TEXT {
            return self.measure_uncached(
                text,
                &parse_family_list(family),
                size,
                parse_weight(weight),
                Style::parse(style),
            );
        }
        let key = format!("{family}\u{1}{size}\u{1}{weight}\u{1}{style}\u{1}{text}");
        if let Some(m) = self
            .measured
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
        {
            return *m;
        }
        let m = self.measure_uncached(
            text,
            &parse_family_list(family),
            size,
            parse_weight(weight),
            Style::parse(style),
        );
        let mut cache = self.measured.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= MAX_MEASURE_ENTRIES {
            cache.clear();
        }
        cache.insert(key, m);
        m
    }

    fn measure_uncached(
        &self,
        text: &str,
        families: &[String],
        size: f64,
        weight: u16,
        style: Style,
    ) -> TextMetrics {
        let fallback_metrics = TextMetrics {
            width: text.chars().count() as f64 * size * 0.6,
            ascent: size * 0.9,
            descent: size * 0.25,
        };
        let Some(primary) = self.select(families, weight, style) else {
            return fallback_metrics;
        };
        let Some(primary_bytes) = self.bytes(primary) else {
            return fallback_metrics;
        };
        let Ok(primary_face) =
            rustybuzz::ttf_parser::Face::parse(&primary_bytes, self.face_index(primary))
        else {
            return fallback_metrics;
        };
        // vertical metrics come from the primary face, as in browsers
        let upem = primary_face.units_per_em() as f64;
        let ascent = primary_face.ascender() as f64 / upem * size;
        let descent = -(primary_face.descender() as f64) / upem * size;

        // split into runs of characters drawn by the same face
        let mut runs: Vec<(fontdb::ID, String)> = Vec::new();
        for c in text.chars() {
            let face = if c.is_control() || primary_face.glyph_index(c).is_some() {
                primary
            } else {
                self.fallback_for(primary, c).unwrap_or(primary)
            };
            match runs.last_mut() {
                Some((id, s)) if *id == face => s.push(c),
                _ => runs.push((face, c.to_string())),
            }
        }

        let mut width = 0.0;
        for (id, run) in runs {
            let Some(bytes) = self.bytes(id) else {
                continue;
            };
            let Some(face) = rustybuzz::Face::from_slice(&bytes, self.face_index(id)) else {
                continue;
            };
            let mut buf = rustybuzz::UnicodeBuffer::new();
            buf.push_str(&run);
            let shaped = rustybuzz::shape(&face, &[], buf);
            let units: i64 = shaped
                .glyph_positions()
                .iter()
                .map(|p| p.x_advance as i64)
                .sum();
            width += units as f64 / face.units_per_em() as f64 * size;
        }
        TextMetrics {
            width,
            ascent,
            descent,
        }
    }

    /// The fontdb database (for callers that need direct queries).
    pub fn database(&self) -> &Arc<fontdb::Database> {
        &self.db
    }
}

/// Metric-compatible substitutes for common proprietary families, in the
/// order fontconfig's default configuration tries them (30-metric-aliases
/// and 45/60 generic aliases). Lower-case keys and values.
fn substitutes(family: &str) -> &'static [&'static str] {
    match family {
        "arial" | "helvetica" | "helvetica neue" | "arimo" => {
            &["liberation sans", "arimo", "dejavu sans"]
        }
        "times new roman" | "times" | "tinos" => &["liberation serif", "tinos", "dejavu serif"],
        "courier new" | "courier" | "cousine" => {
            &["liberation mono", "cousine", "dejavu sans mono"]
        }
        "arial narrow" => &["liberation sans narrow"],
        "verdana" | "tahoma" | "segoe ui" => &["dejavu sans"],
        "georgia" => &["gelasio", "dejavu serif"],
        "calibri" => &["carlito"],
        "cambria" => &["caladea"],
        _ => &[],
    }
}

fn key_of(fonts: &Fonts, id: fontdb::ID) -> Option<usvg::FontKey> {
    fonts.index_of.get(&id).map(|i| usvg::FontKey(*i as u64))
}

fn id_of(fonts: &Fonts, key: usvg::FontKey) -> Option<fontdb::ID> {
    fonts.ids.get(usize::try_from(key.0).ok()?).copied()
}

fn families_of(font: &usvg::Font) -> Vec<String> {
    font.families()
        .iter()
        .map(|f| match f {
            usvg::FontFamily::Serif => "serif".to_string(),
            usvg::FontFamily::SansSerif => "sans-serif".to_string(),
            usvg::FontFamily::Cursive => "cursive".to_string(),
            usvg::FontFamily::Fantasy => "fantasy".to_string(),
            usvg::FontFamily::Monospace => "monospace".to_string(),
            usvg::FontFamily::Named(s) => s.clone(),
        })
        .collect()
}

fn style_of(font: &usvg::Font) -> Style {
    match font.style() {
        usvg::FontStyle::Normal => Style::Normal,
        usvg::FontStyle::Italic => Style::Italic,
        usvg::FontStyle::Oblique => Style::Oblique,
    }
}

impl usvg::FontResolver for Fonts {
    fn select_font(&self, font: &usvg::Font) -> Option<usvg::FontKey> {
        let id = self.select(&families_of(font), font.weight(), style_of(font))?;
        key_of(self, id)
    }

    fn select_fallback(
        &self,
        c: char,
        _font: &usvg::Font,
        used: &[usvg::FontKey],
    ) -> Option<usvg::FontKey> {
        let primary = id_of(self, *used.first()?)?;
        let id = self.fallback_for(primary, c)?;
        let key = key_of(self, id)?;
        if used.contains(&key) {
            None
        } else {
            Some(key)
        }
    }

    fn load(&self, key: usvg::FontKey) -> Option<usvg::FontData> {
        let id = id_of(self, key)?;
        let bytes = self.bytes(id)?;
        Some(usvg::FontData::new(SharedBytes(bytes), self.face_index(id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_list_parsing() {
        assert_eq!(
            parse_family_list("\"Open Sans\", verdana, arial, sans-serif"),
            vec!["Open Sans", "verdana", "arial", "sans-serif"]
        );
        assert_eq!(
            parse_family_list("'Courier New',  monospace"),
            vec!["Courier New", "monospace"]
        );
        assert_eq!(parse_family_list(""), Vec::<String>::new());
    }

    #[test]
    fn weight_parsing() {
        assert_eq!(parse_weight("bold"), 700);
        assert_eq!(parse_weight("normal"), 400);
        assert_eq!(parse_weight("600"), 600);
        assert_eq!(parse_weight("junk"), 400);
    }

    #[test]
    fn measures_wider_text_as_wider() {
        let fonts = Fonts::new(FontConfig::default());
        if fonts.face_count() == 0 {
            return; // no fonts on this machine
        }
        let a = fonts.measure("ab", "sans-serif", 12.0, "400", "normal");
        let b = fonts.measure("abcdef", "sans-serif", 12.0, "400", "normal");
        assert!(b.width > a.width && a.width > 0.0);
        assert!(a.ascent > 0.0 && a.descent > 0.0);
        let big = fonts.measure("ab", "sans-serif", 24.0, "400", "normal");
        assert!((big.width - 2.0 * a.width).abs() < 0.01);
    }
}
