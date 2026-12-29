// Live: every streamed texture record by format, size and level count.
const {read,readAll}=require('./probe.js');const q=(b,o)=>b.readBigUInt64LE(o);const F={},Z={},used=new Map;let total=0,files=0;
const cls=read(0x149c3e1d0,56*4096);
for(let i=0;i<256;i++){const p=q(read(0x14929cf20+8*i,8),0);if(p<0x10000n)continue;const r=read(p,56),n=r.readUInt32LE(32);if(!n||n>200000)continue;files++;let t;try{t=Buffer.concat([...Array(Math.ceil(n/8192))].map((_,k)=>read(q(r,0)+BigInt(65536*k),8*Math.min(8192,n-8192*k))))}catch(e){console.log('skip',i,n,e.message);continue}
 for(let j=0;j<n;j++){const k=t.readUInt32LE(8*j);if(!k)continue;total++;const c=k&0xfff;used.set(c,(used.get(c)||0)+1)}}
const D={71:'BC1',72:'BC1 sRGB',74:'BC2',77:'BC3',78:'BC3 sRGB',80:'BC4',81:'BC4s',83:'BC5',84:'BC5s',95:'BC6H',96:'BC6Hs',98:'BC7',99:'BC7 sRGB',28:'RGBA8',29:'RGBA8 sRGB',61:'R8',49:'RG8',10:'RGBA16F',54:'R16F',41:'R32F'};
for(const[c,n]of used){const o=56*c,f=cls[o+15],w=cls.readUInt16LE(o+8),h=cls.readUInt16LE(o+10);const a=F[D[f]||f]??=0;F[D[f]||f]=a+n;const s=w+'x'+h;Z[s]=(Z[s]||0)+n}
console.log('files',files,'texture records',total,'classes used',used.size,'highest',Math.max(...used.keys()));const top=o=>Object.entries(o).sort((a,b)=>b[1]-a[1]).slice(0,16).map(x=>x.join(': ')).join(', ');console.log(top(F));console.log(top(Z));
const L={};for(const[c,n]of used){const o=56*c,fl=cls.readUInt16LE(o+20),k=(fl&8)?'flag 8':(fl&16)?'64KB_D':'suggested (4KB_S)';L[k]=(L[k]||0)+n}console.log('tiling',top(L));
