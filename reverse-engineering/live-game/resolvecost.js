// resolvecost.js <tag> <scene> [regex]: GPU time of the encoders that START with a program whose name matches (default the ray hit materials), from a run with TIMES=1 (whole runs of dispatches stay in one encoder) or TIMES=2 (one encoder per program). Medians over 5 s windows, and per frame.
// Rows are by first program, so an encoder that starts with something else and holds such a program later is not counted, and the reverse is.
const fs = require('fs'), [tag, scene, re = 'RaytracingResolve|DummyResolve'] = process.argv.slice(2), R = new RegExp(re);
const log = fs.readFileSync(`${process.env.HOME}/Downloads/winmac-recorder/bench-logs/${tag}.log`, 'latin1').replace(/\x1b\[[0-9;]*m/g, '').split('\n');
const sc = fs.readFileSync(`${__dirname}/data/${tag}.scenes`, 'utf8').trim().split('\n').map(l => l.split(' ')), i = sc.findIndex(s => s[1] === scene), from = +sc[i][0] + 12, to = +sc[i + 1][0];
const name = {}, prog = {}, W = []; let now = 0, cur = null;
for (const l of log) { const d = /^(\d{4}-\d\d-\d\dT[\d:.]+)/.exec(l); if (d) now = Date.parse(d[1] + 'Z') / 1000; let m;
  if (m = /program first seen stage="?\w+"? hash="?(\w+)"? program=(\S+)/.exec(l)) name[m[1]] = m[2]; if (m = /compute pipeline made handle=0x([0-9a-f]+).*?([0-9a-f]{16})/.exec(l)) prog[m[1]] = m[2];
  if (m = /frame summary .*fps=([\d.]+)/.exec(l)) { if (cur && !cur.fps) cur.fps = +m[1]; }
  if (m = /gpu times \(5 s, \d+ submits\): compute (\d+) ms in (\d+).*render (\d+) ms/.exec(l)) { cur = now >= from && now < to ? { c: +m[1], e: +m[2], r: +m[3], ms: 0, enc: 0, mixed: 0, calls: 0 } : null; if (cur) W.push(cur); }
  if (cur && (m = /by pipeline 0x([0-9a-f]+): ([\d.]+) ms in (\d+) encoders \((\d+) with other pipelines too\), (\d+) dispatches/.exec(l)) && R.test(name[prog[m[1]]] || '')) { cur.ms += +m[2]; cur.enc += +m[3]; cur.mixed += +m[4]; cur.calls += +m[5]; } }
const med = k => { const a = W.map(w => w[k]).filter(x => x != null).sort((x, y) => x - y); return a[a.length >> 1] || 0; }, f = 5 * med('fps');
console.log(`${tag} ${scene}: ${W.length} windows, ${med('fps').toFixed(1)} fps; compute ${med('c')} render ${med('r')} ms per 5 s; matching: ${med('ms').toFixed(0)} ms (${(100 * med('ms') / (med('c') + med('r'))).toFixed(1)}%), ${med('enc')} encoders (${med('mixed')} mixed), ${med('calls')} dispatches` + (f ? `; per frame ${(med('ms') / f).toFixed(2)} ms, ${(med('enc') / f).toFixed(1)} encoders, ${(med('calls') / f).toFixed(0)} dispatches; ${(1000 * med('ms') / med('enc')).toFixed(1)} us per encoder, ${(1000 * med('ms') / med('calls')).toFixed(2)} us per dispatch` : ''));
