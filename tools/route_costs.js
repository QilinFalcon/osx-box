// node route_costs.js <run folder> <run folder>: what two builds need for the same way (tools/route.sh): the frames of the flight, and the GPU's ms a frame by place over the timed frames both have
const fs = require('fs'), D = __dirname + '/../local/recordings/';
const read = r => {
  const d = D + r + '/', [from, to] = fs.readFileSync(d + 'flight.txt', 'utf8').trim().split(' ').map(Number);
  const rows = fs.readFileSync(d + 'b.frames', 'utf8').trim().split('\n').slice(1).map(l => l.split(',').map(Number)).filter(x => x[0] > from && x[0] <= to);
  const gaps = rows.map(x => x[2]).sort((a, b) => a - b), at = q => gaps[Math.floor(gaps.length * q)];
  const step = rows.slice(1).reduce((s, x, i) => s + Math.abs(x[2] - rows[i][2]), 0) / (rows.length - 1);
  console.log(`${r}: ${rows.length} frames, ${(1000 / (gaps.reduce((a, b) => a + b, 0) / gaps.length)).toFixed(1)} fps, gap median ${at(.5).toFixed(1)}, slowest tenth from ${at(.9).toFixed(1)}, slowest hundredth from ${at(.99).toFixed(1)} ms, step between neighbours ${step.toFixed(1)} ms`);
  const listed = {};
  for (const f of fs.readdirSync(d + 'listed')) {
    const t = fs.readFileSync(d + 'listed/' + f, 'utf8'); const places = {}; let place = null, timed = 0;
    for (const l of t.split('\n')) {
      const h = l.match(/^ +\d+  (compute|render pass|upscale)( from (\+0x[0-9a-f]+))?/); if (h) { place = (h[1] === 'render pass' ? 'pass ' : h[1] === 'upscale' ? 'upscale ' : '') + (h[3] || 'ours'); continue; }
      const m = l.match(/on the GPU from .* \(([\d.]+) ms\)/); if (m && place) { places[place] = (places[place] || 0) + +m[1]; timed++; }
    }
    if (timed > 200) listed[f] = places;
  }
  return listed;
};
const [a, b] = process.argv.slice(2).map(read), both = Object.keys(a).filter(f => b[f] && f.startsWith('at'));
// The middle over the frames: now and then a pass stands waiting for the frame before (5 to 57 ms), and its time is that wait.
const middle = l => { const s = {}; for (const p of new Set(both.flatMap(f => Object.keys(l[f])))) s[p] = both.map(f => l[f][p] || 0).sort((x, y) => x - y)[both.length >> 1]; return s; };
const x = middle(a), y = middle(b), all = s => Object.values(s).reduce((p, q) => p + q, 0);
console.log(`${both.length} timed frames of both; pieces together ${all(x).toFixed(1)} -> ${all(y).toFixed(1)} ms`);
for (const p of Object.keys({ ...x, ...y }).sort((p, q) => (x[q] || 0) - (x[p] || 0)).slice(0, 34)) console.log(p.padEnd(22), (x[p] || 0).toFixed(2).padStart(6), (y[p] || 0).toFixed(2).padStart(6), ((y[p] || 0) - (x[p] || 0)).toFixed(2).padStart(6));
