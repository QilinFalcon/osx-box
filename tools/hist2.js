const fs=require('fs'),d=process.argv[2];const b=fs.readFileSync(d+'/b.stream');const n=b.length/48;const w=new BigUint64Array(b.buffer.slice(b.byteOffset,b.byteOffset+n*48));
const rr=fs.readFileSync(d+'/b.places','utf8').match(/\d+/g).map(Number);const R=[];for(let i=0;i<rr.length;i+=3)R.push(rr.slice(i,i+3));const ri=new Map(R.map((r,i)=>[r[0],i]));
const lostA=fs.readFileSync(d+'/b.ranges','utf8').split('\n').slice(1).filter(Boolean).map(l=>parseInt(l,16));const lost=new Set(lostA.map(a=>{const i=R.findIndex(r=>a>=r[1]&&a<r[1]+r[2]);return i*1e7+(a-R[i][1])/65536}));
// per tile: list of [flush, page or -1, call, index in the call]
const T=new Map(),P=new Map();let call=-1,pk='',at=0;const C=[];
for(let i=0;i<n;i++){const f=Number(w[6*i]),r=ri.get(Number(w[6*i+1])),s=Number(w[6*i+2]),t=Number(w[6*i+3]),c=Number(w[6*i+4]),o=Number(w[6*i+5]);const k=f+':'+r+':'+s;if(k!==pk){pk=k;call++;C.push({f,r,s,n:0,tiles:0});at=0}C[call].n++;C[call].tiles+=c;
 for(let j=0;j<c;j++){const key=r*1e7+t+j;let h=T.get(key);if(!h)T.set(key,h=[]);const pg=s?o+j:-1;const q=h[h.length-1];if(lost.has(key)&&q&&q[1]===pg&&pg>=0)continue;h.push([f,pg,call,at]);if(s){let a=P.get(pg);if(!a)P.set(pg,a=[]);a.push([f,key,call])}}at++}
const flushesLost=new Map(),flushAll=new Map();let g={L:{},A:{}};const kinds={L:{},A:{}};
const bucket=x=>x===undefined?'never':x<=0?'0':x<=1?'1':x<=2?'2':x<=4?'3-4':x<=16?'5-16':'more';
for(const[key,h]of T){const m=h[h.length-1];if(m[1]<0)continue;const p=h[h.length-2];const isL=lost.has(key);const e=isL?'L':'A';const k=(p?(p[1]<0?'after unmap, ':'over page, '):'first, ')+bucket(p&&m[0]-p[0]);kinds[e][k]=(kinds[e][k]||0)+1;
 // when was the page last mapped anywhere else before
 const a=(P.get(m[1])||[]).filter(x=>x[1]!==key&&x[0]<=m[0]);const y=a[a.length-1];const later=(P.get(m[1])||[]).filter(x=>x[1]!==key&&x[0]>m[0]).length;const q='page elsewhere '+bucket(y&&m[0]-y[0])+(later?' later too':'');g[e][q]=(g[e][q]||0)+1;
 flushAll.set(m[0],(flushAll.get(m[0])||0)+1);if(isL)flushesLost.set(m[0],(flushesLost.get(m[0])||0)+1)}
console.log('lost',kinds.L,'\nall others',kinds.A);console.log('lost',g.L,'\nall others',g.A);
console.log('flush: lost / tiles standing from it; calls');for(const[f,c]of[...flushesLost].sort((a,b)=>a[0]-b[0]))console.log(f,c+'/'+flushAll.get(f),C.filter(x=>x.f===f).map(x=>`${x.s?'map':'unmap'} r${x.r} ops${x.n} t${x.tiles}`).join('; '));
const f0=[...flushesLost].sort((a,b)=>b[1]-a[1])[0][0];console.log('around flush',f0);for(const x of C.filter(x=>Math.abs(x.f-f0)<=4))console.log(x.f,x.s?'map':'unmap','r'+x.r,'ops',x.n,'tiles',x.tiles);
const span={};for(const[key,h]of T){const m=h[h.length-1];if(m[0]!==f0||m[1]<0)continue;(span[C[m[2]].r]??=[]).push([m[3],lost.has(key)?'X':'.',m[1].toString(16),(key%1e7).toString(16)])}for(const r in span)console.log('range',r,span[r].sort((a,b)=>a[0]-b[0]).map(x=>x[1]+x[0]+'@'+x[3]+'>'+x[2]).join(' ').slice(0,2500));
