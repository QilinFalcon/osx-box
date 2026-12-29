// passnames.js <pass fn...>: named strings reachable from a pass: in its call tree (depth 3) and in the functions that create the globals it reads.
const cp=require('child_process'),fs=require('fs');const {calls}=require('./reachjs.js');const sh=c=>{try{return cp.execSync(c,{encoding:'utf8',maxBuffer:1<<28,stdio:['ignore','pipe','ignore']})}catch(e){return e.stdout||''}};
const pcs=f=>{const h=f.toString(16),p='pc/'+h+'.c';if(!fs.existsSync(p))sh('node dc.js -q '+h);return fs.existsSync(p)?fs.readFileSync(p,'utf8'):''};
const strs=t=>[...t.matchAll(/"([A-Za-z][A-Za-z0-9_ .:%\/-]{3,60})"/g)].map(m=>m[1]).filter(s=>!/^(sub_|bn_|windows|Pseudo|x86_64)/.test(s));
for(const a of process.argv.slice(2)){const root=parseInt(a,16);const seen=new Set([root]);let fr=[root];for(let d=0;d<2;d++){const nx=[];for(const f of fr)for(const c of calls(f))if(!seen.has(c)&&seen.size<60){seen.add(c);nx.push(c)}fr=nx}
 const S=new Set,G=new Map;for(const f of seen){const t=pcs(f);strs(t.slice(t.indexOf('bn-pseudoc'))).forEach(s=>S.add(s));if(f===root||calls(root).includes(f))for(const m of t.matchAll(/data_(14[789][0-9a-f]{6})/g))G.set(m[1],(G.get(m[1])||0)+1)}
 const mk=new Map;for(const g of [...G.keys()].slice(0,40))for(const m of sh('./ref '+g).matchAll(/([0-9a-f]{9}) write/g)){const o=sh('node fn.js '+m[1]).match(/14[0-9a-f]{7}/);if(o)mk.set(o[0],(mk.get(o[0])||0)+1)}
 const M=[];for(const[f,n]of [...mk].sort((x,y)=>y[1]-x[1]).slice(0,8)){const t=pcs(parseInt(f,16));const q=[...new Set(strs(t.slice(t.indexOf('bn-pseudoc'))))];if(q.length)M.push(f+'('+n+'): '+q.slice(0,14).join(', '))}
 console.log('== '+a+'\n in code: '+[...S].slice(0,20).join(', ')+'\n creators: '+M.join('\n           '))}
