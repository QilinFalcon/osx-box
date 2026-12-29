// Shares ray query objects in a disassembled program: node run/shareq.js in.ll out.ll %90=%83 %91=... (none: rewrites nothing)
const fs=require('fs'),[,,i,o,...m]=process.argv;const to=Object.fromEntries(m.map(x=>x.split('=')));let uses=0,gone=0;
fs.writeFileSync(o,fs.readFileSync(i,'utf8').split('\n').map(s=>{const a=s.match(/^\s+(%\d+) = call i32 @dx\.op\.allocateRayQuery/);
 if(a){if(to[a[1]]){gone++;return `  ${a[1]} = add i32 0, 0`}return s}
 if(/call .*@dx\.op\.rayQuery_/.test(s))return s.replace(/(\(i32 \d+, i32 )(%\d+)(?=[,)])/,(x,p,h)=>to[h]?(uses++,p+to[h]):x);return s}).join('\n'));
console.log(o,'removed',gone,'uses moved',uses);
