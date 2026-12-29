# Render passes by place: what can be expressed, run seams37 (24 Dec 2026)

ARM64 build, RAYS=0, scene street-day (day), binja 3c5c127, winmac-recorder 7f4696f. Compute was answered by the layer
during the run; two pictures 33 s apart are correct, no stream was refused, D3D12 list functions entered for a command of ours: 0.

NOTE (24 Dec, after run seams44): this table says what is EXPRESSIBLE and no more. Up to that run a shadow read
its draws before the game's function ran, so their arguments were staged from the tables of an earlier draw (see
the README, "A shadow reads a draw after the game's function ran for it"). The counts below stand as counts of what
could be recorded; they say nothing about the arguments, and the reports now name the count "expressible".

"Expressible" = every draw of the pass could be recorded by our encoder BESIDE the game. These recordings were not run on
the GPU and their pictures were not compared: this table says what we can express, not that it draws correctly.
Places are return addresses in the image of this executable; they are a reading aid and are never used in code.

Places 93, always expressible 36. Passes tried 34294, expressible 13314. Draws tried 1108557, recorded 18485.

Reasons for refused draws or passes:
- state: PipelineByKey: 947766
- draw: Primitive(OwnClass): 134793
- draw: NotSupplied(Record, NotOfferedYet): 5623
- targets: NoTarget: 1557
- draw: the context has no list open: 1163
- draw: IndicesOutsideTheBuffer: 718
- draw: the kind of the record is not known: 5
- draw: NotSupplied(Pipeline, NoPipeline): 4

| place | seen | tried | expressible | draws | recorded | vertex buffers | refused |
|---|---|---|---|---|---|---|---|
| +0x28e414a | 31248 | 2193 | 2193 | 2193 | 2193 | 0 |  |
| +0x28e4680 | 19263 | 1443 | 1443 | 1443 | 1443 | 0 |  |
| +0x1b9efbb | 13392 | 1077 | 1077 | 1077 | 1077 | 1077 |  |
| +0x28e38da | 13392 | 1077 | 1077 | 1077 | 1077 | 0 |  |
| +0x28fa7d8 | 8924 | 797 | 797 | 797 | 797 | 797 |  |
| +0x10d47b7 | 4464 | 519 | 519 | 519 | 519 | 0 |  |
| +0x1101b27 | 4464 | 519 | 519 | 519 | 519 | 519 |  |
| +0x1109ad4 | 4464 | 519 | 519 | 519 | 519 | 0 |  |
| +0x1467913 | 4464 | 519 | 519 | 519 | 519 | 0 |  |
| +0x1467d6e | 4464 | 519 | 519 | 519 | 519 | 0 |  |
| +0x28ee70d | 4464 | 519 | 519 | 519 | 519 | 0 |  |
| +0x28eebc7 | 4464 | 519 | 519 | 519 | 519 | 0 |  |
| +0x35ceeda | 4464 | 519 | 519 | 519 | 519 | 519 |  |
| +0x5178dec | 4464 | 519 | 519 | 519 | 519 | 0 |  |
| +0x234967a | 453 | 268 | 268 | 268 | 268 | 268 |  |
| +0x75560a | 179 | 179 | 179 | 904 | 904 | 0 |  |
| +0x15661a4 | 123 | 123 | 123 | 123 | 123 | 0 |  |
| +0x5a6a7 | 30 | 30 | 30 | 1390 | 1390 | 0 |  |
| +0xd9f4ac | 15 | 15 | 15 | 15 | 15 | 0 |  |
| +0xd9fd2d | 15 | 15 | 15 | 15 | 15 | 0 |  |
| +0x1452a06 | 15 | 15 | 15 | 15 | 15 | 15 |  |
| +0x18fbca2 | 15 | 15 | 15 | 15 | 15 | 0 |  |
| +0x291b715 | 15 | 15 | 15 | 90 | 90 | 0 |  |
| +0x2e69f48 | 15 | 15 | 15 | 15 | 15 | 0 |  |
| +0x39f2cdf | 15 | 15 | 15 | 75 | 75 | 0 |  |
| +0x1e6896b | 2 | 2 | 2 | 60 | 60 | 0 |  |
| +0x1e6959f | 2 | 2 | 2 | 2 | 2 | 0 |  |
| +0x1e69a6a | 2 | 2 | 2 | 2 | 2 | 0 |  |
| +0x261bb31 | 2 | 2 | 2 | 2 | 2 | 0 |  |
| +0x261c0dd | 2 | 2 | 2 | 2 | 2 | 0 |  |
| +0x11b7b0b | 1 | 1 | 1 | 1 | 1 | 0 |  |
| +0x11b802a | 1 | 1 | 1 | 1 | 1 | 0 |  |
| +0x11b853a | 1 | 1 | 1 | 1 | 1 | 0 |  |
| +0x11b8a65 | 1 | 1 | 1 | 1 | 1 | 0 |  |
| +0x11b8cab | 1 | 1 | 1 | 1 | 1 | 0 |  |
| +0x11b8edd | 1 | 1 | 1 | 1 | 1 | 0 |  |
| +0x5215856 | 41237 | 2817 | 0 | 226908 | 42 | 21 | draw: the context has no list open 45; draw: the kind of the record is not known 1; state: PipelineByKey 226820 |
| +0x111c69d | 13419 | 1078 | 0 | 324142 | 0 | 0 | state: PipelineByKey 324142 |
| +0x4ade69 | 13392 | 1077 | 0 | 14429 | 1372 | 1731 | draw: IndicesOutsideTheBuffer 718; draw: NotSupplied(Record, NotOfferedYet) 1677; draw: the kind of the record is not known 1; state: PipelineByKey 10661 |
| +0x125db4 | 5470 | 581 | 0 | 581 | 0 | 0 | state: PipelineByKey 581 |
| +0x25ed533 | 4466 | 519 | 2 | 6212 | 8 | 0 | draw: Primitive(OwnClass) 6204 |
| +0x359cab6 | 4466 | 519 | 0 | 33090 | 0 | 0 | draw: Primitive(OwnClass) 33088; state: PipelineByKey 2 |
| +0x13a661 | 4464 | 519 | 0 | 94260 | 0 | 0 | state: PipelineByKey 94260 |
| +0x36a176 | 4464 | 519 | 0 | 129160 | 0 | 0 | state: PipelineByKey 129160 |
| +0x107577e | 4464 | 519 | 0 | 519 | 0 | 0 | draw: the context has no list open 519 |
| +0x111c72d | 4464 | 519 | 0 | 43563 | 0 | 0 | state: PipelineByKey 43563 |
| +0x1184b08 | 4464 | 519 | 0 | 519 | 0 | 0 | draw: the context has no list open 519 |
| +0x16ca5b9 | 4464 | 519 | 0 | 0 | 0 | 0 | targets: NoTarget 519 |
| +0x200bfc4 | 4464 | 519 | 0 | 0 | 0 | 0 | targets: NoTarget 519 |
| +0x202e4f3 | 4464 | 519 | 0 | 519 | 0 | 0 | state: PipelineByKey 519 |
| +0x2054e12 | 4464 | 519 | 0 | 519 | 0 | 0 | state: PipelineByKey 519 |
| +0x25d00e2 | 4464 | 519 | 0 | 27677 | 486 | 0 | draw: the kind of the record is not known 1; state: PipelineByKey 27190 |
| +0x25d0918 | 4464 | 519 | 517 | 519 | 517 | 0 | draw: NotSupplied(Pipeline, NoPipeline) 2 |
| +0x25d1841 | 4464 | 519 | 0 | 26684 | 0 | 0 | state: PipelineByKey 26684 |
| +0x25d2388 | 4464 | 519 | 518 | 519 | 518 | 0 | draw: NotSupplied(Pipeline, NoPipeline) 1 |
| +0x28e9392 | 4464 | 519 | 0 | 519 | 0 | 0 | draw: Primitive(OwnClass) 519 |
| +0x28ea094 | 4464 | 519 | 0 | 519 | 0 | 0 | draw: Primitive(OwnClass) 519 |
| +0x28f6eb2 | 4464 | 519 | 0 | 519 | 0 | 0 | draw: Primitive(OwnClass) 519 |
| +0x28f73f7 | 4464 | 519 | 0 | 0 | 0 | 0 | targets: NoTarget 519 |
| +0x28f79ec | 4464 | 519 | 0 | 519 | 0 | 0 | draw: NotSupplied(Record, NotOfferedYet) 519 |
| +0x28f7f7f | 4464 | 519 | 0 | 519 | 0 | 0 | draw: NotSupplied(Record, NotOfferedYet) 519 |
| +0x33a2562 | 4464 | 519 | 0 | 519 | 0 | 0 | draw: NotSupplied(Pipeline, NoPipeline) 1; draw: NotSupplied(Record, NotOfferedYet) 518 |
| +0x35d43de | 4464 | 519 | 0 | 2055 | 0 | 0 | draw: NotSupplied(Record, NotOfferedYet) 2055 |
| +0x35dc036 | 4464 | 519 | 0 | 93420 | 0 | 0 | draw: Primitive(OwnClass) 93420 |
| +0x51791b4 | 4464 | 519 | 0 | 770 | 251 | 251 | draw: Primitive(OwnClass) 519 |
| +0x25d036e | 4463 | 518 | 0 | 3739 | 0 | 0 | state: PipelineByKey 3739 |
| +0x25d0db2 | 4463 | 518 | 0 | 27181 | 0 | 0 | draw: the kind of the record is not known 1; state: PipelineByKey 27180 |
| +0x32afa3a | 1907 | 359 | 0 | 12566 | 0 | 0 | state: PipelineByKey 12566 |
| +0x124892 | 1006 | 302 | 0 | 1212 | 0 | 0 | state: PipelineByKey 1212 |
| +0x4fd1d68 | 1006 | 302 | 0 | 302 | 0 | 0 | state: PipelineByKey 302 |
| +0x3a1822e | 603 | 277 | 268 | 277 | 268 | 268 | draw: the context has no list open 9 |
| +0x28e294d | 298 | 258 | 0 | 258 | 0 | 0 | state: PipelineByKey 258 |
| +0x22d3a58 | 172 | 172 | 0 | 788 | 0 | 0 | state: PipelineByKey 788 |
| +0x152a741 | 133 | 133 | 25 | 133 | 25 | 0 | state: PipelineByKey 108 |
| +0xfe49ab | 124 | 124 | 0 | 124 | 0 | 0 | state: PipelineByKey 124 |
| +0x14a0f0f | 123 | 123 | 0 | 123 | 0 | 0 | state: PipelineByKey 123 |
| +0x1566a4e | 123 | 123 | 0 | 123 | 0 | 0 | draw: NotSupplied(Record, NotOfferedYet) 123 |
| +0x156700e | 123 | 123 | 0 | 123 | 0 | 0 | draw: NotSupplied(Record, NotOfferedYet) 123 |
| +0x122dac1 | 120 | 120 | 0 | 15684 | 0 | 0 | state: PipelineByKey 15684 |
| +0x15d72a7 | 103 | 103 | 5 | 841 | 61 | 61 | draw: the context has no list open 71; state: PipelineByKey 709 |
| +0x152a1ed | 61 | 61 | 0 | 61 | 0 | 0 | state: PipelineByKey 61 |
| +0x2257adf | 56 | 56 | 0 | 56 | 0 | 0 | state: PipelineByKey 56 |
| +0x1258e19 | 15 | 15 | 0 | 180 | 0 | 0 | state: PipelineByKey 180 |
| +0x131eaaf | 15 | 15 | 0 | 60 | 0 | 0 | draw: NotSupplied(Record, NotOfferedYet) 60 |
| +0x1393f0a | 15 | 15 | 0 | 15 | 0 | 0 | draw: NotSupplied(Record, NotOfferedYet) 15 |
| +0x25d3134 | 15 | 15 | 0 | 180 | 0 | 0 | state: PipelineByKey 180 |
| +0x2622d4f | 15 | 15 | 0 | 695 | 680 | 0 | draw: NotSupplied(Record, NotOfferedYet) 14; draw: the kind of the record is not known 1 |
| +0x2915a36 | 15 | 15 | 0 | 15 | 0 | 0 | state: PipelineByKey 15 |
| +0x6ee85d | 8 | 8 | 0 | 292 | 0 | 0 | state: PipelineByKey 292 |
| +0x25cf1cc | 8 | 8 | 0 | 8 | 0 | 0 | state: PipelineByKey 8 |
| +0x328c6c2 | 5 | 5 | 0 | 5 | 0 | 0 | draw: Primitive(OwnClass) 5 |
| +0x5cb5a78 | 2 | 2 | 0 | 76 | 0 | 0 | state: PipelineByKey 76 |
| +0x5cb5b28 | 2 | 2 | 0 | 4 | 0 | 0 | state: PipelineByKey 4 |

# Passes compared on the GPU, runs seams45-compare and seams46-control (24 Dec 2026)

ARM64 build, RAYS=0, binja 4baeac9, winmac-recorder 404b329. In both runs no stream was refused and every older
comparison had 0 differences.

- **seams45-compare** (sound): 4,198 passes compared, 4,198 equal, 0 different.
- **seams46-control** (every draw of a compared shadow draws nothing): 7,156 compared, 6,192 different, 964 equal.
  So the check sees a missing draw, except where the game's pass leaves its target as it was.

What a row proves: "equal" in the sound run counts only where the control came out different, that is where the
game's pass changed its target. Neither run counted "the pass changed nothing" itself; from the next run on the check
does (README, "An equal pass counts only if the game's pass changed its target").

Passes of the first kind (one colour target, no depth, vertices made by the program):

| place | sound: compared | equal | different | control: compared | equal | different | verdict |
|---|---|---|---|---|---|---|---|
| +0x10d47b7 | 597 | 597 | 0 | 1020 | 0 | 1020 | compared equal, and the pass changes its target |
| +0x1109ad4 | 599 | 599 | 0 | 1022 | 0 | 1022 | compared equal, and the pass changes its target |
| +0x1467913 | 599 | 599 | 0 | 1022 | 0 | 1022 | compared equal, and the pass changes its target |
| +0x28e38da | 600 | 600 | 0 | 1022 | 0 | 1022 | compared equal, and the pass changes its target |
| +0x28e414a | 600 | 600 | 0 | 1022 | 0 | 1022 | compared equal, and the pass changes its target |
| +0x261c0dd | 2 | 2 | 0 | 2 | 0 | 2 | compared equal, and the pass changes its target (2 passes) |
| +0x28eebc7 | 599 | 599 | 0 | 1022 | 939 | 83 | NOT PROVED: equal mostly proves nothing here, the control is equal too |
| +0x1e69a6a | 2 | 2 | 0 | 2 | 2 | 0 | NOT PROVED: the control is equal too |
| +0x28e4680 | 0 | | | 0 | | | NOT PROVED: never compared (5,553 passes expressible) |
| +0x28ee70d | 0 | | | 0 | | | NOT PROVED: never compared (1,043) |
| +0x5178dec | 0 | | | 0 | | | NOT PROVED: never compared (1,043) |
| +0x75560a | 0 | | | 0 | | | NOT PROVED: never compared (226) |
| +0x5a6a7 | 0 | | | 0 | | | NOT PROVED: never compared (132) |
| +0x15661a4 | 0 | | | 0 | | | NOT PROVED: never compared (74) |
| +0xd9f4ac, +0xd9fd2d, +0x2e69f48 | 0 | | | 0 | | | NOT PROVED: never compared (66 each) |
| +0x261bb31 | 0 | | | 0 | | | NOT PROVED: never compared (2) |
| +0x11b7b0b, +0x11b802a, +0x11b853a, +0x11b8a65, +0x11b8cab, +0x11b8edd | 0 | | | 0 | | | NOT PROVED: never compared (1 each) |

The places never compared were kept and then not handed over: of the whole run 5,220 passes for "the host does not
know what a stage reads" and 81 for "a stage writes"; which of the two a place has is not in these reports.

Passes of no kind that were compared (one colour target, no depth):

| place | sound: compared | equal | different | control: compared | equal | different | note |
|---|---|---|---|---|---|---|---|
| +0x28fa7d8 | 600 | 600 | 0 | 1022 | 23 | 999 | a pipeline that reads vertex buffers: the first such passes compared |

The loading screen place +0x3a1822e (vertex buffers, 547 passes expressible) was kept 452 times and never compared.

# Passes compared on the GPU, run seams47-compare (24 Dec 2026)

ARM64 build, RAYS=0, binja 42ab7e7, winmac-recorder 274f315, sound (no control). No stream refused. 7,235 passes
compared, 0 different; 6,094 of them where the game's pass changed its target, which is what counts. New in this run:
the check counts "equal, and the game's pass changed nothing" itself, the host says why it does not know what a stage
reads, and the places take turns at keeps.

Passes of the first kind: 4,112 equal and changed, 1,023 equal and unchanged, 0 different.

| place | passes seen | compared | equal, target changed | equal, target unchanged | different | verdict |
|---|---|---|---|---|---|---|
| +0x10d47b7 | 2599 | 557 | 557 | 0 | 0 | compared equal |
| +0x1109ad4 | 2599 | 559 | 559 | 0 | 0 | compared equal |
| +0x1467913 | 2599 | 559 | 559 | 0 | 0 | compared equal |
| +0x5178dec | 2599 | 559 | 559 | 0 | 0 | compared equal (first time) |
| +0x28e38da | 7797 | 559 | 559 | 0 | 0 | compared equal |
| +0x28e414a | 18193 | 560 | 560 | 0 | 0 | compared equal |
| +0x28e4680 | 11845 | 560 | 560 | 0 | 0 | compared equal (first time) |
| +0x28ee70d | 2599 | 559 | 81 | 478 | 0 | compared equal where the pass changes its target (first time) |
| +0x28eebc7 | 2599 | 559 | 80 | 479 | 0 | compared equal where the pass changes its target |
| +0x15661a4 | 75 | 37 | 20 | 17 | 0 | compared equal (first time) |
| +0xd9fd2d | 59 | 29 | 9 | 20 | 0 | compared equal (first time) |
| +0x2e69f48 | 59 | 29 | 1 | 28 | 0 | one pass that counts (first time) |
| +0x261bb31, +0x261c0dd | 2 each | 1 each | 1 each | 0 | 0 | one pass each |
| +0x11b7b0b, +0x11b802a, +0x11b853a, +0x11b8a65, +0x11b8cab, +0x11b8edd | 1 each | 1 each | 1 each | 0 | 0 | one pass each (first time) |
| +0x1e69a6a | 2 | 1 | 0 | 1 | 0 | NOT PROVED: its one compared pass changed nothing |
| +0x75560a | 217 | 0 | | | | NOT PROVED: a stage picks views by numbers it computes (93 kept) |
| +0x5a6a7 | 118 | 0 | | | | NOT PROVED: the same (38 kept) |
| +0xd9f4ac | 59 | 0 | | | | NOT PROVED: the same (40 kept) |

From the next run on the last three are compared all the same and counted apart (README, "A pass whose reads are not
known is compared all the same").

Passes of no kind that were compared (one colour target, no depth):

| place | passes seen | compared | equal, target changed | equal, target unchanged | different | note |
|---|---|---|---|---|---|---|
| +0x1b9efbb | 7797 | 529 | 529 | 0 | 0 | a pipeline that reads vertex buffers |
| +0x28fa7d8 | 5194 | 560 | 444 | 116 | 0 | a pipeline that reads vertex buffers |
| +0x3a1822e | 553 | 452 | 450 | 2 | 0 | the loading screen, vertex buffers: compared for the first time |
| +0x28ea094 | 2599 | 559 | 559 | 0 | 0 | reads no vertex buffers; why its first draw is of no kind is not in the report |

Not comparable in the whole run: a depth target 11,924, several colour targets 2,024, reads not known 208, a stage
writes 52, no kernel for the format 39. The host had no room for 5,500 keeps and 3,028 kept targets were never
handed over (another list, a pass not expressible, or one of the reasons above).

# The first kind taken on the full proof, run seams50-answer-key (24 Dec 2026)

ARM64 build, RAYS=0, sound, `render_pass=answer` with the shadow, the comparison and `pipeline_by_key=compare`.
Tag `seams-first-pass-kind-verified` in both repositories. No stream refused, 0 D3D12 list functions entered for a
command of ours, picture correct beside run seams48.

- The kind (one colour target, no depth, vertices made by the program, no stage writes): 20,010 passes expressible
  and 0 not; 5,629 compared equal where the game's pass changed its target, 0 different; 0 the check cannot see;
  proved. Then 10,516 passes begun and 10,516 inserted, each of one draw; 0 cut; 0 draws left out for a pipeline
  that was not ready. One pass in 64 stayed the game's (169).
- All comparisons of the run: 9,582 compared, 0 different, 1,655 of the equal on a target the game's pass did not
  change; 86 compared although the host does not know what a stage reads (the heap readers), equal.
- Left to the game after the taking began: 980,727 first draws of a pass of no kind that is taken; 534 "targets or
  state not read" and 535 "the host has no pipeline" (that report did not name the reasons; from the next run on
  it does).
- The key of a pipeline against the game's (`pipeline_by_key`): 39,987 equal, 0 different, the byte beside it too.
  1,658,552 lookups; the 359,302 outside a draw function and the 105,844 that gave an object without a pipeline
  all came before the scene.

## Run seams52-whole (24 Dec): what is still refused, by draws

ARM64, RAYS=0, street-day, about 100 s, binja main with 9f13331 and winmac-recorder 45cbbaa. Whole passes compared for the
first time (several colours, depth, stencil): 6,143 compared, 0 different. 4,534,761 draws in shadowed passes, 823,625
recorded, 3,711,136 refused:

| Refusal | Draws | Mostly at |
|---|---|---|
| mesh threadgroups counted in a record | 2,983,053 | +0x111c69d, +0x5215856, +0x36a176, +0x111c72d |
| rectangles counted in a record | 520,960 | +0x35dc036, +0x359cab6, +0x25ed533 |
| a record the host does not offer yet | 188,614 | +0x111c69d, +0x5215856 |
| rectangles whose pipeline reads vertex buffers | 12,105 | +0x125db4, +0x28e9392, +0x28f6eb2, +0x51791b4 |
| no target | 6,105 | +0x16ca5b9, +0x200bfc4, +0x28f73f7 |
| everything else | 6,409 | |

No draw is refused any more because its pipeline comes by a key.

# The scene's passes on the general gate, runs seams56-scene and seams57-scene (24 Dec 2026)

Tag `seams-scene-passes` in both repositories. seams56: two groups proved, 46.7% of the draw calls of the last window
ours, one pass different at +0x13a661 (open, see the README). seams57: nine groups proved, 11,396 passes compared,
0 different, 0 cut, 0 D3D12 entries, picture correct; of the last window of 131,072 draw calls 100,178 ours (76.4%), and
3,424 of 5,503 passes (62.2%).

## What is still the game's in seams57, by reason and place

| Reason | Passes | Places | Whose |
|---|---|---|---|
| the group of the pass is not proved | 85,842, and 3.2 million draw calls that go on in a pass left to the game | the largest part of what is left | the reasons below keep the groups from being proved |
| "the check cannot see" | 44 and 48 | +0xfe49ab, +0x156700e: not kept, no kernel for the format | A adds the kernels |
| the host gave no pipeline: it draws the pass itself | 3,786 | +0x1184b08: one draw a frame into one colour without depth. Read, not shown: most likely the host's sky pipeline with its ambient estimate (`WINMAC_AMBIENT=estimate` is the default of `tools/macos/play-main-mac.sh`), not a rectangle; an earlier elimination here stood on the switch being off and is withdrawn. If so the draw stands for a feature of WinMac that the title does not have (an estimate in place of what rays give) and belongs to the ray tracing part of the plan | open until the host names the reason |
| first draw refused: rectangles with counts in a record | (13,465 first draws refused in all) | +0x35dc036 (692,640 draws), +0x359cab6 (246,338), +0x25ed533 (46,176) | C's 3544638 with A's bridge part |
| first draw refused: rectangles whose pipeline reads vertex buffers | about 24,000, one draw each | +0x125db4, +0x51791b4, +0x124892, +0x2054e12, +0x28f6eb2, +0x28e9392, +0x328c6c2 | stay the game's: the exact way needs the shader side (`docs/todo.md`, Shaders) |
| first draw refused: a record after stages that write | | +0x25d1841, +0x5215856 (1,058,320 draws), +0x122dac1, +0x35d43de, +0x2622d4f, +0x15d72a7 | C |
| first draw refused: indices outside the buffer, no index buffer | 184 of 184; a third, and 115 | +0x28e294d; +0x4ade69 | our reading: the game's own index lists, corrected after this run (README) |
| a pass of no group: no target | one a frame each | +0x16ca5b9, +0x200bfc4, +0x28f73f7 | not a render pass of ours |
| a pass of no group: the first pipeline has a stage that writes | (28,054 with the row above) | +0x1b9efbb, +0x35ceeda, +0x35d43de, +0x5cb5b28 | C makes the host's fact exact: today it is true for every program that reads memory at a computed address |

## Run seams60-index (24 Dec): the game's own index lists read

90.8% of the draw calls and 68.5% of the passes of the last window ours, 12,588 compared, 0 different, 0 cut, nine groups.

| Place | Before (seams57 / seams58) | seams60 |
|---|---|---|
| +0x4ade69 | 2,082 of 5,900 shadowed passes not whole (indices outside the buffer, no index buffer) | 5,759 of 5,760 whole; 662 comparisons asked, every judged one equal, 92 with a target changed (73 from buffers, 19 from a record) |
| +0x28e294d | 184 of 184 refused | 174 of 174 whole; 75 compared equal, the game's pass changed nothing in any: not proved, stays the game's by the place rule |

Still refused: records after writing stages 54,967 draws (C), rectangles whose pipeline reads vertex buffers about 7,700,
no target 1,422, +0x1184b08 474.

## Runs seams61 to seams67 (24 Dec)

Standing camera unless said; "ours" is of the last window of 131,072 draw calls.

| Run | What was new | Draw calls / passes ours | Compared | Different |
|---|---|---|---|---|
| seams61-stores | C: whether a program writes, read from the game's code | 90.9% / 69.8% | 12,767 | 0 |
| seams62-places | the place rule | 88.8% / 68.6% | 16,393 at the end (13,660 when first read) | 0 |
| seams63-drive | a drive of 1.9 km; a test build ran beside the game in the first minute | (the window at the end is of the drive's end) | 17,791 | 4: +0x13a661 (1), +0x111c69d (2), +0x5215856 (1), all in the first minute while the camera stood; none while moving |
| seams64-load | 12 busy processes beside the game for 60 s | 91.2% / 75.0% | 14,204 | 0 |
| seams65-barriers | A, WinMac 0021: a pass of ours between two queue barriers with device visibility | 88.3% / 68.6% | 13,601 | 0 |
| seams66-inplace | C: what the host changes in place counted for each compared pass; a test build beside the game | | 10,825 | 1 at +0x111c69d (8 texels of a shadow map); the host's page map had not changed during that pass, so the page race is cleared for this one |
| seams67-gathered | the game's gathered barriers sent in front of draws of ours (0ffbe06); two test builds beside the game | 87.1% / 68.4% | 14,410 | 0 |

The different passes: five in all since seams56, at places whose second stage is a mesh pipeline fed by lists that
compute dispatches write, each time with other work loading the Mac. Ruled out so far: the host's fence signalled
early (C read it: one Metal queue, a signal is paid after the GPU has finished), the page race for seams66. Still
open: view slots the host writes in place at every ExecuteCommandLists, and whether the host's own pass, which
waits on fences alone, sees every earlier write (A's text in the README). Tag `seams-passes-behind-barriers` in
both repositories after seams67.
