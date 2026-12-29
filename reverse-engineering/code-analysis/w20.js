const fs=require('fs');const p=__dirname+'/../RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');if(!s.includes('## 19.'))s+=fs.readFileSync(__dirname+'/w19.md','utf8');
const a=s.indexOf('## 5. Open');const b=s.indexOf('\n## ',a+5);s=s.slice(0,a)+s.slice(b+1);
s+=`
## 20. Open
- 0x140096F50, the 93 KB view test: which shape and occlusion tests, in what order. The CPU occlusion input to the depth pyramid.
- How the 32 list numbers are formed from material group and draw type (0x1425F7910 computes them; the full key is not written down).
- Job names (2,053 hashes) and most simulation graphs.
- What passes 3, 8, 27, 44, 77 and 79 are for, and phase pass 43: none drew anything in these captures.
- How the 28 markers inside lighting are named.
- The queue from asset request to file read.
- Which surfaces use virtual texture pages.
- Why traced rays miss on this M1. Needs a capture from the M6.
- Other scenes: all numbers are from one street, standing still, by day. Driving, interiors and night are not captured.
- GPU cost per pass with rays on: not measured cleanly. Command counts are not cost.
`;fs.writeFileSync(p,s);
