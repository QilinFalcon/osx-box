// slotnear <hexoffset> [window]: indirect calls through that table offset that follow a call of the context's interface getter (0x144E6B090) or a read of its table (0x1475E7EC0) within the window
const {T,find,S}=require('./reachjs.js');const B=0x140001000,d=parseInt(process.argv[2],16),w=+(process.argv[3]||160);
for(let o=w;o+6<T.length;o++)if(T[o]===0xff&&(T[o+1]>>6)===2&&(T[o+1]&0x38)>>3>=2&&((T[o+1]&0x38)>>3===2||(T[o+1]&0x38)>>3===4)&&(T[o+1]&7)!==4&&T.readInt32LE(o+2)===d){
 let how='';for(let q=o-w;q<o;q++){if(T[q]===0xe8&&B+q+5+T.readInt32LE(q+1)===0x144E6B090)how='getter';if((T[q]&0xc7)===0x05&&T[q-1]===0x8d&&B+q+5+T.readInt32LE(q+1)===0x1475E7EC0)how='table'}
 if(how){const f=find(B+o);console.log((B+o).toString(16),'in',f>=0?S[f].toString(16):'?',how)}}
