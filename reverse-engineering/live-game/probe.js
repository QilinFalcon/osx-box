// const {read,write}=require('./probe.js'): live memory of the running game. Several reads in one request come from nearly the same moment.
const fs=require('fs'),dir=__dirname;const wait=ms=>Atomics.wait(new Int32Array(new SharedArrayBuffer(4)),0,0,ms);
function request(lines,length){const f=dir+'/probe.txt';const n=(parseInt(fs.readFileSync(f,'utf8'))||0)+1;const out=`${dir}/probe-${n}.bin`;if(fs.existsSync(out))fs.unlinkSync(out);fs.writeFileSync(f+'.new',n+'\n'+lines.join('\n')+'\n');fs.renameSync(f+'.new',f);for(let i=0;i<400;i++){if(fs.existsSync(out)){const b=fs.readFileSync(out);fs.unlinkSync(out);return b}wait(10)}throw new Error('no answer from the game')}
// Addresses from the exe (0x140000000 up) are moved to where this run loaded it, read from the newest log.
const logs='/Users/you/Downloads/winmac-recorder/bench-logs/';const base=(()=>{const f=process.env.RUN_LOG||fs.readdirSync(logs).filter(x=>x.endsWith('.log')).map(x=>[fs.statSync(logs+x).mtimeMs,x]).sort((a,b)=>b[0]-a[0])[0][1];const m=fs.readFileSync(logs+f,'latin1').match(/mapped at\s+0x([0-9a-f]+) \(preferred 0x140000000\)/);return m?BigInt('0x'+m[1]):0x140000000n})();
const live=a=>{a=BigInt(a);return a>=0x140000000n&&a<0x14b100000n?a-0x140000000n+base:a};exports.exe=a=>{a=BigInt(a);return a>=base&&a<base+0xb100000n?a-base+0x140000000n:a};
const hex=a=>live(a).toString(16);
exports.readAll=list=>{const b=request(list.map(([a,l])=>`read ${hex(a)} ${l}`));let o=0;return list.map(([a,l])=>b.subarray(o,o+=l))};
exports.read=(a,l)=>exports.readAll([[a,l]])[0];exports.write=(a,b)=>request([`write ${hex(a)} ${Buffer.from(b).toString('hex')}`]);
