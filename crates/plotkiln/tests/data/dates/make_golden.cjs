// Writes dates_golden.json: plotly.js 4.3.1's own lib/dates.js run on a
// fixed set of inputs, for the unit tests in src/native/dates.rs.
//
//   TZ=UTC node --experimental-strip-types -r ./tshook.cjs make_golden.cjs PLOTLY_DIR
//
// PLOTLY_DIR is a plotly.js checkout with its node_modules installed.
// tshook.cjs (next to this file) lets node load plotly.js's .ts sources and
// stubs the two modules dates.js needs only for warnings and world calendars.
'use strict';
const path = require('path');
const fs = require('fs');
const dir = process.argv[2];
const L = require(path.join(dir, 'src/lib/dates.js'));
const timeFormat = require(path.join(dir, 'node_modules/d3-time-format')).timeFormat;

// A fixed pseudo-random sequence (mulberry32) so the file is reproducible.
let seed = 12345;
function rnd() {
    seed |= 0; seed = (seed + 0x6D2B79F5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
const DAY = 86400000;
const times = [0, -1, 1, 0.04, 0.05, 0.06, 0.95, 999.95, 59999.96, DAY - 0.04,
    946684800000, 946684800000.5, 1704067200000, 1704435009404.4, -62198755200000,
    -377705116800000, 253402300799999.9, 951782400000, 951868800000];
for (let i = 0; i < 120; i++) {
    const scale = [1e3, 1e5, 1e8, 1e10, 1e12, 3e14][i % 6];
    let x = (rnd() * 2 - 1) * scale;
    if (i % 3 === 0) x = Math.round(x);
    if (i % 5 === 0) x = Math.round(x / 1000) * 1000 + [0, 0.1, 0.5, 0.05, 999.99][i % 4];
    times.push(x);
}
const ranges = [0, 1000, 299999, 300000, 3 * 3600000 - 1, 3 * 3600000, 90 * DAY - 1, 90 * DAY, 1e13];
const out = {ms2DateTime: [], dateTime2ms: [], incrementMonth: [], formatDate: []};
for (const x of times) {
    for (const r of ranges) out.ms2DateTime.push([x, r, L.ms2DateTime(x, r)]);
    for (const dm of [1, -1, 3, 12, -13, 25]) out.incrementMonth.push([x, dm, L.incrementMonth(x, dm)]);
}
const strings = ['2020', '2020-02', '2020-02-29 23:59:59.9999', '-0044-03-15', '1970-01-01 00:00:00.001',
    '2024-01-05 06:10:09.4044', '9999-12-31 23:59:59.9999', '-9999', '2000-01-01 12:00:30.5',
    '1999-12-31T23:59', '2010-06-15 7', ' 2010-06-15 ', '2010-06-15 07:05:03.123456789'];
for (const s of strings) out.dateTime2ms.push([s, L.dateTime2ms(s)]);
const extra = {year: '%Y', month: '%b %Y', dayMonth: '%b %-d', dayMonthYear: '%b %-d, %Y'};
const fmts = ['', '%Y-%m-%d', '%a %A %b %B %d %e %H %I %j %L %m %M %p %q %S %u %w %y %Y',
    '%-d %_d %0e %-H %_I %-j %-m %_M %-S %-y %_Y', '%f|%3f|%1f|%9f|%h|%Hh', '%H:%M:%S.%2f', 'Q%q %Y',
    '%-I:%M %p'];
const trs = ['y', 'm', 'd', 'M', 'S', 0, 1, 2, 3, 4];
times.forEach((x, i) => {
    for (const fmt of fmts) {
        if (fmt) out.formatDate.push([x, fmt, 'd', L.formatDate(x, fmt, 'd', timeFormat, 'gregorian', extra)]);
        else for (const tr of trs) out.formatDate.push([x, '', tr, L.formatDate(x, '', tr, timeFormat, 'gregorian', extra)]);
    }
});
fs.writeFileSync(path.join(__dirname, 'dates_golden.json'), JSON.stringify(out) + '\n');
