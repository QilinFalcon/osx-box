// absum.js <tag>: sides A and B of a WINMAC_AB run, per scene: fps from the labelled frame lines, GPU ms a frame from 5 s windows that lie inside one side.
const fs = require('fs'), tag = process.argv[2];
const log = fs.readFileSync(`${process.env.HOME}/Downloads/winmac-recorder/bench-logs/${tag}.log`, 'latin1').replace(/\x1b\[[0-9;]*m/g, '').split('\n');
const sc = fs.readFileSync(`data/${tag}.scenes`, 'utf8').trim().split('\n').map(l => l.split(' ')).map(([t, n]) => [+t, n]);
const T = s => Date.parse(s.endsWith('Z') ? s : s + 'Z') / 1000; let now = 0; const flips = [], frames = [], gpu = [];
for (const l of log) { const d = /^(\d{4}-\d\d-\d\dT[\d:.]+Z?)/.exec(l); if (d) now = T(d[1]); let m;
  if (/WINMAC_AB: started/.test(l)) flips.push([now, 'A']);
  if (m = /frames after this one run on side (\w)/.exec(l)) flips.push([now, m[1]]);
  if (m = /frame presented|fps/.test(l) && /\bfps[=: ]+"?([\d.]+)/.exec(l)) frames.push([now, +m[1]]);
  if (m = /gpu times \(5 s, \d+ submits\): compute (\d+) ms in (\d+) encoders \((\d+) dispatches\), render (\d+) ms in (\d+) passes/.exec(l)) gpu.push([now, +m[1], +m[4], +m[2], +m[5]]); }
const side = (a, b) => { let s = null; for (const [t, x] of flips) if (t <= a) s = x; for (const [t] of flips) if (t > a && t < b) return null; return s; };
const mean = a => a.reduce((x, y) => x + y, 0) / a.length, sd = a => Math.sqrt(mean(a.map(x => (x - mean(a)) ** 2)));
console.log(`${flips.length} flips, ${frames.length} frame lines, ${gpu.length} GPU windows`);
for (let i = 0; i + 1 < sc.length; i++) { const [from, name] = sc[i], to = sc[i + 1][0]; const r = { A: { fps: [], c: [], g: [], p: [] }, B: { fps: [], c: [], g: [], p: [] } };
  for (const [t, f] of frames) { if (t < from + 10 || t > to) continue; const s = side(t - 5.2, t - 0.05); if (s) r[s].fps.push(f); }
  for (const [t, c, g, , p] of gpu) { if (t < from + 10 || t > to) continue; const s = side(t - 5.6, t + 0.1); if (!s) continue; const near = frames.filter(([u]) => u > t - 5 && u < t + 5).map(x => x[1]); if (!near.length) continue; const n = mean(near) * 5; r[s].c.push(c / n); r[s].g.push(g / n); r[s].p.push(p / n); }
  for (const s of ['A', 'B']) if (r[s].fps.length && r[s].c.length) console.log(name.padEnd(16), s, `fps ${mean(r[s].fps).toFixed(2)} (sd ${sd(r[s].fps).toFixed(2)}, n ${r[s].fps.length})`, `GPU ms: compute ${mean(r[s].c).toFixed(1)} (sd ${sd(r[s].c).toFixed(1)}), render ${mean(r[s].g).toFixed(1)} (sd ${sd(r[s].g).toFixed(1)}), passes ${mean(r[s].p).toFixed(0)}, windows ${r[s].c.length}`); }
