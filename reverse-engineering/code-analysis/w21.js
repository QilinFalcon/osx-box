const fs=require('fs');const p=__dirname+'/../RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
s=s.replace(/- \*\*On disk\*\*: streamed mips[^\n]*\n/,"").replace(/- \*\*Compression\*\*: BCPack[^\n]*\n/,"");
s+=`
### 21.1 The file format, decoded and proven [C]
- 57 \`.ttpf\` files in data/ttdb, 61.9 GB packed, 151.6 GB unpacked, 1,026,890 pieces. \`regenerate/src/ttpf.js\` checks every file: 0 fail.
- Header (16 bytes): \`RDS5\`, u32 entry count, then a u64 whose low 40 bits are the total unpacked size. Opened by 0x140F435F0.
- Then one u64 per entry. Bits 0-25: file offset / 256. Bits 26-29: compression. Bits 30-51: unpacked offset / 4096. Bits 52-63: padding bytes after the data. Packed size = (next offset - this offset) - padding. The last entry only marks the end. Read by 0x144FFD520.
- Compression: 0 none, 1-7 the BCPack format number, **8 zlib only**, 9-13 other combinations (not used in these files). By unpacked size zlib is 134.8 GB (89%) and BCPack 16.7 GB (11%, nearly all code 1). Largest piece 4 MiB.
- Texture record (8 bytes): u32 key (low 12 bits: class), u8 file number, u16 slot at +6. 354,367 records. File table 0x14929CF20; each file record: +0 records, +8 open file, +24 start pages (3 per u64, 21 bits each, 4 KiB units), +32 count, +36 path hash. Start page: 0x144ED3230. Level address: 0x144ED31E0.
- Class (56 bytes, 0x149C3E1D0): +8 the texture description (width, height, slices, format at +15, levels at +18, layout flags at +20), +24 level offsets, +32 level sizes in pages, +40 slices, +42 pages per slice, +44 total bytes. 808 classes in use.
- By record: BC1 254,103, BC7 77,838, BC3 6,925, BC5 6,904, BC4 4,656, BC6H 1,025.
- **Tiling**: layout flag 0x10 gives SW_64KB_D (36,535 records), otherwise SW_4KB_S (317,832), chosen in 0x144ECC940. Levels lie smallest first, level 0 last.
- **Proof**: \`work/untile\` read 3,838 textures from disk without the game; the four viewed or exported look right (two viewed). 1,224 more were skipped because the tool has no BCPack decoder.

### 21.2 What costs time (native ARM, one thread, M1 Max, game running at the same time)
| step | result |
|---|---|
| inflate (zlib) | 288 MB/s of output |
| untile | 11,082 MB/s |
So the untile is about 1/38 of the inflate. Skipping it alone saves little when native. WinMac runs both under Rosetta, where neither was measured here.
`;fs.writeFileSync(p,s);
