// What stands between two render passes that use the same targets? node passgaps.js <frame file>...
const fs = require('fs'); const sum = {}; const ex = {}; let files = 0, passes = 0; const seq = {};
for (const file of process.argv.slice(2)) {
  files++; let bound = '', prev = null, gap = null, open = false, program = '';
  const lines = fs.readFileSync(file, 'latin1').split('\n');
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i], k = l.split(' ', 1)[0];
    if (k === 'reset') { if (gap) gap.list = 1; open = false; bound = ''; }
    else if (k === 'program') program = l.slice(8, 60);
    else if (k === 'targets') { bound = l.replace(/ <.*/, '').slice(8); open = false; if (gap) gap.targets = 1; }
    else if (k === 'barrier') { open = false; if (gap) { gap.barrier = (gap.barrier || 0) + 1; gap.ids = (gap.ids || []).concat([...l.matchAll(/\[e ([0-9a-f]+)\//g)].map(m => m[1])); } }
    else if (k === 'dispatch') { open = false; if (gap) gap.dispatch = (gap.dispatch || 0) + 1; }
    else if (k.startsWith('copy')) { open = false; if (gap) gap.copy = 1; }
    else if (k.startsWith('clear')) { open = false; if (gap) gap.clear = 1; }
    else if (k === 'indirect' && /compute=/.test(program)) { open = false; if (gap) gap.dispatch = (gap.dispatch || 0) + 1; }
    else if (/^draw|^indirect/.test(k)) {
      if (!bound) continue;
      if (!open) {
        passes++; open = true;
        if (prev) {
          const same = prev.bound === bound, dp = x => (/depth ([^ ]+)/.exec(x) || [])[1];
          const kind = same ? 'same targets' : dp(prev.bound) && dp(prev.bound) === dp(bound) ? 'same depth, other colours' : 'other targets';
          const mine = new Set([...bound.matchAll(/([0-9a-f]+)\/\d+x/g)].map(m => m[1]));
          const hit = (gap.ids || []).some(x => mine.has(x));
          const why = [gap.dispatch && 'dispatch', gap.copy && 'copy', gap.clear && 'clear', gap.barrier && (hit ? 'barrier on a target' : 'barrier on other things'), gap.list && 'new list'].filter(Boolean).join(' + ') || 'nothing';
          const key = kind + ' | ' + why; sum[key] = (sum[key] || 0) + 1; (ex[key] ??= `${file.slice(-10)}:${i + 1} ${bound.replace(/\/m.*?(?= |$)/g, '').slice(0, 70)}`);
        }
      }
      prev = { bound }; gap = {};
    }
  }
}
console.log(files + ' captures, passes a frame ' + (passes / files / 2).toFixed(0));
for (const [k, n] of Object.entries(sum).sort((a, b) => b[1] - a[1]).slice(0, 22)) console.log((n / files / 2).toFixed(1).padStart(6), k, '  e.g.', ex[k]);
