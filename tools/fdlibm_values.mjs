// Writes crates/plotkiln/tests/data/fdlibm_values.txt: values of Math.exp and
// Math.pow as V8 computes them (V8 runs fdlibm's exp and pow, ported in
// src/base/ieee754.cc), for the test of the ports in
// crates/plotkiln/src/native/jsnum.rs (`exp_js`, `pow_js`; phase 4, D0 (g)).
//
// Run with Node 22 (the V8 that the committed table was made with is printed
// in its first line). Inputs come from a fixed pseudo-random sequence over
// the ranges phase-4 code uses (kernel density estimates, autobin sizes,
// log tick labels, colour contrast) plus special values, so the table is the
// same every time it is generated with the same V8.
//
// Format, one value per line, every number as the 16 hex digits of its
// IEEE-754 bits:
//   e <x> <Math.exp(x)>
//   p <x> <y> <Math.pow(x, y)>
//
// Usage: node tools/fdlibm_values.mjs [out.txt]
//        node tools/fdlibm_values.mjs --check   (exit 1 if the table differs)
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const check = process.argv[2] === '--check';
const outPath = (!check && process.argv[2]) ||
    path.join(root, 'crates/plotkiln/tests/data/fdlibm_values.txt');

// Deterministic pseudo-random numbers (mulberry32).
let seed = 0x0fd11b0e;
function rand() {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = seed;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
function between(a, b) { return a + (b - a) * rand(); }
function pick(a) { return a[Math.floor(rand() * a.length)]; }
// A random double: random sign, exponent in [e0, e1], random mantissa.
function anyDouble(e0, e1) {
    return (rand() < 0.5 ? -1 : 1) * (1 + rand()) * Math.pow(2, Math.floor(between(e0, e1 + 1)));
}

const f64 = new Float64Array(1);
const u64 = new BigUint64Array(f64.buffer);
function hex(x) {
    f64[0] = x;
    return u64[0].toString(16).padStart(16, '0');
}

const lines = [`# V8 ${process.versions.v8}, node ${process.version}; made by tools/fdlibm_values.mjs`];
function e(x) { lines.push(`e ${hex(x)} ${hex(Math.exp(x))}`); }
function p(x, y) { lines.push(`p ${hex(x)} ${hex(y)} ${hex(Math.pow(x, y))}`); }

// exp: special values and the edges of fdlibm's branches.
const expSpecial = [0, -0, 1, -1, 0.5, -0.5, NaN, Infinity, -Infinity,
    709.782712893384, 709.7827128933841, 709.79, 710, -745.1332191019411,
    -745.1332191019412, -745.2, -746, -708.4, -708.3964185322641, -720,
    0.34657359027997264, 0.3465735902799727, 1.0397207708399179,
    1.039720770839918, 3.725290298461914e-9, 3.7252902984619136e-9,
    1e-300, -1e-300, 5e-324, 2.220446049250313e-16, Math.LN2, -Math.LN2,
    Math.log(10), 2, 3, 10, -10, 100, -100, 700, -700];
for (const x of expSpecial) e(x);
// Kernel density estimates: exp(-0.5 * u * u) for u in [-40, 40].
for (let i = 0; i < 1200; i++) { const u = between(-40, 40); e(-0.5 * u * u); }
for (let i = 0; i < 400; i++) e(between(-1.2, 1.2));
for (let i = 0; i < 400; i++) e(between(-745, 710));
for (let i = 0; i < 300; i++) e(anyDouble(-60, 9));

// pow: special values.
const powX = [0, -0, 1, -1, 2, -2, 0.5, -0.5, 10, -10, 3, Infinity,
    -Infinity, NaN, 1e-310, -1e-310, 1e300, 0.9999999999999999,
    1.0000000000000002, 5e-324];
const powY = [0, -0, 1, -1, 2, -2, 0.5, -0.5, 3, -3, 0.4, 1 / 3, -0.2,
    Infinity, -Infinity, NaN, 1e10, -1e10, 2147483648, 1e20, 1075, -1075,
    1024, -1074, 53, 0.1];
for (const x of powX) for (const y of powY) p(x, y);
// Math.pow(10, k): log tick values and number formatting.
for (let k = -330; k <= 315; k++) p(10, k);
for (let i = 0; i < 200; i++) p(10, between(-20, 20));
// Autobin: Math.pow(len, 0.4); Silverman and Scott: Math.pow(n, -0.2).
for (let n = 1; n <= 400; n++) { p(n, 0.4); p(n, -0.2); }
for (let i = 0; i < 300; i++) { const n = Math.floor(between(1, 2e6)); p(n, 0.4); p(n, -0.2); }
// Colour contrast (WCAG): Math.pow((c + 0.055) / 1.055, 2.4).
for (let c = 0; c <= 255; c++) p((c / 255 + 0.055) / 1.055, 2.4);
// Log axes and nice steps: Math.pow(base, small exponents).
for (let i = 0; i < 600; i++) p(between(0, 20), between(-6, 6));
for (let i = 0; i < 400; i++) p(between(0.9, 1.1), between(-500, 500));
for (let i = 0; i < 300; i++) p(-between(0, 20), Math.floor(between(-30, 30)));
for (let i = 0; i < 300; i++) p(-between(0, 20), between(-5, 5));
for (let i = 0; i < 600; i++) p(Math.abs(anyDouble(-1074, 1023)), anyDouble(-30, 10));
for (let i = 0; i < 200; i++) p(anyDouble(-20, 20), pick([2, 3, -1, 0.5, 4, 1.5, -2.5, 7]));

const text = lines.join('\n') + '\n';
if (check) {
    const old = fs.readFileSync(outPath, 'utf8');
    // The first line names the V8 version; compare the values only.
    const body = (s) => s.slice(s.indexOf('\n') + 1);
    if (body(old) !== body(text)) {
        console.error(`${outPath} differs from this Node's Math.exp and Math.pow`);
        process.exit(1);
    }
    console.log(`${outPath}: ${lines.length - 1} values match`);
} else {
    fs.writeFileSync(outPath, text);
    console.log(`wrote ${outPath}: ${lines.length - 1} values`);
}
