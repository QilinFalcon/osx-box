// disp32.js <hex displacement>...: every .text place holding that 32-bit value, with its function start (via fn.js).
const fs=require('fs'),{execFileSync}=require('child_process');const b=fs.readFileSync(__dirname+'/g.exe');const S=0x140001000,O=0x400,E=0x5f3fe00;
for(const x of process.argv.slice(2)){const d=Buffer.alloc(4);d.writeUInt32LE(parseInt(x,16));const at=[];for(let i=b.indexOf(d,O);i>=0&&i<E;i=b.indexOf(d,i+1))at.push((S+i-O).toString(16));
let f={};for(const a of at){let k='?';try{k=execFileSync('node',[__dirname+'/fn.js',a]).toString().trim().split(/\s+/)[0]}catch{}(f[k]??=[]).push(a)}console.log('== '+x+' '+at.length);for(const k in f)console.log(k,f[k].join(' '))}
