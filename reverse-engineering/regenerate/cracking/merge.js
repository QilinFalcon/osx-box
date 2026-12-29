// Adds camelCase names to the field list; hashes that already have a name keep it unless the new one is a single word.
const fs=require('fs');const rd=f=>fs.readFileSync(f,'utf8').trim().split('\n').map(l=>l.split('\t'));const m=new Map(rd('accepted.txt').map(x=>[x[0],x[1]]));let add=0,clash=0;
for(const [h,n] of rd(process.argv[2])){const c=n[0].toLowerCase()+n.slice(1);if(m.has(h)){if(m.get(h)!==c)clash++;if(n.includes('|'))continue}else add++;m.set(h,c)}
fs.writeFileSync('accepted.txt',[...m].sort((a,b)=>a[0]<b[0]?-1:1).map(x=>x.join('\t')).join('\n')+'\n');console.log('added',add,'clashes',clash,'total',m.size);
