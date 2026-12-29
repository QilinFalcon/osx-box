// node withroot.js <kept.dxil> <new.dxil> <out>: the new container with the root signature part of the kept one
const fs=require('fs'),[,,K,N,O]=process.argv;const parts=b=>{const r=[];for(let i=0,n=b.readUInt32LE(28);i<n;i++){const o=b.readUInt32LE(32+4*i);r.push([b.toString('latin1',o,o+4),b.subarray(o,o+8+b.readUInt32LE(o+4))])}return r};
const k=parts(fs.readFileSync(K)),nb=fs.readFileSync(N),n=parts(nb);console.log('kept',k.map(p=>p[0]+':'+p[1].length).join(' '),'| new',n.map(p=>p[0]+':'+p[1].length).join(' '));
const root=k.find(p=>p[0]==='RTS0');if(!root)throw 'no root signature';const all=n.filter(p=>p[0]!=='RTS0');all.splice(-1,0,root);
let at=32+4*all.length;const off=[];for(const p of all){off.push(at);at+=p[1].length}const h=Buffer.alloc(32+4*all.length);nb.copy(h,0,0,20);h.writeUInt32LE(1,20);h.writeUInt32LE(at,24);h.writeUInt32LE(all.length,28);off.forEach((o,i)=>h.writeUInt32LE(o,32+4*i));fs.writeFileSync(O,Buffer.concat([h,...all.map(p=>p[1])]));
