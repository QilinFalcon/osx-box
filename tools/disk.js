// disk.js <run folder> [last seconds]: is the disk slow, or the queue before it? Times of reads by size, and how many ran while others waited.
const fs = require('fs'), [dir, last = 0] = process.argv.slice(2);
let r = fs.readFileSync(`${dir}/reads.csv`, 'utf8').split('\n').slice(0, -1).filter(l => l.startsWith('read,')).map(l => { const v = l.split(','); return { a: +v[1], s: +v[2], e: +v[3], out: +v[6], src: +v[7], pack: /ttpf/.test(v[8]) } });
const end = r.reduce((m, x) => Math.max(m, x.e), 0); if (+last) r = r.filter(x => x.e > end - last * 1e6);
const q = (v, p) => v.length ? (v[Math.min(v.length - 1, Math.floor(v.length * p))] / 1000).toFixed(2) : '-';
console.log('source size        n   read+unpack ms: middle, 9/10, 99/100, longest | wait ms: middle, 9/10 | MB/s of one thread');
for (const [lo, hi] of [[0, 16], [16, 64], [64, 256], [256, 1024], [1024, 1e9]]) { const g = r.filter(x => x.src >= lo * 1024 && x.src < hi * 1024), t = g.map(x => x.e - x.s).sort((a, b) => a - b), w = g.map(x => x.s - x.a).sort((a, b) => a - b); if (g.length) console.log(`${lo}..${hi} KB`.padEnd(16), String(g.length).padStart(6), q(t, .5), q(t, .9), q(t, .99), q(t, 1), '|', q(w, .5), q(w, .9), '|', (g.reduce((n, x) => n + x.src, 0) / t.reduce((n, x) => n + x, 0)).toFixed(0)) }
const ev = []; for (const x of r) ev.push([x.a, 0, 1], [x.s, 0, -1], [x.s, 1, 1], [x.e, 1, -1]); ev.sort((a, b) => a[0] - b[0]);
let w = 0, n = 0, t = ev[0][0]; const by = {}, wt = {}; for (const [at, k, d] of ev) { if (w > 0) { by[n] = (by[n] || 0) + at - t; wt[n] = (wt[n] || 0) + (at - t) * w } k ? n += d : w += d; t = at }
const all = Object.values(by).reduce((a, b) => a + b, 0), wa = Object.values(wt).reduce((a, b) => a + b, 0);
console.log(`\nwhile something waited (${(all / 1e6).toFixed(1)} s of ${((end - r[0].a) / 1e6).toFixed(0)} s), reads running at once: share of the time | share of all waiting`); for (const k in by) console.log(`${k}: ${(100 * by[k] / all).toFixed(0)}% | ${(100 * wt[k] / wa).toFixed(0)}%`);
