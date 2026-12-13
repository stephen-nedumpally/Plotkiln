# Third-party code shipped in Plotkiln

| Component | Where | License | Notes |
|---|---|---|---|
| plotly.js 4.3.1 (commit `86000aab`), custom bundle of 31 trace types | inside `js/dist/fallback.js`, embedded in the binary | MIT, Copyright 2012-2026 Plotly, Inc. | Built unmodified by `js/build.sh`; its license header is kept at the start of the bundle |
| QuickJS (through rquickjs) | compiled into the binary | MIT | |
| resvg, usvg, tiny-skia, fontdb, rustybuzz, svg2pdf and other Rust crates | compiled into the binary | MIT or Apache-2.0 (see `Cargo.lock` and each crate) | |

`js/src/sort.js` is our own implementation of the TimSort algorithm as V8
uses it; no V8 or CPython source is copied.
