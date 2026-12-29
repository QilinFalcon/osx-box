// node passes_to_join.js <listings...>: render passes that directly follow one with the same targets and load what it stored: these could be one pass. Also near misses: the same targets with only compute work between.
const fs=require('fs');const by={};let n=0,small=[];const files=process.argv.slice(2);let near={};
for(const f of files){let prev=null,between=[];for(const p of fs.readFileSync(f,'utf8').split(/\n(?=\s*\d+  )/)){const h=p.match(/^\s*(\d+)  (render pass|compute)(?: from (\+0x[0-9a-f]+))?/);if(!h)continue;const ms=+(p.match(/\(([\d.]+) ms\)/)?.[1]??0);
if(h[2]=='compute'){between.push((h[3]??'ours')+' '+ms);continue}
const t=[...p.matchAll(/^\s+(colour \d|depth|stencil): texture (0x[0-9a-f]+).*?level (\d+) layer (\d+), (.*)$/gm)].map(m=>[m[1],m[2],m[3],m[4],m[5]]),key=t.map(x=>x.slice(0,4).join(' ')).join('|'),kept=t.length&&t.every(x=>/kept at the start/.test(x[4]));
if(prev&&prev.key==key&&kept){const k=(prev.place??'ours')+' > '+(h[3]??'ours')+' targets '+t.length;const D=between.length?near:by;const x=D[k]??=[0,0,0,{}];x[0]++;x[1]+=ms;x[2]+=+(p.match(/steps before the pass (\d+)/)?.[1]??0);for(const b of between){const q=b.split(' ')[0];x[3][q]=(x[3][q]??0)+1}if(!between.length)n++}
prev={key,place:h[3]};between=[]}}
const say=(t,D)=>{console.log(t);for(const [k,x] of Object.entries(D).sort((a,b)=>b[1][0]-a[1][0]).slice(0,16))console.log('  a frame',(x[0]/files.length).toFixed(2),'the second takes ms',(x[1]/x[0]).toFixed(3),'steps',(x[2]/x[0]).toFixed(0),k,Object.entries(x[3]).sort((a,b)=>b[1]-a[1]).slice(0,4).map(([a,b])=>a+' x'+(b/files.length).toFixed(1)).join(', '))};
console.log('directly behind each other, a frame:',(n/files.length).toFixed(1));say('directly',by);say('with compute between',near);
