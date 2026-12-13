//! Decides which renderer draws a figure.
//!
//! There are two routes: the native Rust renderer for the common chart
//! types, and the plotly.js fallback for everything else (see
//! `docs/ARCHITECTURE.md`). The caller asks for a [`RouteRequest`]; the
//! renderer runs the native gate (the defaults pass in [`crate::native`])
//! and records the outcome as a [`Decision`] with a stable reason code.
//!
//! In week 2, `auto` still draws everything with the fallback;
//! `--route native` draws gate-eligible figures natively.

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
    /// Let the router choose. In week 2 this always draws with the fallback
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
    /// `auto`: the figure passed the native gate, but its feature set is
    /// not switched on for `auto` yet.
    pub const AUTO_NATIVE_OFF: &str = "auto_native_off";
    /// `auto`: the figure passed the gate and its feature set is on.
    pub const AUTO_NATIVE: &str = "auto_native";
    /// `auto`: the native renderer failed, so the fallback drew it.
    pub const NATIVE_BAILED: &str = "native_bailed";
    /// `auto` in a build without the fallback: native is the only route.
    pub const NO_FALLBACK: &str = "no_fallback";
}

/// Native feature sets that `auto` sends to the native renderer. Empty in
/// week 2; week 3 adds sets that meet the rule in `docs/plan/week-02.md`.
pub const AUTO_NATIVE_FEATURE_SETS: &[&str] = &[];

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
    /// The native feature set the figure belongs to, when it passed the gate.
    pub feature_set: Option<&'static str>,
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
