// Joins component columns, pools, lookups and names into OBJECT-MODEL.md and component function names.
const fs=require('fs');const rd=f=>fs.readFileSync(f,'utf8').trim().split('\n').map(l=>l.split('\t'));const names=new Map(rd(process.env.NAMES+'/component-names.tsv'));
const typeName={2:'Vehicle',3:'Ped',4:'Object'};const lookups=new Map;for(const [kind,address,type,column,calls] of rd('components.tsv'))if(kind==='typed'){const key=type+'/'+column;if(!lookups.has(key))lookups.set(key,[]);lookups.get(key).push([address,+calls])}
for(const l of lookups.values())l.sort((a,b)=>b[1]-a[1]||(a[0]<b[0]?-1:1));
const rows=rd('component-pools.tsv').map(([type,column,pool,hash,size])=>({type:+type,column:+column,pool,hash,size:parseInt(size,16),name:names.get(hash)||'',lookup:lookups.get(type+'/'+column)||[]})).sort((a,b)=>a.type-b.type||a.column-b.column);
const functions=[];for(const r of rows)r.lookup.forEach(([address],i)=>functions.push([address,'get_'+(r.name||'component_'+r.hash)+(i?'_'+(i+1):'')]));fs.writeFileSync('names-components.tsv',functions.map(f=>f.join('\t')).join('\n')+'\n');
const table=type=>rows.filter(r=>r.type===type).map(r=>`| ${r.column} | ${r.name||'?'} | 0x${r.size.toString(16)} | ${r.lookup.length?'0x'+r.lookup[0][0]:''} | ${r.lookup.reduce((n,x)=>n+x[1],0)} | 0x${r.pool} | ${r.hash} |`).join('\n');
const anyType=rd('components.tsv').filter(x=>x[0]==='any').sort((a,b)=>+a[3]-+b[3]||+b[4]-+a[4]);const named=rows.filter(r=>r.name).length;
fs.writeFileSync(process.env.OUT+'/OBJECT-MODEL.md',`# Object model

Game objects are IDs. Their data lives in components, each kept in its own memory pool. [C] confirmed in code, [L] likely.
${rows.length} components on three object types, ${named} named. Names are cracked from hashes (lowercase, "c...component"); expect a few to be wrong.

## Object ID
| Bits | Meaning |
|---|---|
| 0-16 | Index [C]. 0x1FFFF means none |
| 17-21 | Object type [C] |
| 22-31 | Reuse counter, so old IDs stop matching [C] |

- Many objects store their own ID at +0x9C. [C]
- Type 2 is vehicles, 3 is people and animals (peds), 4 is objects. Component names say so; code also checks a type byte at object+0x30 for 2 and 3. [C]\n- Vehicle column 1 is missing below: its lookup is 0x144DB7A10, but its pool was not matched.
- Lookup: row = index, column = component. The table gives a 16-bit slot, 0xFFFF for "has none". Address = pool start + slot * element size. [C]
- Type records start at 0x14ABBF3B0, 0x238 bytes each. Each holds a map from shared component number to that type's column. [C]
- Pool sizes come from config by name: 0x1450CEF40(config, count, nameHash, default). [C]

"Uses" counts direct calls and jumps to the lookup functions in the exe, not how often they run.

${[3,2,4].map(type=>`## ${typeName[type]} components\n| Column | Component | Size | Lookup | Uses | Pool | Hash |\n|---|---|---|---|---|---|---|\n${table(type)}\n`).join('\n')}
## Lookups that work on any object type
| Shared number | Function | Uses |
|---|---|---|
${anyType.map(x=>`| ${x[3]} | 0x${x[1]} | ${x[4]} |`).join('\n')}
`);console.log('components',rows.length,'named',named,'lookup functions',functions.length);
