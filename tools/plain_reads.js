// plain_reads.js <run folders...>: do reads of bytes as they lie in the game's files touch pieces the light packs hold? Such pieces must not be freed.
const fs = require('fs'), rl = require('readline'), packs = process.env.HOME + '/Downloads/GTA6 Xbox Own Dump/light-packs/', asked = new Map();
const pieces = name => {
  const b = fs.readFileSync(packs + name + '.records'), n = Math.floor((b.length - 24) / 40), order = new Float64Array(n), size = new Map();
  for (let i = 0; i < n; i++) { const at = 24 + i * 40, o = Number(b.readBigUInt64LE(at)); order[i] = o; size.set(o, b.readUInt32LE(at + 8)); }
  return [order.sort(), size];
};
(async () => {
  for (const run of process.argv.slice(2)) for await (const l of rl.createInterface({ input: fs.createReadStream(run + '/reads.csv') })) {
    if (!l.startsWith('plain,')) continue;
    const [, offset, bytes, ...file] = l.split(','), name = file.join(',').replace(/^.*(own dump.|:)/i, '').split(/[\\/]/).filter(p => p && p != '.').join('+').toLowerCase();
    if (!asked.has(name)) asked.set(name, new Map());
    asked.get(name).set(+offset, Math.max(+bytes, asked.get(name).get(+offset) || 0));
  }
  for (const [name, reads] of asked) {
    let order, size; try { [order, size] = pieces(name); } catch { console.log(name, reads.size, 'reads, no light pack'); continue; }
    const hits = [];
    for (const [from, bytes] of reads) {
      let low = 0, high = order.length; // the first piece that begins at or behind the read's end
      while (low < high) { const mid = (low + high) >> 1; order[mid] < from + bytes ? low = mid + 1 : high = mid; }
      let touched = 0; for (let i = low - 1; i >= 0 && order[i] + size.get(order[i]) > from; i--) touched++;
      if (touched) hits.push([from, bytes, touched, order[low - touched]]);
    }
    console.log(name.padEnd(48), order.length, 'pieces;', reads.size, 'places read as they lie;', hits.length, 'touch pieces', JSON.stringify(hits.slice(0, 4)));
  }
})();
