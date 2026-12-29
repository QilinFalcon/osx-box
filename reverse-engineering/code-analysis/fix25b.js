const fs=require('fs');const p='/Users/you/Downloads/gta6-ports/binja/RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');const i=s.indexOf('## 25. '),j=s.indexOf('## 26. ');if(i<0||j<0)throw 1;
s=s.slice(0,i)+`## 25. How the detail level of an object is chosen, per view [C]
(An earlier version of this section called the low five bits a list number. That was wrong: they are detail levels.)
0x1425F7910 asks each drawable, once per view, for a 16-bit detail key (method +0x60 of the object at drawable +0x28):

| bits | meaning |
|---|---|
| 0 to 4 | which detail levels to draw, one bit per level (level 0 is the finest) |
| 5 to 12 | fade amount between two levels, 0 to 255 |
| 13 | a fade is running |
| 15 | kept from before; meaning not known |

Two kinds of object, seen live (15,361 entries, 3 views):
- **Type 6** (method table 0x14646D6D0, key 0x14006DFE0): takes the distance to the **nearest and the farthest point of its box**, finds the level for each (0x1435A4BF0) and asks for **every level in between**. So one big object can be drawn in several levels at once, near parts finer. For some views a per-object mask of allowed levels (+0x2D1 or +0x2D2) is applied. Live values: 0, 1, 2, 3, 4, 6, 7, 8, 12, 14, 15.
- **Type 27** (method table 0x14646D060, key 0x14008FE30): one level from distance (0x1400B0760, adjusted by 0x140A1FE20). During a change it asks for that level **and the next one**, with the fade amount. Live values: 1, 2, 4, 6 (fading, order 7), 8.
- Both can be switched off per object (+0x127, low two bits).
- The chosen levels are stored per view (index = view +0x184, 56 views, header = capacity, count, pointer): 0x148563B88 for type 6 (16 bytes: object, levels, -1) and 0x148563F08 for type 27 (24 bytes: drawable, object, levels, fade).
- Tool: \`run/listkinds.js\` (its "list" column is the level mask, "order" the fade).

`+s.slice(j);
s=s.replace('- How the 32 list numbers are formed from material group and draw type (0x1425F7910 computes them; the full key is not written down).','- How the 32 list numbers are formed from material group and draw type (inside 0x1425F7910). The detail key is a different thing and is solved in section 25.');fs.writeFileSync(p,s);
