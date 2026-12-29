const fs=require('fs');const m=new Map();for(const l of fs.readFileSync('strings.txt','latin1').split('\n'))for(const w of l.match(/[A-Z]?[a-z]{2,14}/g)||[]){if(!/[aeiouy]/i.test(w))continue;const k=w[0].toUpperCase()+w.slice(1);m.set(k,(m.get(k)||0)+1)}
for(const [k,n] of m)if(n<3)m.delete(k);else m.set(k,Math.min(3,Math.sqrt(n)/6));
for(const l of fs.readFileSync('accepted.txt','utf8').trim().split('\n'))for(let w of l.split('\t')[1].split('|')){w=w[0].toUpperCase()+w.slice(1);m.set(w,(m.get(w)||0)+3)}
for(const w of ['Bb','Bs','Lod','Hd','Idx','Num','Dist','Min','Max','Hash'])m.set(w,(m.get(w)||0)+20);
const e=[...m].sort((a,b)=>b[1]-a[1]);fs.writeFileSync('vocab.txt',e.map(x=>x[0]+' '+x[1].toFixed(3)).join('\n')+'\n');console.log('vocab',e.length)
