// Adds to uses[programs][pass id]: compute dispatches by program, and render passes by the first programs drawn after a change of targets.
module.exports=(uses,L,C,byFn)=>{let cur='',ren='',fresh=true;const add=(key,l)=>{const m=l.match(/ @(\d+)$/);const k=(m&&C[m[1]]||[]).find(a=>byFn.has(a));const p=k===undefined?'?':byFn.get(k);const u=uses[key]||(uses[key]={});u[p]=(u[p]||0)+1};
for(const l of L){if(l.startsWith('== list')){cur=ren='';fresh=true}const op=l.split(' ')[0];if(op==='targets'){fresh=true;continue}if(op==='program'){const m=l.match(/compute=([0-9a-f]{16})/);cur=m?m[1]:'';ren=m?'':[...l.matchAll(/=([0-9a-f]{16})/g)].map(x=>x[1]).join('+');continue}
if(cur&&/^(dispatch|indirect)/.test(op))add(cur,l);else if(ren&&fresh&&/^(draw|indirect)/.test(op)){add(ren,l);fresh=false}}};
