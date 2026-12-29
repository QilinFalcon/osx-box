// slotpair <hexoffset...>: functions that call all these table offsets through what looks like the interface: also slots 0x160 or 0x168 (dispatch), or a name of a context interface test nearby. Lists the functions with a call through the offset whose first argument register was the object itself (mov rax,[rcx]; call [rax+d])
const {T,find,S,E}=require('./reachjs.js');const B=0x140001000;const by=new Map;
for(let o=1;o+6<T.length;o++)if(T[o]===0xff&&(T[o+1]>>6)===2&&[2,4].includes((T[o+1]&0x38)>>3)&&(T[o+1]&7)!==4){const d=T.readInt32LE(o+2);if(d>=0x80&&d<0x2f8&&!(d&7)){const f=find(B+o);if(f<0)continue;if(!by.has(f))by.set(f,new Map);const m=by.get(f);m.set(d,(m.get(d)||0)+1)}}
const want=process.argv.slice(2).map(x=>parseInt(x,16));
for(const [f,m] of by)if(want.every(w=>m.has(w)))console.log(S[f].toString(16),E[f]-S[f],[...m].sort((a,b)=>a[0]-b[0]).map(([d,n])=>(d/8)+(n>1?'x'+n:'')).join(' '))
