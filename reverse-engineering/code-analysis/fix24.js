const fs=require('fs');const p='RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
const a='After loading (standing in the world) p50 is 8 to 57 ms. This is loading, not driving.';
if(s.split(a).length!==2)throw Error('note not found once');
s=s.replace(a,'The last lines of the run have p50 of 8 to 57 ms. The screenshot at the end shows the Rockstar logo, so this run never reached the world: it covers start-up and part of loading only, not play or driving.');
s+=`- **First pair, load-a (2+2 workers) against load-b (8 workers)** [one run each, not settled]: textures mean of p50 154 -> 88 ms, mean of p90 319 -> 242 ms, worst 1,054 -> 619 ms; other reads mean of p50 73 -> 34 ms. Run time per read rose (textures 0.88 -> 1.07 ms). Valid only if both runs stopped at the same point; check shot-load-*.png. Frame rate cost not measured.
`;fs.writeFileSync(p,s);
