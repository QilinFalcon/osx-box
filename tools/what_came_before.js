// node what_came_before.js <run folder ...>: the commits of the flight that stood longest before they started, and what page mapping and residency came in the 12 commits up to them
const fs=require('fs'),read=f=>fs.readFileSync(f,'utf8').trim().split('\n').slice(1).map(l=>l.split(',').map(Number)),sum=(a,i)=>a.reduce((t,x)=>t+x[i],0),mid=a=>a.sort((x,y)=>x-y)[a.length>>1]??0;
for(const r of process.argv.slice(2)){const rows=read(r+'/stalls.csv').filter(x=>x.length>=11),fr=read(r+'/b.frames'),[a,b]=fs.readFileSync(r+'/flight.txt','utf8').trim().split(' ').map(Number);
// frame rows carry the commits of each frame, so the commits are counted through
let at=0;const first=rows[0][0],of=new Map;for(const x of fr){for(let i=0;i<x[5];i++)of.set(first+at++,x[0])}
const m=rows.filter(x=>{const f=of.get(x[0]);return f>a+20&&f<b});console.log(r,'commits',m.length,'not started',sum(m,5).toFixed(0),'ms, of it in waits over 5 ms',sum(m.filter(x=>x[5]>5),5).toFixed(0));
for(const x of m.filter(x=>x[5]>8)){const i=rows.indexOf(x),p=rows.slice(Math.max(0,i-12),i+1);console.log('  frame ~'+of.get(x[0]),((x[1]-rows[0][1])/1000).toFixed(1)+'s','waited',x[5].toFixed(1),'| own: textures',x[6]+'/'+x[7],'buffers',x[8]+'/'+x[9],'| 12 before: textures',sum(p,6)+'/'+sum(p,7),'buffers',sum(p,8)+'/'+sum(p,9),'residency',Math.max(...p.map(y=>y[10])).toFixed(1))}
const show=(n,g)=>{const x=m.filter(g);console.log('  '+n.padEnd(34),x.length,'commits, middle',mid(x.map(y=>y[5])).toFixed(3),'together',sum(x,5).toFixed(0),'ms')};
show('maps nothing',y=>!y[6]&&!y[8]);show('maps textures only',y=>y[6]&&!y[8]);show('maps buffers, under 500 operations',y=>y[8]&&y[9]<500);show('maps buffers, 500 and more',y=>y[9]>=500)}
