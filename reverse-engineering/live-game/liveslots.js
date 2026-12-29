// liveslots.js: which of the 95 slots of the graphics (G) and async (A) tables were ever called, summed over every run/data/*.counts (layer/standin.rs)
const fs=require('fs'),D=__dirname+'/data/',T={};let runs=0;
for(const f of fs.readdirSync(D).filter(f=>/\.counts$/.test(f))){runs++;for(const m of fs.readFileSync(D+f,'utf8').matchAll(/(?<![\w.])([GA])(\d+)=(\d+)/g))T[m[1]+m[2]]=(T[m[1]+m[2]]||0)+ +m[3]}
console.log(runs,'runs');for(const t of 'GA'){const u=[],n=[];for(let i=0;i<95;i++)(T[t+i]?u:n).push(i);console.log(t,'called',u.length+':',u.sort((a,b)=>T[t+b]-T[t+a]).map(i=>i+'('+T[t+i]+')').join(' '));console.log(t,'never',n.length+':',n.join(' '))}
