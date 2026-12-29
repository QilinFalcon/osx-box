// showpass.js <log> <frame> <pass>: every command whose call chain holds the pass function, with its program names, targets and where in the chain the pass sits.
const fs=require('fs');const[log,f,want]=process.argv.slice(2);process.argv[2]=f;const{L,C,byFn,names,h}=require('./chains.js');const name={};
for(const m of fs.readFileSync(log,'latin1').replace(/\x1b\[[0-9;]*m/g,'').matchAll(/program first seen stage="?(\w+)"? hash="?(\w+)"? program=(\S+)/g))name[m[2]]=m[3];
let p='',tg='',list='',out={};for(const l of L){let m;if(l.startsWith('== list'))list=l;if(/^program/.test(l)){p=[...l.matchAll(/=([0-9a-f]{16})/g)].map(x=>name[x[1]]||x[1]).join('+')}if(/^targets/.test(l))tg=l.replace(/ <.*/,'').slice(0,120);
if(!(m=l.match(/^(draw\w*|dispatch|indirect|copy_\w+|clear_\w+|build_rays) .* @(\d+)$/)))continue;const c=C[m[2]]||[];const k=c.findIndex(a=>String(byFn.get(a))===want);if(k<0)continue;
const first=c.find(a=>byFn.has(a));const key=[m[1],/draw|disp|ind/.test(m[1])?p:'',/draw|clear/.test(m[1])?tg:'',`at ${k}/${c.length}, first pass in chain ${byFn.get(first)}`,m[2]].join(' | ');(out[key]??={n:0,l,c,list}).n++}
for(const[k,v]of Object.entries(out)){console.log(v.n+'x',k,'\n    ',v.l.slice(0,150),'\n    ',v.c.map(x=>h(x)+(names.has(x)?':'+names.get(x).replace('sga_gfx_',''):'')).slice(0,16).join(' < '))}
