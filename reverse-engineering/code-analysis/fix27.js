const fs=require('fs');const p='/Users/you/Downloads/gta6-ports/binja/RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');const r=(a,b)=>{if(s.split(a).length!==2)throw Error(a.slice(0,40));s=s.replace(a,()=>b)};
r('- **77** draws lists 0 and 3 of its view. **8**','- **77** draws list 29, distant models (section 27). **8**');
r('- How the 32 list numbers are formed from material group and draw type (inside 0x1425F7910). The detail key is a different thing and is solved in section 25.\n','');
r('Two kinds of object, seen live','(Section 15 has the same choice per type; this section adds the key layout and where it is stored.)\n\nTwo kinds of object, seen live');fs.writeFileSync(p,s);
