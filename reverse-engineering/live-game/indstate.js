// indstate.js <frame>...: for every indirect dispatch, the state (access) the game last put its argument buffer in. "marked" = the last barrier naming that buffer leaves it readable as indirect arguments (access 0x200). Lists are read in capture order, so state carries between lists only as far as that order is the submit order.
const fs = require('fs'); const T = { marked: 0, other: 0, never: 0, mixed: 0 }, why = {};
for (const f of process.argv.slice(2)) { const st = {}; let list = '', comp = false;
  for (const l of fs.readFileSync(f, 'latin1').split('\n')) { const k = l.split(' ')[0]; if (l.startsWith('== list')) { list = l.slice(0, 60); comp = false; continue; }
    if (k === 'program') { comp = /compute=/.test(l); continue; }
    if (k === 'barrier') { for (const m of l.matchAll(/\[e (\w+)\/buffer\/\d+ (\w+)>(\w+) sync (\w+)>(\w+)/g)) st[m[1]] = { a: parseInt(m[3], 16), l: list, t: m[0] }; continue; }
    if (k === 'indirect' && comp) { const m = /args (\w+)\/buffer\/(\d+)/.exec(l); if (!m) { T.mixed++; continue; } const s = st[m[1]]; if (!s) { T.never++; why['never ' + m[2]] = (why['never ' + m[2]] || 0) + 1; } else if (s.a & 0x200) T.marked++; else { T.other++; const w = `size ${m[2]} access ${s.a.toString(16)} ${s.l === list ? 'same list' : 'earlier list'}`; why[w] = (why[w] || 0) + 1; } } } }
console.log(T); for (const [w, n] of Object.entries(why).sort((a, b) => b[1] - a[1]).slice(0, 25)) console.log(n, w);
