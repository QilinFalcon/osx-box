// asked_to_read.js <run folder>: from the engine's asking to the disk, counted in ms and in the frames of that moment
const fs=require('fs'),d=process.argv[2],L=f=>fs.readFileSync(`${d}/${f}`,'utf8').split('\n').slice(0,-1);
const reads=[];for(const l of L('reads.csv'))if(l.startsWith('read,')){const v=l.split(',');if(/ttpf/.test(v[8]||''))reads.push(+v[1])}reads.sort((a,b)=>a-b);
const prev=new Map(),asks=[];for(const l of L('slots.csv')){const [t,i,,w,a,g]=l.split(',').map(Number);const p=prev.get(i);if(p!==undefined&&a>p&&a>g)asks.push(t);prev.set(i,a)}
const groups=(v,gap)=>{const o=[];for(const t of v)if(o.length&&t-o[o.length-1].e<gap){o[o.length-1].e=t;o[o.length-1].n++}else o.push({s:t,e:t,n:1});return o};
const A=groups(asks.sort((a,b)=>a-b),8e3),R=groups(reads,8e3),q=(v,p)=>v.sort((x,y)=>x-y)[Math.floor((v.length-1)*p)];
const g=(X,n)=>{const v=X.slice(1).map((x,i)=>(x.s-X[i].s)/1e3).filter(x=>x<2000);console.log(n,'bursts',X.length,'items middle',q(X.map(x=>x.n),.5),'most',q(X.map(x=>x.n),1),'apart ms middle',q(v,.5).toFixed(0),'9/10',q(v,.9).toFixed(0))};g(A,'asked');g(R,'given to disk');
let j=0;const w=[];for(const a of A){while(j<R.length&&R[j].s<a.s)j++;if(j<R.length)w.push((R[j].s-a.s)/1e3)}console.log('from a burst of asking to the next burst given to the disk: ms middle',q(w,.5).toFixed(0),'9/10',q(w,.9).toFixed(0));
