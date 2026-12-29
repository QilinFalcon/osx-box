// picks a 1024x1024 BC7 sRGB one-slice streamed texture and prints where its bytes are
const {read}=require('../live-game/probe.js');const q=(b,o)=>b.readBigUInt64LE(o);const cls=read(0x149c3e1d0,56*4096);let out=0;
for(let i=0;i<57&&out<4;i++){const p=q(read(0x14929cf20+8*i,8),0);if(p<0x10000n)continue;const r=read(p,56),n=r.readUInt32LE(32);const t=read(q(r,0),8*Math.min(n,4000));const seq=read(q(r,24),8*Math.ceil(Math.min(n,4000)/3));const fo=read(q(r,8),0x48);const size=q(fo,8);
 for(let j=0;j<Math.min(n,4000)&&out<4;j++){const k=t.readUInt32LE(8*j),o=56*(k&0xfff);const w=cls.readUInt16LE(o+8),h=cls.readUInt16LE(o+10);if(cls[o+15]!==99||w!==1024||h!==1024)continue;const base=Number(q(seq,8*Math.floor(j/3))>>BigInt(21*(j%3))&0x1fffffn);
 console.log(JSON.stringify({file:i,rec:j,key:k.toString(16),base,total:Number(size),pathHash:r.readUInt32LE(36).toString(16),cls:cls.subarray(o,o+56).toString('hex').replace(/(.{4})/g,'$1 ')}));out++;j+=400}}
