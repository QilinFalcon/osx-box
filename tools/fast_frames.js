// fast_frames.js <run folder> [speed] [count]: a timed listing of one frame each time the car goes at least this fast (fast1, fast2, ...), 10 s apart
const fs=require('fs'),[,,dir,speed=35,count=3]=process.argv,log=__dirname+'/../scenemod/waits.log',nap=ms=>new Promise(r=>setTimeout(r,ms));
const now=()=>{const l=fs.readFileSync(log,'utf8').trim().split('\n').at(-1);return +(/speed ([\d.]+)/.exec(l)||[0,0])[1]};
(async()=>{const until=Date.now()+45*60e3;for(let n=1;n<=count&&Date.now()<until;){await nap(1000);if(!fs.existsSync(dir+'/b')||now()<speed)continue;
fs.renameSync(dir+'/b',`${dir}/b-before-fast${n}`);for(let i=0;i<40&&!fs.existsSync(dir+'/b');i++)await nap(500);await nap(1500);if(!fs.existsSync(dir+'/b'))continue;
fs.copyFileSync(dir+'/b',`${dir}/fast${n}`);console.log('fast'+n,'speed',now());n++;await nap(10000)}})()
