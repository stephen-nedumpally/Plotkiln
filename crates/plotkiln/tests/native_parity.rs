//! The native route against the fallback route (phase 2, D9): every figure
//! in `tests/figures/native/` that the gate accepts must render natively
//! without starting the JavaScript engine, and its PNG must be the same
//! bytes as the fallback's (both routes share the rasteriser and the PNG
//! encoder, so equal bytes means equal pixels).
//!
//! `bench/native_diff.py` checks the same figures anchor by anchor against
//! plotly.js's internal state and can also run the proxy corpus and the
//! plotly.js mocks.

#![cfg(feature = "fallback")]

use plotkiln::{Format, RenderOptions, Renderer, RendererConfig, Route, RouteRequest};

/// Figures the gate is expected to refuse, with the reason.
const EXPECTED_INELIGIBLE: &[(&str, &str)] = &[
    // exponentformat 'B' past 1e15 writes 1×10<sup>15</sup>; the gate cannot
    // foresee it, so the figure has no rich_text tag and layout refuses it
    ("huge_values", "tick_label_style"),
];

#[test]
fn native_png_is_identical_to_the_fallback_png() {
    let dir = format!("{}/tests/figures/native", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    names.sort();
    assert!(names.len() >= 40, "{} figures in {dir}", names.len());

    let mut native = Renderer::new(RendererConfig::default());
    let mut fallback = Renderer::new(RendererConfig::default());
    let opts = |route| RenderOptions {
        format: Format::Png,
        route,
        ..RenderOptions::default()
    };
    let mut failures = Vec::new();
    let mut compared = 0;
    for path in &names {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let json = std::fs::read_to_string(path).unwrap();
        let expected_reason = EXPECTED_INELIGIBLE
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, r)| *r);
        let got = native.render(&json, &opts(RouteRequest::Native));
        match (got, expected_reason) {
            (Err(plotkiln::Error::NotEligible { reason, .. }), Some(r)) if reason == r => continue,
            (Err(e), _) => {
                failures.push(format!("{name}: native failed: {e}"));
                continue;
            }
            (Ok(_), Some(r)) => {
                failures.push(format!("{name}: expected not eligible ({r}), rendered"));
                continue;
            }
            (Ok(n), None) => {
                assert_eq!(n.decision.route, Route::Native);
                let f = fallback
                    .render(&json, &opts(RouteRequest::Fallback))
                    .unwrap_or_else(|e| panic!("{name}: fallback failed: {e}"));
                compared += 1;
                if n.bytes != f.bytes {
                    failures.push(format!("{name}: PNG differs from the fallback"));
                }
            }
        }
    }
    assert!(
        !native.engine_created(),
        "the native route started the JavaScript engine"
    );
    assert!(
        failures.is_empty(),
        "{compared} compared:\n{}",
        failures.join("\n")
    );
    assert!(compared >= 40, "only {compared} figures compared");
}
