// over_time.js <book>.frames [seconds a row] [last seconds]: the run in slices, to see what grows when it gets slow
const [,,f,step=5,last=240]=process.argv;const r=require('fs').readFileSync(f,'utf8').trim().split('\n').slice(1).map(l=>l.split(',').map(Number));
const end=r.at(-1)[1];const b={};for(const x of r)if(x[1]>end-last*1000)(b[Math.floor((x[1]-end)/1000/step)]??=[]).push(x);
console.log('  from s   fps  gap mid  worst  gpu ms  gap-gpu  longest commit  commits passes compute  draws barriers');
for(const k of Object.keys(b).map(Number).sort((a,c)=>a-c)){const a=b[k],m=i=>a.reduce((t,x)=>t+x[i],0)/a.length,g=a.map(x=>x[2]).sort((p,q)=>p-q);
console.log([(k*step),(1000/m(2)).toFixed(1),g[g.length>>1],g.at(-1),m(3).toFixed(1),(m(2)-m(3)).toFixed(1),Math.max(...a.map(x=>x[4])),...[5,6,7,8,9].map(i=>m(i).toFixed(0))].map(v=>String(v).padStart(8)).join(''))}
