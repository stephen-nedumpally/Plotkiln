//! The native SVG must not change unless a change means to change it
//! (week 3, D0). Every figure in `tests/figures/native/` and in the proxy
//! corpus (`bench/corpus/proxy/`) that renders natively has the hash of its
//! SVG recorded in `tests/data/native_svg_hashes.json`, together with the
//! feature tags it uses.
//!
//! A refactor must keep every hash. A change that means to change output
//! regenerates the file with `PLOTKILN_BLESS=1 cargo test --release
//! --test native_svg_hashes` and says why in its commit message; the diff
//! of the JSON file shows which figures changed.
//!
//! The hash is 64-bit FNV-1a over the SVG bytes, which needs no new
//! dependency; it detects changes, it is not a security measure.

use std::collections::BTreeMap;

use plotkiln::{Format, RenderOptions, Renderer, RendererConfig, RouteRequest};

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
    let path = format!(
        "{}/tests/data/native_svg_hashes.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut r = Renderer::new(RendererConfig::default());
    let opts = RenderOptions {
        format: Format::Svg,
        route: RouteRequest::Native,
        ..RenderOptions::default()
    };
    let mut got: BTreeMap<String, String> = BTreeMap::new();
    for (name, p) in figures() {
        let json = std::fs::read_to_string(&p).unwrap();
        if let Ok(out) = r.render(&json, &opts) {
            got.insert(name, fnv1a(&out.bytes));
        }
    }
    assert!(got.len() >= 80, "only {} native figures", got.len());

    if std::env::var_os("PLOTKILN_BLESS").is_some() {
        let text = serde_json::to_string_pretty(&got).unwrap();
        std::fs::write(&path, text + "\n").unwrap();
        return;
    }
    let want: BTreeMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("hash file; bless it once"))
            .unwrap();
    let mut diffs = Vec::new();
    for (k, v) in &want {
        match got.get(k) {
            None => diffs.push(format!("{k}: no longer native")),
            Some(g) if g != v => diffs.push(format!("{k}: SVG changed")),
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
