const fs=require('fs');const p=__dirname+'/../RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
s+=`
### 21.3 What to drop in our own layer
- **Duplicate copies.** Buffers already have none: WinMac wraps game memory as Metal buffers in place. A streamed texture today goes packed bytes -> unpacked tiled bytes -> untiled staging -> GPU texture. Our layer can unpack and untile straight into staging, one step less. The last GPU copy stays unless Metal loads the file itself. [L]
- **Own cache on disk.** Untiled data could be stored once in Metal's own file format and loaded straight into textures (MTLIO), skipping unpack, untile and staging on every later load. Unpacked data is 151.6 GB, so only what gets used can be kept. Not tested. [L]
- **When it matters.** Standing still: 0 reads and 0 untiles in 600 frames. This is about load times, pop-in and hitches while moving, not steady frame rate. [C for standing still]
- **Address table.** The game converts CPU to GPU addresses itself: 0x144ECC8F0 returns address - A + B when it lies in window A (base 0x149E1DAC0, size 0x149E1DAC8 = 16 GiB live, B 0x149E1DAD0); 41 functions touch these globals. [C] WinMac sets A = B, so shaders hold CPU addresses and must look each one up, per 64 KiB page. If our layer sets B to a real Metal GPU address, streamed data needs no lookup. Needs one GPU range covering the window, and the same for resources outside it, where the address comes from GetGPUVirtualAddress. Not tested. [L]
- **Change detection.** Hashing or comparing texture memory exists only because WinMac cannot see who writes. In our layer every write goes through sga calls. [L]

## 22. The tests for one object in one view: 0x140096F50 [C unless marked]
Views are 0xB50 records at 0x148528500 in use order; +0x718 is the view number, +0x708 a 64-bit flag word. Main camera (29) live: 0xE0869D. Objects are tested four at a time, one bit per view per object.
1. **Distance and detail**: one of 24 variants (0x1423E5B60 to 0x1423F20E0), picked by the view's flags. Bit 18 picks a separate set.
2. **One shape test**, the first flag that is set wins:
| flag bit | test | used live by |
|---|---|---|
| 2 | view frustum, inline at 0x14009F4CF | main camera |
| 45 | box against all planes of a volume, then exact check 0x144F88000 | none live |
| 17 | shadow shape; big objects also through the occupancy grid 0x144F325C0 | view 37 and 34 use bits 23, 24 instead |
| 33 | local light shape 0x1423E01C0, with per-face bits | lights 5, 7, 9, 10 |
| 18 | separate small path | none live |
| 42 | list of volumes at +0x28B20 | view 17 |
3. **Occlusion** (bits 9 and 19 both set): the box is tested against stored occluder data (+0x280, +0x288). The main camera has bit 9 only. [L for what the data is]
4. **Per-object flags** hide or force objects by view kind (bits 6, 2, 32, 10, 20). [L]
5. **Occupancy grid** (bit 16 or 21): sphere against the object's grid, 0x144E9A620 and 0x145250700.
6. **Bits 15 and 22** (main camera has both): the box is moved into another view's space (+0x1D8) and tested along a direction (0x144F4AC70, 0x144836120, 0x144835F10). Looks like "does its shadow reach the picture". [L]
7. **Bit 44**: extra pass 0x144F18370, skipped when bit 11 of the global options is set.
- **Occupancy grid**: 1,024 bits per object, 32x32, 16 or 64 cells wide (+0xA2), origin +0x80, inverse cell size +0xA4, height range +0x88 to +0xA8. Built at 0x144EB02BD. It stops a big hollow object from counting as visible when only its empty part is in view.
`;
s=s.replace("| 17 | shadow shape; big objects also through the occupancy grid 0x144F325C0 | view 37 and 34 use bits 23, 24 instead |","| 17 | shadow shape; big objects also through the occupancy grid 0x144F325C0 | none live |");
s=s.replace(/- 0x140096F50, the 93 KB view test[^\n]*\n/,"").replace("- The queue from asset request to file read.\n","");
fs.writeFileSync(p,s);
