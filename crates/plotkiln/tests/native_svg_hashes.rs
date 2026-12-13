//! The native SVG must not change unless a change means to change it
//! (phase 3, D0). Every figure in `tests/figures/native/`, the proxy corpus
//! (`bench/corpus/proxy/`) and the realistic corpus
//! (`bench/corpus/realistic/`, added at D2) that renders natively has the hash of its
//! SVG recorded in `tests/data/native_svg_hashes.json`, together with the
//! feature tags it uses.
//!
//! A refactor must keep every hash. A change that means to change output
//! regenerates the file with `PLOTKILN_BLESS=1 cargo test --release
//! --test native_svg_hashes` and says why in its commit message; the diff
//! of the JSON file shows which figures changed.
//!
//! The same file pins the feature tags of each figure (phase 3, D1): every
//! golden lists the tags it is expected to carry, so a feature cannot be
//! admitted untagged without this test failing. Two more tests hold the gate
//! to its tags: with no tags allowed it accepts exactly the phase-2 set
//! (`tests/data/native_base_set.json`, frozen), and disallowing any landed
//! tag refuses every figure that carries it.
//!
//! The hash is 64-bit FNV-1a over the SVG bytes, which needs no new
//! dependency; it detects changes, it is not a security measure.

use std::collections::BTreeMap;

use plotkiln::native::{TagSet, TAGS};
use plotkiln::{Format, RenderOptions, Renderer, RendererConfig, RouteRequest};

/// One recorded native figure.
#[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
struct Entry {
    hash: String,
    tags: Vec<String>,
}

fn data_path(file: &str) -> String {
    format!("{}/tests/data/{file}", env!("CARGO_MANIFEST_DIR"))
}

fn svg_opts() -> RenderOptions {
    RenderOptions {
        format: Format::Svg,
        route: RouteRequest::Native,
        ..RenderOptions::default()
    }
}

fn recorded() -> BTreeMap<String, Entry> {
    let text = std::fs::read_to_string(data_path("native_svg_hashes.json"))
        .expect("hash file; bless it once");
    serde_json::from_str(&text).unwrap()
}

fn fnv1a(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn figures() -> Vec<(String, std::path::PathBuf)> {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut out = Vec::new();
    for (label, dir) in [
        ("fixtures", format!("{root}/tests/figures/native")),
        ("proxy", format!("{root}/../../bench/corpus/proxy")),
        ("realistic", format!("{root}/../../bench/corpus/realistic")),
    ] {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "json") {
                let name = format!("{label}/{}", p.file_name().unwrap().to_string_lossy());
                out.push((name, p));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn native_svg_hashes_are_unchanged() {
    let path = data_path("native_svg_hashes.json");
    let mut r = Renderer::new(RendererConfig::default());
    let opts = svg_opts();
    let mut got: BTreeMap<String, Entry> = BTreeMap::new();
    for (name, p) in figures() {
        let json = std::fs::read_to_string(&p).unwrap();
        if let Ok(out) = r.render(&json, &opts) {
            let tags = out
                .decision
                .features
                .expect("a native figure has its tags")
                .names()
                .into_iter()
                .map(String::from)
                .collect();
            got.insert(
                name,
                Entry {
                    hash: fnv1a(&out.bytes),
                    tags,
                },
            );
        }
    }
    assert!(got.len() >= 80, "only {} native figures", got.len());

    if std::env::var_os("PLOTKILN_BLESS").is_some() {
        let text = serde_json::to_string_pretty(&got).unwrap();
        std::fs::write(&path, text + "\n").unwrap();
        return;
    }
    let want = recorded();
    let mut diffs = Vec::new();
    for (k, v) in &want {
        match got.get(k) {
            None => diffs.push(format!("{k}: no longer native")),
            Some(g) if g.tags != v.tags => {
                diffs.push(format!("{k}: tags {:?}, expected {:?}", g.tags, v.tags))
            }
            Some(g) if g.hash != v.hash => diffs.push(format!("{k}: SVG changed")),
            _ => {}
        }
    }
    for k in got.keys() {
        if !want.contains_key(k) {
            diffs.push(format!("{k}: newly native (bless to record)"));
        }
    }
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

#[test]
fn with_no_tags_allowed_the_gate_accepts_the_phase_2_set() {
    // The gate set, not the rendered set: a few figures pass the gate and
    // are refused later (a legend taller than the plot, a tick overflow).
    // `PLOTKILN_BLESS_BASE=1` wrote the list from the phase-2 gate (at D1,
    // and again at D2 to add the realistic corpus, before any tag landed);
    // it must not be blessed again. A new fixture that needs no tag is
    // added by hand: phase 3 D5 added category_numeric_strings_linear and
    // category_zero_length_autotype, which autotype linear.
    let want: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(data_path("native_base_set.json")).unwrap())
            .unwrap();
    let opts = svg_opts();
    let mut got = Vec::new();
    for (name, p) in figures() {
        let json = std::fs::read_to_string(&p).unwrap();
        if let Ok(tags) = plotkiln::native_features_with(&json, &opts, TagSet::empty()) {
            assert!(tags.is_empty(), "{name}: tags {tags:?} with none allowed");
            got.push(name);
        }
    }
    if std::env::var_os("PLOTKILN_BLESS_BASE").is_some() {
        let text = serde_json::to_string_pretty(&got).unwrap();
        std::fs::write(data_path("native_base_set.json"), text + "\n").unwrap();
        return;
    }
    assert_eq!(got, want, "the untagged base must not grow or shrink");
}

#[test]
fn disallowing_a_tag_refuses_every_figure_that_carries_it() {
    let opts = svg_opts();
    let paths: BTreeMap<String, std::path::PathBuf> = figures().into_iter().collect();
    for &tag in TAGS {
        let mut allowed = TagSet::landed();
        allowed.remove(tag);
        let mut carriers = 0;
        for (name, e) in recorded() {
            if !e.tags.iter().any(|t| t == tag.as_str()) {
                continue;
            }
            carriers += 1;
            let json = std::fs::read_to_string(&paths[&name]).unwrap();
            match plotkiln::native_features_with(&json, &opts, allowed) {
                Err(plotkiln::Error::NotEligible { reason, .. }) => {
                    assert_eq!(reason, "tag_denied", "{name} without {tag}")
                }
                other => panic!("{name} without {tag}: {other:?}"),
            }
        }
        assert!(
            carriers > 0,
            "no recorded figure carries the landed tag {tag}"
        );
    }
}
