// entries.js <frame file>...: which game function issues each kind of list command (first return address of each command), to prove the hook list is complete.
const fs = require('fs'), { execFileSync } = require('child_process'); const at = {};
for (const f of process.argv.slice(2)) for (const l of fs.readFileSync(f, 'latin1').split('\n')) { const m = /^(\w+) .*<6ff[0-9a-f]+ @(\d+)$/.exec(l); if (!m) continue; (at[f] ??= []).push([m[1], m[2], l]); }
const fnOf = {}, table = {}; for (const f of Object.keys(at)) { const ch = {}; for (const l of fs.readFileSync(f, 'latin1').split('\n')) if (l.startsWith('chain ')) { const p = l.split(' '); ch[p[1]] = p[2]; }
  for (const [k, n] of at[f]) { const c = ch[n]; if (!c) continue; const a = (0x140000000 + parseInt(c, 16)).toString(16); const fn = fnOf[a] ??= execFileSync('node', ['../code-analysis/fn.js', a]).toString().trim().split('\n').pop().split(' ')[0]; (table[k] ??= {})[fn] = (table[k][fn] || 0) + 1; } }
for (const [k, v] of Object.entries(table).sort()) console.log(k.padEnd(14), Object.entries(v).sort((a, b) => b[1] - a[1]).map(([f, n]) => f + ' x' + n).join(', '));
