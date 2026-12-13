//! Types shared by the layout steps: plot-area size, axis scaling, autorange
//! extremes and margin pushes. Field names follow plotly.js
//! (`fullLayout._size`, `ax._m`, `ax._b`, `ax._extremes`, `Plots.autoMargin`
//! options) so ported code reads like its source.

/// `fullLayout._size`: margins and the plot area, in px.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Left margin.
    pub l: f64,
    /// Right margin.
    pub r: f64,
    /// Top margin.
    pub t: f64,
    /// Bottom margin.
    pub b: f64,
    /// Plot-area width (`width - l - r`).
    pub w: f64,
    /// Plot-area height (`height - t - b`).
    pub h: f64,
    /// `margin.pad` (always 0 on the native route).
    pub p: f64,
}

/// One entry of `ax._extremes.min` / `.max` (`findExtremes` in
/// src/plots/cartesian/autorange.js): a data value and the pixels it needs
/// beyond it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    /// Data value (linearised).
    pub val: f64,
    /// Padding in px.
    pub pad: f64,
    /// `extrapad`: the 5% padding applies (`padded` option).
    pub extrapad: bool,
}

/// `ax._extremes` for one trace and one axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extremes {
    /// `min` list.
    pub min: Vec<Bound>,
    /// `max` list.
    pub max: Vec<Bound>,
}

/// A linear axis after `setScale`: `l2p(v) = m * v + b` gives px inside the
/// plot area (from its left or top edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisGeom {
    /// `'x'` or `'y'`.
    pub letter: char,
    /// `ax.range` after autorange (`[start, end]`; reversed when start > end).
    pub range: [f64; 2],
    /// `ax._length`: plot-area width (x) or height (y).
    pub length: f64,
    /// `ax._offset`: plot-area left (x) or top (y) in the figure.
    pub offset: f64,
    /// `ax._m`.
    pub m: f64,
    /// `ax._b`.
    pub b: f64,
}

impl AxisGeom {
    /// Port of `setScale` in src/plots/cartesian/set_convert.js for a
    /// linear axis on a plot area of `size`.
    pub fn new(letter: char, range: [f64; 2], size: &Size) -> AxisGeom {
        let (length, offset) = if letter == 'x' {
            (size.w, size.l)
        } else {
            (size.h, size.t)
        };
        let (m, b) = if letter == 'x' {
            let m = length / (range[1] - range[0]);
            (m, -m * range[0])
        } else {
            let m = length / (range[0] - range[1]);
            (m, -m * range[1])
        };
        AxisGeom {
            letter,
            range,
            length,
            offset,
            m,
            b,
        }
    }

    /// `ax.l2p` / `c2p` for a linear axis: px inside the plot area.
    pub fn l2p(&self, v: f64) -> f64 {
        self.b + self.m * v
    }

    /// `ax.p2l`.
    pub fn p2l(&self, px: f64) -> f64 {
        (px - self.b) / self.m
    }
}

/// The options of one `Plots.autoMargin(gd, id, o)` call: a component that
/// needs room at fraction `x` / `y` of the plot area, `l`/`r`/`t`/`b` px
/// beyond that point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    /// Fraction of the plot width the push is anchored at.
    pub x: f64,
    /// Fraction of the plot height.
    pub y: f64,
    /// px needed to the left of `x`.
    pub l: f64,
    /// px needed to the right of `x`.
    pub r: f64,
    /// px needed above `y`.
    pub t: f64,
    /// px needed below `y`.
    pub b: f64,
}
