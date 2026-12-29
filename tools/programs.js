// programs.js <book of one timed frame> <log>: GPU time by program of the game, dispatches only (GRAPHICS_LAYER_TIME_INSIDE=all).
// A dispatch's time runs from the last time before it, so what runs side by side is counted to the one that ends later.
// The GPU writes no time behind an indirect dispatch of nothing: such an entry is passed over.
const fs=require('fs'),[,,book,log]=process.argv,name={};for(const m of fs.readFileSync(book,'utf8').matchAll(/(0x[0-9a-f]+)=([0-9a-f+]+)/g))name[m[1]]=m[2];
const commits={};for(const l of fs.readFileSync(log,'latin1').split('\n')){const m=l.match(/INSIDE commit (\d+): +(\d+): +([\d.-]+) ms, command (\d+), pipeline (0x[0-9a-f]+)/);if(m)(commits[m[1]]??=[]).push({ms:+m[3],kind:+m[4],p:m[5]})}
const g={};let all=0,none=0,entries=0;for(const rows of Object.values(commits)){let t=0;for(const r of rows)r.t=t+=r.ms;const top=Math.max(...rows.map(r=>r.t));let last=null;for(const r of rows){entries++;if(top-r.t>1000){none++;continue}const ms=last==null?0:Math.max(0,r.t-last);last=Math.max(last??r.t,r.t);
const k=r.p=='0x0'?'(no program) command '+r.kind:(name[r.p]||'(not named) '+r.p)+' command '+r.kind,x=g[k]??=[0,0,0];x[0]+=ms;x[1]++;x[2]=Math.max(x[2],ms);all+=ms}}
console.log(Object.keys(commits).length,'commits,',entries,'entries,',none,'without a time, together',all.toFixed(1),'ms');let sum=0;
for(const [k,v] of Object.entries(g).sort((a,b)=>b[1][0]-a[1][0]).slice(0,24)){sum+=v[0];console.log(v[0].toFixed(2).padStart(7),'ms',String(v[1]).padStart(5),'x, longest',v[2].toFixed(2).padStart(6),' so far',(100*sum/all).toFixed(0).padStart(3)+'%',k)}
