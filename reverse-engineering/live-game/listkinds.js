// listkinds.js [samples]: live entries of the per-view draw lists. Which kinds of object (method table, key function, type byte) go to which list.
const {readAll,read,exe}=require('./probe.js');const N=+(process.argv[2]||12);const K=new Map;let ok=0,bad=0;const wait=ms=>Atomics.wait(new Int32Array(new SharedArrayBuffer(4)),0,0,ms);const key={};
const sane=p=>p>0x10000n&&p<0x7fffffffffffn&&(p&7n)===0n;
for(let s=0;s<N;s++){const h=read(0x148563b88,0x700);for(const[kind,off,size,at]of[['plain',0,16,0],['ordered',0x380,24,8]])for(let v=0;v<56;v++){const o=off+v*16,cap=h.readUInt32LE(o),n=h.readUInt32LE(o+4),p=h.readBigUInt64LE(o+8);if(!n||n>cap||n>20000||!sane(p))continue;let e;try{e=read(p,Math.min(n,400)*size)}catch{continue}
 const L=[];for(let i=0;i<Math.min(n,400);i++){const obj=e.readBigUInt64LE(i*size+at),list=e.readUInt16LE(i*size+at+8),ord=e.readInt16LE(i*size+at+10);if(sane(obj)&&list<32)L.push([obj,list,ord]);else bad++}
 if(!L.length)continue;let R;try{R=readAll(L.map(x=>[x[0],0x140]))}catch{bad+=L.length;continue}
 R.forEach((b,i)=>{const vt=exe(b.readBigUInt64LE(0));if(vt<0x145f41000n||vt>0x14b100000n){bad++;return}ok++;const k=[kind,'list '+L[i][1],'table '+vt.toString(16),'type '+b[0x138]].join('  ');const r=K.get(k)??{n:0,views:new Set,ord:new Set};r.n++;r.views.add(v);if(r.ord.size<6)r.ord.add(L[i][2]);K.set(k,r)})}wait(150)}
console.log('entries',ok,'rejected',bad);const F={};for(const k of K.keys()){const t=k.match(/table (\w+)/)[1];if(!F[t])try{F[t]=exe(read(BigInt('0x'+t)+0x60n,8).readBigUInt64LE(0)).toString(16)}catch{F[t]='?'}}
for(const[k,r]of[...K].sort((a,b)=>a[0].localeCompare(b[0],'en',{numeric:true})))console.log(k,' key fn',F[k.match(/table (\w+)/)[1]],' n',r.n,' views',[...r.views].sort((a,b)=>a-b).join(','),' order',[...r.ord].join(','));
