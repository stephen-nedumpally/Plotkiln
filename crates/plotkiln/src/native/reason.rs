//! Stable gate reason codes: why a figure cannot take the native route.
//!
//! Reports, the benchmark's reason histogram and the `not_eligible` error
//! all use these strings, so they never change meaning once released. The
//! detail that goes with a reason (an attribute path such as
//! `data[1].fill` or `layout.yaxis.minallowed`) is free text.

/// A trace type the native renderer does not draw.
pub const TRACE_TYPE: &str = "trace_type";
/// More than one pair of cartesian axes, or traces on axes other than
/// `x`/`y`.
pub const SUBPLOT: &str = "subplot";
/// An axis type the native renderer does not draw (linear, log, date and
/// category are drawn; log since phase 4, D3), an autotype it cannot
/// settle, or a value the axis type cannot draw.
pub const AXIS_TYPE: &str = "axis_type";
/// A user attribute the defaults pass did not consume and that is not on
/// the audited ignore list.
pub const UNSUPPORTED_KEY: &str = "unsupported_key";
/// A consumed attribute whose value the native renderer does not draw.
pub const UNSUPPORTED_VALUE: &str = "unsupported_value";
/// `range` given explicitly on an axis; on a log axis (phase 4, D3),
/// also `minallowed` or `maxallowed`.
pub const AXIS_RANGE_EXPLICIT: &str = "axis_range_explicit";
/// `autorange` other than `true` (reversed, min/max variants). On a log
/// axis (phase 4, D3): partial autorange and `autorangeoptions`.
pub const AXIS_AUTORANGE_MODE: &str = "axis_autorange_mode";
/// `constrain`, `scaleanchor`, `matches`.
pub const AXIS_CONSTRAINT: &str = "axis_constraint";
/// An axis `domain` other than `[0, 1]`.
pub const AXIS_DOMAIN: &str = "axis_domain";
/// `side`, `anchor`, `position`, `overlaying`, `mirror`.
pub const AXIS_POSITION: &str = "axis_position";
/// Range sliders, rangebreaks, minor ticks, `tickson`, `griddash`,
/// `labelalias`, `layer`.
pub const AXIS_EXTRA: &str = "axis_extra";
/// `ticklabelposition`, `ticklabeloverflow`, `ticklabelstep`,
/// `ticklabelindex`, `ticklabelshift`, `ticklabelstandoff`.
pub const TICK_LABEL_STYLE: &str = "tick_label_style";
/// `tickformat` (the general d3-format port was moved out of phase 4 and is
/// not planned: development is paused).
pub const TICKFORMAT: &str = "tickformat";
/// `margin.autoexpand: false`. Narrowed in phase 4 (D10): `margin.pad`
/// is drawn (tag `margin_title`).
pub const MARGIN_OPTION: &str = "margin_option";
/// An automargin push the native route does not port. Phase 2 gave it for
/// axis automargin (ported in phase 2, D5) and the figure title's
/// `title.automargin`; since phase 4 (D10) the title's push is drawn too
/// (paper and container references, `title.pad`, multi-line titles; tag
/// `margin_title`), so no figure gets this code. It keeps its meaning for
/// older reports. A title with a subtitle stays refused under
/// [`LAYOUT_COMPONENT`].
pub const AUTOMARGIN_WOULD_PUSH: &str = "automargin_would_push";
/// Legend placement or styling the native legend does not draw.
pub const LEGEND_LAYOUT: &str = "legend_layout";
/// Shown text containing markup, entities, LaTeX or a template.
pub const RICH_TEXT: &str = "rich_text";
/// A font feature (variant, shadow, textcase, unusual weight).
pub const FONT_FEATURE: &str = "font_feature";
/// A scatter feature not drawn yet (fill, error bars, text mode, ...;
/// `stackgroup` on a log axis). Since phase 4 (D4) a `marker.color` or
/// `marker.line.color` array of numbers coloured by a colour scale is
/// drawn; still refused here: a colour scale on `line.color`, a scaled
/// colour that is not an array of numbers (and nulls), and a scale on a
/// trace that calc never runs (legend-only). Also the work limits: more
/// than 100,000 points in a figure, and (phase 4, D9; weights from the
/// phase-4 review, R9) a figure over the weighted drawn-element budget of
/// 100,000 over every trace (a scatter point counts 1, a bar or histogram
/// bin 2, a box 10, a box mean line 4, each drawn box point 1), counted
/// once calc has binned the samples.
pub const TRACE_FEATURE: &str = "trace_feature";
/// `scattermode: group`.
pub const SCATTERMODE: &str = "scattermode";
/// `autotypenumbers: strict`.
pub const AUTOTYPENUMBERS: &str = "autotypenumbers";
/// `separators` other than the default.
pub const SEPARATORS: &str = "separators";
/// Nothing visible to draw (no traces, or all hidden); plotly.js then draws
/// an empty plot area with different defaults.
pub const NO_VISIBLE_DATA: &str = "no_visible_data";
/// A layout component that is not drawn natively (shapes, annotations,
/// images, sliders, updatemenus, ...). Colour bars and the colour axes
/// the traces use left this reason in phase 4 (D4); a `layout.coloraxis*`
/// no trace uses, and `layout.colorscale` in a figure without a colour
/// scale, still give it.
pub const LAYOUT_COMPONENT: &str = "layout_component";

/// A category-axis feature not drawn natively: `categoryorder` by value,
/// `multicategory`, `tickson: 'boundaries'`, category values plotly.js
/// stores oddly (booleans, objects, `Object.prototype` names), or `x0`/`dx`
/// steps on a category axis.
pub const CATEGORY_FEATURE: &str = "category_feature";

/// A date-axis feature not drawn natively: a calendar other than
/// gregorian, `ticklabelmode: 'period'`, `rangebreaks`, a range selector or
/// a visible range slider, dates given as numbers (read in the local time
/// zone), two-digit years (their century depends on the clock), strings
/// that are not dates, `x0`/`dx` steps, `tickformatstops`, a `tickformat`
/// outside the ported subset of d3-time-format, `minallowed` /
/// `maxallowed`, `autorangeoptions` and the partial autorange modes.
pub const DATE_FEATURE: &str = "date_feature";

/// A bar-trace feature not drawn natively: text on the bars, rounded
/// corners (`marker.cornerradius`, `barcornerradius`), `barnorm`, `base`,
/// array `offset` / `width`, per-bar arrays other than a full list of
/// colour strings or (phase 4, D4) a colour-scaled array of numbers in
/// `marker.color`, a colour scale on `marker.line.color`, patterns, error
/// bars and `cliponaxis: false`; bars whose position axis is log.
pub const BAR_FEATURE: &str = "bar_feature";

/// A histogram feature not drawn natively (phase 4, D1): `histogram2d`
/// and `histogram2dcontour`, 2D data arrays, calendars, error bars, text
/// on the bars (`text`, `texttemplate`), rounded corners, a colour scale
/// on `marker.line.color` (since phase 4, D4, a colour scale on
/// `marker.color` is drawn), patterns, per-bar arrays other than a full
/// list of colour strings or colour-scaled numbers in `marker.color` (or a
/// colour list shorter than the drawn bins),
/// `autobinx`/`autobiny` given at all, hidden (`visible: false`) or empty
/// histograms that would join a bin group, histograms of both
/// orientations in one figure, a position axis other than linear, date or
/// category, a size axis other than linear or log, bin `start`/`end` other
/// than finite numbers (date strings on a date axis), bin sizes other than
/// positive numbers (and `M<n>` on a date axis), `null` bin attributes, a
/// `bingroup` named like a generated group, a bin group with no value to
/// bin or no bin size (plotly.js throws), and more than `MAX_HIST_BINS`
/// (5,000) bins in one trace or `MAX_HIST_BINS_TOTAL` (100,000) in all
/// histograms together (phase 4, D9; counted from start, end and size
/// before binning, every month the span touches for month sizes).
pub const HISTOGRAM_FEATURE: &str = "histogram_feature";

/// A feature tag the figure needs is not allowed for this render
/// (`PLOTKILN_NATIVE_DENY`, or a caller that restricted the tags). The
/// detail names the tag and the path that needed it.
pub const TAG_DENIED: &str = "tag_denied";

/// A colour-bar option the native renderer does not draw (phase 4, D4):
/// `xref` / `yref` `'container'`, `ticklabelposition` other than
/// `'outside'`, a title with markup, a horizontal bar above the plot
/// (`yanchor: 'bottom'`, `y >= 1`, its default place) with a title, the
/// placeholder included (plotly.js moves the figure's other titles for
/// it), a horizontal bar with a border or a background of its own (it
/// hides the end labels that cross it), and a horizontal bar's bottom
/// title with no tick labels (plotly.js throws there; refused when drawn).
/// A colour-bar `tickformat` gives [`TICKFORMAT`]; `ticklabelstep` and
/// `labelalias` give [`TICK_LABEL_STYLE`].
pub const COLORBAR: &str = "colorbar";

/// A box-trace feature not drawn natively (phase 4, D2): precomputed
/// statistics (`q1`, `median` and `q3` given), `sizemode: 'sd'`, the
/// `selected` / `unselected` styles, 2D sample arrays and multicategory
/// positions, a box with no value array (positions only, or values from
/// `y0`/`dy`) or with an empty position array, calendars, a
/// `marker.color` that is not a colour string (plotly.js takes it
/// unvalidated as the line colour), `marker.angle` other than 0, a
/// category value axis, a sorted category order over a box without a
/// position array, and on a date position axis a box placed by a name
/// that may or may not be a date, or by the box count.
pub const BOX_FEATURE: &str = "box_feature";

/// A figure past one of the native route's work caps that has no code of
/// its own (phase-4 review, R2 to R5): more than
/// [`MAX_COLORBARS`](crate::native::defaults::MAX_COLORBARS) colour bars,
/// a colour bar longer than 20,000 px (the figure size limit), a colour
/// scale with more than
/// [`MAX_SCALE_STOPS`](crate::native::defaults::MAX_SCALE_STOPS) stops,
/// more than [`MAX_TICKVALS`](crate::native::defaults::MAX_TICKVALS)
/// `tickvals` or `ticktext` on an axis or a colour bar, and (found while
/// laying out) more than [`MAX_TICKS`](crate::native::defaults::MAX_TICKS)
/// ticks on an axis or more than
/// [`MAX_COLORBAR_TICKS`](crate::native::defaults::MAX_COLORBAR_TICKS) on
/// a colour bar (plotly.js's own 1,001 on an axis up to 1,000 px), or more
/// than
/// [`MAX_COLORBAR_TICKS_TOTAL`](crate::native::defaults::MAX_COLORBAR_TICKS_TOTAL)
/// on the figure's colour bars together. The point, bin and drawn-element
/// caps keep their codes (`trace_feature`, `histogram_feature`).
pub const WORK_LIMIT: &str = "work_limit";

/// A count for a refusal detail, compact when huge (phase-4 review, R13):
/// a whole number below 1e15 in full, anything else in exponent form
/// (`1e300`, not 301 digits).
pub(crate) fn count(x: f64) -> String {
    if x.is_finite() && x.abs() < 1e15 && x.fract() == 0.0 {
        format!("{x}")
    } else {
        format!("{x:e}")
    }
}

/// Every gate reason, for docs and the benchmark.
pub const ALL: &[&str] = &[
    TRACE_TYPE,
    SUBPLOT,
    AXIS_TYPE,
    UNSUPPORTED_KEY,
    UNSUPPORTED_VALUE,
    AXIS_RANGE_EXPLICIT,
    AXIS_AUTORANGE_MODE,
    AXIS_CONSTRAINT,
    AXIS_DOMAIN,
    AXIS_POSITION,
    AXIS_EXTRA,
    TICK_LABEL_STYLE,
    TICKFORMAT,
    MARGIN_OPTION,
    AUTOMARGIN_WOULD_PUSH,
    LEGEND_LAYOUT,
    RICH_TEXT,
    FONT_FEATURE,
    TRACE_FEATURE,
    SCATTERMODE,
    AUTOTYPENUMBERS,
    SEPARATORS,
    NO_VISIBLE_DATA,
    LAYOUT_COMPONENT,
    CATEGORY_FEATURE,
    DATE_FEATURE,
    BAR_FEATURE,
    TAG_DENIED,
    HISTOGRAM_FEATURE,
    COLORBAR,
    BOX_FEATURE,
    WORK_LIMIT,
];

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn counts_print_compactly() {
        // phase-4 review, R13: a huge estimate must not print 300 digits
        assert_eq!(count(5000.0), "5000");
        assert_eq!(count(1e300), "1e300");
        assert_eq!(count(2.5), "2.5e0");
        assert_eq!(count(f64::INFINITY), "inf");
    }
}
