//! Feature tags: the named parts of the native renderer that go beyond the
//! phase-2 base (scatter on one pair of linear axes, plain text).
//!
//! Every time the gate admits something outside the base it calls
//! `Gate::feature` with a [`Tag`]. That one call both checks the tag is
//! allowed for this render and records it on the figure, so a feature
//! cannot be admitted without being named. The figure's tags
//! ([`crate::native::FullFigure::features`]) then decide routing: `auto`
//! draws natively only when every tag is in
//! [`crate::router::AUTO_NATIVE_TAGS`], and `PLOTKILN_NATIVE_DENY` refuses
//! the listed tags on every route.
//!
//! Tag names are stable: reports, the `info` command and the benchmark
//! print them, and they never change meaning once released. Variants are
//! declared for every feature planned in `docs/plan/phase-03.md` so the
//! names are fixed early, but only the tags in [`TAGS`] can be recorded by
//! this build; the others are refused under their old gate reasons until
//! their feature lands.

use std::fmt;

/// One feature beyond the phase-2 base.
///
/// Non-exhaustive: later phases add tags (phase 4, D0 (h)), so code
/// outside this crate matches with a wildcard arm.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Tag {
    /// Pseudo-HTML in text: `<br>`, `<b>`, `<i>`, `<sup>`, `<sub>`,
    /// `<span style>` and entities (phase 3, D3).
    RichText,
    /// An explicit axis `range` (phase 3, D4).
    AxisRange,
    /// A category axis (phase 3, D5).
    CategoryAxis,
    /// A date axis (phase 3, D6).
    DateAxis,
    /// Bar traces (phase 3, D7).
    Bar,
    /// Marker symbols, per-point marker arrays and `marker.line` (phase 3,
    /// D8).
    MarkerStyle,
    /// `fill` and `stackgroup` on scatter traces (phase 3, D8).
    Fill,
    /// `line.shape` other than linear, and `line.simplify: false` (phase 3,
    /// D8).
    LineShape,
    /// A legend placed or shaped beyond the phase-2 default: `orientation`,
    /// `x`, `y`, anchors, `itemwidth`, `entrywidth`, a trace's
    /// `legendwidth` or a `title.side` other than top (phase 3, D9).
    LegendPosition,
    /// An axis with `type: 'log'` (phase 4, D3).
    LogAxis,
    /// Histogram traces (phase 4, D1); a histogram also records [`Tag::Bar`],
    /// whose drawing it uses.
    Histogram,
    /// A trace coloured by a colour scale: `marker.color` or
    /// `marker.line.color` given as numbers, with its own scale or a
    /// colour axis (phase 4, D4).
    Colorscale,
    /// A colour bar is drawn (`showscale`, phase 4, D4).
    Colorbar,
    /// Box traces (phase 4, D2).
    Box,
    /// Margin and title layout beyond the base (phase 4, D10): a non-zero
    /// `margin.pad` (axis lines, ticks and labels moved off the plot
    /// area) and the figure title's `title.automargin` (which moves the
    /// plot area). Its own tag since the phase-4 review (B2); not yet
    /// approved for `auto`.
    MarginTitle,
}

impl Tag {
    /// Every declared tag, in a fixed order (the order reports list them).
    /// A slice, so adding a tag changes no type (phase 4, D0 (h)).
    pub const ALL: &'static [Tag] = &[
        Tag::RichText,
        Tag::AxisRange,
        Tag::CategoryAxis,
        Tag::DateAxis,
        Tag::Bar,
        Tag::MarkerStyle,
        Tag::Fill,
        Tag::LineShape,
        Tag::LegendPosition,
        Tag::LogAxis,
        Tag::Histogram,
        Tag::Colorscale,
        Tag::Colorbar,
        Tag::Box,
        Tag::MarginTitle,
    ];

    /// The stable name.
    pub fn as_str(self) -> &'static str {
        match self {
            Tag::RichText => "rich_text",
            Tag::AxisRange => "axis_range",
            Tag::CategoryAxis => "category_axis",
            Tag::DateAxis => "date_axis",
            Tag::Bar => "bar",
            Tag::MarkerStyle => "marker_style",
            Tag::Fill => "fill",
            Tag::LineShape => "line_shape",
            Tag::LegendPosition => "legend_position",
            Tag::LogAxis => "log_axis",
            Tag::Histogram => "histogram",
            Tag::Colorscale => "colorscale",
            Tag::Colorbar => "colorbar",
            Tag::Box => "box",
            Tag::MarginTitle => "margin_title",
        }
    }

    /// The tag with this stable name, declared or not yet landed.
    pub fn from_name(name: &str) -> Option<Tag> {
        Tag::ALL.iter().copied().find(|t| t.as_str() == name)
    }

    /// Whether this build's gate can record the tag (its feature landed).
    pub fn landed(self) -> bool {
        TAGS.contains(&self)
    }

    fn bit(self) -> u64 {
        1 << (self as u64)
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Tags the native gate of this build can record, in [`Tag::ALL`] order.
/// A tag joins this list in the commit that lands its feature.
pub const TAGS: &[Tag] = &[
    Tag::RichText,
    Tag::AxisRange,
    Tag::CategoryAxis,
    Tag::DateAxis,
    Tag::Bar,
    Tag::MarkerStyle,
    Tag::Fill,
    Tag::LineShape,
    Tag::LegendPosition,
    Tag::LogAxis,
    Tag::Histogram,
    Tag::Colorscale,
    Tag::Colorbar,
    Tag::Box,
    Tag::MarginTitle,
];

// `TagSet` has one bit per tag.
const _: () = assert!(Tag::ALL.len() <= 64, "TagSet holds 64 tags");

/// A set of tags, one bit per [`Tag`]: room for 64 tags.
#[derive(Copy, Clone, Default, PartialEq, Eq, Hash)]
pub struct TagSet(u64);

impl TagSet {
    /// No tags: the phase-2 base only.
    pub const fn empty() -> TagSet {
        TagSet(0)
    }

    /// Every tag in [`TAGS`].
    pub fn landed() -> TagSet {
        TagSet::from_tags(TAGS)
    }

    /// The set of these tags.
    pub fn from_tags(tags: &[Tag]) -> TagSet {
        let mut s = TagSet::empty();
        for &t in tags {
            s.insert(t);
        }
        s
    }

    /// Adds a tag.
    pub fn insert(&mut self, tag: Tag) {
        self.0 |= tag.bit();
    }

    /// Removes a tag.
    pub fn remove(&mut self, tag: Tag) {
        self.0 &= !tag.bit();
    }

    /// Whether the set holds `tag`.
    pub fn contains(self, tag: Tag) -> bool {
        self.0 & tag.bit() != 0
    }

    /// Whether the set holds no tag.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether every tag of `self` is in `other`.
    pub fn is_subset(self, other: TagSet) -> bool {
        self.0 & !other.0 == 0
    }

    /// Tags of `self` not in `other`.
    pub fn difference(self, other: TagSet) -> TagSet {
        TagSet(self.0 & !other.0)
    }

    /// The tags, in [`Tag::ALL`] order.
    pub fn iter(self) -> impl Iterator<Item = Tag> {
        Tag::ALL.iter().copied().filter(move |t| self.contains(*t))
    }

    /// The stable names, in [`Tag::ALL`] order.
    pub fn names(self) -> Vec<&'static str> {
        self.iter().map(Tag::as_str).collect()
    }
}

impl fmt::Debug for TagSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl serde::Serialize for TagSet {
    /// A list of stable names, in [`Tag::ALL`] order.
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.iter().map(Tag::as_str))
    }
}

impl serde::Serialize for Tag {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// Parses a comma-separated list of tag names (`PLOTKILN_NATIVE_DENY`).
/// Blank items are skipped; an unknown name is an error naming it. Tags
/// that have not landed are accepted, so a deny list keeps working when
/// the tag arrives.
pub fn parse_list(list: &str) -> Result<TagSet, String> {
    let mut s = TagSet::empty();
    for item in list.split(',') {
        let name = item.trim();
        if name.is_empty() {
            continue;
        }
        match Tag::from_name(name) {
            Some(t) => s.insert(t),
            None => {
                let known: Vec<&str> = Tag::ALL.iter().map(|t| t.as_str()).collect();
                return Err(format!(
                    "unknown native tag `{name}` (known: {})",
                    known.join(", ")
                ));
            }
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for &t in Tag::ALL {
            assert_eq!(Tag::from_name(t.as_str()), Some(t));
            assert!(seen.insert(t.as_str()));
            assert!(t
                .as_str()
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'_'));
        }
        assert_eq!(Tag::from_name("scatter_linear"), None);
    }

    #[test]
    fn landed_tags_are_in_declared_order() {
        let order: Vec<Tag> = Tag::ALL.iter().copied().filter(|t| t.landed()).collect();
        assert_eq!(order, TAGS);
    }

    #[test]
    fn set_operations() {
        let mut s = TagSet::empty();
        assert!(s.is_empty());
        s.insert(Tag::Bar);
        s.insert(Tag::RichText);
        assert_eq!(s.names(), ["rich_text", "bar"]);
        assert!(TagSet::from_tags(&[Tag::Bar]).is_subset(s));
        assert!(!s.is_subset(TagSet::from_tags(&[Tag::Bar])));
        assert_eq!(
            s.difference(TagSet::from_tags(&[Tag::Bar])).names(),
            ["rich_text"]
        );
        s.remove(Tag::Bar);
        assert_eq!(format!("{s:?}"), "{RichText}");
    }

    #[test]
    fn parses_lists() {
        assert_eq!(parse_list("").unwrap(), TagSet::empty());
        assert_eq!(
            parse_list(" bar, ,date_axis").unwrap().names(),
            ["date_axis", "bar"]
        );
        let e = parse_list("bar,bars").unwrap_err();
        assert!(e.contains("`bars`"), "{e}");
    }
}
