// Frames a second while driving, second by second: node fps_driving.js run78 run80. Speeds from the run's own rows of waits.log
// (the live one for a run that has no copy); that file is added to by every run, so its last run counts.
const fs = require('fs'), here = __dirname + '/../';
for (const run of process.argv.slice(2)) {
  const own = `${here}local/recordings/${run}/`, from = f => fs.existsSync(own + f) ? own + f : here + 'local/live-game/scenemod/' + f;
  let speeds = fs.readFileSync(from('waits.log'), 'utf8').trim().split('\n').map(l => l.split(' ')).map(r => [+r[0], +r[2]]).filter(r => r.every(Number.isFinite));
  speeds = speeds.slice(speeds.findLastIndex((r, i) => i && r[0] < speeds[i - 1][0]) + 1 || 0);
  const rows = fs.readFileSync(from('timeline.csv'), 'utf8').trim().split('\n').map(l => l.split(','));
  const start = +rows[0][0], goes = rows.filter(r => r[1] === 'goes').map(r => (+r[0] - start) / 1e7);
  const busy = rows.filter(r => r[1] === 'passes' && +r[2] > 40).map(r => (+r[0] - start) / 1e7);
  const world = new Set(busy.map(Math.floor)), second = new Map();
  for (const t of goes) second.set(Math.floor(t), (second.get(Math.floor(t)) || 0) + 1);
  const speed = t => speeds.findLast(([s]) => s <= t)?.[1] ?? 0;
  for (const [name, low, high] of [['standing', 0, .5], ['driving 12+', 12, 999], ['driving 24+', 24, 999]]) {
    // Per second of the clock; the last, unfinished second is left out.
    const f = [...second].filter(([t]) => world.has(t) && t < Math.floor(goes.at(-1)) && speed(t) >= low && speed(t) < high).map(([, n]) => n).sort((a, b) => a - b);
    if (!f.length) continue;
    const share = n => (100 * f.filter(x => x <= n).length / f.length).toFixed(0) + ' %';
    console.log(run, name.padEnd(12), String(f.length).padStart(4), 's; mean', (f.reduce((a, b) => a + b, 0) / f.length).toFixed(1), 'worst 10 %', f[Math.floor(f.length * .1)], '; seconds at 15 or less', share(15));
  }
}
