//! End-to-end tests: figure JSON in, SVG / PNG / PDF out, through the
//! fallback engine. Figures live in `tests/figures/` at the repository root.

use plotkiln::{Format, RenderOptions, Renderer, RendererConfig, Route, RouteRequest};

fn figure(name: &str) -> String {
    let path = format!("{}/../../tests/figures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "not a PNG");
    let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
    (w, h)
}

fn opts(format: Format) -> RenderOptions {
    RenderOptions {
        format,
        ..RenderOptions::default()
    }
}

#[test]
fn smoke_figures_render_to_png_with_expected_sizes() {
    let mut r = Renderer::new(RendererConfig::default());
    for (name, size) in [
        ("scatter.json", (700, 500)),
        ("bar.json", (400, 300)),
        ("pie.json", (700, 500)),
        ("heatmap.json", (700, 500)),
        ("typed_array.json", (700, 500)),
        ("mime_bundle.json", (700, 500)),
    ] {
        let out = r
            .render(&figure(name), &opts(Format::Png))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(png_size(&out.bytes), size, "{name}");
        assert_eq!(out.format, Format::Png);
    }
}

#[test]
fn engine_is_reused_and_state_does_not_leak() {
    let mut r = Renderer::new(RendererConfig::default());
    let a1 = r.render(&figure("bar.json"), &opts(Format::Svg)).unwrap();
    let _ = r
        .render(&figure("heatmap.json"), &opts(Format::Svg))
        .unwrap();
    let a2 = r.render(&figure("bar.json"), &opts(Format::Svg)).unwrap();
    // plotly.js gives each plot a random uid (used in defs and clip-path ids);
    // replace it before comparing.
    let strip = |b: &[u8]| {
        let s = String::from_utf8(b.to_vec()).unwrap();
        let start = s.find("id=\"defs-").expect("defs id") + "id=\"defs-".len();
        let uid: String = s[start..].chars().take_while(|c| *c != '"').collect();
        s.replace(&uid, "UID")
    };
    assert_eq!(strip(&a1.bytes), strip(&a2.bytes));
}

#[test]
fn svg_and_pdf_outputs() {
    let mut r = Renderer::new(RendererConfig::default());
    let svg = r
        .render(&figure("scatter.json"), &opts(Format::Svg))
        .unwrap();
    let text = std::str::from_utf8(&svg.bytes).unwrap();
    assert!(text.starts_with("<svg"), "{}", &text[..40.min(text.len())]);
    assert!(text.contains("Scatter smoke test"));
    let pdf = r
        .render(&figure("scatter.json"), &opts(Format::Pdf))
        .unwrap();
    assert!(pdf.bytes.starts_with(b"%PDF-"));
}

#[test]
fn scale_and_explicit_size() {
    let mut r = Renderer::new(RendererConfig::default());
    let out = r
        .render(
            &figure("pie.json"),
            &RenderOptions {
                format: Format::Png,
                width: Some(300.0),
                height: Some(200.0),
                scale: 2.0,
                ..RenderOptions::default()
            },
        )
        .unwrap();
    assert_eq!(png_size(&out.bytes), (600, 400));
}

#[test]
fn errors_have_stable_kinds() {
    let mut r = Renderer::new(RendererConfig::default());
    let kind =
        |r: &mut Renderer, json: &str, o: RenderOptions| r.render(json, &o).unwrap_err().kind();
    assert_eq!(
        kind(&mut r, &figure("unsupported_gl.json"), opts(Format::Png)),
        "unsupported"
    );
    assert_eq!(kind(&mut r, "{not json", opts(Format::Png)), "figure");
    assert_eq!(kind(&mut r, "[1,2]", opts(Format::Png)), "figure");
    let bad_size = RenderOptions {
        width: Some(5.0),
        ..opts(Format::Png)
    };
    assert_eq!(kind(&mut r, &figure("bar.json"), bad_size), "options");
    let huge = RenderOptions {
        width: Some(20_000.0),
        height: Some(20_000.0),
        scale: 4.0,
        ..opts(Format::Png)
    };
    assert_eq!(kind(&mut r, &figure("bar.json"), huge), "options");
    // the engine still works after errors
    assert!(r.render(&figure("bar.json"), &opts(Format::Png)).is_ok());
}

#[test]
fn empty_figure_renders() {
    let mut r = Renderer::new(RendererConfig::default());
    let out = r
        .render(r#"{"data":[],"layout":{}}"#, &opts(Format::Png))
        .unwrap();
    assert_eq!(png_size(&out.bytes), (700, 500));
}

#[test]
fn same_figure_gives_identical_svg() {
    // Math.random is re-seeded for every render, so plotly.js's random ids
    // and therefore the whole SVG are the same each time.
    let mut r = Renderer::new(RendererConfig::default());
    let a = r
        .render(&figure("scatter.json"), &opts(Format::Svg))
        .unwrap();
    let _ = r.render(&figure("bar.json"), &opts(Format::Svg)).unwrap();
    let b = r
        .render(&figure("scatter.json"), &opts(Format::Svg))
        .unwrap();
    assert_eq!(a.bytes, b.bytes);
}

#[test]
fn unsafe_link_protocols_are_removed() {
    // plotly.js drops links whose protocol is not http, https or mailto;
    // that check reads a.protocol from the DOM, which the shim provides.
    let fig = r#"{"data":[],"layout":{"annotations":[
        {"text":"<a href=\"javascript:alert(1)\">bad</a>","x":0,"y":0,"showarrow":false},
        {"text":"<a href=\" JAVA\tSCRIPT:alert(2)\">bad2</a>","x":1,"y":0,"showarrow":false},
        {"text":"<a href=\"https://example.com/\">good</a>","x":0,"y":1,"showarrow":false}]}}"#;
    let mut r = Renderer::new(RendererConfig::default());
    let svg = String::from_utf8(r.render(fig, &opts(Format::Svg)).unwrap().bytes).unwrap();
    assert!(
        !svg.to_ascii_lowercase().contains("script:"),
        "unsafe href kept"
    );
    assert!(svg.contains("https://example.com/"), "safe href dropped");
}

#[test]
fn text_decoration_and_preserved_spaces_are_serialised() {
    let fig = r#"{"data":[],"layout":{"title":{"text":"a  b","font":{"lineposition":"under"}}}}"#;
    let mut r = Renderer::new(RendererConfig::default());
    let svg = String::from_utf8(r.render(fig, &opts(Format::Svg)).unwrap().bytes).unwrap();
    assert!(
        svg.contains("text-decoration: underline"),
        "no text-decoration shorthand"
    );
    assert!(
        svg.contains("xml:space=\"preserve\""),
        "no xml:space on text"
    );
}

#[test]
fn route_native_rejects_ineligible_figures_without_loading_the_engine() {
    let mut r = Renderer::new(RendererConfig::default());
    let native = RenderOptions {
        route: RouteRequest::Native,
        ..opts(Format::Svg)
    };
    let err = r.render(&figure("heatmap.json"), &native).unwrap_err();
    assert_eq!(err.kind(), "not_eligible");
    match err {
        plotkiln::Error::NotEligible { reason, .. } => assert_eq!(reason, "trace_type"),
        other => panic!("unexpected {other:?}"),
    }
    assert!(!r.engine_created());
}

#[test]
fn auto_records_the_gate_reason_and_draws_with_the_fallback() {
    let mut r = Renderer::new(RendererConfig::default());
    let out = r
        .render(&figure("heatmap.json"), &opts(Format::Svg))
        .unwrap();
    assert_eq!(out.decision.route, Route::Fallback);
    assert_eq!(out.decision.requested, RouteRequest::Auto);
    assert_eq!(out.decision.reason, "trace_type");
    assert!(out.timings.engine_load.is_some());
    assert!(r.engine_created());
    // the second fallback figure reuses the engine
    let again = r
        .render(&figure("heatmap.json"), &opts(Format::Svg))
        .unwrap();
    assert!(again.timings.engine_load.is_none());
    let forced = RenderOptions {
        route: RouteRequest::Fallback,
        ..opts(Format::Svg)
    };
    let out = r.render(&figure("bar.json"), &forced).unwrap();
    assert_eq!(out.decision.reason, "requested");
    assert!(out.timings.defaults.is_none());
}

#[test]
fn auto_draws_the_untagged_base_natively_without_the_engine() {
    // Phase 3, D1: the phase-2 base (no feature tags) is approved for auto.
    let mut r = Renderer::new(RendererConfig::default());
    let fig = r#"{"data": [{"y": [1, 3, 2]}]}"#;
    let out = r.render(fig, &opts(Format::Svg)).unwrap();
    assert_eq!(out.decision.route, Route::Native);
    assert_eq!(out.decision.reason, "auto_native");
    assert_eq!(out.decision.detail, None);
    assert_eq!(
        out.decision.features,
        Some(plotkiln::native::TagSet::empty())
    );
    assert_eq!(out.decision.feature_set, Some("scatter_linear"));
    assert!(!r.engine_created());
    // the gate-only entry points agree
    let o = opts(Format::Svg);
    assert!(plotkiln::native_features(fig, &o).unwrap().is_empty());
    assert_eq!(
        plotkiln::native_eligibility(fig, &o).unwrap(),
        "scatter_linear"
    );
    // a refused figure has no tags
    let out = r.render(&figure("bar.json"), &o).unwrap();
    assert_eq!(out.decision.features, None);
}

#[test]
fn auto_routes_by_approved_tags() {
    // Phase 3, D11: tags approved in router::AUTO_NATIVE_TAGS go native
    // under auto; a figure with an unapproved tag goes to the fallback and
    // the report names the tag. Phase 4, D12 approved `marker_style`, so
    // the unapproved example is now `line_shape`.
    let mut r = Renderer::new(RendererConfig::default());
    let o = opts(Format::Svg);
    let bars = r#"{"data": [{"type": "bar", "x": ["a", "b"], "y": [1, 2]}]}"#;
    let out = r.render(bars, &o).unwrap();
    assert_eq!(out.decision.route, Route::Native);
    assert_eq!(out.decision.reason, "auto_native");
    assert!(!r.engine_created());
    let stars = r#"{"data": [{"y": [1, 3, 2], "mode": "markers", "marker": {"symbol": "star"}}]}"#;
    let out = r.render(stars, &o).unwrap();
    assert_eq!(out.decision.route, Route::Native);
    assert_eq!(out.decision.reason, "auto_native");
    let spline = r#"{"data": [{"y": [1, 3, 2], "line": {"shape": "spline"}}]}"#;
    let out = r.render(spline, &o).unwrap();
    assert_eq!(out.decision.route, Route::Fallback);
    assert_eq!(out.decision.reason, "auto_native_off");
    assert_eq!(out.decision.detail.as_deref(), Some("line_shape"));
}

#[test]
fn recycled_engine_renders_the_same_figure() {
    // batch --engine-recycle-mb drops a worker's engine and lets the next
    // fallback figure start a new one; the output must not change.
    let mut r = Renderer::new(RendererConfig::default());
    assert_eq!(
        r.engine_heap(),
        None,
        "no engine before the first fallback figure"
    );
    let before = r.render(&figure("bar.json"), &opts(Format::Png)).unwrap();
    let heap = r
        .engine_heap()
        .expect("the engine exists after a fallback figure");
    assert!(
        heap > 1_000_000,
        "plotly.js alone is several MB on the heap, got {heap}"
    );
    r.collect_garbage();
    r.recycle_engine();
    assert_eq!(r.engine_heap(), None);
    let after = r.render(&figure("bar.json"), &opts(Format::Png)).unwrap();
    assert!(
        after.timings.engine_load.is_some(),
        "a new engine was created"
    );
    assert_eq!(before.bytes, after.bytes);
}

#[test]
fn native_deadline_falls_back_under_auto_and_fails_under_native() {
    // Phase 4, D9: past the native deadline, `auto` draws the figure with
    // the fallback and records `native_deadline`; `--route native` fails
    // with error kind `native` and a message that starts with the code.
    let mut r = Renderer::new(RendererConfig::default());
    r.set_native_deadline(std::time::Duration::ZERO);
    let fig = r#"{"data": [{"y": [1, 3, 2]}]}"#;
    let out = r.render(fig, &opts(Format::Svg)).unwrap();
    assert_eq!(out.decision.route, Route::Fallback);
    assert_eq!(out.decision.reason, "native_deadline");
    assert!(
        out.decision.features.is_some(),
        "a deadline is not a refusal"
    );
    let native = RenderOptions {
        route: RouteRequest::Native,
        ..opts(Format::Svg)
    };
    let hist = r#"{"data": [{"type": "histogram", "x": [1, 2, 2, 3]}]}"#;
    let err = r.render(hist, &native).unwrap_err();
    assert_eq!(err.kind(), "native", "{err}");
    match &err {
        plotkiln::Error::Native(m) => assert!(m.starts_with("native_deadline"), "{m}"),
        other => panic!("unexpected {other:?}"),
    }
    // with the default limit the same figure draws natively
    r.set_native_deadline(plotkiln::native::deadline::NATIVE_DEADLINE);
    let out = r.render(hist, &native).unwrap();
    assert_eq!(out.decision.route, Route::Native);
}

#[test]
fn a_figure_plotly_js_throws_on_fails_with_its_error_on_both_routes() {
    // Phase-4 review, R7/Q2: plotly.js's setScale throws "Something went
    // wrong with axis scaling" when the plot area has a negative length.
    // The native route ports the throw as a failure, so `auto` falls back
    // and gets plotly.js's own error (kind `plotly`), and `--route native`
    // fails with the same message.
    let fig = r#"{"data": [{"y": [1, 2]}], "layout": {"title": {"text":
        "A<br>B<br>C<br>D<br>E<br>F", "automargin": true, "font": {"size": 40}},
        "height": 300}}"#;
    let mut r = Renderer::new(RendererConfig::default());
    let native = RenderOptions {
        route: RouteRequest::Native,
        ..opts(Format::Svg)
    };
    let err = r.render(fig, &native).unwrap_err();
    assert_eq!(err.kind(), "plotly", "{err}");
    assert!(
        err.to_string()
            .contains("Something went wrong with axis scaling"),
        "{err}"
    );
    let err = r.render(fig, &opts(Format::Svg)).unwrap_err();
    assert_eq!(err.kind(), "plotly", "{err}");
    assert!(
        err.to_string()
            .contains("Something went wrong with axis scaling"),
        "{err}"
    );
}

#[test]
fn work_caps_refuse_before_drawing() {
    // Phase-4 review, R2-R5 and R8: gate caps with reason `work_limit`, and
    // a colour range that is not finite refused before layout.
    let mut r = Renderer::new(RendererConfig::default());
    let native = RenderOptions {
        route: RouteRequest::Native,
        ..opts(Format::Svg)
    };
    let reason_of = |r: &mut Renderer, fig: &str| match r.render(fig, &native) {
        Err(plotkiln::Error::NotEligible { reason, detail }) => (reason, detail),
        other => panic!("expected a refusal, got {:?}", other.map(|o| o.decision)),
    };
    let tickvals: Vec<usize> = (0..1001).collect();
    let fig = format!(
        r#"{{"data": [{{"y": [1, 2]}}], "layout": {{"xaxis": {{"tickvals": {tickvals:?}}}}}}}"#
    );
    let (reason, detail) = reason_of(&mut r, &fig);
    assert_eq!(reason, "work_limit", "{detail}");
    let stops: Vec<(f64, &str)> = (0..257).map(|i| (i as f64 / 256.0, "red")).collect();
    let stops: Vec<String> = stops
        .iter()
        .map(|(o, c)| format!("[{o}, \"{c}\"]"))
        .collect();
    let fig = format!(
        r#"{{"data": [{{"y": [1, 2], "mode": "markers", "marker": {{"color": [1, 2],
            "colorscale": [{}]}}}}]}}"#,
        stops.join(",")
    );
    let (reason, detail) = reason_of(&mut r, &fig);
    assert_eq!(reason, "work_limit", "{detail}");
    let bars: Vec<String> = (0..21)
        .map(|_| {
            r#"{"y": [1, 2], "mode": "markers", "marker": {"color": [1, 2], "showscale": true}}"#
                .to_string()
        })
        .collect();
    let fig = format!(
        r#"{{"data": [{}], "layout": {{"showlegend": false}}}}"#,
        bars.join(",")
    );
    let (reason, detail) = reason_of(&mut r, &fig);
    assert_eq!(reason, "work_limit", "{detail}");
    assert!(detail.contains("21 colour bars"), "{detail}");
    // a colour bar longer than 1,000 px with a tiny dtick gets more ticks
    // than plotly.js's 1,001 on a shorter one
    let fig = r#"{"data": [{"y": [1, 2], "mode": "markers", "marker": {"color": [1, 2],
        "showscale": true, "colorbar": {"len": 2000, "lenmode": "pixels",
        "dtick": 0.0001}}}]}"#;
    let (reason, detail) = reason_of(&mut r, fig);
    assert_eq!(reason, "work_limit", "{detail}");
    assert!(detail.contains("(most 1001)"), "{detail}");
    // four bars at 1,001 ticks each are over the total of 3,003
    let bar = r#"{"y": [1, 2], "mode": "markers", "marker": {"color": [0, 1],
        "showscale": true, "colorbar": {"len": 900, "lenmode": "pixels", "dtick": 0.001}}}"#;
    let fig = format!(
        r#"{{"data": [{}], "layout": {{"showlegend": false, "height": 1000}}}}"#,
        [bar; 4].join(",")
    );
    let (reason, detail) = reason_of(&mut r, &fig);
    assert_eq!(reason, "work_limit", "{detail}");
    assert!(detail.contains("3003 ticks together"), "{detail}");
    let fig = r#"{"data": [{"y": [1, 2], "mode": "markers", "marker": {"color": [1, 2],
        "cmin": -1e308, "cmax": 1e308}}]}"#;
    let (reason, detail) = reason_of(&mut r, fig);
    assert_eq!(reason, "unsupported_value", "{detail}");
    assert!(detail.contains("colour range not finite"), "{detail}");
}
