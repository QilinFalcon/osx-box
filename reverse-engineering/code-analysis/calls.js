// calls.js <addr> [max]: absolute targets of the direct calls and jumps out of a function, in order.
const { execFileSync } = require('child_process'); const run = (c, a) => execFileSync(c, a, { cwd: __dirname }).toString();
const a = process.argv[2], max = +process.argv[3] || 14, e = run('node', ['fn.js', a]).trim().split('\n').pop().split(' ').pop();
const lo = parseInt(a, 16), hi = parseInt(e, 16), out = []; if (!(hi > lo)) { console.log(a, "no unwind data: a leaf or a stub, read it with dis.sh"); process.exit(); }
for (const l of run('./dis.sh', [a, String(hi - lo)]).split('\n')) { const m = /\t(callq|jmp)\t(0x[0-9a-f]+)/.exec(l); if (!m) continue; const t = (BigInt(lo) + BigInt(m[2])) & 0xffffffffffffffffn; if (t >= BigInt(lo) && t < BigInt(hi)) continue; out.push((m[1] === 'jmp' ? 'jump:' : '') + t.toString(16)); }
console.log(a, out.length, 'calls:', out.slice(0, max).join(' '));
