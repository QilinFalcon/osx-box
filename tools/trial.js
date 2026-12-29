// node trial.js <book>.frames [from frame] [to frame] [ways 0,1,..]: the ways of a trial (`trial of K ways every N frames`) against way 0, block by block, so that what drifts in the run falls out
const [, , file, from = 0, to = 1e9] = process.argv, SKIP = 6
const rows = require('fs').readFileSync(file, 'utf8').trim().split('\n').slice(1).map(l => l.split(',').map(Number)).filter(r => r[0] > +from && r[0] <= +to)
const blocks = []; for (const r of rows) { if (!blocks.length || blocks.at(-1).way !== r[10]) blocks.push({ way: r[10], rows: [] }); blocks.at(-1).rows.push(r) }
const mean = a => a.reduce((x, y) => x + y, 0) / a.length
const col = (b, i) => { const v = b.rows.slice(SKIP).map(r => r[i]).sort((x, y) => x - y); return mean(v.slice(0, Math.ceil(v.length * .95))) } // without the slowest twentieth
const whole = blocks.slice(1, -1).filter(b => b.rows.length > SKIP * 2), ways = [...new Set(whole.map(b => b.way))].sort()
const names = { gap: 2, gpu: 3 }
for (const w of ways) {
  const mine = whole.filter(b => b.way === w); let line = `way ${w}: ${mine.length} blocks`
  for (const [n, i] of Object.entries(names)) {
    line += `, ${n} ${mean(mine.map(b => col(b, i))).toFixed(2)}`
    if (w) { // against the mean of the blocks of way 0 on either side
      const d = whole.flatMap((b, at) => { if (b.way !== w) return []; const l = whole.slice(0, at).findLast(x => x.way === 0), r = whole.slice(at).find(x => x.way === 0); return l && r ? [col(b, i) - (col(l, i) + col(r, i)) / 2] : [] })
      const m = mean(d), s = Math.sqrt(mean(d.map(x => (x - m) ** 2)) / Math.max(1, d.length - 1)); line += ` (${m >= 0 ? '+' : ''}${m.toFixed(2)} ± ${s.toFixed(2)})`
    }
  }
  console.log(line)
}
