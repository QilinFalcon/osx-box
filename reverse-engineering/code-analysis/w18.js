const fs=require('fs');const p=__dirname+'/../RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
s=s.replace(/- \*\*One master for ray tracing\*\*[^\n]*\n/,"- **No separate master switch for ray tracing.** 0x140229B60 reads +0x753 (the on switch) of the phase stored at 0x14876A0D0, and that phase is the lighting phase itself (live check: pass 1, class 0x1463DDC10). It is false only while 0x144F46290 is true. The per-frame setters 0x14022CBA0, 0x14022A3B0 and 0x14022AEE0 copy it into the switches above. So in this build tracing is on whenever lighting is.\n");
s=s.replace("| Pass 43 (water, from its shaders) | 0x1401ACB10 |","| Pass 43 | 0x1401ACB10. Not active in these captures, purpose not known |");
s=s.replace("| 16 | 2 | 37 | - | 14093CD10 |","| 16 | 2 | 37 | - | 14093CD10 **builds the ray tracing scene** |");
if(!s.includes('## 18.'))s+=fs.readFileSync(__dirname+'/w18.md','utf8');fs.writeFileSync(p,s);
