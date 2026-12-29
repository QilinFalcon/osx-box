// readread.js <frame>...: how often a one-to-one translation of the engine's barriers to Metal would lose a wait (SGA-LAYER-SPEC.md section 58). Whole resources (the captures' text has no range); "in list" follows a resource only inside one list, "in file" through the whole frame in the order of the file.
const fs = require('fs'); const M = [[1, 63], [2, 3], [4, 1], [8, 1], [16, 2], [32, 2], [64, 2], [128, 4], [256, 4], [512, 8], [1024, 2], [2048, 5], [4096, 7]]; const stages = s => M.reduce((r, [b, v]) => s & b ? r | v : r, 0); const writes = a => a === 0 || (a & 0x1438) !== 0; const NONE = 0x80000000;
const C = {}; const add = k => C[k] = (C[k] || 0) + 1; let frames = 0;
for (const f of process.argv.slice(2)) { frames++; const S = { list: {}, file: {} }; let work = 0, line = 0;
	for (const l of fs.readFileSync(f, 'latin1').split('\n')) {
		if (/^== list/.test(l)) S.list = {}; if (/^(draw|dispatch|clear|copy|indirect|resolve)/.test(l)) work++;
		line++; if (!l.startsWith("barrier")) continue;
		for (const m of l.matchAll(/\[e (\w+)\/(\S+) (\w+)>(\w+) sync (\w+)>(\w+)/g)) { const id = m[1], [a, b, s, t] = m.slice(3).map(x => parseInt(x, 16)); const none = [a === NONE, b === NONE], w = [writes(a) && !none[0], writes(b) && !none[1]];
			const kind = none[0] ? 'from unused' : none[1] ? 'to unused' : (w[0] ? 'write' : 'read') + ' > ' + (w[1] ? 'write' : 'read'); add(kind);
			for (const k of ['list', 'file']) { const r = S[k][id] ??= { writer: 0, at: -1, line: -1 };
				if (kind === 'read > read' && r.writer) { add(`${k}: read > read, writer known`); if (stages(t) & ~r.waited) { add(`${k}: read > read, a stage that never waited for the writer`); if (r.writer & ~stages(s)) add(`${k}: ... and the barrier's own "after" misses the writer's stage`); } r.waited |= stages(t); }
				if (w[0] && r.at === work && r.state && r.line !== line) add(`${k}: left a write state with no work at all in between`);
				if (w[1]) { r.writer = stages(t); r.waited = 0; r.at = work; r.line = line; r.state = 1; } else if (none[1]) { delete S[k][id]; } else { r.state = 0; if (w[0]) { r.writer = stages(s); r.waited = stages(t); } } } } } }
console.log(frames, 'frames, per frame:'); for (const [k, v] of Object.entries(C).sort()) console.log(' ', k.padEnd(75), (v / frames).toFixed(1));
