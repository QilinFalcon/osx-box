// The DXIL part of one container put into another: node run/dxilsplice.js original.dxil assembled.dxil out.dxil
const fs=require('fs'),[,,a,b,o]=process.argv;const parts=f=>{const d=fs.readFileSync(f),n=d.readUInt32LE(28);return{d,p:[...Array(n)].map((_,i)=>{const at=d.readUInt32LE(32+4*i);return{t:d.toString('latin1',at,at+4),b:d.subarray(at+8,at+8+d.readUInt32LE(at+4))}})}};
const A=parts(a),B=parts(b);console.log(A.p.map(x=>x.t+':'+x.b.length).join(' '),'|',B.p.map(x=>x.t+':'+x.b.length).join(' '));
const n=B.p.find(x=>x.t==='DXIL').b;const P=A.p.map(x=>x.t==='DXIL'?{t:x.t,b:n}:x);
let at=32+4*P.length;const h=Buffer.alloc(at),out=[h];A.d.copy(h,0,0,32);P.forEach((x,i)=>{h.writeUInt32LE(at,32+4*i);const k=Buffer.alloc(8);k.write(x.t,'latin1');k.writeUInt32LE(x.b.length,4);out.push(k,x.b);at+=8+x.b.length});h.writeUInt32LE(at,24);fs.writeFileSync(o,Buffer.concat(out));
