// turns.js <run folder>: the frames of one drive by the stretch of ten seconds they fell in: threads held to the fast cores (GRAPHICS_LAYER_CORES_IN_TURNS) or left alone
const fs=require('fs'),d=process.argv[2],R=f=>fs.readFileSync(d+'/'+f,'utf8').trim().split('\n').slice(1).map(l=>l.split(',').map(Number));
const s=R('shows.csv').filter(x=>x.length==10),st=R('stalls.csv').filter(x=>x.length>=11),mean=a=>a.reduce((t,x)=>t+x,0)/a.length;const T={0:[],1:[]};
// Only pictures of the world (over 60 works), and not the first second after a change; the jump is between neighbours of one stretch.
const P=new Map;for(let i=1;i<s.length;i++){const gap=s[i][0]-s[i-1][0],t=s[i][0]/1e4,n=Math.floor(t);if(s[i][5]<=60||gap>1000||t-n<.1)continue;if(!P.has(n))P.set(n,[]);P.get(n).push(gap)}
console.log('stretch  held  frames  fps  middle  9of10  over100ms%  jump  GPU idle ms/s');const row=(l,g,j,i)=>{const q=[...g].sort((a,b)=>a-b);console.log(l.padEnd(14),String(g.length).padStart(6),(1000/mean(g)).toFixed(1).padStart(6),q[q.length>>1].toFixed(0).padStart(6),q[Math.floor(q.length*.9)].toFixed(0).padStart(6),(100*g.filter(x=>x>100).length/g.length).toFixed(1).padStart(9),j.toFixed(0).padStart(7),i.toFixed(0).padStart(8))};
const jump=g=>mean(g.slice(1).map((x,i)=>Math.abs(x-g[i]))),idle=n=>st.filter(x=>x[1]>=n*1e4&&x[1]<n*1e4+1e4).reduce((t,x)=>t+x[2]+x[3]+x[4]+x[5],0)/10;const first=Math.min(...P.keys());
for(const[n,g]of P){if(g.length<40)continue;const o={g,j:jump(g),i:idle(n)};T[n%2].push(o);row(((n-first)*10+'s').padEnd(7)+(n%2?'HELD':'free'),g,o.j,o.i)}
for(const k of[0,1])if(T[k].length)row('all '+(k?'HELD':'free'),T[k].flatMap(o=>o.g),mean(T[k].map(o=>o.j)),mean(T[k].map(o=>o.i)));
