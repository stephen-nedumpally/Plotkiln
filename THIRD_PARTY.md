# Third-party code shipped in Plotkiln

| Component | Where | License | Notes |
|---|---|---|---|
| plotly.js 4.3.1 (commit `86000aab`), custom bundle of 31 trace types | inside `js/dist/fallback.js`, embedded in the binary | MIT, Copyright 2012-2026 Plotly, Inc. | Built unmodified by `js/build.sh`; its license header is kept at the start of the bundle |
| plotly.js 4.3.1 (commit `86000aab`), logic ported to Rust | `crates/plotkiln/src/native/` | MIT, Copyright 2012-2026 Plotly, Inc. | Defaults, axes (linear, log, date, category), ticks, dates, number formatting, margins (with `margin.pad` and title automargin), scatter (line shapes, marker symbols, fills and stack groups), bar, histogram, box, the colour scale and colour bar components, legend (vertical and horizontal, with row wrapping and placement) and text placement are line-by-line ports. Each ported file starts with plotly.js's MIT notice and each ported function names its source file and function |
| culori 4.0.2 (colour parsing, as used by plotly.js 4.3.1), ported | `crates/plotkiln/src/native/color.rs` | MIT, Copyright (c) 2018 Dan Burzo | Ported with plotly.js's colour handling; notice in the file |
| fdlibm `log`, `exp` and `pow` (as V8 uses them for `Math.log`, `Math.exp` and `Math.pow`), ported | `crates/plotkiln/src/native/jsnum.rs` | fdlibm's permissive notice (Sun Microsystems) | Needed so tick values and bin sizes match JavaScript to the last digit; notice in the file |
| d3 v3 linear scale (`@plotly/d3`, as plotly.js's colour scales use it), ported | `crates/plotkiln/src/native/components/colorscale.rs` | BSD-3-Clause, Copyright (c) 2010-2016 Michael Bostock | `scale.linear().clamp(true)` and its interpolation; notice in the file |
| QuickJS (through rquickjs) | compiled into the binary | MIT | |
| resvg, usvg, tiny-skia, fontdb, rustybuzz, svg2pdf and other Rust crates | compiled into the binary | MIT or Apache-2.0 (see `Cargo.lock` and each crate) | |

`js/src/sort.js` is our own implementation of the TimSort algorithm as V8
uses it; no V8 or CPython source is copied.
