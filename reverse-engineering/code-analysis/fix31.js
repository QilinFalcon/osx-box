const fs=require('fs');const p='/Users/you/Downloads/gta6-ports/binja/RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');const r=(a,b)=>{if(s.split(a).length!==2)throw Error(a);s=s.replace(a,()=>b)};
r('- How the 28 markers inside lighting are named.\n','');r('- Which surfaces use virtual texture pages.\n','');
s=s.trimEnd()+`

### Lighting (0x1415B4AB0) step by step [C for programs and order, words are mine]
From the marsh capture (frame 9756, two frames of commands): \`node run/lightsteps.js tour run/frames-old/frame-009756.txt\`, full program lists in run/data/lightsteps-marsh.txt. The code has 19 direct sga_BeginPass calls; an earlier note counted 28 markers, the rest would be inside called functions.

| Step | Commands | What it does |
|---|---|---|
| 3E, 41, 4F, 53 | 0 | nothing recorded in this capture |
| 3F | 2 | clear screen tile arguments |
| 40 | 151 | water surface: build and cull patches, rasterize them |
| 42 | 38 | water line and under-water tile classification, near plane |
| 43 | 2 | decals on water |
| 44 | 154 | water height from above, wind ripples, then weathering (wet, dirt) per material tile |
| 45 | 256 | particles: emit, update, sort, prepare for drawing |
| 46 | 148 | ray budget: primary ray and screen probe requests, light clusters, shadow tile classification, screen space rays first |
| 47 | 82 | trace: alpha, sky radiance, fog volumes, ray traced shadows, distant shadows, irradiance cache |
| 48 | 220 | sort hits by material (shader bins), then resolve primary hits |
| 49 | 674 | shade: irradiance cache, reflections, screen probes; spatial filters |
| 4A | 10 | final gather: probes to pixels, bent cones, caustics |
| 4B | 12 | denoise: spatial filter, temporal resolve, blur, history |
| 4E | 88 | shadow edges, distant window lights into the G-buffer |
| 50 | 615 | **the actual lighting**: one full-screen tiled draw per material kind (TL_PS_PBR_*), then skin, local lights, vehicle lights at the horizon |
| 52 | 55 | light atlas for particles |

So the lighting pass traces first, then sorts hits by material, shades, denoises, and only then lights the screen by material tile.
`;fs.writeFileSync(p,s);
