//! `PLOTKILN_NATIVE_DENY` (phase 3, D1). One test function, because it sets
//! a process environment variable and tests in a binary run in parallel.

use plotkiln::native::{Tag, TagSet, TAGS};
use plotkiln::{Format, RenderOptions, Renderer, RendererConfig, Route};

#[test]
fn native_deny_list() {
    let opts = RenderOptions {
        format: Format::Svg,
        ..RenderOptions::default()
    };
    let base = r#"{"data": [{"y": [1, 3, 2]}]}"#;
    let mut r = Renderer::new(RendererConfig::default());

    // An unknown name is an options error, so a typo cannot leave a tag on.
    std::env::set_var(plotkiln::router::ENV_NATIVE_DENY, "bar,no_such_tag");
    let err = r.render(base, &opts).unwrap_err();
    assert_eq!(err.kind(), "options", "{err}");
    assert!(err.to_string().contains("no_such_tag"), "{err}");
    assert!(plotkiln::native_features(base, &opts).is_err());

    // Every declared tag name parses, landed or not; denying them all
    // leaves the base native.
    let all: Vec<&str> = Tag::ALL.iter().map(|t| t.as_str()).collect();
    std::env::set_var(plotkiln::router::ENV_NATIVE_DENY, all.join(","));
    assert_eq!(
        plotkiln::router::allowed_tags().unwrap(),
        TagSet::empty(),
        "nothing allowed"
    );
    let out = r.render(base, &opts).unwrap();
    assert_eq!(out.decision.route, Route::Native);

    // Denying nothing allows every landed tag.
    std::env::set_var(plotkiln::router::ENV_NATIVE_DENY, "");
    assert_eq!(
        plotkiln::router::allowed_tags().unwrap(),
        TagSet::from_tags(TAGS)
    );
    std::env::remove_var(plotkiln::router::ENV_NATIVE_DENY);
}
