// Writes crates/plotkiln/tests/data/ticks_golden.json: major tick values and
// labels of linear and log axes as plotly.js computes them, for the unit tests of
// crates/plotkiln/src/native/ticks.rs.
//
// Each figure is rendered with plotly.js from js/dist/fallback.js (plotly.js
// at the pinned commit plus our DOM shim) in a bare Node vm context, as
// js/test/vm_smoke.js does. After the render, the inputs of calcTicks (the
// axis range after autorange, ax._length and the tick settings) and its
// outputs (ax._vals, dtick, tick0, _tickround, _tickexponent, _tmin, _tmax)
// are read off gd._fullLayout.xaxis / yaxis. Text widths are estimates in
// the vm, which can move margins and so _length; that does not matter here
// because the length used is recorded with the case.
//
// Usage: node tools/tick_goldens.mjs [out.json]
import fs from 'fs';
import path from 'path';
import vm from 'vm';
import { fileURLToPath } from 'url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const outPath = process.argv[2] ||
    path.join(root, 'crates/plotkiln/tests/data/ticks_golden.json');

const src = fs.readFileSync(path.join(root, 'js/dist/fallback.js'), 'utf8');
const ctx = vm.createContext({});
vm.runInContext('globalThis.globalThis = globalThis;', ctx);
vm.runInContext(src, ctx, { filename: 'fallback.js' });

// Deterministic pseudo-random numbers (mulberry32).
let seed = 0x5eed1234;
function rand() {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = seed;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
function pick(a) { return a[Math.floor(rand() * a.length)]; }
function between(a, b) { return a + (b - a) * rand(); }

const figures = [];
function add(name, yData, opts = {}) {
    const n = yData.length;
    const x = opts.x || yData.map((_, i) => i);
    const layout = {
        width: opts.width || 700,
        height: opts.height || 500,
        xaxis: Object.assign({}, opts.xaxis || {}),
        yaxis: Object.assign({}, opts.yaxis || {}),
        showlegend: false,
    };
    if (opts.separators !== undefined) layout.separators = opts.separators;
    if (opts.margin) layout.margin = opts.margin;
    figures.push({
        name,
        data: [{ type: 'scatter', mode: opts.mode || 'lines', x, y: yData.slice(0, n) }],
        layout,
    });
}

const sizes = [[300, 200], [400, 300], [500, 400], [700, 500], [900, 600],
    [1100, 800], [1400, 1000], [600, 250], [350, 900], [1200, 350]];

// 1. Magnitudes 1e-9 .. 1e12 (and a little beyond), data-driven autorange.
for (let e = -12; e <= 16; e++) {
    const s = Math.pow(10, e);
    const [w, h] = sizes[(e + 12) % sizes.length];
    const a = between(-1, 3) * s;
    const b = a + between(0.2, 9) * s;
    add(`mag_e${e}`, [a, (a + b) / 2, b], { width: w, height: h,
        x: [between(-5, 5) * s, 0, between(6, 20) * s] });
}
// 2. Negative and zero-crossing ranges, random sizes.
for (let i = 0; i < 24; i++) {
    const e = Math.floor(between(-9, 13));
    const s = Math.pow(10, e);
    const lo = -between(0.1, 50) * s;
    const hi = (i % 2 ? -between(0, 0.09) : between(0, 40)) * s;
    const [w, h] = pick(sizes);
    add(`neg_${i}`, [hi, lo, (lo + hi) / 3], { width: w, height: h, mode: pick(['lines', 'markers']) });
}
// 3. Explicit ranges, both directions, odd lengths.
for (let i = 0; i < 30; i++) {
    const e = Math.floor(between(-9, 13));
    const s = Math.pow(10, e);
    const a = between(-20, 20) * s;
    const b = a + between(0.05, 30) * s;
    const rev = i % 3 === 0;
    add(`range_${i}`, [0, 1, 2], {
        width: Math.round(between(300, 1400)), height: Math.round(between(200, 1000)),
        xaxis: { range: rev ? [b, a] : [a, b] },
        yaxis: { range: rev ? [a * 0.5, b] : [b, a * 0.5] },
    });
}
// 4. Reversed autorange and tiny spans around large offsets.
const tiny = [[1 + 1e-10, 1 + 3e-10], [123456.789, 123456.7893], [1e12, 1e12 + 0.5],
    [-1e6 - 1e-3, -1e6], [0.1 + 1e-12, 0.1 + 4e-12], [999999.5, 1000000.5],
    [42, 42.000001], [-3.3e-7, -3.29e-7], [7e9, 7e9 + 30], [5.5, 5.5000004]];
tiny.forEach((r, i) => {
    add(`tiny_${i}`, [r[0], r[1]], {
        width: pick([300, 700, 1300]), height: pick([250, 500, 900]),
        xaxis: { autorange: i % 2 ? 'reversed' : true },
        yaxis: { autorange: i % 2 ? true : 'reversed' },
    });
});
// 5. nticks.
for (let i = 0; i < 16; i++) {
    const s = Math.pow(10, Math.floor(between(-6, 9)));
    const nt = [1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 15, 20, 25, 40, 60, 100][i];
    add(`nticks_${nt}`, [between(-5, 0) * s, between(1, 9) * s], {
        width: pick([300, 700, 1400]), height: pick([200, 500, 1000]),
        xaxis: { nticks: nt }, yaxis: { nticks: Math.max(1, nt >> 1) },
    });
}
// 6. tickmode linear with tick0 / dtick.
const linear = [[0, 0.1], [0.05, 0.25], [-1, 3], [0, 1e-5], [2.5, 7], [0.3, 0.2],
    [100, 250], [-0.001, 0.0004], [1e9, 2.5e9], [0, 0.3], [0.1, 0.1], [7, 1]];
linear.forEach(([t0, dt], i) => {
    const span = dt * between(3, 15);
    const a = t0 + between(-2, 2) * dt;
    add(`linear_${i}`, [a, a + span], {
        width: pick([400, 700, 1000]), height: pick([300, 500]),
        xaxis: { tickmode: 'linear', tick0: t0, dtick: dt, range: i % 4 === 1 ? [a + span, a] : undefined },
        yaxis: { tick0: t0, dtick: dt },
    });
});
// 7. tickmode array: tickvals with and without ticktext.
const arrays = [
    { tickvals: [0, 1, 2, 3, 4, 5] },
    { tickvals: [-10, 0.5, 2.25, 3.125, 100], ticktext: ['a', 'b', 'c'] },
    { tickvals: [1e6, 2.5e6, 4e6], ticktext: ['one', 'two', 'three', 'four'] },
    { tickvals: [0.0001, 0.00025, 0.0005] },
    { tickvals: [12345, 23456, 34567], separatethousands: true },
    { tickvals: [1, 2, 3], ticktext: ['x', 'y', 'z'], tickprefix: '$' },
    { tickvals: [1e-7, 2e-7, 3.5e-7], exponentformat: 'power' },
    { tickvals: [1e5, 2e5, 3.5e5], exponentformat: 'SI', showexponent: 'last' },
    { tickvals: [0, 33333.3333, 66666.6667, 100000], ticksuffix: ' u', showticksuffix: 'first' },
    { tickvals: [-2e9, -1e9, 0, 1e9], exponentformat: 'e' },
];
arrays.forEach((ax, i) => {
    const v = ax.tickvals;
    const lo = Math.min(...v), hi = Math.max(...v);
    const sp = (hi - lo) || 1;
    add(`array_${i}`, [lo - sp * 0.1, hi + sp * 0.05], {
        width: pick([400, 700, 1000]), height: pick([300, 500]),
        margin: { l: 80, r: 80, t: 100, b: 80, autoexpand: false },
        xaxis: Object.assign({ tickmode: 'array', range: [lo - sp * 0.2, hi + sp * 0.2] }, ax),
        yaxis: Object.assign({}, ax),
    });
});
// 8. exponentformat x showexponent.
const efs = ['none', 'e', 'E', 'power', 'SI', 'B', 'SI extended'];
const ses = ['all', 'first', 'last', 'none'];
let k = 0;
for (const ef of efs) {
    for (const se of ses) {
        const e = [-9, -6, -4, 4, 6, 9, 11, 13, 16, 20, -14, 15][k % 12];
        const s = Math.pow(10, e);
        const neg = k % 5 === 0;
        add(`exp_${ef.replace(' ', '_')}_${se}`, neg ? [-3 * s, 2 * s] : [0.5 * s, 9 * s], {
            width: pick([500, 900, 1300]), height: pick([300, 600]),
            xaxis: { exponentformat: ef, showexponent: se, range: neg ? [-2 * s, 3 * s] : [0, 7.7 * s] },
            yaxis: { exponentformat: ef, showexponent: se },
        });
        k++;
    }
}
// 9. minexponent.
[0, 1, 2, 5, 8, 10].forEach((me, i) => {
    const s = Math.pow(10, [1, 2, -2, 6, -7, 9][i]);
    add(`minexp_${me}`, [s, 8 * s], {
        xaxis: { minexponent: me, range: [-s, 5 * s] }, yaxis: { minexponent: me, exponentformat: pick(['SI', 'e', 'B']) },
    });
});
// 10. separatethousands and separators.
const seps = [undefined, ',.', ' ,', '.', "'.", ', ', '٫٬'];
seps.forEach((sp, i) => {
    [[1000, 9999], [10000, 99999], [1234.5, 1236.5], [1e6, 3e6]].forEach((r, j) => {
        add(`sep_${i}_${j}`, [r[0], r[1]], {
            separators: sp, width: pick([500, 800]),
            xaxis: { separatethousands: j % 2 === 0, range: [r[0] - 0.5, r[1] + 0.5], exponentformat: 'none' },
            yaxis: { separatethousands: j % 2 === 1, exponentformat: pick(['none', 'B']) },
        });
    });
});
// 11. prefixes and suffixes.
for (const sp of ses) {
    for (const ss of ses) {
        const s = Math.pow(10, Math.floor(between(-3, 7)));
        add(`fix_${sp}_${ss}`, [-s, 4 * s], {
            width: pick([400, 900]),
            xaxis: { tickprefix: pick(['$', '≈ ', 'p']), showtickprefix: sp, ticksuffix: pick(['%', ' kg', 'x']), showticksuffix: ss },
            yaxis: { tickprefix: '<', showtickprefix: ss, ticksuffix: ' €', showticksuffix: sp, exponentformat: pick(efs) },
        });
    }
}
// 12. Random mix.
for (let i = 0; i < 40; i++) {
    const e = Math.floor(between(-9, 13));
    const s = Math.pow(10, e);
    const a = between(-50, 50) * s;
    const b = a + Math.pow(10, between(-3, 2)) * s;
    add(`mix_${i}`, [a, b, (2 * a + b) / 3], {
        width: Math.round(between(300, 1400)), height: Math.round(between(200, 1000)),
        mode: pick(['lines', 'markers', 'lines+markers']),
        xaxis: { exponentformat: pick(efs), separatethousands: rand() < 0.3 },
        yaxis: { exponentformat: pick(efs), showexponent: pick(ses), nticks: rand() < 0.3 ? Math.floor(between(2, 15)) : undefined },
    });
}

// 13. Log axes (phase 4, D3): autoTicks' log branch (integer decades, D1,
// D2, L<f>), tickmode linear with numeric and string dtick, tickvals and the
// exponentformat / minorloglabels forms of formatLog. Appended last, so the
// random draws of the sections above stay the same.
const logRanges = [[1, 1e6], [1, 100], [1, 1000], [2, 30], [0.5, 4], [3, 7], [1e-5, 1e3],
    [1e-12, 1e12], [0.01, 0.05], [10, 11], [1e3, 1e30], [0.2, 0.9], [1e-3, 3]];
logRanges.forEach((r, i) => {
    const [w, h] = sizes[i % sizes.length];
    add(`log_auto_${i}`, [r[0], Math.sqrt(r[0] * r[1]), r[1]], {
        width: w, height: h, x: [r[1], 1, r[0] + 1],
        xaxis: { type: 'log', exponentformat: pick(efs), minorloglabels: pick(['small digits', 'complete', 'none']) },
        yaxis: { type: 'log', exponentformat: pick(efs), showexponent: pick(ses) },
    });
});
const logLinear = [[0, 1], [0, 2], [0.5, 0.5], [0, 'D1'], [0, 'D2'], [1, 'L2.5'], [0, 'L0.5'], [2, 3]];
logLinear.forEach(([t0, dt], i) => {
    const r = [[1, 1e5], [1, 1e8], [3, 3e4], [1, 100], [0.1, 1e3], [1, 30], [2, 9], [1e-3, 1e9]][i];
    add(`log_linear_${i}`, [r[0], r[1]], {
        width: pick([400, 700, 1000]), height: pick([300, 500]),
        xaxis: { type: 'log', tickmode: 'linear', tick0: t0, dtick: dt },
        yaxis: { type: 'log', tick0: t0, dtick: dt, exponentformat: pick(efs),
            range: i % 3 === 1 ? [Math.log10(r[1]), Math.log10(r[0])] : undefined },
    });
});
[{ tickvals: [1, 10, 100, 1000] }, { tickvals: [2, 5, 20, 50], ticktext: ['a', 'b'] },
    { tickvals: [0.001, 0.3, 7, 4000], exponentformat: 'power' }].forEach((ax, i) => {
    add(`log_array_${i}`, [0.0005, 5000], {
        xaxis: Object.assign({ type: 'log', tickmode: 'array' }, ax),
        yaxis: Object.assign({ type: 'log' }, ax),
    });
});

function render(fig) {
    ctx.__fig = JSON.stringify(fig);
    vm.runInContext(`
        var __res = null;
        if (globalThis.__gd) { Plotly.purge(__gd); __gd.parentNode && __gd.parentNode.removeChild(__gd); }
        globalThis.__gd = document.createElement('div');
        document.body.appendChild(__gd);
        (function () {
            var f = JSON.parse(__fig);
            Plotly.newPlot(__gd, f.data, f.layout).then(function () { __res = 'ok'; },
                function (e) { __res = 'error: ' + (e && e.message || e); });
        })();`, ctx);
}

// Numbers are written as JavaScript prints them (String(x)), not as JSON
// numbers: some JSON parsers (serde_json without float_roundtrip) do not
// round decimal text exactly, and the tests compare bit for bit.
const dump = `JSON.stringify(['xaxis', 'yaxis'].map(function (k) {
    function S(v) { return typeof v === 'number' ? String(v) : null; }
    var a = __gd._fullLayout[k];
    var linearMode = a.tickmode === 'linear';
    var c = {
        axis_letter: k.charAt(0),
        range: a.range.map(S),
        length: S(a._length),
        tickmode: a.tickmode,
        nticks: a.nticks || 0,
        tick0: S(linearMode ? a._tick0Init : 0),
        dtick: S(linearMode ? a._dtickInit : 0),
        tickvals: a.tickmode === 'array' ? Array.from(a.tickvals).map(S) : [],
        ticktext: a.tickmode === 'array' && a.ticktext ? Array.from(a.ticktext).map(String) : [],
        format: {
            exponentformat: a.exponentformat,
            showexponent: a.showexponent,
            minexponent: S(a.minexponent),
            separatethousands: !!a.separatethousands,
            tickprefix: a.tickprefix || '',
            showtickprefix: a.showtickprefix,
            ticksuffix: a.ticksuffix || '',
            showticksuffix: a.showticksuffix,
            separators: __gd._fullLayout.separators,
        },
        out: {
            dtick: S(a.dtick),
            tick0: S(a.tick0),
            tickround: S(a._tickround),
            tickexponent: S(a._tickexponent),
            tmin: S(a._tmin),
            tmax: S(a._tmax),
            values: a._vals.filter(function (v) { return !v.minor; }).map(function (v) { return S(v.x); }),
            texts: a._vals.filter(function (v) { return !v.minor; }).map(function (v) { return v.text; }),
        },
    };
    // Log axes only, so the cases of linear axes stay as they were: the
    // axis type, minorloglabels, and dtick in its string forms ('D1',
    // 'L0.5'), which S() would drop.
    if (a.type === 'log') {
        c.type = 'log';
        c.minorloglabels = a.minorloglabels;
        c.dtick_in = linearMode ? String(a._dtickInit) : null;
        c.out.dtick_out = String(a.dtick);
    }
    return c;
}))`;

const cases = [];
const failed = [];
for (const fig of figures) {
    render(fig);
    for (let i = 0; i < 2000 && !ctx.__res; i++) {
        await new Promise((r) => setImmediate(r));
        vm.runInContext('__plotkiln_runTimers(1000)', ctx);
    }
    if (ctx.__res !== 'ok') { failed.push(fig.name + ': ' + ctx.__res); continue; }
    for (const c of JSON.parse(vm.runInContext(dump, ctx))) {
        c.name = fig.name + '/' + c.axis_letter;
        cases.push(c);
    }
}
if (failed.length) { console.error('render failures:\n' + failed.join('\n')); process.exit(1); }

const out = {
    note: 'Generated by tools/tick_goldens.mjs from plotly.js ' +
        vm.runInContext('Plotly.version', ctx) +
        ' (commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712) in js/dist/fallback.js. Do not edit.',
    cases,
};
fs.mkdirSync(path.dirname(outPath), { recursive: true });
// one case per line, so a change shows as a readable diff
fs.writeFileSync(outPath, '{"note": ' + JSON.stringify(out.note) + ',\n"cases": [\n' +
    out.cases.map((c) => JSON.stringify(c)).join(',\n') + '\n]}\n');
console.log(`${cases.length} cases from ${figures.length} figures -> ${path.relative(root, outPath)}`);
