// hitches.js <tag> [n]: longest frames in the 40 s of movement and what the recorder says about each.
const fs=require('fs');const t=process.argv[2],n=+(process.argv[3]||6);const st=Number(fs.readFileSync(__dirname+'/data/'+t+'.moving','utf8'))*1000;
const L=fs.readFileSync('/Users/you/Downloads/winmac-recorder/bench-logs/'+t+'.log','latin1').replace(/\x1b\[[0-9;]*m/g,'').split('\n');const H=[];
for(const l of L){if(!l.includes('metal hitch:'))continue;const d=Date.parse(l.slice(0,24)+(l[23]=='Z'?'':'Z'))||Date.parse(l.match(/^[^ ]+/)[0]);if(d<st||d>st+41000)continue;H.push({s:((d-st)/1000).toFixed(1),ms:+l.match(/ ms=(\d+)/)[1],rest:l.replace(/.*WINMAC_METAL_HITCH_MS/,'')})}
H.sort((a,b)=>b.ms-a.ms);console.log(t,'long frames',H.length,'total ms',H.reduce((a,b)=>a+b.ms,0));for(const h of H.slice(0,n))console.log(' +'+h.s+'s',h.rest.slice(0,900))
