// hashname.js <hash>...: names whose one-at-a-time hash is one of these, from the exe's strings and the files given in NAMES.
const fs=require('fs');const want=new Set(process.argv.slice(2).map(x=>parseInt(x,16)>>>0));
const h=(s,seed=0)=>{let k=seed;for(let i=0;i<s.length;i++){let c=s.charCodeAt(i);if(c>=65&&c<=90)c+=32;k=(k+c)>>>0;k=(k+(k<<10))>>>0;k=(k^(k>>>6))>>>0}k=(k+(k<<3))>>>0;k=(k^(k>>>11))>>>0;return(k+(k<<15))>>>0};
if(h('adder')!==0xb779a091)throw Error('hash self-test failed');
const seen=new Set();const add=t=>{for(const m of t.matchAll(/[A-Za-z_][A-Za-z0-9_.%:\/ -]{2,79}/g))for(const w of [m[0],...m[0].split(/[^A-Za-z0-9_]+/)])if(w.length>2)seen.add(w)};
for(const f of [process.env.EXE,...(process.env.NAMES||'').split(':')].filter(Boolean)){const b=fs.readFileSync(f);for(let i=0;i<b.length;i+=1<<26)add(b.toString('latin1',i,Math.min(b.length,i+(1<<26)+80)))}
console.log('names tried',seen.size);for(const s of seen){if(want.has(h(s)))console.log(h(s).toString(16),s)}
