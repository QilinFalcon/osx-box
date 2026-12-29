// ready_made.js: compute programs with the game's read-only buffers read as constant memory (seams/src/pipelines/ready_made.rs puts them in).
//   node ready_made.js variants <folder for them>   from run/ready-made/*.original: n unchanged, c every buffer, x<i> every one but the i-th, o<i> only that; the function named `own` for layer/replay.sh (L4_LIBS)
//   node ready_made.js checkable <folder> <file of hashes> <part/of>  n, 1n and 1c of those, to be timed and checked in the replay
//   node ready_made.js all <folder> <file of hashes> <part/of>  1n of all of those, unchecked, for an experiment
//   node ready_made.js write <hash> <c|x1,3|o2|1n|1c|..>     the chosen one (1: with one length check a buffer), under the digest of its original
// Every length check of the program stays: only the kind of memory a pointer speaks of changes. A program that writes buffers, has atomics or traces rays is left alone.
const fs=require('fs'),{execFileSync}=require('child_process'),R=__dirname+'/../ready-made/';
const x=(c,...a)=>execFileSync('xcrun',[c,...a],{maxBuffer:1<<28,stdio:'pipe'}).toString();
const text=f=>{const t=x('metal-objdump','--disassemble',f);return t.slice(t.indexOf('source_filename'))};
const leftAlone=t=>{const b=t.split('\n').filter(l=>!/^(declare|!|attributes)/.test(l)).join('\n');return /@air\.[\w.]*(intersection|ray_data|raytracing)/.test(b)?'traces rays':/@air\.atomic(?!\.fence)|\batomicrmw\b|\bcmpxchg\b/.test(b)?'atomics':/^\s*store [^\n]*addrspace\(1\)\*/m.test(b)?'writes buffers':''};
// The buffers of the text, each with the lines that speak of it, if it is only stepped through, checked against null and read.
function buffers(L,a,b){const use={},def={},found=[];
 for(let i=a+1;i<b;i++){const m=L[i].match(/^  (%[\w.]+) = /);if(m)def[m[1]]=i;for(const v of new Set((m?L[i].slice(m[0].length):L[i]).replace(/%struct[\w.]*/g,'').match(/%[\w.]+/g)||[]))(use[v]??=[]).push(i)}
 for(let i=a+1;i<b;i++){const m=L[i].match(/^  (%[\w.]+) = load (i8|i32|float) addrspace\(1\)\*, \2 addrspace\(1\)\* addrspace\(2\)\* (%[\w.]+), align/);if(!m||use[m[3]].length>1||!/ = bitcast /.test(L[def[m[3]]]))continue;
  const lines=new Set([i]),follow=[m[1]];let only=true;while(follow.length&&only)for(const j of use[follow.pop()]||[]){const d=L[j].match(/^  (%[\w.]+) = (getelementptr|bitcast|select|load) /);if(!d||/volatile/.test(L[j])||(d[2]==='select'&&!/addrspace\(1\)\* null$/.test(L[j]))){only=false;break}if(!lines.has(j)){lines.add(j);if(d[2]!=='load')follow.push(d[1])}}
  if(only)found.push({slot:def[m[3]],lines})}return found}
function constant(t,chosen){const L=t.split('\n'),a=L.findIndex(l=>l.startsWith('define')),b=L.indexOf('}',a),all=buffers(L,a,b);
 all.forEach((buffer,n)=>{if(!chosen(n))return;L[buffer.slot]=L[buffer.slot].replace(/addrspace\(1\)\* addrspace\(2\)\*$/,'addrspace(2)* addrspace(2)*');for(const j of buffer.lines)L[j]=L[j].replace(/addrspace\(1\)\*/g,'addrspace(2)*')});return[L.join('\n'),all]}
// One length check a buffer in place of one a read: at every read at a fixed place the length is held against the furthest such place of the buffer. Only for buffers the program does not write. Nothing beyond a length is read, as before; a buffer shorter than the program's furthest fixed read gives 0 for all of them, not only for those beyond its end.
function oneCheck(t){const L=t.split('\n'),def={},checks=[],furthest={};L.forEach((l,i)=>{const m=l.match(/^  (%[\w.]+) = /);if(m)def[m[1]]=i});
 const first=v=>{for(let m;(m=L[def[v]]?.match(/= bitcast [^%]*(%[\w.]+) to/));)v=m[1];return v};
 for(const l of L){const m=l.match(/^  %[\w.]+ = select i1 (%[\w.]+), (\S+ addrspace\([12]\)\*) (%[\w.]+), \2 null/),q=m&&L[def[m[1]]].match(/= icmp ugt i32 %[\w.]+, (\d+)$/);if(q)checks.push([def[m[1]],first(m[3]),+q[1]])}
 const a=L.findIndex(l=>l.startsWith('define')),read=new Set(buffers(L,a,L.indexOf('}',a)).map(b=>L[Math.min(...b.lines)].match(/^  (%[\w.]+) = /)[1]));
 for(let i=checks.length;i--;)if(!read.has(checks[i][1]))checks.splice(i,1);
 for(const[,b,at]of checks)furthest[b]=Math.max(furthest[b]??0,at);for(const[i,b]of checks)L[i]=L[i].replace(/\d+$/,furthest[b]);return L.join('\n')}
const chosenBy=v=>v==='n'?()=>false:v==='c'?()=>true:v[0]==='x'?n=>!v.slice(1).split(',').includes(''+n):n=>v.slice(1).split(',').includes(''+n);
const build=(t,to)=>{fs.writeFileSync(to+'.ll',t);x('metal-as',to+'.ll','-o',to+'.air');x('metallib',to+'.air','-o',to+'.metallib')};
const originals=()=>fs.readdirSync(R).filter(f=>f.endsWith('.original'));
const [,,what,A,V,W]=process.argv;
if(what==='variants')for(const f of originals()){const h=f.split('.')[0],t=text(R+f),why=leftAlone(t),[,all]=constant(t,()=>false);if(why||!all.length){console.log(h,why||'no buffer that is only read');continue}
 const name=t.match(/^define [^@]*@([\w.$]+)\(/m)[1],own=u=>u.replace(new RegExp('@'+name.replace(/[.$]/g,'\\$&')+'(?![\\w.$])','g'),'@own');build(own(t),`${A}/${h}.n`);const made=['c'];if(all.length>1&&all.length<=14)for(let i=0;i<all.length;i++)made.push('x'+i,'o'+i);
 for(const v of made)build(own(constant(t,chosenBy(v))[0]),`${A}/${h}.${v}`);console.log(h,'buffers',all.length,'reads',all.map(b=>b.lines.size).join(','))}
else if(what==='checkable'){const all=fs.readFileSync(V,'utf8').trim().split('\n'),[part,of]=W.split('/').map(Number);for(const h of all.filter((_,i)=>i%of===part))try{const f=originals().find(f=>f.startsWith(h)),t=text(R+f),name=t.match(/^define [^@]*@([\w.$]+)\(/m)[1],own=u=>u.replace(new RegExp('@'+name.replace(/[.$]/g,'\\$&')+'(?![\\w.$])','g'),'@own'),alone=leftAlone(t),one=oneCheck(t),both=alone?one:constant(one,()=>true)[0];if(both===t){console.log(h,'nothing to change');continue}build(own(t),`${A}/${h}.n`);build(own(one),`${A}/${h}.1n`);build(own(both),`${A}/${h}.1c`)}catch(e){console.log(h,'not built',String(e.stderr||e).slice(0,120))}}
else if(what==='all'){const names=new Set(fs.readFileSync(V,'utf8').trim().split('\n')),[part,of]=W.split('/').map(Number);let made=0,same=0,bad=0;for(const f of originals().filter(f=>names.has(f.split('.')[0])).filter((f,i,all)=>all.findIndex(g=>g.split('.')[1]===f.split('.')[1])===i).filter((_,i)=>i%of===part)){const d=f.split('.')[1];try{const t=text(R+f),u=oneCheck(t);if(u===t)same++;else{build(u,`${A}/${d}`);made++}}catch(e){if(++bad<3)console.log(f,String(e.stderr||e).slice(0,160))}}console.log('made',made,'same',same,'bad',bad)}
else if(what==='write'){const f=originals().find(f=>f.startsWith(A)),d=f.split('.')[1],t=text(R+f);if(leftAlone(t)&&V!=='1n')throw leftAlone(t);build((V[0]==='1'?u=>constant(oneCheck(u),chosenBy(V.slice(1)))[0]:u=>constant(u,chosenBy(V))[0])(t),`${W}/${d}`);fs.copyFileSync(`${W}/${d}.metallib`,R+d+'.metallib');console.log(A,V,'->',d+'.metallib')}
else console.log('variants <folder> | write <hash> <variant> <folder for the steps>');
