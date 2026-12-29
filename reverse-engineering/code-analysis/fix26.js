const fs=require('fs');const p='/Users/you/Downloads/gta6-ports/binja/RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');const T=fs.readFileSync(__dirname+'/../run/data/tour-passes.txt','utf8').trimEnd();
const r=(a,b)=>{if(s.split(a).length!==2)throw Error(a);s=s.replace(a,()=>b)};
r('**3**, **79**: purpose still not known.','**79** draws hair (section 29). **3**: purpose still not known.');
s+=`
## 29. Scene tour: commands per pass in nine scenes, and passes named by it
Commands (draws, dispatches, indirect) per pass, one capture per scene, taken 12 s or more away from a scene change. \`node run/tourpasses.js tour run/frames-old\`. "-" = pass not seen, 0 = ran without drawing. Command counts are not GPU cost, and one capture per scene is a single sample.

\`\`\`
${T}
\`\`\`

Program names per pass: \`node run/passprogs.js tour <frame> <passes>\`.
- **79 = hair** [C]: strands drawn into a visibility buffer (VS_HairStrandGeometry + PS_HairStrandVBuffer, or in compute by CS_VisHair), tiles sorted (CS_HairTileClassify), then resolved into the G-buffer (CS_ResolveToGBufferTiled_0 to 7).
- **17 = water simulation** [C]: disturbers, flow direction, foam, time step and sweep solver (CS_Sweep), ocean FFT (CS_InverseFFT_X and Y), displacement, height look-ups. Off in the street scenes, on at sunset, beach, water, high above and marsh.
- **44 = trail map** [C]: CS_TrailMap* clear, blur, fade, mips, and a read-back copy. Draws at beach, water and marsh, not in the street.
- **82** also clears the virtual shadow table and irradiance cache activation, builds depth pyramids and, near deep water, the ocean gradients (14 commands becomes 56).
- **7** runs only in the two water scenes: 4 draws with sga_dr_vs_pos_color_tex + default_ps_tex.
- After the jump to the bay, pass 69 (static world) had no draws until about 58 s later (frames 6906 and 7056). A flat picture there before that likely shows an area not loaded yet [L].
`;fs.writeFileSync(p,s);
