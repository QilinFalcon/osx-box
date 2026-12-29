// clearsab.js <tag>: per frame and scene, the "metal clears by side" totals of a WINMAC_AB=WINMAC_METAL_CLEARS_WAIT run: how clears ran on side A and B.
const fs=require('fs'),tag=process.argv[2];if(!tag){console.log('usage: clearsab.js <tag>');process.exit(1)}
const sc=fs.readFileSync(`data/${tag}.scenes`,'utf8').trim().split('\n').map(l=>l.split(' '));
const rows=[];for(const l of fs.readFileSync(process.env.HOME+`/Downloads/winmac-recorder/bench-logs/${tag}.log`,'latin1').split('\n')){if(!l.includes('metal clears by side'))continue;const c=l.replace(/\x1b\[[0-9;]*m/g,'');const m=c.match(/^(\S+Z).*passes (\[\[.*\]\])/),f=c.match(/frame=(\d+)/);if(m&&f)rows.push([Date.parse(m[1])/1e3,+f[1],JSON.parse(m[2])])}
const N=['merged','alone: dispatch','alone: other pass','alone: list end','alone: other','kept over dispatch','kept over pass','draw passes'];
for(let i=0;i+1<sc.length;i++){const a=+sc[i][0]+10,b=+sc[i+1][0],r=rows.filter(x=>x[0]>=a&&x[0]<=b);if(r.length<2)continue;const p=r[0],q=r.at(-1),fr=q[1]-p[1];
// Both sides record the same frames' work, so each side's own number of draw passes gives its share of frames.
const d=[0,1].map(s=>q[2][s].map((v,k)=>v-p[2][s][k]));const tot=d[0][7]+d[1][7];console.log(`${sc[i][1]}: ${fr} frames (side's share taken from its draw passes)`);N.forEach((n,k)=>console.log('  '+n.padEnd(20),...d.map((x,s)=>((s?'B ':'A ')+(x[k]/(fr*x[7]/tot)).toFixed(1)).padStart(9))))}
