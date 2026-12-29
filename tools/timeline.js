// timeline.js <run folder> [timeline.csv] [last seconds]: per frame, how long the main thread updates the game and waits for the render thread, how long the render
// thread records, and where the GPU ran dry (stalls.csv, the same clock)
const fs=require('fs'),d=process.argv[2],T=process.argv[3]||d+'/timeline.csv',last=+(process.argv[4]||30);
const e=fs.readFileSync(T,'utf8').trim().split('\n').map(l=>l.split(',')).filter(x=>x.length==3).map(x=>[x[0]/1e4,x[1],+x[2]]).sort((a,b)=>a[0]-b[0]);const end=e.at(-1)[0],E=e.filter(x=>x[0]>end-last*1000&&x[0]<end-1500);
const st=fs.readFileSync(d+'/stalls.csv','utf8').trim().split('\n').slice(1).map(l=>l.split(',').map(Number)).filter(x=>x.length>=11);
const F=[];let f=null;for(const[t,w,v]of E){if(w=='goes'){if(f)F.push(f);f={go:t}}else if(f){if(w=='waits')f.wait=t;else if(w=='rendered')f.done=t;else if(w=='recorders'&&v>0&&!f.first)f.first=t}}
for(let i=0;i+1<F.length;i++){const a=F[i];a.next=F[i+1].go}
const G=F.filter(a=>a.next&&a.wait&&a.done&&a.first&&a.next-a.go<250),q=(a,p)=>{a=[...a].sort((x,y)=>x-y);return a[Math.floor((a.length-1)*p)]},show=(n,g)=>{const a=G.map(g);console.log(n.padEnd(66),'mean',(a.reduce((x,y)=>x+y,0)/a.length).toFixed(1).padStart(5),' middle',q(a,.5).toFixed(1).padStart(5),' 9 of 10',q(a,.9).toFixed(1).padStart(5))};
console.log(G.length,'frames of',F.length);show('frame',a=>a.next-a.go);show('main: updates the game',a=>a.wait-a.go);show('main: stands and waits for the render thread',a=>a.next-a.wait);show('render: let go -> first pass handed to the recorders',a=>a.first-a.go);show('render: first pass -> all passes recorded',a=>a.done-a.first);show('all passes recorded -> main lets the next frame go',a=>a.next-a.done);
const late=G.filter(a=>a.done>a.wait).length;console.log('the render thread was the later one in',(100*late/G.length).toFixed(0)+'% of frames');
const H=Array(12).fill(0);let sum=0;for(const s of st){if(s[2]<.3)continue;const a=G.find(a=>s[1]>=a.go&&s[1]<a.next);if(!a)continue;sum+=s[2];H[Math.min(11,Math.floor((s[1]-a.go)/5))]+=s[2]}
console.log('GPU dry (nothing handed in) ms a frame',(sum/G.length).toFixed(1),'; by when it ended, in steps of 5 ms from "let go":',H.map(x=>(x/G.length).toFixed(2)).join(' '));
