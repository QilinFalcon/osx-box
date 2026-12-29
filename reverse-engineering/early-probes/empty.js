const fs=require('fs');const names={};for(const l of fs.readFileSync(process.argv[2],'utf8').replace(/\x1b\[[0-9;]*m/g,'').split('\n')){const m=l.match(/program first seen stage="?\w+"? hash="?(\w+)"? program=(\S+)/);if(m)names[m[1]]=m[2].replace(/_[0-9a-f]{8}$/,'').replace(/(_\d+)+$/,'')}
for(const f of process.argv.slice(3)){const t=fs.readFileSync(f,'utf8');const A={};for(const m of t.matchAll(/^arguments (\d+) (\d+) (\d+) (\d+) (\d+)/gm))(A[m[1]]??=[]).push(m.slice(2).map(Number));
let prog='',comp=false;const g={};let all=0,empty=0,un=0;const gs={};
for(const l of t.split('\n')){if(l.startsWith('program')){comp=l.includes('compute=');const h=l.replace(/ <.*/,'').split('=').pop();prog=names[h]||h}
 else if(l.startsWith('indirect')){const n=l.match(/#(\d+)/)?.[1];const a=A[n];all++;const e=g[(comp?'':'draw ')+prog]??=[0,0,0,0];e[0]++;if(!a){un++;e[2]++;continue}
  const z=comp?a[0][0]*a[0][1]*a[0][2]:a[0][0]*a[0][1];if(!z){empty++;e[1]++}else e[3]+=z}}
console.log(f.slice(-10),`indirect ${all}, empty ${empty} (${(100*empty/(all-un)).toFixed(0)}% of those read), not read ${un}`);
for(const [k,[n,z,u,s]] of Object.entries(g).sort((a,b)=>b[1][1]-a[1][1]).slice(0,22))console.log(`  ${z} of ${n-u} empty${u?` (${u} unread)`:''}, groups in the rest ${s}  ${k}`)}
