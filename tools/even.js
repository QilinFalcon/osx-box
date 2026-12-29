// How evenly the frames come: node even.js run80 run81 [first seconds only]. "handed in" is when the game gave the frame to be
// shown (shows.csv); "on the screen" is when its picture came there, and the pictures and made frames together (screen.csv).
const fs = require('fs');
const args = process.argv.slice(2), most = args.find(a => /^\d+$/.test(a));
const table = path => {
  if (!fs.existsSync(path)) return [];
  const [names, ...rows] = fs.readFileSync(path, 'utf8').trim().split('\n').map(l => l.split(','));
  return rows.filter(r => r.length === names.length).map(r => Object.fromEntries(names.map((n, i) => [n, +r[i]])));
};
const say = (run, what, times) => {
  const gaps = [];
  for (let i = 1; i < times.length; i++) if (times[i] - times[i - 1] < 200 && (!most || times[i] - times[0] < most * 1e3)) gaps.push(times[i] - times[i - 1]);
  if (gaps.length < 2) return;
  const mean = a => a.reduce((s, x) => s + x, 0) / a.length, sorted = [...gaps].sort((a, b) => a - b), at = q => sorted[Math.floor(q * (gaps.length - 1))].toFixed(1);
  console.log(run, what.padEnd(26), String(gaps.length).padStart(5), 'gaps; mean', mean(gaps).toFixed(1), 'ms; 10 / 50 / 90 / 99 %', at(.1), at(.5), at(.9), at(.99), '; step between neighbours', mean(gaps.slice(1).map((g, i) => Math.abs(g - gaps[i]))).toFixed(1));
};
for (const run of args.filter(a => a !== most)) {
  const folder = `${__dirname}/../local/recordings/${run}/`, shows = table(folder + 'shows.csv').filter(r => r['works handed in'] > 90);
  say(run, 'handed in', shows.map(r => r['asked ms']));
  const from = shows[0]?.['asked ms'], seen = table(folder + 'screen.csv').filter(r => r['on the screen ms'] > from).sort((a, b) => a['on the screen ms'] - b['on the screen ms']);
  say(run, 'on the screen, pictures', seen.filter(r => !r.made).map(r => r['on the screen ms']));
  say(run, 'on the screen, all', seen.map(r => r['on the screen ms']));
}
