// Lets node load plotly.js sources for make_golden.cjs: tries `.ts` where a
// relative `.js` is missing, and gives lib/dates.js stubs for its logger and
// registry (used only for warnings and world calendars).
const M = require('module'); const fs=require('fs'); const path=require('path');
const orig = M._resolveFilename;
const stubs = {'./loggers': require.resolve('./stub_loggers.cjs'), '../registry': require.resolve('./stub_registry.cjs')};
M._resolveFilename = function(req, parent, ...r){
  if (stubs[req] && parent && parent.filename.includes('/src/lib/dates')) return stubs[req];
  try { return orig.call(this, req, parent, ...r); } catch(e){
    if (req.startsWith('.') && parent) { const p = path.resolve(path.dirname(parent.filename), req)+'.ts'; if (fs.existsSync(p)) return p; }
    throw e; }
};
