const fs=require('fs');const p='/Users/you/Downloads/gta6-ports/binja/RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
const r=(a,b)=>{if(s.split(a).length!==2)throw Error('not once: '+a.slice(0,50));s=s.replace(a,()=>b)};
r('The screenshot at the end shows the Rockstar logo, so this run never reached the world: it covers start-up and part of loading only, not play or driving.','This is loading, not driving. (The end picture shows the Rockstar logo, but the first picture of a run can be an old image, and the last frame summary has 66 ms of GPU time, so the run did reach the world.)');
r('- load-c (default) did reach the world, so "only 8 workers reached it in time" is not a result.','- All four runs reached the world: the logo picture of load-a was a stale first capture. "Only 8 workers reached it in time" is not a result.');
r('(load-a was still loading), ','');
s=s.replace(/- Same launch script, same waits: load-b \(8 workers\) ended in the world.*\n/,'');
s+=`- **Pictures**: the first screencapture of a run can return an old image (fly-k-1 shows the start-up screen although the flight was running). fly.sh now takes a throwaway picture first.
- **fly-k (2+2)**, valid: textures 63,098 reads, 2,947 MB, mean of p50 102 ms, of p90 232 ms, worst 1,324 ms. Other reads mean of p50 187 ms, of p90 379 ms. Up to 1,669 waiting. Frame 86.2 ms, GPU 66.3 ms, worst frame 1,150 ms. Sound mixer 187.1 Hz mean, 185.2 lowest (needs 187.5). It agrees with fly-a.
- **Where streaming is centred** [C]: 0x1406B0020 (reached from the frame update) writes the streaming position 0x14AB56F80 and velocity 0x14AB56F90 from a source chosen by 0x14AB56F74: 0 and 1 for the normal sources, 2 for the script focus. More streaming volumes are at 0x14AB56FB0, 0x7B0 bytes each, count 0x14AB56FA4.
`;fs.writeFileSync(p,s);
