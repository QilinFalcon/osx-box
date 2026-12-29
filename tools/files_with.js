// files_with.js <light pack, without .records> <word…>: the game's files in it that hold one of the words, as text or as the engine's
// hash of it (either byte order). `KEEP=<folder>` writes those files there, named after their place in the archive. Reads only.
const fs = require('fs'), [pack, ...words] = process.argv.slice(2), keep = process.env.KEEP;
const joaat = text => { let h = 0; for (const c of Buffer.from(text.toLowerCase())) { h = (h + c) >>> 0; h = (h + (h << 10)) >>> 0; h = (h ^ (h >>> 6)) >>> 0 } h = (h + (h << 3)) >>> 0; h = (h ^ (h >>> 11)) >>> 0; return (h + (h << 15)) >>> 0 };
function unpackLz4(from, size) {
  const to = Buffer.alloc(size); let i = 0, o = 0;
  const more = n => { if (n === 15) { let b; do { b = from[i++]; n += b } while (b === 255) } return n };
  for (;;) {
    const token = from[i++], plain = more(token >> 4); from.copy(to, o, i, i + plain); i += plain; o += plain;
    if (i >= from.length) return to;
    const back = from[i] | from[i + 1] << 8; i += 2; const count = more(token & 15) + 4;
    if (back >= count) { to.copy(to, o, o - back, o - back + count); o += count } else for (let k = 0; k < count; k++, o++) to[o] = to[o - back];
  }
}
const records = fs.readFileSync(pack + '.records'), pieces = fs.openSync(pack + '.pieces'), all = [];
for (let r = 24; r + 40 <= records.length; r += 40) all.push({ at: Number(records.readBigUInt64LE(r)), packed: records.readUInt32LE(r + 8), size: records.readUInt32LE(r + 12), kept: records.readUInt32LE(r + 20), place: Number(records.readBigUInt64LE(r + 24)) });
all.sort((a, b) => a.at - b.at);
const needles = words.flatMap(w => { const h = Buffer.alloc(4), g = Buffer.alloc(4); h.writeUInt32LE(joaat(w)); g.writeUInt32BE(joaat(w)); return [[w, Buffer.from(w)], [w + ' (hash)', h], [w + ' (hash, turned)', g]] });
let files = 0, file = null; const close = () => {
  if (!file) return; files++; const bytes = Buffer.concat(file.parts), found = [];
  for (const [name, needle] of needles) { let n = 0; for (let i = bytes.indexOf(needle); i >= 0 && n < 9999; i = bytes.indexOf(needle, i + 1)) n++; if (n) found.push(name + ' ' + n) }
  if (found.length) { console.log(file.at.toString(16).padStart(10), String(bytes.length).padStart(9), JSON.stringify(bytes.toString('latin1', 0, 24)), found.join(', ')); if (keep) fs.writeFileSync(`${keep}/${file.at.toString(16)}`, bytes) }
  file = null;
};
for (const p of all) {
  const kept = Buffer.alloc(p.kept); fs.readSync(pieces, kept, 0, p.kept, p.place); const bytes = p.kept === p.size ? kept : unpackLz4(kept, p.size);
  if (file && !(file.last.size === 65536 && Math.ceil((file.last.at + file.last.packed) / 16) * 16 === p.at)) close();
  file ??= { at: p.at, parts: [] }; file.parts.push(bytes); file.last = p;
}
close(); console.log(`${files} files, ${all.length} pieces`);
