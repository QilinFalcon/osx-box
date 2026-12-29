// textures.js <run folder> [last seconds] [how many of the slowest]: where the time of every texture went, step by step.
// Joins textures.csv (our layer), reads.csv (disk) and slots.csv (the engine's own slot), by the texture and the address of its memory.
const fs = require('fs'), [dir, last = 0, most = 12] = process.argv.slice(2);
const lines = f => { try { return fs.readFileSync(`${dir}/${f}`, 'utf8').split('\n').slice(0, -1) } catch { return [] } };
const PAGE = 65536, before = (list, t, of) => { let a = 0, b = list.length; while (a < b) { const m = (a + b) >> 1; of(list[m]) <= t ? a = m + 1 : b = m } return a - 1 };
const [head, ...rows] = lines('textures.csv'), names = head.split(',');
let brought = rows.map(l => { const v = l.split(','), o = {}; names.forEach((n, i) => o[n] = n == 'texture' || n == 'memory' ? parseInt(v[i], 16) : +v[i]); o.key = v[0]; return o });
const end = brought.reduce((m, b) => Math.max(m, b.shown), 0);
if (+last) brought = brought.filter(b => b.shown > end - last * 1e6);
// Reads by the 64 KiB block of memory they write; a page is where it was shown; page numbers count 4 KiB, so they go up by 16.
const shown = new Map(), pagesAt = new Map(), blocks = new Map(), reads = [], aliases = [];
const put = (address, r) => { for (let b = Math.floor(address / PAGE), e = Math.floor((address + r.bytes - 1) / PAGE); b <= e; b++) (blocks.get(b) ?? blocks.set(b, []).get(b)).push(r) };
for (const l of lines('reads.csv')) {
  const v = l.split(',');
  if (v[0] == 'alias') { const to = parseInt(v[2], 16), from = parseInt(v[3], 16); for (let i = 0; i < +v[4]; i += PAGE) aliases.push([+v[1], to + i, from + i]) }
  else if (v[0] == 'map') { const p = parseInt(v[4], 16), at = parseInt(v[2], 16); for (let i = 0; i < +v[3]; i++) (shown.get(p + i * 16) ?? shown.set(p + i * 16, []).get(p + i * 16)).push([+v[1], at + i * PAGE]) }
  else if (v[0] == 'read') { const r = { asked: +v[1], started: +v[2], ended: +v[3], bytes: +v[6], file: v.slice(8).join(',') }; if (v[4] == 'a') { r.at = parseInt(v[5], 16) } else { const [p, o] = v[5].split(':').map(x => parseInt(x, 16)); r.page = p; r.offset = o } reads.push(r) }
}
// Memory shown a second time: what is read into the one place is read at the other too.
const second = new Map(); for (const [, to, from] of aliases) (second.get(from / PAGE) ?? second.set(from / PAGE, new Set()).get(from / PAGE)).add(to);
for (const r of reads) if (r.at !== undefined) put(r.at, r); else for (const [, at] of shown.get(r.page) ?? []) { put(at + r.offset, r); for (const to of second.get(at / PAGE) ?? []) put(to + r.offset, r) }
for (const list of blocks.values()) list.sort((a, b) => a.ended - b.ended);
const slots = new Map();
for (const l of lines('slots.csv')) { const [t, , o, w, a, d] = l.split(','); (slots.get(o) ?? slots.set(o, []).get(o)).push({ t: +t, w: +w, a: +a, d: +d }) }
const lastWritten = new Map();
for (const b of brought) {
  const since = lastWritten.get(b.key) ?? b.written - 30e6; lastWritten.set(b.key, b.written);
  const found = new Set();
  if (b.memory) for (let k = Math.floor(b.memory / PAGE), e = Math.floor((b.memory + b.bytes - 1) / PAGE); k <= e; k++) { const list = blocks.get(k); if (!list) continue; const i = before(list, b.written, r => r.ended); if (i >= 0 && list[i].ended > since) found.add(list[i]) }
  if (found.size) { b.readAsked = Math.min(...[...found].map(r => r.asked)); b.readStarted = Math.min(...[...found].map(r => r.started)); b.readEnded = Math.max(...[...found].map(r => r.ended)); b.file = [...found][0].file }
  const s = slots.get(b.key); if (!s) continue;
  // The rise of the levels loaded that this writing belongs to: the watcher looks every 4 ms.
  let i = before(s, b.written + 60e3, x => x.t); while (i > 0 && s[i].d <= s[i - 1].d) i--;
  if (i <= 0 || Math.abs(s[i].t - b.written) > 200e3) continue;
  const had = s[i - 1].d; let a = i - 1; while (a > 0 && s[a - 1].d == had && s[a - 1].a > had) a--;
  let w = i - 1; while (w > 0 && s[w - 1].d == had && s[w - 1].w > had) w--;
  if (s[a].a > had) b.engineAsked = s[a].t; if (s[w].w > had) b.wanted = s[w].t;
}
const steps = [['wanted -> asked by the engine', 'wanted', 'engineAsked'], ['asked -> given to the disk queue', 'engineAsked', 'readAsked'], ['waits in the disk queue', 'readAsked', 'readStarted'], ['read and unpacked', 'readStarted', 'readEnded'],
  ['read -> the engine switches to it', 'readEnded', 'written'], ['asked -> the engine switches to it', 'engineAsked', 'written'], ['waits for our thread', 'written', 'taken'], ['tiles and staging', 'taken', 'planned'], ['waits for one of the hands', 'planned', 'untiling'], ['converted', 'untiling', 'untiled'],
  ['waits for the rest and the commit', 'untiled', 'committed'], ['the GPU copies, then on screen', 'committed', 'shown'], ['', '', ''], ['our part: switched -> on screen', 'written', 'shown'], ['asked -> on screen', 'engineAsked', 'shown'], ['wanted -> on screen', 'wanted', 'shown']];
const at = (v, p) => v.length ? (v[Math.min(v.length - 1, Math.floor(v.length * p))] / 1000).toFixed(1) : '-';
const part = n => brought.filter(b => b[n] !== undefined).length;
console.log(`${brought.length} bringings, ${(brought.reduce((n, b) => n + b.bytes, 0) / 1e9).toFixed(2)} GB; with their read found ${part('readAsked')}, with their engine slot found ${part('engineAsked')}; ${reads.length} reads in all\n${'ms'.padEnd(36)}${['middle', '9 of 10', '99 of 100', 'longest', 'n'].map(x => x.padStart(11)).join('')}`);
for (const [name, a, b] of steps) { if (!name) { console.log(); continue } const v = brought.filter(x => x[a] !== undefined && x[b] !== undefined).map(x => x[b] - x[a]).sort((x, y) => x - y); console.log(name.padEnd(36) + [at(v, .5), at(v, .9), at(v, .99), at(v, 1), v.length].map(x => String(x).padStart(11)).join('')) }
const packs = reads.filter(r => /ttpf/.test(r.file) && (!+last || r.ended > end - last * 1e6));
console.log(`\nall reads of texture packs together, ${packs.length}, ${(packs.reduce((n, r) => n + r.bytes, 0) / 1e9).toFixed(2)} GB:`);
for (const [name, a, b] of [['wait in the disk queue', 'asked', 'started'], ['read and unpacked', 'started', 'ended']]) { const v = packs.map(r => r[b] - r[a]).sort((x, y) => x - y); console.log(name.padEnd(36) + [at(v, .5), at(v, .9), at(v, .99), at(v, 1), v.length].map(x => String(x).padStart(11)).join('')) }
const from = b => b.engineAsked ?? b.readAsked ?? b.written;
console.log(`\nthe slowest, ms from the engine's asking:`);
for (const b of [...brought].sort((x, y) => (y.shown - from(y)) - (x.shown - from(x))).slice(0, +most)) {
  const z = from(b), t = n => b[n] === undefined ? '?' : ((b[n] - z) / 1000).toFixed(0);
  console.log(`#${b.number} ${b.width}x${b.height} levels ${b['first level']}..${b['levels end']} ${(b.bytes / 1024).toFixed(0)} KB | disk queue ${t('readAsked')} read ${t('readStarted')} read done ${t('readEnded')} switched ${t('written')} our thread ${t('taken')} converted ${t('untiled')} sent ${t('committed')} on screen ${t('shown')} | ${(b.file ?? '').split(/[\\/]/).pop()}`);
}
