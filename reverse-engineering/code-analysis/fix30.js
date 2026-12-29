const fs=require('fs');const p='/Users/you/Downloads/gta6-ports/binja/RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');const r=(a,b)=>{if(s.split(a).length!==2)throw Error(a);s=s.replace(a,()=>b)};
r('| 0x14329D1A0 (pass not found) |','| lighting 1 (0x1425EEA00 -> 0x14329D1A0); 0x142030A40 hands it to 1, 11, 15, 30, 43 |');
r('| 22 | empty | pass bit 8 and flag 0x8000 | not found |','| 22 | empty | pass bit 8 and flag 0x8000 | lighting 1 (direct call in 0x1415B4AB0) |');
r('| 24 | 5 single models | pass bit 0x40 | not found |','| 24 | 5 single models | pass bit 0x40 | **water surfaces**: read by the water renderer (0x142920E30, 0x142920290, 0x14122F7A0, 0x14291CB20), reached from lighting 1; not through 0x144FF4760 |');
r('| 30 | vehicles | pass bits 0x88 and kind 2 | not found |','| 30 | vehicles | pass bits 0x88 and kind 2 | 13 (0x1425CEDB0) |');
r('- Draw lists 5, 22, 24 and 30: which pass draws them (section 27).\n','');fs.writeFileSync(p,s);
