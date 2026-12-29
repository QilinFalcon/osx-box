// two_runs.js <run folder>...: how even the frames of each run are, by speed, and where its GPU stood still; the running game's waits.log is read where a folder has none
const fs=require('fs'),R=f=>fs.readFileSync(f,'utf8').trim().split('\n');
const q=(a,p)=>a.length?a[Math.min(a.length-1,Math.floor(a.length*p))]:0,mean=a=>a.reduce((t,x)=>t+x,0)/a.length;
console.log('run    speed     frames   fps  middle  9of10  99of100  over60ms%  over100ms%  jump   gpu  idle:nothing in  idle:rest  draws');
for(const d of process.argv.slice(2)){const own=d+'/waits.log';const w=R(fs.existsSync(own)?own:__dirname+'/../scenemod/waits.log').map(l=>/^(\d+) speed ([\d.]+)/.exec(l)).filter(Boolean).map(m=>[+m[1],+m[2]]);
 let k=w.length-1;while(k>0&&w[k-1][0]<w[k][0])k--;const run=w.slice(k),f=R(d+'/b.frames').slice(1).map(l=>l.split(',').map(Number)).filter(x=>x.length>=15);const fe=f.at(-1)[1]/1000,we=run.at(-1)[0];
 for(const[a,b,n]of[[.5,12,'0.5-12'],[12,24,'12-24'],[24,99,'24+'],[.5,99,'all']]){const v=run.filter(x=>x[1]>=a&&x[1]<b);const fr=f.filter(y=>{const t=y[1]/1000-fe+we;return y[8]>1000&&y[2]<1000&&v.some(x=>t>x[0]-5&&t<=x[0])});if(fr.length<20)continue;
  const g=fr.map(x=>x[2]).sort((x,y)=>x-y),c=(l)=>(100*g.filter(x=>x>l).length/g.length).toFixed(1),j=mean(fr.slice(1).filter((x,i)=>x[0]==fr[i][0]+1).map((x)=>Math.abs(x[2]-f.find(y=>y[0]==x[0]-1)[2])));
  const p=(x,l,z=1)=>x.toFixed(z).padStart(l);console.log(d.split('/').at(-1).padEnd(6),n.padEnd(8),p(fr.length,7,0),p(1000/mean(g),6),p(q(g,.5),7),p(q(g,.9),6),p(q(g,.99),8),c(60).padStart(10),c(100).padStart(11),p(j,6),p(mean(fr.map(x=>x[3])),6),p(mean(fr.map(x=>x[11])),11),p(mean(fr.map(x=>x[12]+x[13]+x[14])),12),p(mean(fr.map(x=>x[8])),8,0))}}
