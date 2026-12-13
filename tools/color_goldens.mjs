// Writes crates/plotkiln/tests/data/color_golden.json: what plotly.js's
// src/components/color/index.js (and culori, which it uses) returns for a
// few hundred colour strings. Checked by the color.rs unit tests.
//
// Usage: node tools/color_goldens.mjs [PLOTLY_JS_DIR]
// PLOTLY_JS_DIR defaults to /home/claude/plotly/plotly.js (the pinned
// checkout, commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712). The colour
// module is loaded from that checkout's source unmodified; only its three
// small helpers (array, loggers, attributes) are stubbed or loaded directly.

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const plotlyDir = process.argv[2] || '/home/claude/plotly/plotly.js';
const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(here, '..', 'crates', 'plotkiln', 'tests', 'data', 'color_golden.json');
const req = createRequire(path.join(plotlyDir, 'package.json'));

function loadCjs(file, requireMap) {
    const src = fs.readFileSync(file, 'utf8');
    const module = { exports: {} };
    const fn = vm.runInThisContext('(function (module, exports, require) {' + src + '\n})', { filename: file });
    fn(module, module.exports, (name) => {
        if (name in requireMap) return requireMap[name];
        return req(name);
    });
    return module.exports;
}

const colorDir = path.join(plotlyDir, 'src', 'components', 'color');
const attributes = loadCjs(path.join(colorDir, 'attributes.js'), {});
const Color = loadCjs(path.join(colorDir, 'index.js'), {
    '../../lib/array': {
        isArrayOrTypedArray: (a) => Array.isArray(a) || (ArrayBuffer.isView(a) && !(a instanceof DataView))
    },
    '../../lib/loggers': { warn: () => {} },
    './attributes': attributes
});
const named = Object.keys(req('culori').colorsNamed);

const inputs = [];
const add = (s) => inputs.push(s);

// Named colours, in several cases and with padding.
for (const n of named) add(n);
for (const n of named.slice(0, 40)) add(n.toUpperCase());
['Red', ' red ', '\tblue\n', 'red ', 'transparent', 'TRANSPARENT', ' transparent', 'rebeccapurple',
 'grey', 'gray', 'darkgrey', 'lightgoldenrodyellow', 'notacolor', 'redd', 're d', '', ' ', 'none',
 'currentcolor', 'inherit', 'constructor', '__proto__', 'toString', 'hasOwnProperty'].forEach(add);

// Hex.
['#fff', '#FFF', '#000', '#abc', '#abcd', '#aabbcc', '#AABBCC', '#aabbccdd', '#aabbcc80', '#1f77b4',
 '#ff7f0e', '#444', '#eee', '#BEC8D9', '#12345', '#1234567', '#123456789', '#ggg', '#', '##fff',
 'fff', 'aabbcc', 'abc', '123', '0', ' #fff ', '#fff ', '#f0f8', '#00000000', '#ffffff00'].forEach(add);

// rgb() legacy.
['rgb(255, 0, 0)', 'rgb(255,0,0)', 'rgba(255, 0, 0, 0.5)', 'rgba(255,0,0,.5)', 'rgb(31, 119, 180)',
 'rgb( 31 , 119 , 180 )', 'rgba(0, 0, 0, 0)', 'rgba(0,0,0,1)', 'rgba(10, 20, 30, 50%)',
 'rgb(100%, 0%, 0%)', 'rgb(50%, 50%, 50%)', 'rgba(50%, 25%, 0%, 0.3)', 'rgb(100%, 0, 0)',
 'rgb(300, -20, 0)', 'rgb(1e2, 2e1, 3)', 'rgb(1.5, 2.5, 3.5)', 'rgb(127.5, 127.5, 127.5)',
 'rgb(+5, -5, .5)', 'rgb(255, 0)', 'rgb(255, 0, 0, 0, 0)', 'rgba(255, 0, 0, 2)', 'rgba(255, 0, 0, -1)',
 'rgba(255, 0, 0, 150%)', 'rgb(255, 0, 0', 'rgb 255 0 0', 'rgb(255,,0)', 'RGB(255, 0, 0)',
 'RGBA(1,2,3,0.4)', 'rgb(1., 2, 3)', 'rgb(1e, 2, 3)', 'rgb(1, 2, 3)x', 'rgba(1, 2, 3, 0.25)',
 'rgba(1, 2, 3, 0.125)', 'rgba(1, 2, 3, 0.005)', 'rgba(1, 2, 3, 0.994)', 'rgba(1, 2, 3, 0.995)',
 'rgb(0.5, 0.5, 0.5)', 'rgba(255,255,255,0.33)', 'rgb( 255, 0, 0)', 'rgb(255 , 0 , 0)'].forEach(add);

// rgb() modern.
['rgb(255 0 0)', 'rgb(255 0 0 / 0.5)', 'rgb(255 0 0 / 50%)', 'rgb(255 0 0/0.5)', 'rgba(255 0 0 / .25)',
 'rgb(100% 0% 0%)', 'rgb(100% 0 50%)', 'rgb(none 0 0)', 'rgb(255 none none)', 'rgb(255 0 0 / none)',
 'rgb(255 0 0', 'rgb(255 0 0))', 'rgb(255 0 0) x', 'rgb(255 0)', 'rgb(255 0 0 0)', 'rgb(1 2 3 / 4 / 5)',
 'rgb(10deg 0 0)', 'rgb(1px 2 3)', 'rgb(1 2 3 / 1deg)', 'rgb(-10 300 1e2)', 'rgb(1e-1 2E1 3e+1)',
 'rgb(+1 -2 .3)', 'rgb(  1   2   3  )', 'rgb(1\t2\n3)', 'rgb(/ 1 2 3)', 'rgb()', 'rgb', 'rgb(red)',
 'rgb(1 2 3 / -1)', 'rgb(1 2 3 / 200%)', 'rgb(1 2 3/none)', 'rgb(1 2 3 / -0.5)'].forEach(add);

// hsl().
['hsl(0, 100%, 50%)', 'hsl(120, 100%, 25%)', 'hsla(240, 100%, 50%, 0.5)', 'hsl(0,0%,0%)',
 'hsl(360, 100%, 50%)', 'hsl(-120, 100%, 50%)', 'hsl(720, 50%, 50%)', 'hsl(90deg, 50%, 50%)',
 'hsl(1rad, 50%, 50%)', 'hsl(100grad, 50%, 50%)', 'hsl(0.25turn, 50%, 50%)', 'hsl(0, 150%, 50%)',
 'hsl(0, 100, 50)', 'hsl(0, 100%, 50%, 50%)', 'hsl(0 100% 50%)', 'hsl(0 100% 50% / 0.5)',
 'hsl(0 100 50)', 'hsl(none 100% 50%)', 'hsl(120 none 50%)', 'hsl(120 50% none)', 'hsl(30% 50% 50%)',
 'hsl(30 50deg 50%)', 'hsl(210 40% 60% / 25%)', 'hsla(210 40% 60%)', 'hsl(210, 40%, 60%', 'HSL(0, 100%, 50%)',
 'hsl(1e3, 50%, 50%)', 'hsl(45.5, 33.3%, 66.6%)', 'hsl(0, -10%, 50%)', 'hsl(0 -10% 50%)',
 'hsl(0 100% 150%)', 'hsl(300 76% 72%)', 'hsl(17.5 60% 40% / 0.75)'].forEach(add);

// hwb, lab, lch, oklab, oklch.
['hwb(0 0% 0%)', 'hwb(120 20% 30%)', 'hwb(240 60% 60%)', 'hwb(90 10% 20% / 0.5)', 'hwb(none 0% 0%)',
 'hwb(0, 0%, 0%)', 'hwb(30 50 50)', 'lab(50% 40 59.5)', 'lab(50 40 59.5)', 'lab(100 0 0)', 'lab(0 0 0)',
 'lab(50 -20 30 / 0.5)', 'lab(50% 50% -50%)', 'lab(none 10 10)', 'lab(150 0 0)', 'lab(50 10deg 10)',
 'lch(50% 30 120)', 'lch(50 30 120deg)', 'lch(70 50 0.5turn)', 'lch(50 30% 120)', 'lch(50 30 none)',
 'lch(50 -5 120)', 'lch(50 30 50%)', 'lch(29.2345 44.2 27)', 'oklab(0.5 0.1 -0.1)', 'oklab(50% 25% -25%)',
 'oklab(1 0 0)', 'oklab(0.7 0.05 0.05 / 0.4)', 'oklab(2 0 0)', 'oklch(0.7 0.15 180)', 'oklch(70% 0.1 30)',
 'oklch(0.5 50% 270deg)', 'oklch(0.6 0 0)', 'oklch(0.628 0.2577 29.23)', 'oklch(0.5 0.1 none / none)'].forEach(add);

// color() profiles.
['color(srgb 1 0 0)', 'color(srgb 100% 50% 0%)', 'color(srgb 0.5 0.5 0.5 / 0.5)', 'color(srgb-linear 0.5 0.2 0.1)',
 'color(display-p3 1 0 0)', 'color(display-p3 0.2 0.6 0.4 / 50%)', 'color(a98-rgb 0.5 0.5 0.5)', 'color(a98-rgb -0.1 1 0)',
 'color(prophoto-rgb 0.4 0.3 0.2)', 'color(prophoto-rgb 0.01 0.02 0.03)', 'color(rec2020 0.5 0.6 0.7)',
 'color(rec2020 0.01 0.5 1)', 'color(xyz 0.2 0.3 0.4)', 'color(xyz-d65 0.95 1 1.09)', 'color(xyz-d50 0.3 0.4 0.2)',
 'color(--hsv 120 0.5 0.5)', 'color(--hsv 400 1 1)', 'color(--lab-d65 50 20 -30)', 'color(--lch-d65 60 40 200)',
 'color(--cubehelix 100 1 0.5)', 'color(--yiq 0.5 0.1 0.1)', 'color(--okhsl 30 0.5 0.5)', 'color(--luv 50 10 10)',
 'color(--unknown 1 2 3)', 'color(srgb 1 0)', 'color(srgb 1 0 0 0)', 'color(srgb 10deg 0 0)', 'color(1 0 0)',
 'color(srgb none 0.5 none)', 'color()', 'color(srgb', 'COLOR(SRGB 1 0 0)', 'color(display-p3 1, 0, 0)'].forEach(add);

// Not colours (other functions, odd syntax).
['hsv(0, 100%, 100%)', 'hsva(0, 100%, 100%, 1)', 'hsv 0 1 1', 'cmyk(0, 0, 0, 0)', 'url(#a)', 'var(--x)',
 '1 2 3', '-', '--', '-x', 'x(1 2 3)', 'rgb(1 2 3) rgb(1 2 3)', '#fff #000', 'red blue', ',', 'red,',
 'é', 'réd', '+', '.', '/', 'rgb(1 2 3 / ', 'calc(1)', 'rgb(1%2 3)', 'rgb(1 2 3)/'].forEach(add);

// A deterministic sweep of rgba numbers and hsl values.
let seed = 12345;
const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648);
for (let i = 0; i < 60; i++) {
    const r = Math.floor(rnd() * 256), g = Math.floor(rnd() * 256), b = Math.floor(rnd() * 256);
    const a = Math.round(rnd() * 1000) / 1000;
    add(`rgba(${r}, ${g}, ${b}, ${a})`);
    add(`hsl(${Math.round(rnd() * 3600) / 10}, ${Math.round(rnd() * 1000) / 10}%, ${Math.round(rnd() * 1000) / 10}%)`);
    add('#' + [r, g, b].map((x) => x.toString(16).padStart(2, '0')).join(''));
}

const num = (x) => (Number.isNaN(x) ? null : x);
const colors = [...new Set(inputs)].map((s) => {
    const valid = Color.isValid(s);
    const c = Color.parse(s);
    return {
        input: s,
        valid,
        r: num(c.r), g: num(c.g), b: num(c.b), a: num(c.alpha),
        rgb: Color.rgb(s),
        rgba: Color.rgbaString(s),
        opacity: Color.opacity(s),
        stroke_opacity: String(Color.parse(s).alpha),
    };
});

// Two-colour helpers over a fixed set of pairs.
const pairColors = ['#1f77b4', 'rgba(255, 0, 0, 0.5)', 'rgba(0,0,0,0)', '#444', '#fff', 'transparent',
    'hsla(120, 50%, 50%, 0.25)', 'rgba(10, 200, 30, 0.75)', 'notacolor', 'rgb(none 10 20)'];
const pairs = [];
for (const f of pairColors) {
    for (const b of pairColors) {
        pairs.push({
            front: f, back: b,
            combine: Color.combine(f, b),
            mix: Color.mix(f, b, attributes.lightFraction),
            mix30: Color.mix(f, b, 30),
            interpolate: Color.interpolate(f, b, 0.3)
        });
    }
    pairs.push({ front: f, back: null, combine: Color.combine(f) });
}
const opacities = [];
for (const c of pairColors) {
    for (const op of [0, 0.5, 1, 0.333, 1.5, -1, 0.004, 0.996]) {
        opacities.push({ input: c, op, out: Color.addOpacity(c, op) });
    }
}

const data = {
    source: 'plotly.js src/components/color/index.js with culori ' + req('culori/package.json').version,
    colors, pairs, opacities
};
// One entry per line: small, and diffs stay readable.
const list = (xs) => '[\n' + xs.map((x) => JSON.stringify(x)).join(',\n') + '\n]';
fs.writeFileSync(out, `{"source": ${JSON.stringify(data.source)},\n"colors": ${list(colors)},\n"pairs": ${list(pairs)},\n"opacities": ${list(opacities)}}\n`);
console.log(`wrote ${out}: ${colors.length} colours (${colors.filter((c) => c.valid).length} valid), ${pairs.length} pairs, ${opacities.length} opacities`);
