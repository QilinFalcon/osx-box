// callers.js <addr>: direct calls and jumps to an address, with the function they are in.
const fs = require('fs'); const t = parseInt(process.argv[2], 16) - 0x140000000, f = fs.readFileSync(__dirname + '/g.exe'); const { execFileSync } = require('child_process'); const out = [];
const S = 0x400, E = 0x5f3fe00; for (let o = S; o < E - 5; o++) { const b = f[o]; if (b !== 0xe8 && b !== 0xe9) continue; const va = o - 0x400 + 0x1000; if (va + 5 + f.readInt32LE(o + 1) === t) out.push([b === 0xe8 ? 'call' : 'jump', va + 0x140000000]); }
for (const [k, a] of out.slice(0, +process.argv[3] || 40)) console.log(k, a.toString(16), 'in', execFileSync('node', [__dirname + '/fn.js', a.toString(16)]).toString().trim().split('\n').pop().split(' ')[0]); console.log(out.length, 'in all');
