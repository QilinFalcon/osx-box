// per_frame.js <run folder> [last seconds]: how many textures the engine asks for and switches in each frame, while a line of them waits
const fs = require('fs'), [dir, last = 170] = process.argv.slice(2);
const s = fs.readFileSync(`${dir}/slots.csv`, 'utf8').split('\n').slice(0, -1).map(l => { const v = l.split(','); return [+v[0], +v[1], +v[4], +v[5], v[2]] });
const sw = fs.readFileSync(`${dir}/textures.csv`, 'utf8').split('\n').slice(1, -1).map(l => +l.split(',')[9]).sort((a, b) => a - b);
const end = s[s.length - 1][0], was = new Map(), ev = [];
for (const [t, i, a, d, o] of s) { const w = was.get(i); if (w && w[2] == o) { if (a > w[0]) ev.push([t, 0]); if (d > w[1]) ev.push([t, 1]) } was.set(i, [a, d, o]) }
const group = v => { const g = []; let from = 0; for (const t of v) { if (g.length && t - g[g.length - 1][1] < 12e3) { g[g.length - 1][1] = t; g[g.length - 1][2]++ } else g.push([t, t, 1]) } return g };
for (const [name, v] of [['asked', ev.filter(e => !e[1]).map(e => e[0])], ['loaded', ev.filter(e => e[1]).map(e => e[0])], ['views written', sw]]) {
  const g = group(v.filter(t => t > end - last * 1e6)), n = g.map(x => x[2]).sort((a, b) => a - b), c = {}; for (const x of n) c[x] = (c[x] || 0) + 1;
  console.log(`${name}: ${g.length} bursts, ${(g.length / last).toFixed(1)} a second; a burst: middle ${n[n.length >> 1]}, 9/10 ${n[Math.floor(n.length * .9)]}, 99/100 ${n[Math.floor(n.length * .99)]}, most ${n[n.length - 1]}; commonest sizes ${Object.entries(c).filter(([k]) => k > 20).sort((a, b) => b[1] - a[1]).slice(0, 8).map(([k, m]) => `${k} (${m}x)`).join(', ')}`);
}
