// Compares rendered PNGs with reference PNGs the way plotly.js's own image
// tests do (test/image/compare_pixels_test.mjs upstream): pixelmatch with a
// colour threshold of 0.4, images must have the same size.
//
// Input (stdin): JSON lines {"name", "test", "reference"} (file paths).
// Output (stdout): JSON lines {"name", "status", "diff_pixels", "total_pixels",
//   "diff_ratio", "width", "height", "ref_width", "ref_height"}.
// status: "match" (0 differing pixels), "diff", "size_mismatch", "missing".
// Optional: --diff-dir DIR writes a diff image for every non-match.
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';
import pixelmatch from 'pixelmatch';
import { PNG } from 'pngjs';

const args = process.argv.slice(2);
const diffDir = args.includes('--diff-dir') ? args[args.indexOf('--diff-dir') + 1] : null;
const threshold = args.includes('--threshold') ? Number(args[args.indexOf('--threshold') + 1]) : 0.4;
if (diffDir) fs.mkdirSync(diffDir, { recursive: true });

const rl = readline.createInterface({ input: process.stdin });
for await (const line of rl) {
  if (!line.trim()) continue;
  const { name, test, reference } = JSON.parse(line);
  const out = { name, status: 'missing', diff_pixels: null, total_pixels: null, diff_ratio: null };
  try {
    if (!fs.existsSync(test) || !fs.existsSync(reference)) {
      console.log(JSON.stringify(out));
      continue;
    }
    const a = PNG.sync.read(fs.readFileSync(reference));
    const b = PNG.sync.read(fs.readFileSync(test));
    Object.assign(out, { width: b.width, height: b.height, ref_width: a.width, ref_height: a.height });
    if (a.width !== b.width || a.height !== b.height) {
      out.status = 'size_mismatch';
    } else {
      const diff = diffDir ? new PNG({ width: a.width, height: a.height }) : null;
      const n = pixelmatch(a.data, b.data, diff ? diff.data : null, a.width, a.height, { threshold });
      out.diff_pixels = n;
      out.total_pixels = a.width * a.height;
      out.diff_ratio = n / out.total_pixels;
      out.status = n === 0 ? 'match' : 'diff';
      if (diff && n > 0) fs.writeFileSync(path.join(diffDir, name + '.png'), PNG.sync.write(diff));
    }
  } catch (e) {
    out.status = 'error';
    out.error = String(e);
  }
  console.log(JSON.stringify(out));
}
