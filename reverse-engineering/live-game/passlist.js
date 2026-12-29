// passlist.js <frame file>...: commands per game pass (pass function in the call chain), and which known passes never appear.
const n = {}; let files = 0;
for (const f of process.argv.slice(2)) { files++; process.argv[2] = f; delete require.cache[require.resolve('./chains.js')]; const { L, C, byFn } = require('./chains.js'); globalThis.all = [...new Set([...byFn.values()].map(String))];
  for (const l of L) { const m = l.match(/^(draw\w*|dispatch|indirect|copy_\w+|clear_\w+|build_rays) .* @(\d+)$/); if (!m) continue; const ps = new Set((C[m[2]] || []).filter(a => byFn.has(a)).map(a => String(byFn.get(a)))); for (const p of ps) (n[p] ??= {})[f] = (n[p][f] || 0) + 1; } }
const num = (a, b) => a - b; console.log(files, 'captures. seen:', Object.keys(n).map(Number).sort(num).join(' ')); console.log('never seen:', all.filter(p => !n[p]).map(Number).sort(num).join(' '));
for (const p of ['7', '16', '18', '19', '20', '27', '46', '47', '48', '72']) if (n[p]) console.log('pass', p, JSON.stringify(n[p]));
