//! Decides which renderer draws a figure.
//!
//! The finished design has two routes: the native Rust renderer for the
//! common chart types, and the plotly.js fallback for everything else (see
//! `docs/ARCHITECTURE.md`). Week 1 has only the fallback, so every
//! supported figure goes there; the router already records the trace types
//! and the reason, so the benchmark can report the native share from week 2
//! on without changing its format.

use serde_json::Value;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    /// Drawn by plotly.js in QuickJS.
    Fallback,
    /// Drawn by the native Rust renderer (from week 2).
    Native,
}

/// The router's decision and the facts behind it.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Decision {
    /// Which renderer draws the figure.
    pub route: Route,
    /// Distinct trace types in the figure, in first-seen order.
    pub trace_types: Vec<String>,
    /// Human-readable reason for the route.
    pub reason: String,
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

/// Routes a figure, or says which of its trace types no route can draw.
pub fn decide(figure: &Value) -> Result<Decision, Vec<String>> {
    let types = trace_types(figure);
    let missing: Vec<String> = types
        .iter()
        .filter(|t| !FALLBACK_TRACES.contains(&t.as_str()))
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    Ok(Decision {
        route: Route::Fallback,
        trace_types: types,
        reason: "native renderer not built yet (week 1)".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_type_is_scatter() {
        let fig = json!({"data": [{"y": [1, 2]}, {"type": "bar"}, {"type": "scatter"}]});
        assert_eq!(trace_types(&fig), vec!["scatter", "bar"]);
        assert_eq!(decide(&fig).unwrap().route, Route::Fallback);
    }

    #[test]
    fn rejects_webgl_and_maps() {
        let fig = json!({"data": [{"type": "scattergl"}, {"type": "scattermap"}, {"type": "bar"}]});
        assert_eq!(decide(&fig).unwrap_err(), vec!["scattergl", "scattermap"]);
    }

    #[test]
    fn empty_figure_is_fine() {
        assert!(decide(&json!({})).is_ok());
    }
}
