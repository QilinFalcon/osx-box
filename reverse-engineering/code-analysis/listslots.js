// listslots.js: the methods the game calls on its command lists. A list stands at +0x48 of a context's
// list block, +0x127C8 of a graphics context, +0x12348 of an async one. Prints, for each table offset,
// the functions with a call through it soon after such a load, `=` where the load is of a context's own
// offset or the object goes straight into the call (mov rcx,[x+48]; mov rax,[rcx]; call [rax+d]).
const {T,find,S}=require('./reachjs.js');const B=0x140001000,W=64;
const out=new Map;
for(let o=W;o+6<T.length;o++){if(T[o]!==0xff)continue;const m=T[o+1];if((m&0x38)!==0x10||(m&7)===4)continue;const mod=m>>6;let d;if(mod===1)d=T.readInt8(o+2);else if(mod===2)d=T.readInt32LE(o+2);else continue;
 if(d<0||d>0x600||d&7)continue;const tableReg=m&7;
 // the table load right before: 48/49 8b /r mod 0, reg = tableReg
 let obj=-1;for(let q=o-3;q>=o-40;q--){if((T[q]&0xf8)===0x48&&T[q+1]===0x8b&&(T[q+2]>>6)===0&&((T[q+2]>>3)&7)===tableReg&&(T[q+2]&7)!==4&&(T[q+2]&7)!==5){obj=(T[q+2]&7)|((T[q]&1)<<3);var at=q;break}}
 if(obj<0)continue;
 let own=0,hit=0;for(let q=at-4;q>=o-W&&!hit;q--){if((T[q]&0xf8)!==0x48||T[q+1]!==0x8b)continue;const r=T[q+2];const dst=((r>>3)&7)|((T[q]&4)<<1);if(dst!==obj)continue;if((r&7)===4)continue;
  if((r>>6)===1&&T[q+3]===0x48)hit=1;else if((r>>6)===2){const x=T.readInt32LE(q+3);if(x===0x127c8||x===0x12348){hit=1;own=1}}else break}
 if(!hit)continue;const f=find(B+o);const k=d;if(!out.has(k))out.set(k,new Map);const n=f>=0?S[f].toString(16)+(own?'=':''):'?';out.get(k).set(n,(out.get(k).get(n)||0)+1)}
for(const [d,m] of [...out].sort((a,b)=>a[0]-b[0]))console.log('0x'+d.toString(16),[...m].length,[...m].slice(0,9).map(([a,n])=>a+(n>1?'x'+n:'')).join(' '));
