const fs=require('fs');const p='RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
s=s.replace('### 24.1 Load test (running when this was written)','### 24.1 Load test (done: four runs, alternating)');
s+=`- **Result, first 60 s, same work in all four runs, M1 Max** [C for loading]:

| run | workers | textures: mean of p50 | mean of p90 | worst | other reads: mean of p50 |
|---|---|---|---|---|---|
| load-a | 2 + 2 | 186 ms | 347 ms | 1,054 ms | 76 ms |
| load-c | 2 + 2 | 270 ms | 430 ms | 1,189 ms | 116 ms |
| load-b | 8 | 85 ms | 242 ms | 619 ms | 35 ms |
| load-d | 8 | 57 ms | 202 ms | 790 ms | 30 ms |

- load-c (default) did reach the world, so "only 8 workers reached it in time" is not a result.
- **Not shown**: any gain while driving, or on the M6. Frame rate cost is open: the last frame summaries were 14.7 and 8.7 fps with 8 workers against 11.0 with default (load-a was still loading), single samples, too noisy to use.
`;fs.writeFileSync(p,s);
