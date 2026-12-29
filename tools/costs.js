// costs.js <book>: GPU time of a timed frame by the place its pieces were recorded from, and the longest pieces
const t=require('fs').readFileSync(process.argv[2],'utf8').split('\n');const p=[];let c
for(const l of t){let m=l.match(/^ {0,3}(\d+)  (compute|render pass|.*?)(?: from (\+0x[0-9a-f]+))?: (\d+) words/);if(m){c={n:+m[1],k:m[2],at:m[3]||'-',a:0,b:0,d:[]};p.push(c);continue}
 if(!c)continue;m=l.match(/on the GPU from ([\d.]+) ms to ([\d.]+) ms/);if(m){c.a=+m[1];c.b=+m[2]}m=l.match(/(draws|dispatches[^,]*) (\d+)/);if(m)c.d.push(m[0]);m=l.match(/colour 0: .*?\((\d+ x \d+)/);if(m)c.d.unshift(m[1])}
// time in which a piece is the only new one: laid out by start, each counts from the later of its start and the end before it
const s=p.filter(x=>x.b>x.a).sort((x,y)=>x.a-y.a);let end=0,g={},sum=0;for(const x of s){x.own=Math.max(0,x.b-Math.max(end,x.a));end=Math.max(end,x.b);sum+=x.own;const k=x.k+' '+x.at;(g[k]??=[0,0,0]);g[k][0]+=x.own;g[k][1]+=x.b-x.a;g[k][2]++}
console.log(`${p.length} pieces, busy ${sum.toFixed(1)} ms, ends at ${end.toFixed(1)}`);console.log('own ms  length  pieces  place')
for(const[k,v]of Object.entries(g).sort((a,b)=>b[1][0]-a[1][0]).slice(0,28))console.log(v[0].toFixed(2).padStart(6),v[1].toFixed(2).padStart(7),String(v[2]).padStart(5),' ',k)
console.log('longest:');for(const x of [...s].sort((a,b)=>b.own-a.own).slice(0,16))console.log(x.own.toFixed(2).padStart(6),'#'+x.n,x.k,x.at,`${x.a}-${x.b}`,x.d.join(' '))
