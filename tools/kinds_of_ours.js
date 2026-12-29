// node kinds_of_ours.js <listings...>: the pieces the layer adds itself (no place of the game), by what they hold: middle ms a frame, pieces, bytes
const fs = require('fs'), files = process.argv.slice(2), per = [];
for (const f of files) {
  const by = {}; let head = null, ms = 0;
  for (const l of fs.readFileSync(f, 'utf8').split('\n')) {
    const h = l.match(/^ +\d+  (.*)/); if (h) { head = / from \+0x/.test(h[1]) ? null : h[1].split(':')[0]; ms = 0; continue; }
    if (!head) continue;
    const m = l.match(/\(([\d.]+) ms\)/); if (m && /on the GPU/.test(l)) { ms = +m[1]; continue; }
    if (/^ {6}(nothing|barriers|buffer|copies|draws|pipelines set|texture|ray|bottom|top|[a-z ]+ \d)/.test(l) && !/pipelines:/.test(l)) {
      const key = head + ': ' + l.trim().split(', ').filter(x => !/^bytes|^barriers|^threadgroups|^vert|^inst|^tri/.test(x)).map(x => x.replace(/ [\d.]+.*$/, '')).join(' + ');
      const b = l.match(/bytes copied[^,]* (\d+)/); const s = by[key] ??= [0, 0, 0]; s[0] += ms; s[1]++; s[2] += b ? +b[1] : 0; head = null;
    }
  }
  per.push(by);
}
const mid = a => a.sort((x, y) => x - y)[a.length >> 1];
for (const [k, v] of [...new Set(per.flatMap(Object.keys))].map(k => [k, [0, 1, 2].map(i => mid(per.map(p => p[k]?.[i] || 0)))]).sort((a, b) => b[1][0] - a[1][0]).slice(0, 16)) console.log(v[0].toFixed(2), 'ms', String(v[1]).padStart(4), 'pieces', String(v[2]).padStart(9), 'bytes ', k.slice(0, 150));
