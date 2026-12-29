// indrule.js <frame>...: GPU stops per frame under three rules for indirect dispatches. any = after any barrier; asked = after a barrier to access 0x200; safe = asked, or a barrier out of a write state that names the argument's own buffer. Also: uses that "asked" would run without a stop although their buffer left a write state since the last stop.
const fs = require('fs'); const W = 0x10 | 0x400 | 0x4 | 0x20; let c = { any: 0, asked: 0, safe: 0, uses: 0, missed: 0 }, n = 0, why = {};
for (const f of process.argv.slice(2)) { n++; let any = false, ask = false, ask2 = false, comp = false, left = new Map(), left2 = new Map(), list = 0;
  for (const l of fs.readFileSync(f, 'latin1').split('\n')) { const k = l.split(' ')[0];
    if (l.startsWith('== list')) { comp = false; any = ask = ask2 = false; left.clear(); left2.clear(); continue; } // a new list starts a new encoder
    if (k === 'program') { comp = /compute=/.test(l); continue; }
    if (k === 'barrier') { any = true; if (!/\[e /.test(l)) ask = ask2 = true; for (const m of l.matchAll(/\[e (\w+)\/buffer\/\d+ (\w+)>(\w+) sync/g)) { if (parseInt(m[3], 16) & 0x200) ask = ask2 = true; if (parseInt(m[2], 16) & W) { left.set(m[1], m[2] + '>' + m[3]); left2.set(m[1], 1); } } continue; }
    if (k !== 'indirect' || !comp) continue; const m = /args (\w+)\/buffer/.exec(l); c.uses++;
    if (any) { c.any++; any = false; }
    if (ask) { c.asked++; ask = false; left.clear(); } else if (left.has(m[1])) { c.missed++; const w = left.get(m[1]); why[w] = (why[w] || 0) + 1; }
    if (ask2 || left2.has(m[1])) { c.safe++; ask2 = false; left2.clear(); } } }
for (const k in c) c[k] = +(c[k] / n / 2).toFixed(1); console.log(n + ' captures, per frame', c, 'missed by transition', why);
