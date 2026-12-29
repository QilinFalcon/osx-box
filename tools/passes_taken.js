const fs=require('fs');const e=fs.readFileSync('scenemod/timeline.csv','utf8').trim().split('\n').map(l=>l.split(',')).filter(x=>x.length==3).map(x=>[x[0]/1e4,x[1],+x[2]]).sort((a,b)=>a[0]-b[0]);const end=e.at(-1)[0],E=e.filter(x=>x[0]>end-120000);
let f=null;const F=[];for(const[t,w,v]of E){if(w=='goes'){if(f)F.push(f);f={go:t,p:[]}}else if(f&&w=='passes')f.p.push([t-f.go,v]);else if(f&&w=='recorders')f.p.push([t-f.go,'r'+v])}
for(const a of F.slice(-3))console.log(a.p.map(x=>x[0].toFixed(1)+':'+x[1]).join(' '),'\n');
// for each count left: when reached, how long until the next
const S={};for(const a of F){const p=a.p.filter(x=>typeof x[1]=='number');for(let i=0;i+1<p.length;i++){const k=p[i][1];(S[k]??=[0,0,0]);S[k][0]++;S[k][1]+=p[i][0];S[k][2]+=p[i+1][0]-p[i][0]}}
console.log('left: frames, at ms, ms until next');console.log(Object.entries(S).sort((a,b)=>b[0]-a[0]).map(([k,s])=>`${k}:${s[0]},${(s[1]/s[0]).toFixed(1)},${(s[2]/s[0]).toFixed(1)}`).join('  '))
