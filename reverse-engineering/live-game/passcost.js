// passcost.js <tag> <from ISO> <to ISO> <frame file>...: GPU time per game pass, from a run with TIMES=2.
// Compute: ms per program (own encoders), shared over passes by how often each pass runs that program in the frames. Render: ms per render pass, placed by the first program drawn after a change of targets. A program that opens render passes in several game passes is split by count, so those shares are estimates.
const fs=require('fs');const[tag,from,to,...frames]=process.argv.slice(2);
const log=fs.readFileSync('/Users/you/Downloads/winmac-recorder/bench-logs/'+tag+'.log','latin1').replace(/\x1b\[[0-9;]*m/g,'').split('\n');
const name={},prog={};let now='',win=0,ms={},rs={},size={},comp=0,rend=0,on=false,cut=0,per=[],cw=null;const add=(k,v)=>{cw[k]=(cw[k]||0)+v};
for(const l of log){const d=l.match(/^(\d{4}-\d\d-\d\dT[\d:.]+)/);if(d)now=d[1];let m;
 if(m=l.match(/program first seen stage="?\w+"? hash="?(\w+)"? program=(\S+)/))name[m[1]]=m[2].replace(/_[0-9a-f]{8}$/,"");
 if(m=l.match(/compute pipeline made handle=(0x[0-9a-f]+).*?([0-9a-f]{16})/))prog[m[1]]=m[2];
 if(m=l.match(/render pipeline made handle=(0x[0-9a-f]+) shaders=\[([^\]]*)\]/))prog[m[1]]=[...m[2].matchAll(/[0-9a-f]{16}/g)].map(x=>x[0]).join('+');
 if(m=l.match(/gpu times \(5 s, \d+ submits\): compute (\d+) ms.*render (\d+) ms/)){on=now>=from&&now<to;if(on){win++;per.push(cw={C:+m[1],R:+m[2]})}}
 if(!on)continue;
 if(m=l.match(/by pipeline (0x[0-9a-f]+): ([\d.]+) ms in (\d+) encoders \((\d+) with other/)){add(m[1],+m[2]);if(+m[4])cut+=+m[2]}
 if(m=l.match(/render from pipeline (0x[0-9a-f]+): ([\d.]+) ms/)){add(m[1],+m[2]);rs[m[1]]=1}
 if(l.includes('render passes by size'))for(const x of l.matchAll(/(\d+x\d+) (\d+) passes (\d+) draws (\d+) ms/g)){const s=size[x[1]]||(size[x[1]]=[0,0]);s[0]+=+x[4];s[1]+=+x[2]}}
if(!win)throw Error('no 5 s windows in that range');
// Median over the windows times their number: a window with a broken GPU time (natcost has one of 19 s in 5 s) does not count.
const med=k=>per.map(w=>w[k]||0).sort((a,b)=>a-b)[win>>1]*win;for(const k of new Set(per.flatMap(w=>Object.keys(w))))if(k==='C')comp=med(k);else if(k==='R')rend=med(k);else ms[k]=med(k);
const uses={};for(const f of frames){process.argv[2]=f;delete require.cache[require.resolve('./chains.js')];const{L,C,byFn}=require('./chains.js');globalThis.last={L,C,byFn};require('./passcost-uses.js')(uses,L,C,byFn)}
const pass={},un={};let done=0,known=0;for(const[h,t]of Object.entries(ms)){done+=t;const p=prog[h],u=p&&uses[p];const n=p?p.split('+').map(x=>name[x]||x).join('+'):({'0x4f7200':'0x4f7200','0x4f7000':'0x4f7000'}[h]||h);const R=rs[h]?'r':'c';if(!u){un[n]=(un[n]||0)+t;continue}known+=t;const sum=Object.values(u).reduce((a,b)=>a+b,0);for(const[k,c]of Object.entries(u)){const o=pass[k]||(pass[k]={t:0,r:0,c:0,by:{}});o.t+=t*c/sum;o[R]+=t*c/sum;o.by[n]=(o.by[n]||0)+t*c/sum}}
const f=x=>(x/win).toFixed(1);console.log(`windows ${win} of 5 s; per window: compute ${f(comp)} ms, render ${f(rend)} ms; listed ${f(done)}, placed in a pass ${f(known)}, in shared encoders ${f(cut)}`);
for(const[k,o]of Object.entries(pass).sort((a,b)=>b[1].t-a[1].t).slice(0,30))console.log(`pass ${k}: ${f(o.t)} ms (${(100*o.t/(comp+rend)).toFixed(1)}%) compute ${f(o.c)} render ${f(o.r)}  `+Object.entries(o.by).sort((a,b)=>b[1]-a[1]).slice(0,4).map(([n,t])=>n+' '+f(t)).join(', '));
console.log('not placed:',Object.entries(un).sort((a,b)=>b[1]-a[1]).slice(0,12).map(([n,t])=>n+' '+f(t)).join(', '));
console.log('render by size:',Object.entries(size).sort((a,b)=>b[1][0]-a[1][0]).slice(0,10).map(([n,[t,c]])=>`${n} ${f(t)} ms/${f(c)}`).join(', '));
