// shows.js <run folder> [seconds at the end]: what stood around the showing of a frame, frames of the world only
const fs = require('fs');
const [names, ...lines] = fs.readFileSync(process.argv[2] + '/shows.csv', 'utf8').trim().split('\n').map(l => l.split(','));
const all = lines.filter(l => l.length === names.length).map(l => l.map(Number)), end = all.at(-1)[0], seconds = +process.argv[3] || 1e9;
const rows = all.filter(r => r[names.indexOf('works handed in')] > 90 && r[0] > end - seconds * 1e3);
console.log(rows.length, 'frames');
for (let i = 1; i < names.length; i++) {
  const v = rows.map(r => r[i]).sort((a, b) => a - b), at = q => v[Math.floor(q * (v.length - 1))].toFixed(2);
  console.log(names[i].padEnd(48), 'mean', (v.reduce((a, b) => a + b, 0) / v.length).toFixed(2), 'middle', at(.5), 'nine of ten', at(.9), 'most', at(1));
}
