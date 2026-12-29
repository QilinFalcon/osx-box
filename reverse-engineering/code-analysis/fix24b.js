const fs=require('fs');const p='RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');const a='finished batches are added to the list 0x149C3D808 by 0x140123110. [C for the calls]';
if(s.split(a).length!==2)throw Error('not once');s=s.replace(a,'batches of new detail levels are added to the list 0x149C3D808 by 0x140122CE0 (write at 0x1401230B8). [C]');fs.writeFileSync(p,s);
