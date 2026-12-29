// Every cracked name must hash to the value it is listed under. Fields, structs and enums use exact case; systems use lowercase.
const fs=require('fs');
const joaat=text=>{let h=0;for(const c of Buffer.from(text)){h=(h+c)>>>0;h=(h+(h<<10))>>>0;h=(h^(h>>>6))>>>0}h=(h+(h<<3))>>>0;h=(h^(h>>>11))>>>0;return((h+(h<<15))>>>0).toString(16).padStart(8,'0')};
let checked=0,wrong=0;
for(const file of ['field-names','struct-names','enum-names','enum-value-names','system-names','component-names'])for(const line of fs.readFileSync(process.env.NAMES+'/'+file+'.tsv','utf8').trim().split('\n')){const [hash,name]=line.split('\t');checked++;if(joaat(name.replace(/\|/g,''))!==hash){wrong++;if(wrong<6)console.log('wrong name',file,hash,name)}}
console.log('names checked',checked,'wrong',wrong);process.exit(wrong?1:0);
