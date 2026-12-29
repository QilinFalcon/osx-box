// Picks one name per hash: single words first, then two-word names made only of plain game words.
const fs=require('fs');const rare=new Set('ql mdcp ushsystem uavatv unav wavaw wush cec chss shhshl citer hollow lang kl offending deleteline delete line dgengine postscan extinction retry untry cntry inst shut down'.split(' '));
const good={};for(const l of fs.readFileSync('skhits.txt','utf8').trim().split('\n')){const [h,k,n]=l.split(' ');(good[h]??=[]).push([+k,n])}
const bad=/wush|shhshl|citer|hollow|mdcp|deleteline|meshcec|klanims|asynchdr|postscan|gameshapes|uavat|_off_|_hair_|_rt_|_tcm|_boat_|_fx_|_bake_|occluded_|ctexlod|dgengine/;
const rows=fs.readFileSync('skeleton.tsv','utf8').trim().split('\n').map(l=>l.split('\t'));const pick={};
for(const h in good){const c=good[h].filter(x=>!bad.test(x[1])).sort((a,b)=>a[0]-b[0]||a[1].length-b[1].length)[0];if(c)pick[h]=c[1].replace(/_/g,'')}
fs.writeFileSync('sysnames.tsv',Object.entries(pick).map(x=>x.join('\t')).join('\n')+'\n');const all=new Set(rows.map(r=>r[5]));console.log(Object.keys(pick).length,'of',all.size,'named');
for(const f of ['14589f120','14589f200'])console.log(f+':',rows.filter(r=>r[0]===f).map(r=>(pick[r[5]]||r[5])+'@'+r[4]).join(', '));
for(const f of ['14589f400','14589f720'])console.log(f+':',rows.filter(r=>r[0]===f).map(r=>pick[r[5]]||r[5]).join(', '));
