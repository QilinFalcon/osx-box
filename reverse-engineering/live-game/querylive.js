// Lifetimes of ray query objects in a disassembled program: node run/querylive.js <file.ll>
// A query is live at a block if a trace of it reaches the block and a use of it is reachable from the block.
const L=require('fs').readFileSync(process.argv[2],'utf8').split('\n');
const blocks=[];let cur=null;const id={};
for(const [n,s] of L.entries()){
  if(/^define /.test(s)){cur={name:'entry',at:n+1,ins:[],succ:[]};blocks.push(cur);continue}
  if(!cur)continue; if(/^}/.test(s))break;
  const m=s.match(/^; <label>:(\d+)|^(\d+):/);
  if(m){cur={name:m[1]||m[2],at:n+1,ins:[],succ:[]};blocks.push(cur);continue}
  cur.ins.push([n+1,s]);
  if(/^\s+(br|switch)|^\s+i32 -?\d+, label/.test(s))for(const x of s.matchAll(/label %(\d+)/g))cur.succ.push(x[1]);
}
blocks.forEach((b,i)=>id[b.name]=i);
const succ=blocks.map(b=>b.succ.map(x=>id[x]).filter(x=>x!==undefined)),pred=blocks.map(()=>[]);
succ.forEach((v,i)=>v.forEach(j=>pred[j].push(i)));
const flood=(st,g)=>{const s=new Set(st),w=[...st];while(w.length)for(const j of g[w.pop()])if(!s.has(j)){s.add(j);w.push(j)}return s};
const q=[];
for(const b of blocks)for(const [n,s] of b.ins){const m=s.match(/(%\d+) = call i32 @dx\.op\.allocateRayQuery\(i32 178, i32 (\d+)/);if(m)q.push({h:m[1],flags:+m[2],trace:[],use:[],lines:[]})}
blocks.forEach((b,i)=>b.ins.forEach(([n,s])=>{if(!s.includes('rayQuery_'))return;for(const x of q)if(s.includes('i32 '+x.h+',')||s.includes('i32 '+x.h+')')){x.lines.push(n);(s.includes('TraceRayInline')?x.trace:x.use).push(i)}}));
for(const x of q){const f=flood(x.trace,succ),t=flood(x.use,pred);x.live=new Set([...f].filter(i=>t.has(i)))}
console.log(blocks.length,'blocks');
q.forEach((x,i)=>console.log(i,x.h,'flags',x.flags,'trace blocks',x.trace.join(),'lines',x.lines[0]+'..'+x.lines.at(-1),'uses',x.use.length,'live blocks',x.live.size,'clashes',q.map((y,j)=>j!==i&&(y.trace.some(b=>x.live.has(b))||x.trace.some(b=>y.live.has(b)))?j:-1).filter(j=>j>=0).join()||'-'));
let most=0;blocks.forEach((b,i)=>most=Math.max(most,q.filter(x=>x.live.has(i)).length));console.log('most live in one block',most);
const slot=[];q.forEach((x,i)=>{let s=0;for(;;s++)if(!q.some((y,j)=>j<i&&slot[j]===s&&(y.flags!==x.flags||y.trace.some(b=>x.live.has(b))||x.trace.some(b=>y.live.has(b)))))break;slot.push(s)});console.log('objects needed when shared (same flags only)',new Set(slot).size,'slots',slot.join());
