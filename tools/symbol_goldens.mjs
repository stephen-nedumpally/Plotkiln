// Writes crates/plotkiln/tests/data/symbol_golden.json: the path every
// plotly.js marker symbol draws for a set of radii, and what
// `Drawing.symbolNumber` returns for a set of symbol values. Checked by the
// symbols.rs unit tests.
//
// Usage: node tools/symbol_goldens.mjs [PLOTLY_JS_DIR]
// PLOTLY_JS_DIR defaults to /home/claude/plotly/plotly.js (the pinned
// checkout, commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712).
// src/components/drawing/symbol_defs.js is loaded unmodified. The source of
// `drawing.symbolNumber` is cut out of src/components/drawing/index.js
// unmodified and run with the symbol names built as index.js builds them.

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const plotlyDir = process.argv[2] || '/home/claude/plotly/plotly.js';
const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(here, '..', 'crates', 'plotkiln', 'tests', 'data', 'symbol_golden.json');
const req = createRequire(path.join(plotlyDir, 'package.json'));
const drawingDir = path.join(plotlyDir, 'src', 'components', 'drawing');

function loadCjs(file) {
    const src = fs.readFileSync(file, 'utf8');
    const module = { exports: {} };
    const fn = vm.runInThisContext('(function (module, exports, require) {' + src + '\n})', { filename: file });
    fn(module, module.exports, req);
    return module.exports;
}

const defs = loadCjs(path.join(drawingDir, 'symbol_defs.js'));
const drawing = { symbolNames: [] };
for (const k of Object.keys(defs)) drawing.symbolNames[defs[k].n] = k;
const MAXSYMBOL = drawing.symbolNames.length;

const indexSrc = fs.readFileSync(path.join(drawingDir, 'index.js'), 'utf8');
const m = indexSrc.match(/drawing\.symbolNumber = function \(v\) \{[\s\S]*?\n\};/);
if (!m) throw new Error('symbolNumber not found in drawing/index.js');
const isNumeric = req('fast-isnumeric');
new Function('drawing', 'isNumeric', 'MAXSYMBOL', m[0])(drawing, isNumeric, MAXSYMBOL);

const radii = [0, 0.5, 1, 2.5, 3, 3.3333, 4.005, 6, 7.25, 10.125, 13.7, 20, 33.33];
const paths = {};
drawing.symbolNames.forEach((nm) => {
    paths[nm] = radii.map((r) => defs[nm].f(r, 0, 0));
});

// Values as the per-point code passes them: `symbolNumber(...) || 0`.
const inputs = [
    0, 1, 54, 55, 99, 100, 154, 155, 200, 225, 254, 299, 300, 354, 399, 400, 1e3, -3, -150, 2.7, 3.999,
    '101', '  5 ', '5e1', '0x10', '1e400', '', 'abc', 'circle', 'square-open', 'diamond-dot', 'x-open-dot',
    'x-dot-open', 'open', '-open', 'circle-open-open', 'hash-dot', 'asterisk-dot', 'arrow-up-open',
    'star-triangle-up-open-dot', 'Circle', null, true, false, [], [3], ['5'], ['circle'], [1, 2]
];
const numbers = inputs.map((v) => [v, drawing.symbolNumber(v) || 0]);
const flags = drawing.symbolNames.map((nm) => {
    const d = defs[nm];
    return [nm, !!d.noDot, !!d.needLine, !!d.noFill, d.backoff || 0];
});

fs.writeFileSync(out, JSON.stringify({ radii, paths, numbers, flags }, null, 0) + '\n');
console.log('wrote', out);
