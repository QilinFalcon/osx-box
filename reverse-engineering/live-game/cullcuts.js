// cullcuts.js <frame file>: every culling batch with the game pass that asked for it, and the draws until the next batch.
const f = process.argv[2]; const { L, C, byFn } = require('./chains.js'); let prog = '', cur = null; const rows = []; let bound = '';
const passOf = n => { const c = C[n] || []; const a = c.find(x => byFn.has(x)); return a ? String(byFn.get(a)) : '?'; };
for (let i = 0; i < L.length; i++) { const l = L[i], k = l.split(' ', 1)[0], n = (/ @(\d+)$/.exec(l) || [])[1];
  if (k === 'program') prog = l; else if (k === 'targets') bound = l; else if (k === '====') rows.push({ frame: l });
  else if (k === 'indirect' && /compute=(3b471c12|9f017d90|9146291b)/.test(prog)) { if (!cur || cur.draws || cur.n >= 3) { cur = { line: i + 1, pass: passOf(n), n: 0, draws: 0, list: 0, by: {}, size: '' }; rows.push(cur); } cur.n++; }
  else if (/^(draw|indirect)/.test(k) && !/compute=/.test(prog) && cur) { cur.draws++; const p = passOf(n); cur.by[p] = (cur.by[p] || 0) + 1; cur.size = (/\/(\d+x\d+)/.exec(bound) || [])[1]; cur.last = i + 1; }
  else if (k === 'reset' && cur) cur.list++; }
for (const r of rows) console.log(r.frame ? '== ' + r.frame.slice(0, 40) : `line ${r.line}  culling for pass ${r.pass.padEnd(3)} draws after ${String(r.draws).padStart(4)} into ${r.size} by pass ${JSON.stringify(r.by)} new lists ${r.list}`);
