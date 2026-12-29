const fs=require('fs');const src={'1458a1490':'shutdown?','14589f400':'init','14589f720':'init','14589fde0':'shutdown?','1458a2480':'init','1458a04d0':'shutdown?','14589f120':'update1','14589f200':'update2'};
const rows=[];for(const [f,k] of Object.entries(src)){let mode='',stage='',last='';const t=fs.readFileSync('pc/'+f+'.c','utf8').replace(/\n\s{8,}/g,' ');
for(const l of t.split('\n')){let m;if(m=l.match(/\*data_147127460 = 0x([0-9a-f]+)/)){const v=BigInt('0x'+m[1]);mode=Number(v>>32n);stage=Number(v&0xffffffffn);continue}
 if(m=l.match(/data_147127468 = (\w+)/)){mode='s'+m[1];continue} if(m=l.match(/data_147127460 = (\w+)/)){stage=m[1];continue}
 if(m=l.match(/sub_14589f1f0\((\w+)\)/)){mode='u'+m[1];continue}
 for(const m of l.matchAll(/sub_141bb1(cf0|c30|b00)\(([^,()]+), (0x[0-9a-f]+)/g)){rows.push([f,k,mode,stage,m[2].replace(/^j_|^&/,'').replace(/sub_|data_/,''),(parseInt(m[3])>>>0).toString(16).padStart(8,'0')])}
 for(const m of l.matchAll(/sub_141bb1b60\((0x[0-9a-f]+)/g))rows.push([f,k,mode,stage,'(group)',(parseInt(m[1])>>>0).toString(16).padStart(8,'0')])}}
fs.writeFileSync('skeleton.tsv',rows.map(r=>r.join('\t')).join('\n')+'\n');const h=[...new Set(rows.map(r=>r[5]))];fs.writeFileSync('skhash.txt',h.join('\n')+'\n');console.log(rows.length,'entries',h.length,'distinct names');const c={};rows.forEach(r=>{const k=r[0]+' '+r[1]+' '+r[2]+' stage '+r[3];c[k]=(c[k]||0)+1});console.log(c)
