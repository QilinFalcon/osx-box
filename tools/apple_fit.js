// apple_fit.js <run folder>: would each block-compressed texture brought in the run fit in Apple's layout (16 KiB pages, the small levels in
// one page) into the memory the game holds for the same levels, in whole 64 KiB pages? Rows of textures.csv, each texture+level set once.
const r=require('fs').readFileSync(process.argv[2]+'/textures.csv','latin1').trim().split('\n').slice(1).map(l=>l.split(','));
const bytes={130:8,131:8,140:8,141:8,132:16,133:16,134:16,135:16,142:16,143:16,150:16,151:16,152:16,153:16},tile={8:[256,128],16:[128,128]};const P=16384,G=65536,up=(a,b)=>Math.ceil(a/b)*b;
const seen=new Set,n={},over={};let held=0,want=0,game=0,why={};
for(const x of r){const f=+x[4],b=bytes[f];if(!b)continue;const [w,h,a,z]=[+x[2],+x[3],+x[5],+x[6]],key=[w,h,f,a,z,x[7]].join();if(seen.has(key))continue;seen.add(key);
 let own=0,apple=0,tail=false;for(let l=a;l<z;l++){const W=Math.max(1,w>>l),H=Math.max(1,h>>l),[tw,th]=tile[b];if(W>=tw&&H>=th)apple+=Math.ceil(W/tw)*Math.ceil(H/th)*P;else tail=true}
 if(tail)apple+=P;const g=up(+x[8],G);game+=+x[8];held+=g;want+=apple;const fits=apple<=g;const k=a==0||z-a>1?'chain':'one level';(n[k]??=[0,0])[fits?0:1]++;if(!fits){const s=w+'x'+h+' f'+f+' L'+a+'-'+z+' game '+(+x[8]/1024)+'K apple '+apple/1024+'K';over[s]=(over[s]||0)+1}}
console.log(seen.size,'different; game bytes',(game/2**30).toFixed(2),'GiB, in 64 KiB pages',(held/2**30).toFixed(2),'GiB, in Apple\'s layout',(want/2**30).toFixed(2),'GiB');for(const[k,v]of Object.entries(n))console.log(k,'fits',v[0],'does not',v[1]);
console.log(Object.entries(over).sort((a,b)=>b[1]-a[1]).slice(0,14).map(x=>x[1]+'x '+x[0]).join('\n'));
