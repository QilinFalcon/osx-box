// The links of a frame on the processor, from run/scenemod/timeline.csv: let go -> recording begins -> recording ends -> let go.
// node chain.js [timeline.csv] [waits.log]: with the second, by the speed of driving (m/s).
const fs = require('fs');
const [, , file = __dirname + '/../scenemod/timeline.csv', speeds] = process.argv;
const rows = fs.readFileSync(file, 'utf8').trim().split('\n').map(l => l.split(',')).filter(r => r.length === 3).map(([t, w, v]) => [+t / 1e4, w, +v]);
const frames = []; let f = null;
for (const [t, what, value] of rows) {
  if (what === 'goes') { if (f?.end) frames.push({ ...f, next: t }); f = { goes: t }; }
  else if (!f) continue;
  else if (what === 'recorders' && value > 0) f.begin ??= t;
  else if (what === 'recorders' && value === 0 && f.begin) { f.end = t; }
  else if (what === 'passes' && f.begin && !f.end) { if (value === 0) f.taken ??= t; f.most = Math.max(f.most || 0, value); }
  else if (what === 'waits') f.waits ??= t;
}
const good = frames.filter(f => f.next - f.goes < 250 && f.begin && f.waits && f.most > 40);
const mid = (a, q = .5) => { a = a.filter(Number.isFinite).sort((x, y) => x - y); return a.length ? a[Math.floor(q * (a.length - 1))].toFixed(1).padStart(7) : '      -'; };
const links = [['whole frame', f => f.next - f.goes], ['before recording begins', f => f.begin - f.goes], ['recording', f => f.end - f.begin], ['  of it after the last pass was taken', f => f.end - f.taken], ['after recording', f => f.next - f.end], ['main thread at work', f => f.waits - f.goes]];
const show = (title, some) => {
  const slow = [...some].sort((a, b) => (b.next - b.goes) - (a.next - a.goes)).slice(0, some.length >> 2);
  console.log(`${title}: ${some.length} frames; ms: middle, 90 %, middle of the slowest quarter`);
  for (const [name, of] of links) console.log('  ' + name.padEnd(40), mid(some.map(of)), mid(some.map(of), .9), mid(slow.map(of)));
};
if (!speeds) show('in the world', good);
else {
  // waits.log counts seconds from the start of the mod, as the first row of the timeline does.
  const at = fs.readFileSync(speeds, 'utf8').trim().split('\n').map(l => l.split(' ')).map(r => [+r[0], +r[2]]);
  const speed = f => at.findLast(([s]) => s <= (f.goes - rows[0][0]) / 1e3)?.[1];
  for (const [low, high] of [[0, .5], [.5, 12], [12, 24], [24, 99]]) show(`${low} to ${high} m/s`, good.filter(f => speed(f) >= low && speed(f) < high));
}
