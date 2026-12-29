// patched.js <file.patched> [name or address...]: what WinMac changed in the title's code (written by layer/standin.rs), by kind; and every change inside the functions of layer/sga_abi.rs (hooks), with their real ends.
const fs=require('fs'),{execFileSync}=require('child_process');const L=fs.readFileSync(process.argv[2],'utf8').trim().split('\n').map(l=>{const m=l.match(/^(\w+) (\d+) \[(.*)\]/);return[parseInt(m[1],16),+m[2],m[3].split(', ')]});
const fd=fs.openSync(process.env.HOME+'/Downloads/GTA6 Xbox Own Dump/game_scarlett_master.exe','r');const rd=(va,n)=>{const b=Buffer.alloc(n);fs.readSync(fd,b,0,n,va-0x140001000+0x400);return b};
// A changed run may start up to 8 bytes into the original instruction: look for gs:[0x58] around it.
const kind=([va,n])=>{const o=rd(va-3,n+12).toString('hex');if(/65(48|4c)8b..2558000000/.test(o))return'thread storage (gs:[0x58])';if(/65(48|4c)8b/.test(o))return'other gs: read';return'other'};
const k={};for(const x of L)(k[kind(x)]??=[]).push(x);for(const n in k)console.log(n,k[n].length);
const ends=va=>{const b=rd(va,0x4000);for(let i=16;i<b.length-4;i++)if(b[i]===0xcc&&b[i+1]===0xcc&&(va+i)%16+[...b.subarray(i,i+16)].findIndex(x=>x!==0xcc)>=16)return va+i;return va+0x4000};
const H=[...fs.readFileSync(__dirname+'/../layer/sga_abi.rs','utf8').matchAll(/\("(\w+)", 0x(\w+), 0x\w+, \d+\)/g)].map(m=>[m[1],0x140000000+parseInt(m[2],16)]);for(const a of process.argv.slice(3))H.push([a,parseInt(a,16)]);
console.log('\ninside our functions (up to the first padding):');for(const[n,va]of H){let e=ends(va);if(e-va<=16)e=ends(va+16);const i=L.filter(x=>x[0]>=va&&x[0]<e);if(i.length)console.log(' ',n,va.toString(16)+'-'+e.toString(16),i.map(x=>x[0].toString(16)+' '+kind(x)).slice(0,14).join('; '))}
const o=(k.other||[]).filter(x=>x[0]>=0x140030000);fs.writeFileSync(process.argv[2]+'.other',(k.other||[]).map(x=>x[0].toString(16)+' '+x[1]+' '+rd(x[0],Math.min(x[1],12)).toString('hex')+' -> '+x[2].join('')).join('\n')+'\n');
