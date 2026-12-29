// batches.js <run folder> [last seconds]: where the time of a batch of reads goes, and the two orders of reading side by side
const fs = require('fs'), [dir, last = 1e9] = process.argv.slice(2);
const b = [], o = []; for (const l of fs.readFileSync(`${dir}/reads.csv`, 'utf8').split('\n').slice(0, -1)) { if (l.startsWith('batch,')) { const v = l.split(',').map(Number); b.push({ a: v[1], w: v[2], s: v[3], q: v[4], n: v[5] }) } else if (l.startsWith('order,')) { const v = l.split(','); o.push([+v[1], v[2]]) } }
const end = b.reduce((m, x) => Math.max(m, x.s), 0), from = end - last * 1e6;
const speed = []; try { const w = fs.readFileSync(`${__dirname}/../scenemod/waits.log`, 'utf8').trim().split('\n').map(l => l.split(' ')); let k = w.length - 1; while (k > 0 && +w[k - 1][0] < +w[k][0]) k--; const run = w.slice(k), t = fs.statSync(`${__dirname}/../scenemod/waits.log`).mtimeMs * 1e3, z = +run[run.length - 1][0]; for (const r of run) speed.push([t - (z - r[0]) * 1e6, +r[2]]) } catch {}
const speedAt = t => { let v = 0; for (const [at, s] of speed) { if (at >= t) return s; v = s } return v };
const order = t => { let r = 'smallest'; for (const [at, w] of o) if (at <= t) r = w; return r }, near = t => o.some(([at]) => t >= at - 1e6 && t < at + 2e6);
const byAsk = [...b].sort((x, y) => x.a - y.a || x.n - y.n);
// How long an older batch was still unwritten while this one, written, waited to be seen.
let done = 0; for (const x of byAsk) { x.held = Math.max(0, Math.min(x.s, done) - x.w); done = Math.max(done, x.w) }
const q = (v, p) => v.length ? (v.sort((x, y) => x - y)[Math.min(v.length - 1, Math.floor(v.length * p))] / 1000).toFixed(0) : '-', row = (n, g) => console.log(n.padEnd(26), String(g.length).padStart(6), ...[x => x.w - x.a, x => x.s - x.w, x => x.held, x => x.s - x.a].map(f => { const v = g.map(f); return `${q(v, .5)} / ${q(v, .9)}`.padStart(15) }));
console.log('ms, middle / 9 of 10'.padEnd(26), 'batches', 'asked->written', 'written->seen', 'of it held', 'asked->seen'); const use = byAsk.filter(x => x.a > from); row('all', use);
for (const w of ['smallest', 'oldest']) { const g = use.filter(x => order(x.a) == w && !near(x.a)); row(w + ' first', g); row('  standing', g.filter(x => speedAt(x.a) < 2)); row('  speed 20 and more', g.filter(x => speedAt(x.a) >= 20)) }
const spans = {}; for (const x of use) (spans[x.q] ??= []).push(x); console.log('\nby queue:'); for (const [k, g] of Object.entries(spans).sort((a, b) => b[1].length - a[1].length).slice(0, 8)) row('queue ' + k, g);
