//! Decides which renderer draws a figure.
//!
//! There are two routes: the native Rust renderer for the common chart
//! types, and the plotly.js fallback for everything else (see
//! `docs/ARCHITECTURE.md`). The caller asks for a [`RouteRequest`]; the
//! renderer runs the native gate (the defaults pass in [`crate::native`])
//! and records the outcome as a [`Decision`] with a stable reason code.
//!
//! `--route native` draws every gate-eligible figure natively. Since
//! phase 3 (D11), `auto` draws a gate-eligible figure natively when every
//! one of its feature tags is in [`AUTO_NATIVE_TAGS`], and with the
//! fallback otherwise.

use serde_json::Value;

use crate::native::tags::{self, Tag, TagSet};

/// Trace types compiled into the fallback bundle (`js/build.sh`, TRACES).
pub const FALLBACK_TRACES: &[&str] = &[
    "bar",
    "barpolar",
    "box",
    "candlestick",
    "carpet",
    "contour",
    "contourcarpet",
    "funnel",
    "funnelarea",
    "heatmap",
    "histogram",
    "histogram2d",
    "histogram2dcontour",
    "icicle",
    "image",
    "indicator",
    "ohlc",
    "parcats",
    "pie",
    "quiver",
    "sankey",
    "scatter",
    "scattercarpet",
    "scatterpolar",
    "scattersmith",
    "scatterternary",
    "sunburst",
    "table",
    "treemap",
    "violin",
    "waterfall",
];

/// Which renderer handled a figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    /// Drawn by plotly.js in QuickJS.
    Fallback,
    /// Drawn by the native Rust renderer.
    Native,
}

impl Route {
    /// Lowercase name, as in reports.
    pub fn as_str(self) -> &'static str {
        match self {
            Route::Fallback => "fallback",
            Route::Native => "native",
        }
    }
}

/// Which route the caller asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RouteRequest {
    /// Let the router choose. In phase 2 this always draws with the fallback
    /// (no native feature set is switched on for `auto` yet), but the native
    /// gate still runs so reports can say which figures would qualify.
    #[default]
    Auto,
    /// Use the native renderer or fail with `not_eligible`.
    Native,
    /// Use plotly.js in QuickJS.
    Fallback,
}

impl RouteRequest {
    /// Lowercase name, as in reports.
    pub fn as_str(self) -> &'static str {
        match self {
            RouteRequest::Auto => "auto",
            RouteRequest::Native => "native",
            RouteRequest::Fallback => "fallback",
        }
    }

    /// Reads `PLOTKILN_ROUTE` (`auto`, `native` or `fallback`). The variable
    /// only changes what `auto` means, so it works as a kill switch
    /// (`PLOTKILN_ROUTE=fallback`) without overriding an explicit request.
    /// Unset, empty or `auto` gives `None`; any other value is an error.
    pub fn from_env() -> Result<Option<RouteRequest>, crate::Error> {
        match std::env::var(ENV_ROUTE) {
            Ok(v) if v.is_empty() => Ok(None),
            Ok(v) => match v.parse::<RouteRequest>() {
                Ok(RouteRequest::Auto) => Ok(None),
                Ok(r) => Ok(Some(r)),
                Err(_) => Err(crate::Error::Options(format!(
                    "{ENV_ROUTE} must be auto, native or fallback, got '{v}'"
                ))),
            },
            Err(_) => Ok(None),
        }
    }
}

/// Environment variable that decides what `auto` means.
pub const ENV_ROUTE: &str = "PLOTKILN_ROUTE";

/// Environment variable with a comma-separated list of native feature tags
/// ([`crate::native::Tag`] names) the native gate refuses on every route,
/// with reason `tag_denied`. Under `auto` those figures go to the fallback.
/// A finer kill switch than `PLOTKILN_ROUTE=fallback`.
pub const ENV_NATIVE_DENY: &str = "PLOTKILN_NATIVE_DENY";

/// The tags the native gate may admit for this process: every landed tag
/// minus those listed in [`ENV_NATIVE_DENY`]. An unknown tag name there is
/// an options error, so a typo cannot silently leave a tag on.
pub fn allowed_tags() -> Result<TagSet, crate::Error> {
    let landed = TagSet::landed();
    match std::env::var(ENV_NATIVE_DENY) {
        Ok(v) => match tags::parse_list(&v) {
            Ok(deny) => Ok(landed.difference(deny)),
            Err(e) => Err(crate::Error::Options(format!("{ENV_NATIVE_DENY}: {e}"))),
        },
        Err(_) => Ok(landed),
    }
}

impl std::str::FromStr for RouteRequest {
    type Err = crate::Error;
    fn from_str(s: &str) -> Result<Self, crate::Error> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Ok(RouteRequest::Auto),
            "native" => Ok(RouteRequest::Native),
            "fallback" => Ok(RouteRequest::Fallback),
            _ => Err(crate::Error::Options(format!(
                "unknown route '{s}' (auto, native, fallback)"
            ))),
        }
    }
}

impl std::fmt::Display for RouteRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Route reason codes that are not gate reasons. Gate reasons (why a figure
/// cannot go native) are in [`crate::native::reason`]. Every code is a
/// stable snake_case string; reports and the benchmark group by it.
pub mod reason {
    /// The caller asked for this route explicitly.
    pub const REQUESTED: &str = "requested";
    /// `auto` was resolved by the `PLOTKILN_ROUTE` environment variable.
    pub const ENV: &str = "env";
    /// `auto`: the figure passed the native gate, but one or more of its
    /// feature tags is not approved for `auto` yet. The route detail lists
    /// those tags, comma-separated.
    pub const AUTO_NATIVE_OFF: &str = "auto_native_off";
    /// `auto`: the figure passed the gate and every one of its feature tags
    /// is approved (the phase-2 base, with no tags, is approved).
    pub const AUTO_NATIVE: &str = "auto_native";
    /// `auto`: the native renderer failed, so the fallback drew it.
    pub const NATIVE_BAILED: &str = "native_bailed";
    /// `auto` in a build without the fallback: native is the only route.
    pub const NO_FALLBACK: &str = "no_fallback";
    /// The native render ran past its time limit (phase 4, D9): `auto` drew
    /// the figure with the fallback, and `--route native` fails with error
    /// kind `native` and a message that starts with this code.
    pub const NATIVE_DEADLINE: &str = "native_deadline";
    /// `auto`: the native port reached a point where plotly.js throws for
    /// this figure (phase-4 review, R7: `setScale`'s "Something went wrong
    /// with axis scaling" on a main axis or a colour bar's axis), so the
    /// fallback ran, and it fails with plotly.js's own error (kind
    /// `plotly`). Seen in a report only if a later plotly.js stops
    /// throwing there.
    pub const PLOTLY_THROWS: &str = "plotly_throws";
}

/// Feature tags approved for `auto`: a figure that passed the native gate
/// goes native under `auto` when every one of its tags is listed here. A
/// figure with no tags (the phase-2 base) is always approved. A tag is added
/// only when it meets the rule in `docs/plan/phase-03.md` ("Decisions",
/// item 1), measured in `bench/results/`.
///
/// Approved in phase 3 (D11, `bench/results/phase3/approvals.md`): every
/// tag but `marker_style` and `line_shape`, which had too few figures
/// with a reference picture (5 each; the rule asks for 10).
///
/// Phase 4 (D12, 2026-12-14, `bench/results/phase4/approvals.md` and
/// `approvals.json`, with the rule as `docs/plan/phase-04.md` D6 and its
/// build review left it) adds `marker_style`, `log_axis`, `histogram`,
/// `colorscale`, `colorbar` (these two approved only together) and `box`.
/// Not approved: `line_shape` (9 evidence sources of 10) and
/// `margin_title` (evidence from one corpus only). In [`Tag::ALL`] order.
pub const AUTO_NATIVE_TAGS: &[Tag] = &[
    Tag::RichText,
    Tag::AxisRange,
    Tag::CategoryAxis,
    Tag::DateAxis,
    Tag::Bar,
    Tag::MarkerStyle,
    Tag::Fill,
    Tag::LegendPosition,
    Tag::LogAxis,
    Tag::Histogram,
    Tag::Colorscale,
    Tag::Colorbar,
    Tag::Box,
];

/// Deprecated since phase 3: feature-set names `auto` sends native. Only the
/// base, `scatter_linear`, is on; routing now goes by [`AUTO_NATIVE_TAGS`].
pub const AUTO_NATIVE_FEATURE_SETS: &[&str] = &[crate::native::model::FEATURE_SCATTER_LINEAR];

/// The tags of `features` not approved for `auto` (empty when `auto` may
/// draw the figure natively).
pub fn unapproved(features: TagSet) -> TagSet {
    features.difference(TagSet::from_tags(AUTO_NATIVE_TAGS))
}

/// The router's decision and the facts behind it.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Decision {
    /// Which renderer drew the figure.
    pub route: Route,
    /// What the caller asked for.
    pub requested: RouteRequest,
    /// Distinct trace types in the figure, in first-seen order.
    pub trace_types: Vec<String>,
    /// Stable code: one of [`reason`] or a gate reason from
    /// [`crate::native::reason`].
    pub reason: &'static str,
    /// What triggered a gate reason (an attribute path), or the native
    /// error for `native_bailed`.
    pub detail: Option<String>,
    /// Deprecated: the native feature-set name (`scatter_linear` or
    /// `tagged`), when the figure passed the gate. Read `features`.
    pub feature_set: Option<&'static str>,
    /// The figure's native feature tags when it passed the gate (empty for
    /// the phase-2 base); `None` when the gate refused it or did not run.
    pub features: Option<TagSet>,
}

/// Distinct trace types of a figure. A trace with no `type` is a scatter, as
/// in plotly.js.
pub fn trace_types(figure: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(data) = figure.get("data").and_then(Value::as_array) {
        for trace in data {
            let t = trace
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("scatter")
                .to_string();
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

/// Trace types of `figure` that no route in this build can draw: types
/// missing from the fallback bundle (WebGL, maps, geo). Empty when every
/// trace can be drawn by some route.
pub fn undrawable(types: &[String]) -> Vec<String> {
    types
        .iter()
        .filter(|t| !FALLBACK_TRACES.contains(&t.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_type_is_scatter() {
        let fig = json!({"data": [{"y": [1, 2]}, {"type": "bar"}, {"type": "scatter"}]});
        assert_eq!(trace_types(&fig), vec!["scatter", "bar"]);
        assert!(undrawable(&trace_types(&fig)).is_empty());
    }

    #[test]
    fn rejects_webgl_and_maps() {
        let fig = json!({"data": [{"type": "scattergl"}, {"type": "scattermap"}, {"type": "bar"}]});
        assert_eq!(
            undrawable(&trace_types(&fig)),
            vec!["scattergl", "scattermap"]
        );
    }

    #[test]
    fn empty_figure_is_fine() {
        assert!(undrawable(&trace_types(&json!({}))).is_empty());
    }

    #[test]
    fn parses_route_requests() {
        assert_eq!(
            "Native".parse::<RouteRequest>().unwrap(),
            RouteRequest::Native
        );
        assert!("gpu".parse::<RouteRequest>().is_err());
        assert_eq!(RouteRequest::default().as_str(), "auto");
    }
}
