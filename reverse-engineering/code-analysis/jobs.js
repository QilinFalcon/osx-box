// Every job registered with 0x141C86590: name hash, function run, extra functions, creator. Walks each creator's code once, tracking lea/mov of registers.
const {execFileSync}=require('child_process'),fs=require('fs');const C='141c86590';
const fd=fs.openSync('g.exe');const T=Buffer.alloc(0x5f3f966);fs.readSync(fd,T,0,T.length,0x400);const P=Buffer.alloc(0x36cbac);fs.readSync(fd,P,0,P.length,0x6e03a00);
const fns=[];for(let i=0;i+12<=P.length;i+=12){const a=P.readUInt32LE(i),e=P.readUInt32LE(i+4);if(a)fns.push([0x140000000+a,0x140000000+e])}fns.sort((a,b)=>a[0]-b[0]);const find=x=>{let l=0,h=fns.length-1;while(l<h){const m=(l+h+1)>>1;if(fns[m][0]<=x)l=m;else h=m-1}return fns[l]};
const real=a=>{for(let k=0;k<6;k++){const o=a-0x140001000;if(o<0||o+5>T.length||T[o]!==0xe9)break;a+=5+T.readInt32LE(o+1)}return a};
const target=parseInt(C,16),by=new Map;let sites=0;for(let o=0;o+5<T.length;o++)if((T[o]===0xe8||T[o]===0xe9)&&0x140001000+o+5+T.readInt32LE(o+1)===target){sites++;const f=find(0x140001000+o);by.set(f[0],f)}
const wide=r=>/^r\d+d$/.test(r)?r.slice(0,-1):/^e/.test(r)?'r'+r.slice(1):r;const rows=[];
for(const [s,e] of [...by.values()].sort((a,b)=>a[0]-b[0])){const text=execFileSync('objdump',['-d','--no-show-raw-insn','--start-address=0x'+s.toString(16),'--stop-address=0x'+e.toString(16),'g.exe'],{encoding:'utf8',maxBuffer:1<<28});const reg={},mem=new Map;let order=0;
 for(const line of text.split('\n')){const m=line.match(/^\s*([0-9a-f]+):\s+(\S+)\s*(.*)$/);if(!m)continue;const [,at,op,rest]=m;let x;
  if(op==='leaq'&&(x=rest.match(/, %(\w+)\s+# 0x([0-9a-f]+)/))){reg[x[1]]=parseInt(x[2],16);continue}
  if(op==='leaq'&&(x=rest.match(/^(\S+\(.*\)), %(\w+)/))){reg[x[2]]='@'+x[1];continue}
  if(/^mov[lq]?$/.test(op)||op==='movabsq'){if(x=rest.match(/^\$(-?0x[0-9a-f]+), %(\w+)/)){reg[wide(x[2])]=parseInt(x[1],16)>>>0;continue}
   if(x=rest.match(/^%(\w+), (-?0x[0-9a-f]+)?\(%(\w+)\)/)){mem.set((reg[x[3]]||x[3])+'|'+parseInt(x[2]||'0',16),reg[wide(x[1])]);continue}
   if(x=rest.match(/^%(\w+), %(\w+)/)){reg[wide(x[2])]=reg[wide(x[1])];continue}
   if(x=rest.match(/, %(\w+)/)){delete reg[wide(x[1])];continue}}
  if(op.startsWith('call')||op.startsWith('jmp')){if(rest.includes('0x'+C)){const d=reg.rcx||'rcx';const g=k=>{const v=mem.get(d+'|'+k);return typeof v==='number'&&v>0x140000000?real(v).toString(16):'?'};rows.push([s.toString(16),at,typeof reg.rdx==='number'?reg.rdx.toString(16).padStart(8,'0'):'?',g(8),g(16),g(24)])}
   if(op.startsWith('call'))for(const r of ['rax','rcx','rdx','r8','r9','r10','r11'])delete reg[r]}}}
fs.writeFileSync('jobs.tsv',rows.map(r=>r.join('\t')).join('\n')+'\n');const h=new Set(rows.map(r=>r[2]));console.log('sites',sites,'creators',by.size,'jobs',rows.length,'names',h.size,'with function',rows.filter(r=>r[3]!=='?').length,'no hash',rows.filter(r=>r[2]==='?').length);
