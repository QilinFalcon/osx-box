// Indexes the declarations of SDK frameworks: version, framework, header, line, owner, declaration.
// node run/metal-sdk-index.js <SDK>/System/Library/Frameworks run/data/metal-sdk Metal MetalFX QuartzCore
const fs=require("fs"),p=require("path");const [,,root,out,...fw]=process.argv;let rows=[],nf=0;
for(const f of fw){const d=p.join(root,f+".framework/Headers");if(!fs.existsSync(d)){console.log("missing",f);continue}
for(const h of fs.readdirSync(d).filter(x=>x.endsWith(".h")).sort()){nf++;let t=fs.readFileSync(p.join(d,h),"utf8").replace(/\/\*[\s\S]*?\*\//g,m=>m.replace(/[^\n]/g,"")).replace(/\/\/.*$/gm,"");
let own="",ownv="",pend="";const L=t.split("\n");let buf="",start=0;
for(let i=0;i<L.length;i++){const s=L[i].trim();if(!s||s[0]=="#")continue;if(!buf)start=i+1;buf+=(buf?" ":"")+s;
const m0=buf.match(/@(interface|protocol)\s+(\w+)/);
if(m0&&!/;\s*$/.test(buf)){own=m0[2];ownv=(buf.match(/macos\(([\d.]+)/)||[])[1]||pend||"";rows.push([ownv,f,h,start,own,"type "+m0[1]]);buf="";pend="";continue}
if(/^@end/.test(s)){own="";ownv="";buf="";continue}
if(/[;{},]\s*$/.test(s)||/^\w*EXPORT.*\)$/.test(s)||/^API_AVAILABLE\(.*\)$/.test(s)){const v=(buf.match(/macos\(([\d.]+)/)||[])[1];
if(/^(\w*EXPORT\s*)?(API_AVAILABLE\(.*\))$/.test(buf)){pend=v||"";buf="";continue}
if(/^[-+]|^@property|NS_(ENUM|OPTIONS)|^MTL\w+.*(=|API)/.test(buf))rows.push([v||ownv||"",f,h,start,own,buf.replace(/API_\w+\(.*$/,"").replace(/\s+/g," ").slice(0,220)]);buf=""}}}}
fs.writeFileSync(out+"/all.tsv",rows.map(r=>r.join("\t")).join("\n"));
const nw=rows.filter(r=>parseFloat(r[0])>=26);fs.writeFileSync(out+"/new-26-27.tsv",nw.map(r=>r.join("\t")).join("\n"));
const c={};for(const r of rows)c[r[1]+" "+(parseFloat(r[0])>=27?"27":parseFloat(r[0])>=26?"26":"older")]=(c[r[1]+" "+(parseFloat(r[0])>=27?"27":parseFloat(r[0])>=26?"26":"older")]||0)+1;console.log(nf,"headers",rows.length,"entries",c)
