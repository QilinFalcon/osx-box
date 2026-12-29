// Live: per view, its test flags (+0x708); per world chunk, how many objects carry an occupancy grid.
const {read,exe}=require('./probe.js');const q=(b,o)=>b.readBigUInt64LE(o);const h=v=>v.toString(16);
console.log('windows A',h(q(read(0x149e1dac0,8),0)),'size',h(q(read(0x149e1dac8,8),0)),'B',h(q(read(0x149e1dad0,8),0)));
const V=read(0x148528500,0xb50*54);const seen={};for(let i=0;i<54;i++){const o=0xb50*i,f=V.readUInt32LE(o+0x708),f2=V.readUInt32LE(o+0x70c),bit=V[o+0x718];if(!f&&!f2)continue;console.log('slot',i,'bit',bit,'flags',h(f2)+'_'+h(f).padStart(8,'0'),'type',V.readUInt16LE(o+0x722),'occluder',V.readInt16LE(o+0x724),'mask',h(q(V,o+0x710)))}
