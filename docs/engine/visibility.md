# Detail scan (was wrongly called "how the engine decides what to draw")

Draft 3, 2026-12-23. [C] confirmed in code or live, [L] likely.

**Correction.** Drafts 1 and 2 said this scan decides what gets drawn. It does not. Tests with one copy of the game running:
- Cutting its range 1,000x lowered the objects it accepts by 25 to 40% (3 of 3 rounds).
- Draw commands per pass did not change (largest G-buffer pass: 1,708 against 1,704).
- The main ray tracing structure did not change (about 2,270 instances).

What it is, most likely: the scan that picks which nearby objects should have **high-detail textures and models** loaded. [L] Its limits point there: hdTextureDist, texture density, screen resolution, and fixed 60 m limits for one kind. Its results have not been followed all the way to a load request.

The real drawing decision is in docs/engine/render-pipeline.md.

## Flow [C]
1. The world list at 0x14940BFF0 holds one 32-byte entry per object (about 3,700 live in the street; anything after the end pointer 0x14957F170 is old data).
2. 0x142200EF0(jobCount, jobIndex) runs a slice of it against every scan view (pool of 16 at 0x14712B5F0, 3 active).
3. 0x142200FC0(view, first, last) tests each object. Accepted ones go to 10 lists at view+0x290 (+0 capacity, +4 count, +8 items of 0x80 bytes).
4. 0x140301700 -> 0x142201FA0 -> 0x142202280 -> 0x14062B9E0 works out what each accepted object needs.

Scan views are spheres around the camera with no direction: 10,000 m, 1,200 m and about 400 m.

## Tests per object
| Test | Where |
|---|---|
| View switched on | view+0x44, view+0x45 |
| Accepts this kind | bit (kind) of view+0x0C |
| Accepts this group | bit (group) of view+0x08 |
| Category bits | entry+0x10 against masks from 0x1498E6410 |
| Inside the sphere | view+0xBD0 |
| Close enough | 0x144E99C30 |

Entry: +0x00 object, +0x08 distance in metres from camera to box centre (checked on live objects), +0x0C flags (bits 18-25 sub-kind), +0x10 category bits, +0x18 kind in bits 33-36, group in bits 30-32.

## Distance limit
- Object definition: +0x3C lodDist, **+0x4C hdTextureDist**, +0x6C texture density, all set by 0x14517DDC0 from map data. [C]
- Limit is hdTextureDist, or worked out from texture density, object scale and pixel density (0x144E9A000, 0x144E9A210). Two kinds use fixed limits (first one 60 m).
- All of it is scaled by view+0xC2C = pixel density / reference (0x147128834, 5062956). **Lower render resolution asks for detail closer to the camera.**
