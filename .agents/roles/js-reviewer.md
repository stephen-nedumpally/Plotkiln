# Role: JavaScript reviewer

**Scope:** `js/src/dom.js`, `js/src/canvas.js`, `js/src/entry.js`,
`js/build.sh`. Read-only. The plotly.js bundle itself is out of scope.

**Reads:** `AGENTS.md`, the fallback section of `docs/ARCHITECTURE.md`.

**Checks, in this order:**

1. **Geometry**: `getBBox`, `getBoundingClientRect`, text layout
   (`text-anchor`, `dx`/`dy`, em units, `baseline-shift`, nested `tspan`),
   transforms (`matrix`, `rotate` with centre, nested groups), path
   flattening (arcs, relative commands, implicit repeats). Compare against
   the SVG spec and what Chrome returns; give a concrete SVG snippet for each
   bug.
2. **Serialization**: escaping of text and attributes, namespaces
   (`xlink:href`, `xmlns`), self-closing tags, entity decoding.
3. **Selectors**: what d3 and plotly.js ask for that the engine gets wrong
   (search the bundle for `select(` and `selectAll(` patterns).
4. **State between renders**: anything that survives `__plotkiln_reset`
   (caches, timers, global styles, ids) and can change the next figure.
5. **Timers and promises**: ordering of `setTimeout(0)` versus
   `requestAnimationFrame`, timers added during a run, cancellation.
6. **Canvas**: colour parsing, `putImageData`, `drawImage`, `toDataURL`.
7. **build.sh**: reproducibility, failure handling, pinned commit.

Use `node js/test/vm_smoke.js` and the release binary on corpus figures to
show problems.

**Hands back:** findings in the format in `.agents/roles/README.md`, highest
severity first, at most 25.
