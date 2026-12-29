// lm.js real decoy maxFalse -> scores hits with a position + neighbour word model learned from accepted names, keeps those under the false rate
const fs=require('fs');const [,,vf,out,maxF,...pairs]=process.argv;const rd=f=>fs.existsSync(f)?fs.readFileSync(f,'latin1').trim().split('\n').filter(Boolean):[];
const voc=new Map();let vt=0;for(const l of rd(vf)){const [w,n]=l.split(' ');const k=w[0].toUpperCase()+w.slice(1);voc.set(k,Math.sqrt(+n||1));vt+=Math.sqrt(+n||1)}
const acc=[...rd(process.env.ACC||'accepted.txt')].map(l=>l.split('\t'));const uni=[new Map,new Map,new Map],bi=new Map,left=new Map;let tot=[0,0,0];const inc=(m,k,v=1)=>m.set(k,(m.get(k)||0)+v);
const pos=(i,n)=>i===0?0:i===n-1?2:1;for(const [h,nm] of acc){const w=nm.split('|');w.forEach((x,i)=>{const p=pos(i,w.length);inc(uni[p],x);tot[p]++;if(i){inc(bi,w[i-1]+'|'+x);inc(left,w[i-1])}})}
const pu=(x,p)=>{const base=(voc.get(x)||0.3)/vt;const all=(uni[0].get(x)||0)+(uni[1].get(x)||0)+(uni[2].get(x)||0);const T=tot[0]+tot[1]+tot[2]+1;const back=0.75*all/T+0.25*base;return ((uni[p].get(x)||0)+8*back)/(tot[p]+8)*0.9+0.1*back};
const accSet=new Map(acc);const bump=(nm,v)=>{const w=nm.split('|');w.forEach((x,i)=>{const p=pos(i,w.length);inc(uni[p],x,v);tot[p]+=v;if(i){inc(bi,w[i-1]+'|'+x,v);inc(left,w[i-1],v)}})};
const score=(nm,h)=>{const own=accSet.get(h)===nm;if(own)bump(nm,-1);const s=score0(nm);if(own)bump(nm,1);return s};
const score0=nm=>{const w=nm.split('|');let s=0;w.forEach((x,i)=>{const p=pos(i,w.length);let q=pu(x,p);if(i){const l=left.get(w[i-1])||0;q=((bi.get(w[i-1]+'|'+x)||0)+3*q)/(l+3)}s-=Math.log(q)});return s};
const sib=new Map;const memb=new Map;{let cur=null;for(const l of rd(process.env.CTX||'structs.tsv')){const p=l.split('\t');if(p[0]==='S')cur=[];else{cur.push(p[2]);let a=memb.get(p[2]);if(!a)memb.set(p[2],a=[]);if(a.length<6)a.push(cur)}}}
const unr=h=>h.slice(4)+h.slice(0,4);const ctx=(nm,h,dec)=>{const H=dec?unr(h):h;const cnt=new Map;let tot=0;for(const st of memb.get(H)||[]){if(st.length>80)continue;for(const x of st)if(x!==H){const a=accSet.get(x);if(a)for(const w of a.split('|')){cnt.set(w,(cnt.get(w)||0)+1);tot++}}}if(!tot)return 0;let b=0;for(const w of nm.split('|')){const c=cnt.get(w)||0;const q=pu(w,1);b+=Math.log(0.6+0.4*(c/tot)/q)}return b};
const load=(f,dec)=>rd(f).map(l=>{const [c,n,h,nm]=l.split('\t');return{h,n:+n,nm,s:score(nm,h)-ctx(nm,h,dec)}});
let R=[],D=[];for(const p of pairs){const [a,b]=p.split(',');R.push(...load(a));D.push(...load(b,true))}
let kept=[];const ns=[...new Set(R.map(r=>r.n))].sort();for(const n of ns){const r=R.filter(x=>x.n===n).sort((a,b)=>a.s-b.s),d=D.filter(x=>x.n===n).map(x=>x.s).sort((a,b)=>a-b);
 // local false rate in windows of score
 let j=0,cut=-1,w=Math.max(40,Math.floor(r.length/60));for(let i=0;i<r.length;i+=w){const hi=r[Math.min(r.length-1,i+w-1)].s,lo=r[i].s;const df=d.filter(x=>x>=lo&&x<=hi).length;const f=df/Math.min(w,r.length-i);if(f>+maxF)break;cut=hi}
 const k=r.filter(x=>x.s<=cut);const fd=d.filter(x=>x<=cut).length;console.log(n+' words: hits',r.length,'decoy',d.length,'kept',k.length,'expected false',fd);kept.push(...k)}
const best=new Map;for(const k of kept){const o=best.get(k.h);if(!o||k.s<o.s)best.set(k.h,k)}const e=[...best.values()].sort((a,b)=>a.s-b.s);fs.writeFileSync(out,e.map(k=>k.h+'\t'+k.nm+'\t'+k.s.toFixed(2)).join('\n')+'\n');console.log('names',e.length)
