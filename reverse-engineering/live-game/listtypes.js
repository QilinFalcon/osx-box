// listtypes.js [view]: per live list: object types (+0x138), drawable shape kind (+0x30), pass bits (+0x34) and group (+0x96 low 4), with counts.
const R=require('./listlive.js');const {readAll}=require('./probe.js');
for(const n in R){const seen=new Set,E=R[n].E.filter(e=>{const k=e[0]+'/'+e[1];if(seen.has(k))return false;seen.add(k);return true}).slice(0,200);let B;try{B=readAll(E.flatMap(e=>[[e[0],0xa0],[e[1],0x140]]))}catch{console.log('list',n,'read failed');continue}
const H=[{},{},{},{}];E.forEach((e,i)=>{const d=B[2*i],o=B[2*i+1];[o[0x138],d[0x30],'0x'+(d.readUInt32LE(0x34)&0xffff).toString(16),d.readUInt16LE(0x96)&15].forEach((x,k)=>H[k][x]=(H[k][x]||0)+1)});const f=h=>Object.entries(h).sort((a,b)=>b[1]-a[1]).slice(0,7).map(x=>x.join(':')).join(' ');
console.log('list',n.padStart(2),'n',R[n].c.at(-1),'| type',f(H[0]),'| kind',f(H[1]),'| passes',f(H[2]),'| group',f(H[3]))}
