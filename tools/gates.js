// gates.js <run folder> [last seconds]: what holds a batch of texture requests before the disk: its two frames, the batch before it, or the room for reads
const [dir,last=1e9]=process.argv.slice(2);let v=require('fs').readFileSync(`${dir}/batches.csv`,'utf8').split('\n').slice(0,-1).map(l=>l.split(',').map(Number)).filter(x=>x.length==5);
const end=v[v.length-1][2];v=v.filter(x=>x[2]>end-last*1e6).sort((a,b)=>a[0]-b[0]||a[2]-b[2]);
const q=(a,p)=>a.length?a.sort((x,y)=>x-y)[Math.floor((a.length-1)*p)].toFixed(0):'-',ms=(n,a)=>console.log(n.padEnd(34),q(a,.5).padStart(6),q(a,.9).padStart(6),q(a,.99).padStart(6),(a.reduce((s,x)=>s+x,0)/1e3).toFixed(0).padStart(7)+' s');
let gone=0;for(const x of v){x.frames=(x[1]-x[0])/1e3;x.before=Math.max(0,gone-x[1])/1e3;x.room=Math.max(0,x[2]-Math.max(x[1],gone))/1e3;gone=Math.max(gone,x[2])}
console.log(v.length,'batches,',v.filter(x=>x[3]).length,'told to wait two frames; ms: middle, 9/10, 99/100, all together');ms('waits for its frame',v.map(x=>x.frames));ms('waits behind the batch before',v.map(x=>x.before));ms('at the front, frame reached',v.map(x=>x.room));ms('made to given out',v.map(x=>(x[2]-x[0])/1e3));
