# What the game uses of the console's GPU

Counted 26 Dec 2026 over `shaders.rpf` of 1.0.2.1 by reading the machine code, with
`cargo run --release -p host-ahead --example instructions -- <shaders.rpf> <light-packs>`
(all numbers: `local/tables/gpu-instructions.tsv`). Whether a program is ever drawn with is not in it.

26,503 programs in the database. Of different code: 12,037 pixel, 2,118 vertex, 8,291 mesh, 2,680 compute (25,126), and
195 geometry programs in list 2, which the example and `host-ahead` leave out; read apart, they use 41 instructions, none of them new.

**392 of the 1,232 instructions the decoder knows.** 9 make half of all places, 74 make 90 %, 166 make 99 %. 36 stand in five programs or fewer.

| Kind | Known | Used |
|---|---|---|
| Vector maths `v_` | 468 | 205 |
| Scalar maths and flow `s_` | 283 | 105 |
| Buffers, plain and typed | 91 | 29 |
| Textures `image_` | 103 | 24 |
| Memory of the group and quad swaps `ds_` | 154 | 23 |
| Memory by address `global_` | 57 | 5 (loads only) |
| `scratch_`, `flat_` | 76 | 0 |

**Never used:** tessellation, textures with several samples, asking whether a page is there (`tfe`, `lwe`), memory of the whole GPU (GDS), scratch memory, writing by address.

**Hard for Metal**, in programs of different code:
- 64 lanes a wave: 22,476 of 25,126. A SIMD group of Apple's has 32.
- Values of other lanes (lane numbers, quads, permutations): 6,607 pixel, 196 vertex, all 8,291 mesh, 1,207 compute.
- Calls and far jumps (`s_swappc`, `s_setpc`): 824 vertex, 13 compute.
- Image atomics: 1,001 pixel, 20 compute. Memory of the group: 195 vertex (the partners of the geometry programs), 5 mesh, 485 compute.
- Loads by address: 522. Registers by index (`v_movrel`): 37. Ray tests (`image_bvh*_intersect_ray`): 64 compute.
- Pixels in order (`s_sendmsg 7`, `s_sleep`): 10 pixel. 64-bit floats: 5 compute (an addition and a conversion). `ds_bpermute`: 5 compute.
