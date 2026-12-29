const fs=require('fs');const p='/Users/you/Downloads/gta6-ports/binja/RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
const r=(a,b)=>{if(s.split(a).length!==2)throw Error(a);s=s.replace(a,()=>b)};
r('**3**: purpose still not known.','**3** uploads the imposter table (section 29).');
r('- What passes 3, 8, 27, 44, 77 and 79 are for, and phase pass 43: none drew anything in these captures.\n','- Passes 7 and 8: who fills their work (section 29). Pass 27: ray scene refresh is likely, not proven.\n- Draw lists 5, 22, 24 and 30: which pass draws them (section 27).\n');
s=s.trimEnd()+`
- **3** (0x14082F3B0 -> 0x14082F3D0) draws nothing [C]: it copies 0x5000 bytes from 0x14766C550 + slot * 0x5000 into the GPU buffer at 0x147676560, with a barrier before and after. The function that references this phase (0x140CC89C0) sets up the shaders billboard_nobump, imposter and imposternodiscard, so this is most likely the imposter data table [L].
- **7** (0x1408D8220) replays a recorded list of 2D draws through 0x1401E9FD0 -> 0x1450A5A60. **6** (0x140DB6510) and 7 are both set up from 0x141EB9FD0. What fills the list is not known.
- **8** (0x140986AF0) opens two empty-looking steps (0x13, 0x14) and runs 0x141F6AA80. No commands in any of the nine scenes.
- Flat ground (section 28): the second run shows the same Keys spot with parking lines, stains and a car, none of which were in the flat picture. That fits "not loaded yet" better than a drawing fault [L].
`;fs.writeFileSync(p,s);
