// rip.js <address...>: every instruction operand in .text that points at the address (reads too). Prints function start.
const fs=require('fs'),cp=require('child_process');const T=process.argv.slice(2).map(a=>parseInt(a,16));const f=fs.openSync(__dirname+'/g.exe');const N=0x5f3fe00-0x400,B=Buffer.alloc(N);fs.readSync(f,B,0,N,0x400);const V=0x140001000;
const hits=[];for(let i=0;i<N-8;i++){const e=V+i+4+B.readInt32LE(i);for(const t of T){const d=t-e;if(d===0||d===1||d===4||d===2)hits.push([t,V+i,d])}}
for(const[t,a,d]of hits){let fn='';try{fn=(cp.execSync('node fn.js '+a.toString(16),{encoding:'utf8',cwd:__dirname}).match(/14[0-9a-f]{7}/)||[''])[0]}catch{}if(fn)console.log(t.toString(16),'operand',a.toString(16),'imm',d,'in',fn)}
