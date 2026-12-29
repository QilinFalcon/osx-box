// directcalls.js <address>...: functions with a direct call or jump (E8, E9) to an address, from the original exe.
const fs=require('fs');const b=fs.readFileSync(process.env.HOME+'/Downloads/gta6-ports/binja/game_scarlett_master.original.exe');const S=0x140001000,O=0x400,E=O+0x145f41000-S;const{find,S:F}=require(process.env.HOME+'/Downloads/gta6-ports/binja/work/reachjs.js');const W=process.argv.slice(2).map(x=>parseInt(x,16));const R=Object.fromEntries(W.map(w=>[w,{}]));
for(let i=O;i<E-5;i++){if(b[i]!==0xe8&&b[i]!==0xe9)continue;const a=S+i-O,t=a+5+b.readInt32LE(i+1);const r=R[t];if(r){const k=find(a),f=k>=0?F[k].toString(16):'?';(r[f]??=[]).push(a.toString(16))}}
for(const w of W)console.log(w.toString(16),'called from',Object.entries(R[w]).map(([f,v])=>f+'@'+v.join(',')).join(' '))
