// pass_kinds.js <timed frames...>: GPU time by kind of piece, the mean of the frames: passes without a draw, by what they do to their targets
const fs = require('fs'), sum = {}; let frames = 0;
for (const path of process.argv.slice(2)) {
  const pieces = []; let c;
  for (const l of fs.readFileSync(path, 'utf8').split('\n')) {
    let m = l.match(/^ {0,3}(\d+)  (compute|render pass|\S+).*: (\d+) words/);
    if (m) { pieces.push(c = { kind: m[2], a: 0, b: 0, draws: 0, size: '', text: '' }); continue; }
    if (!c) continue;
    c.text += l + '\n';
    if (m = l.match(/on the GPU from ([\d.]+) ms to ([\d.]+) ms/)) { c.a = +m[1]; c.b = +m[2]; }
    if (m = l.match(/draws (\d+)/)) c.draws += +m[1];
    if (!c.size && (m = l.match(/(?:colour \d|depth).*?\((\d+ x \d+)/))) c.size = (l.includes('depth') ? 'depth only ' : 'colour ') + m[1];
  }
  if (pieces.length < 100) continue;
  frames++; let end = 0;
  for (const p of pieces.filter(p => p.b > p.a).sort((x, y) => x.a - y.a)) {
    const own = Math.max(0, p.b - Math.max(end, p.a)); end = Math.max(end, p.b);
    const key = p.kind === 'compute' ? 'compute' : `${p.draws ? 'draws' : 'no draws'}, ${p.size}`;
    const s = sum[key] ??= [0, 0, 0]; s[0] += own; s[1]++; s[2] += p.draws;
  }
}
console.log(frames, 'frames; own ms, pieces, draws a frame');
for (const [k, [ms, n, d]] of Object.entries(sum).sort((a, b) => b[1][0] - a[1][0]).slice(0, 24)) console.log((ms / frames).toFixed(2).padStart(6), (n / frames).toFixed(1).padStart(6), (d / frames).toFixed(0).padStart(6), ' ', k);
