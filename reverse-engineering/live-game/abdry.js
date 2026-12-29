// abdry.js <tag>: A/B summary for runs without GPU pass timing: frame time, GPU busy and idle share, submit time per side and scene (WINMAC_METAL_CPU_TIMES lines, only 5 s windows inside one side).
const fs = require('fs'), tag = process.argv[2]; const log = fs.readFileSync(`${process.env.HOME}/Downloads/winmac-recorder/bench-logs/${tag}.log`, 'latin1').replace(/\x1b\[[0-9;]*m/g, '').split('\n');
const sc = fs.readFileSync(`data/${tag}.scenes`, 'utf8').trim().split('\n').map(l => l.split(' ')).map(([t, n]) => [+t, n]); const T = s => Date.parse(s.endsWith('Z') ? s : s + 'Z') / 1000; let now = 0; const flips = [], W = [];
for (const l of log) { const d = /^(\d{4}-\d\d-\d\dT[\d:.]+Z?)/.exec(l); if (d) now = T(d[1]); let m;
  if (/WINMAC_AB: started/.test(l)) flips.push([now, 'A']); if (m = /frames after this one run on side (\w)/.exec(l)) flips.push([now, m[1]]);
  if (m = /cpu in calls \(5 s\): present (\d+) ms\/(\d+).* submit (\d+) ms.*gpu busy (\d+) ms idle (\d+) ms/.exec(l)) W.push([now, +m[2], +m[4], +m[5], +m[3], +m[1]]);
  if ((m = /frame summary .*fps=([\d.]+) frame_ms=([\d.]+) gpu_ms=([\d.]+)/.exec(l))) W.push([now, null, +m[2], +m[3]]); }
// Stand-in runs that switch between our code and the game's (SGA_STANDIN_AB): those times count, A = ours, B = the game's own code (counting stubs in both).
const own = `data/${tag}.counts.ab`; if (fs.existsSync(own)) { flips.length = 0; for (const l of fs.readFileSync(own, 'utf8').trim().split('\n')) { const [t, s] = l.split(' '); flips.push([+t, s]); } }
const side = (a, b) => { let s = flips.length ? null : 'A'; for (const [t, x] of flips) if (t <= a) s = x; for (const [t] of flips) if (t > a && t < b) return null; return s; };
const mean = a => a.reduce((x, y) => x + y, 0) / a.length, se = a => Math.sqrt(a.reduce((x, y) => x + (y - mean(a)) ** 2, 0) / Math.max(1, a.length - 1) / a.length); const f = (a, n = 1) => a.length ? `${mean(a).toFixed(n)} ±${(2 * se(a)).toFixed(n)}` : '-';
{ const o = `data/${tag}.out`; if (fs.existsSync(o) && /^FAILED/m.test(fs.readFileSync(o, 'utf8'))) console.log('*** THIS RUN FAILED, numbers are partial: ' + /^FAILED.*/m.exec(fs.readFileSync(o, 'utf8'))[0]); }
console.log(flips.length, 'flips'); for (let i = 0; i < sc.length; i++) { const from = sc[i][0], to = (sc[i + 1] || [1e12])[0]; for (const s of ['A', 'B']) { const w = W.filter(([t]) => t > from + 12 && t < to && side(t - 5.8, t + 0.2) === s), c = w.filter(x => x[1] !== null), g = w.filter(x => x[1] === null); if (!g.length) continue;
  console.log(sc[i][1].padEnd(15), s, 'frame ms', f(g.map(x => x[2])), '| gpu ms', f(g.map(x => x[3])), '| idle % ', f(c.map(x => 100 * x[3] / (x[2] + x[3]))), '| submit ms/frame', f(c.map(x => x[4] / x[1])), '| present ms/frame', f(c.map(x => x[5] / x[1])), '| n', g.length); } }
