// stalls.js <run folder>: the times the GPU stood still, by what it waited for and by how many pages calls came in front
const fs=require('fs'),f=process.argv[2]+'/stalls.csv';const r=fs.readFileSync(f,'utf8').trim().split('\n').slice(1).map(l=>l.split(',').map(Number)).filter(x=>x.length>=11);
const span=(r.at(-1)[1]-r[0][1])/1000,sum=(a,i)=>a.reduce((t,x)=>t+x[i],0),idle=x=>x[2]+x[3]+x[4]+x[5],mid=a=>a.sort((x,y)=>x-y)[a.length>>1]??0;
console.log(r.length,'rows over',span.toFixed(0),'s; stood still ms a second: nothing handed in',(sum(r,2)/span).toFixed(1),'not begun',(sum(r,3)/span).toFixed(1),'encoded',(sum(r,4)/span).toFixed(1),'committed, not started',(sum(r,5)/span).toFixed(1));
const show=(n,c)=>{for(const [a,b] of [[0,0],[1,4],[5,16],[17,64],[65,256],[257,1e9]]){const x=r.filter(y=>y[c]>=a&&y[c]<=b);if(x.length)console.log(n.padEnd(20),(a+(b>a?'-'+(b>1e8?'':b):'')).padEnd(9),String(x.length).padStart(6),'commits; not started: middle',mid(x.map(y=>y[5])).toFixed(2),'together',sum(x,5).toFixed(0),'ms')}};
show('texture calls',6);show('buffer operations',9);
console.log('longest:');for(const x of [...r].sort((a,b)=>idle(b)-idle(a)).slice(0,12))console.log('  '+x.map((v,i)=>i==1?((v-r[0][1])/1000).toFixed(1)+'s':v).join('  '));
