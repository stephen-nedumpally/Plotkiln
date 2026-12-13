// Runs js/dist/fallback.js in a bare V8 context (no Node globals) to catch
// shim errors quickly, before the QuickJS build. Not a substitute for the
// Rust tests: QuickJS differs from V8 in places.
// Usage: node js/test/vm_smoke.js <figure.json> [out.svg]
'use strict';
const fs = require('fs');
const vm = require('vm');
const path = require('path');
const src = fs.readFileSync(path.join(__dirname, '..', 'dist', 'fallback.js'), 'utf8');
const ctx = vm.createContext({});
vm.runInContext('globalThis.globalThis = globalThis;', ctx);
const t0 = Date.now();
vm.runInContext(src, ctx, { filename: 'fallback.js' });
const t1 = Date.now();
const fig = fs.readFileSync(process.argv[2], 'utf8');
ctx.__fig = fig;
vm.runInContext('__plotkiln_start(__fig, "{}")', ctx);
(async () => {
  for (let i = 0; i < 1000; i++) {
    await new Promise((r) => setImmediate(r));
    const st = JSON.parse(vm.runInContext('__plotkiln_runTimers(1000); __plotkiln_poll()', ctx));
    if (st.done) {
      if (st.error) { console.error('ERROR', st.error); process.exit(1); }
      console.log('ok load', t1 - t0, 'ms, render', Date.now() - t1, 'ms, svg', st.svg.length, 'chars');
      if (process.argv[3]) fs.writeFileSync(process.argv[3], st.svg);
      return;
    }
  }
  console.error('timeout'); process.exit(1);
})();
