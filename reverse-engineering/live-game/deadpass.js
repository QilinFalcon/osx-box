// Which render target loads and stores are useless? node deadpass.js <frame file>...
// A load is useless when the texture was undefined (access 80000000) or never drawn since; a store is useless when
// the next thing that happens to the texture is a barrier to "no access", from "no access", or a full clear.
const fs = require('fs');
const BPP = { 2:16, 6:12, 9:8, 10:8, 11:8, 19:5, 20:5, 23:4, 24:4, 26:4, 27:4, 28:4, 29:4, 31:4, 33:4, 34:4, 35:4, 39:4, 40:4, 41:4, 42:4, 45:4, 48:2, 49:2, 51:2, 53:2, 54:2, 55:2, 56:2, 57:2, 60:1, 61:1, 62:1, 65:1, 67:4, 87:4, 91:4, 16:8, 15:8 };
const short = s => { const m = /^([0-9a-f]+)\/(\d+)x(\d+)x(\d+)\/m(\d+)\/f(\d+)\/s(\d+)/.exec(s); if (!m) return null; const lv = +(/@(\d+)\./.exec(s) || [0, 0])[1];
  const w = Math.max(1, m[2] >> lv), h = Math.max(1, m[3] >> lv); return { id: m[1], w, h, f: +m[6], bytes: w * h * (BPP[m[6]] || 4) * m[7], sub: s.split('@')[1] || '', multi: +m[5] > 1 || +m[4] > 1 }; };
const tot = { files: 0, passes: 0, n: 0, load: 0, store: 0, deadLoad: 0, deadStore: 0, clearLoad: 0, unknown: 0 }; const by = {};
for (const file of process.argv.slice(2)) {
  const ev = {}; const passes = []; let cur = null, open = false, bound = null;
  const push = (id, e) => (ev[id] ??= []).push(e);
  const lines = fs.readFileSync(file, 'latin1').split('\n');
  let program = '';
  const close = () => { cur = null; };
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i], k = l.slice(0, l.indexOf(' ') < 0 ? undefined : l.indexOf(' '));
    if (k === 'reset' || k === '==') { close(); bound = null; }
    else if (k === 'program') program = l.split(' ')[1];
    else if (k === 'targets') { close(); bound = l.replace(/ <.*/, '').split(' ').slice(1).filter(x => x !== 'depth' && x !== 'none').map(short).filter(Boolean); }
    else if (k === 'barrier') { close(); for (const m of l.matchAll(/\[e ([^ \]]+) ([0-9a-f]+)>([0-9a-f]+) sync/g)) { const s = short(m[1]); if (s) push(s.id, { i, t: 'bar', a: m[2], b: m[3] }); } }
    else if (k === 'clear_colour' || k === 'clear_depth') { close(); const s = short(l.split(' ')[1]); if (s) push(s.id, { i, t: 'clear', sub: s.sub }); }
    else if (k === 'dispatch' || k.startsWith('copy')) { close(); if (k.startsWith('copy')) for (const w of l.split(' ')) { const s = short(w); if (s) push(s.id, { i, t: 'copy' }); } }
    else if (/^(draw|draw_indexed|draw_mesh|indirect)$/.test(k)) {
      if (!bound || (k === 'indirect' && !bound.length)) continue;
      if (k === 'indirect' && /compute=/.test(program)) { close(); continue; }
      if (!cur) { cur = { i, line: i + 1, targets: bound, draws: 0, program }; passes.push(cur); for (const b of bound) push(b.id, { i, t: 'pass', sub: b.sub }); }
      cur.draws++;
    }
  }
  tot.files++;
  for (const p of passes) { tot.passes++; for (const b of p.targets) {
    const list = ev[b.id], at = list.findIndex(e => e.i === p.i), before = list[at - 1], after = list[at + 1];
    tot.n++; tot.load += b.bytes; tot.store += b.bytes;
    const key = `${b.w}x${b.h} f${b.f}`; const r = by[key] ??= { n: 0, dl: 0, ds: 0, mb: 0 }; r.n++;
    if (!before && !after) tot.unknown++;
    if (before && before.t === 'clear' && before.sub === b.sub) tot.clearLoad += b.bytes;
    else if (before && before.t === 'bar' && before.a === '80000000') { tot.deadLoad += b.bytes; r.dl++; r.mb += b.bytes; }
    let a = after; if (a && ((a.t === 'bar' && (a.b === '80000000' || a.a === '80000000')) || (a.t === 'clear' && a.sub === b.sub && !b.multi))) { tot.deadStore += b.bytes; r.ds++; r.mb += b.bytes; }
  } }
}
const f = tot.files * 2, mb = x => (x / f / 1048576).toFixed(1);
console.log(`${tot.files} captures, a frame: ${(tot.passes / f).toFixed(0)} passes, ${(tot.n / f).toFixed(0)} attachments; load ${mb(tot.load)} MB (already cleared instead ${mb(tot.clearLoad)}, useless ${mb(tot.deadLoad)}); store ${mb(tot.store)} MB (useless ${mb(tot.deadStore)})`);
console.table(Object.entries(by).sort((a, b) => b[1].mb - a[1].mb).slice(0, 14).map(([k, r]) => ({ target: k, uses: +(r.n / f).toFixed(1), uselessLoads: +(r.dl / f).toFixed(1), uselessStores: +(r.ds / f).toFixed(1), MB: +(r.mb / f / 1048576).toFixed(1) })));
