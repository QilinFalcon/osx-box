// gbuf.js <frame file>...: passes that reopen exactly the targets of the pass before with only meshlet culling between, and the bytes loaded and stored for that.
const fs = require('fs'); const BPP = { 19: 5, 20: 5, 28: 4, 29: 4, 34: 4, 10: 8, 24: 4, 26: 4, 53: 2, 54: 2, 56: 2, 49: 2, 61: 1, 60: 1, 57: 2 };
const names = {}; for (const t of fs.readdirSync(process.env.HOME + '/Downloads/winmac-recorder/bench-logs').filter(x => /^(move|street)/.test(x))) for (const m of fs.readFileSync(process.env.HOME + '/Downloads/winmac-recorder/bench-logs/' + t, 'latin1').replace(/\x1b\[[0-9;]*m/g, '').matchAll(/program first seen stage="?(\w+)"? hash="?(\w+)"? program=(\S+)/g)) names[m[2]] = m[3];
for (const f of process.argv.slice(2)) { let bound = '', prev = '', prog = '', cs = [], other = '', open = false; const g = {};
  for (const l of fs.readFileSync(f, 'latin1').split('\n')) { const k = l.split(' ', 1)[0];
    if (k === 'program') prog = l; else if (k === 'targets') { bound = l.replace(/ <.*/, '').slice(8); open = false; } else if (k === 'reset' || k === 'barrier') open = false;
    else if (k === 'dispatch' || (k === 'indirect' && /compute=/.test(prog))) { open = false; cs.push(names[/compute=(\w+)/.exec(prog)?.[1]] || '?'); }
    else if (/^(copy|clear)/.test(k)) { other = k; open = false; }
    else if (/^draw|^indirect/.test(k) && bound && !open) { open = true;
      if (bound === prev && !other) { const kind = !cs.length ? 'nothing or barrier' : cs.every(c => /CS_BatchCull/.test(c)) ? 'only meshlet culling' : 'other compute: ' + [...new Set(cs.filter(c => !/CS_BatchCull/.test(c)))].slice(0, 2).join(','); const n = bound.split(' ').filter(x => /\//.test(x)).length;
        let by = 0; for (const m of bound.matchAll(/\/(\d+)x(\d+)x1\/m\d+\/f(\d+)/g)) by += m[1] * m[2] * (BPP[m[3]] || 4); const key = `${n} targets ${(/\/(\d+x\d+)/.exec(bound) || [])[1]} | ${kind}`; (g[key] ??= [0, 0])[0]++; g[key][1] += by * 2; }
      prev = bound; cs = []; other = ''; } }
  console.log(f.slice(-16)); let t = 0; for (const [k, v] of Object.entries(g).sort((a, b) => b[1][1] - a[1][1]).slice(0, 7)) { console.log('  ' + (v[0] / 2).toFixed(1).padStart(5), 'a frame', (v[1] / 2 / 1048576).toFixed(0).padStart(5), 'MB', k); } for (const v of Object.values(g)) t += v[1]; console.log('  total', (t / 2 / 1048576).toFixed(0), 'MB a frame'); }
