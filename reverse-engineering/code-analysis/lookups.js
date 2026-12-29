// lookups.js <shader cache folder>: how many translated programs read memory by address (WinMac entry format VSH2). Read-only.
// Every entry must be used up to its last byte, or it counts as bad.
const fs=require('fs'),path=require('path');const NAMES=['Ls','Hs','Es','Gs','Vs','Ps','Ms','Cs'];const S={};const c={files:0,refused:0,linked:0,other:0,bad:0};
function one(p){const b=fs.readFileSync(p);c.files++;const m=b.toString('latin1',0,4);if(m==='VSHE'){c.refused++;return}if(m==='VSL1'){c.linked++;return}if(m!=='VSH2'){c.other++;return}
 let o=4;const w=()=>{const v=b.readUInt32LE(o);o+=4;return v};const skip=k=>{const n=w();o+=n*k};
 try{const st=w();skip(1);skip(16);skip(16);skip(40);skip(1);skip(1);skip(1);skip(8);const f=w();const n=w();for(let i=0;i<n;i++)skip(4);if(o!==b.length)throw 0;
  const s=S[NAMES[st]]??={programs:0,readsByAddress:0,writesByAddress:0,viewAddresses:0,heap:0};s.programs++;if(f&1)s.readsByAddress++;if(f&2)s.writesByAddress++;if(f&4)s.viewAddresses++;if(f&8)s.heap++}catch{c.bad++}}
const walk=d=>{for(const e of fs.readdirSync(d,{withFileTypes:true})){const p=path.join(d,e.name);e.isDirectory()?walk(p):one(p)}};
walk(process.argv[2]);console.log(c);console.table(S);
