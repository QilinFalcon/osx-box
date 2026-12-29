# Tools

Made by `node work/toolindex.js`. Run them from their own folder. Scripts without a comment are one-off probes.

## run/
| Script | What it does |
|---|---|
| abdry.js | <tag>: A/B summary for runs without GPU pass timing: frame time, GPU busy and idle share, submit time per side and scene (WINMAC_METAL_CPU_TIMES lines, only 5 s windows inside one side). |
| abstreet.luau | from street.luau; two busy downtown scenes, 165 s each, for WINMAC_AB runs. |
| absum.js | <tag>: sides A and B of a WINMAC_AB run, per scene: fps from the labelled frame lines, GPU ms a frame from 5 s windows that lie inside one side. |
| asynccost.js | <log with GPU times> <async log> <async frame>: GPU ms a frame of the programs the game puts on its async queues, measured in a run where they ran in line (WINMAC_METAL_GPU_TIMES on). |
| asynclists.js | <log> <frame>...: what the game runs on its async compute queues (runs with WINMAC_SUBRENDER_WORKERS=5): lists, commands, waits, programs, and the function that made each. |
| binseq.js | <log> <program name part> <frame>...: how the dispatches of one program family follow each other: count, what stands between them, and whether each has a barrier before it. |
| callsites.js | <frame>...: which game functions issue each GPU command, and which of them layer/sga_abi.rs does not cover (sga inlined into engine code). Return addresses in captures are image offset + the image base of that run, found from barriers_send. |
| car.luau | finds the nearest car by widening the search, sits the player in it and lets the game drive it for four scenes. Hot-loadable. |
| chains.js | Attributes each GPU command to a render pass: the nearest known record function in its call chain. |
| clearsab.js | <tag>: per frame and scene, the "metal clears by side" totals of a WINMAC_AB=WINMAC_METAL_CLEARS_WAIT run: how clears ran on side A and B. |
| costcheck.js | <clean log> <from> <to>: GPU ms per 5 s by program name, with programs, encoders per frame, and time left after taking off the cost of an empty encoder. |
| cputhreads.js | [seconds]: real CPU time per thread of the running game (ps -M twice), named with `sample`. Tells work from waiting. |
| cullcuts.js | <frame file>: every culling batch with the game pass that asked for it, and the draws until the next batch. |
| daynight.luau | same spot, 70 s at 12:30 then 70 s at 23:30, for GPU cost. |
| deadpass.js | Which render target loads and stores are useless? node deadpass.js <frame file>... |
| decal.luau | places decals at the player's feet for 25 s so a capture catches pass 45. Vectors are packed: x\|y in one cell, z in the next. |
| drawlever.js | Takes one capture at each setting and compares commands per pass. |
| drawlists.js | Live draw lists: for each view number, how many objects are in each of its lists. |
| drive.luau | goes to a parked car in the Keys, asks the shell to press the enter button ("drive: PRESS"), and lets the game's own driver drive it (three scenes), then scans around for interiors and visits up to four. |
| drive.sh | <tag> [model]: driving tour. Runs tour.sh and hands the car name to the spawner plugin when the script asks. |
| driver.sh | presses F whenever drive.luau asks for it. |
| dumpgraphs.js | Saves every live graph: jobs in list order with hash, function, condition, masks, followers, and parallel ranges. |
| empties.js | <log> <frame>...: indirect work that turned out empty (sizes read back after the GPU ran), per frame, compute and draws apart, top programs. Each capture holds two frames. |
| entries.js | <frame file>...: which game function issues each kind of list command (first return address of each command), to prove the hook list is complete. |
| findgraph.js | Finds job graphs: objects whose +0x40 is an array of nodes that point back at +0x80. Looks from the exe's globals, then one level deeper. |
| fly.luau | same camera flight every time. Copy it into vise/scripts to start; it runs once. |
| fly.sh | <tag> [workers]: launch with VISE, load the save, fly the fixed route, take pictures, stop. |
| fnprogs.js | <log> <frame> <function address>: programs and targets of every command that went through one game function. |
| front.sh | brings the game window to the front. |
| gbuf.js | <frame file>...: passes that reopen exactly the targets of the pass before with only meshlet culling between, and the bytes loaded and stored for that. |
| gputime.js | Alternates a setting and reads the emulator's own frame summaries. |
| ground.luau | is the flat ground caused by the script? Same place, first with the forced streaming point and camera, then without both, then back to the street. |
| groundprogs.js | <tag> <frame file...>: for every draw whose vertex/mesh/pixel program is terrain, the full program set and pass state lines before it. |
| hitches.js | <tag> [n]: longest frames in the 40 s of movement and what the recorder says about each. |
| indneed.js | <frame>...: how often the GPU must stop so that indirect dispatches see fresh arguments. "asked" = the game's barriers to the indirect-argument state (access 0x200) before the next indirect dispatch; "any" = after any barrier; "clamp" = runs of indirect dispatches, about what WinMac's clamp step stops for today. Each capture holds two frames. |
| indrule.js | <frame>...: GPU stops per frame under three rules for indirect dispatches. any = after any barrier; asked = after a barrier to access 0x200; safe = asked, or a barrier out of a write state that names the argument's own buffer. Also: uses that "asked" would run without a stop although their buffer left a write state since the last stop. |
| indstate.js | <frame>...: for every indirect dispatch, the state (access) the game last put its argument buffer in. "marked" = the last barrier naming that buffer leaves it readable as indirect arguments (access 0x200). Lists are read in capture order, so state carries between lists only as far as that order is the submit order. |
| joincost.js | <tag>: per frame cost of our joining of first-use notes (layer/first_use.rs) from data/<tag>.counts, medians of the 5 s windows on our side of the switch; and night frame, submit and idle over time. |
| launch.sh | Launches the recorder build of WinMac on a copy of the saves. |
| lever.js | Scales the draw distance reference and reports what the main view accepts, averaged over samples. |
| lightsteps.js | <tag> <frame>: lighting (0x1415B4AB0) commands grouped by numbered step: the last sga_BeginPass call placed before the call site in the code. |
| listkinds.js | [samples]: live entries of the per-view draw lists. Which kinds of object (method table, key function, type byte) go to which list. |
| listlive.js | [view] [samples]: live contents of the lists of one view: count, object types, draw group (bits 33-36 of the draw word), pass mask of the drawable. |
| listtypes.js | [view]: per live list: object types (+0x138), drawable shape kind (+0x30), pass bits (+0x34) and group (+0x96 low 4), with counts. |
| loadtest.sh | <tag> [workers]: one clean launch, loads the save, waits, stops. Results: bench-logs/<tag>.log |
| lodlever.js | Alternates the per-level distance scales and counts what the main camera sees and draws. |
| menu.sh | <action> [row]: drives the VISE menu through its local control port. menu.sh state prints the menu. Actions: open close up down left right select back run. |
| mkroute.js | writes route.luau from a recorded route file (points driven by the user, so all on a road). |
| next.sh | After the running set: own-copy formats on a quiet machine, then two flights with WinMac's disk store (fill, use). |
| night.luau | night on foot, then decals on the ground at the player, to make passes 19 and 45 run. |
| nopass.js | <tag> <frame>: commands with no known pass, by program and by the nearest functions in their call chain. |
| passcost-uses.js | Adds to uses[programs][pass id]: compute dispatches by program, and render passes by the first programs drawn after a change of targets. |
| passcost.js | <tag> <from ISO> <to ISO> <frame file>...: GPU time per game pass, from a run with TIMES=2. |
| passgaps.js | What stands between two render passes that use the same targets? node passgaps.js <frame file>... |
| passlist.js | <frame file>...: commands per game pass (pass function in the call chain), and which known passes never appear. |
| passprogs.js | <tag> <frame> <pass ids,comma>: program names used by each pass, with draw/dispatch counts, in first-use order. |
| passtable.js | One row per pass in frame order: commands, busiest shaders, targets, and the inner functions that issue the draws. |
| passus.js | <tag> [regex]: microseconds a render pass, by the first pipeline of the pass (a ceiling for what opening, loading and storing cost). |
| probe.js | const {read,write}=require('./probe.js'): live memory of the running game. Several reads in one request come from nearly the same moment. |
| progcost.js | <tag> <from ISO> <to ISO> [rows], HASH=1 for exact programs: GPU time per program from a run with TIMES=2, as the median over 5 s windows (one stall does not count), and the share of all. TIMES=2 gives each program its own encoder, which slows the frame, so read shares, not ms. |
| progcount.js | <tag> <folder> <regex>: draws or dispatches per capture made with programs whose name matches. |
| queue-cost.sh | waits for the running native run, then natcost (native, GPU time per program) and ros1 (Rosetta, same tool as nat1). |
| queue-depth.sh | after run async1, the present depth A/B (1 against 2) and its control, one after the other. |
| queue-native.sh | the same downtown street on the native ARM64 build and then on Rosetta, same tool, no tracing, no GPU timing. |
| queue-prio.sh | after the running run: prio1 (native, encoding thread's importance 0 against 31), standin1 (native, layer/standin.rs hooks and counts), ros1 (Rosetta twin of nat1). |
| queue8.js | the draw objects queued for pass 8, by class table, with the flag that lets pass 8 draw them. |
| quiet.js | <dir> [step]: which of the quiet passes record any command, over every step-th frame of a folder. |
| rayhits.js | <log> <frame>...: per ray program, indirect dispatches in the frames, how many were empty, and thread groups run (sizes read back when the GPU work finished). |
| rays.js | <frame>: call chain (functions) of every ray structure build, copy and rehydrate, and the pass of the commands next to it in the same list. |
| resolvecost.js | <tag> <scene> [regex]: GPU time of the encoders that START with a program whose name matches (default the ray hit materials), from a run with TIMES=1 (whole runs of dispatches stay in one encoder) or TIMES=2 (one encoder per program). Medians over 5 s windows, and per frame. |
| route.luau | (made by mkroute.js): moves the player and the camera along a route the user drove, at car speed. Four scenes. |
| showpass.js | <log> <frame> <pass>: every command whose call chain holds the pass function, with its program names, targets and where in the chain the pass sits. |
| spawncar.sh | once the player exists, spawns a car with the VISE menu's spawner and gets in, until wander.luau reports a car. |
| spot.sh | <tag>: day and night in the busy downtown street (150 s each), driven by run/scenemod instead of VISE, so it also works on the native ARM64 build (ARM=1), where VISE hangs. Read with `node abdry.js <tag>`. |
| standin.js | <tag> <unix from> <unix to>: median sga calls per frame from layer/standin.rs counts (frame = slot 37 of the graphics table, called once a frame). |
| statecheck.js | <frame>...: checks the state table of layer/sga_abi.h against captures: each side (sync + access) of every enhanced barrier must be a state of the table, and before == after only for state 5 (rule 1 of the barrier builder). |
| steps.js | <tag> <frame> <fn>: programs used by one record function, grouped by the direct call made from it (nearest child function in the chain), in order of first use. |
| stop.sh | Stops this recorder's game. Asks only once and never forces: a game stuck on the GPU cannot be killed cleanly. |
| street.luau | busy city streets at positions the user saved and verified (scene files spot2 and ocean-drive). 90 s per scene. |
| substeps.js | substeps <capture> <record function>: the functions a pass calls directly, in order, with what each records per frame. |
| tablerate.js | <tag>: descriptor tables and entries per frame in each scene of a stand-in run (own_table counts, only the 5 s steps where our code answered). |
| taxi.luau | stands at the downtown junction (spot2), asks for a car from the spawner plugin (run/spawner), lets the game drive it, marks four 45 s scenes. |
| texclasses.js | Live: every streamed texture record by format, size and level count. |
| threadtop.js | <sample file> <thread name>: where one thread of a macOS `sample` report spends its samples: by own function (leaf) and by the first few levels. |
| toldab.js | <tag>: descriptor slots a frame the layer was told of, while our code (A) or the title's (B) answered. Both sides must be alike, else our table writes are not reported. |
| tour.luau | one scene every 45 s. Weather, hour, place, camera height and pitch are fixed per scene. |
| tour.sh | <tag> [script]: launch with VISE, run a scene script, take a picture near the end of each scene, note scene start times, stop. |
| tourpasses.js | <tag> <frames folder>: commands per pass for the last capture of each scene. Scene times from data/<tag>.scenes. |
| up.sh | <log>: waits (under two minutes) for the game window or a build error. |
| usageab.sh | <switch> <value a> <value b> <tag>: a switch that only counts at start: four whole runs a, b, b, a (spot.sh each), results with abdry.js. About 30 minutes. |
| variants.js | <log>...: render pipelines made in a run (needs WINMAC_METAL_GPU_TIMES on), and how many repeat shaders already built. A repeat = a variant the game would have derived on the console. |
| views.js | Prints every live view: switches, masks, camera, distance scale and its sub-entries. |
| visstate.js | Live: per view, its test flags (+0x708); per world chunk, how many objects carry an occupancy grid. |
| waits.js | <tag...>: read waiting times per run, weighted by reads, from the "read waits" lines. |
| wander.luau | once the player sits in a car (spawned with the VISE menu), lets the game drive it and marks four 40 s scenes. |
| warmpair.sh | <tag> [threads only for scene]: one spot.sh run (day and night street) with real CPU time per thread (cputhreads.js, 8 s, up to 3 tries) and the load of the whole Mac, taken twice in the night scene: 60 s and 115 s in. Output data/<tag>.threads. No stand-in, no tracing. |
| whoran.js | <function addresses, comma separated> <frame file>...: commands per frame whose call chain passes through each function. |
| win.js | <tag>: per scene, the UTC window from 42 s after the scene starts (picture taken at 36 s) to 2 s before it ends, frame rate, GPU ms, and the captures inside it. |
| window.js | <tag...>: read waits during the 40 s of movement only. Start time = shot-<tag>-1.png minus 12 s (fly.sh), so good to about 1 s. |
| world.js | The world list: how many objects of each kind, group and sub-kind, and how large the per-view result lists are. |
| world.sh | <tag> [workers]: launch, load the save, leave the game running. |

## work/
| Script | What it does |
|---|---|
| arch.cpp | After "mov R,[X+0x20]" (object -> definition), which offsets of R are read within the next 48 bytes, split by float / integer / write. |
| bn.js | Binary Ninja's local server. The token stays in its settings file and is never printed. |
| callers.cpp | callers <addr...> : functions that call each address, with how many of the given addresses each one calls |
| callers.js | <addr>: direct calls and jumps to an address, with the function they are in. |
| calls.js | <addr> [max]: absolute targets of the direct calls and jumps out of a function, in order. |
| camel.cpp | PascalCase joaat cracker. pc <hashes> <vocab: word weight> <maxwords> <budget millions> <prefix,prefix,...> |
| cluster.js | cluster <lo> <hi>: functions that touch globals in a range, with how often, and shaders or strings they mention. |
| coverage.js | for every function of layer/sga_abi.h, the sections of docs/graphics-interface/layer-spec.md that name its address. Few sections = badly described. |
| dc.js | <addr...>: decompile into pc/ and print, trimmed. -q: only fetch. |
| defread.js | functions that load [obj+0x20] and then read the given definition offset soon after, as float or int |
| directcalls.js | <address>...: functions with a direct call or jump (E8, E9) to an address, from the original exe. |
| dis.sh | <address> [bytes]: disassembles the game exe at an address with the real addresses shown. |
| disp32.js | <hex displacement>...: every .text place holding that 32-bit value, with its function start (via fn.js). |
| disprefs.js | <address>...: instructions that address a table as image base + 32-bit offset, with their function. |
| early.js | First conditions in each step that end it early, with the globals and check functions they read. |
| ecs.cpp | Lists component lookup functions. Typed: checks one object type and reads a fixed column. Any-type: uses the per-type column map. |
| fix26.js | # 29. Scene tour: commands per pass in nine scenes, and passes named by it |
| fix31.js | ## Lighting (0x1415B4AB0) step by step [C for programs and order, words are mine] |
| getters.cpp | Counts calls whose argument was just loaded from [entity+0x9c], grouped by callee. |
| gpuva.js | who calls resource->GetGPUVirtualAddress: ID3D12Resource slot 11 (+0x58) |
| guards.js | guards <function> [stepsfile]: conditions (by indentation) around each step call, and the small check functions they use. |
| hashname.js | <hash>...: names whose one-at-a-time hash is one of these, from the exe's strings and the files given in NAMES. |
| ifdump.js | <first> <last> [G\|A]: disassembly of the context interface slots, padding and prologue noise removed. |
| imports.js | <text>: imported functions (name, address of the pointer in .rdata) whose DLL or name contains the text. |
| jobs.js | Every job registered with 0x141C86590: name hash, function run, extra functions, creator. Walks each creator's code once, tracking lea/mov of registers. |
| known.js | Well-known RAGE field names, accepted only when their exact hash exists in this exe. |
| leas.js | <address>...: instructions that take a fixed address (lea), with their function. |
| listcalls.js | every caller of the list drawer 0x144FF4760: the list expression (offset/0x30 = list number), and the passes that reach it. |
| listpass.js | for each render pass function (depth 2), which list numbers of the phase (+0x210 + 0x30*n) it touches. |
| listrules.js | <filler fn>: every draw list the filler can append to (list n has its capacity at 0x20+0x30n of the view) and the if-tests around each append. |
| listuse.js | <list numbers,comma>: functions that touch the draw list table (directly, or are callers/callees of the known list users) and mention the offset of a given list. |
| lookups.js | <shader cache folder>: how many translated programs read memory by address (WinMac entry format VSH2). Read-only. |
| lower.cpp | PascalCase joaat cracker. pc <hashes> <vocab: word weight> <maxwords> <budget millions> <prefix,prefix,...> |
| merge.js | Adds camelCase names to the field list; hashes that already have a name keep it unless the new one is a single word. |
| mid.cpp | mid <hashes> <small words> <big words> : <prefix><middle>component with a middle of one big word, or up to two small words (three from the top 400) |
| offs.cpp | offs <disp,disp,...> : functions that read all these offsets from one register |
| pairs.cpp | functions with: vmovss a(%x),%xmm  ... vmovss %xmm, b(%y)  within 40 bytes |
| passes.js | Every pass queued with 0x144FF02E0: number, recording function, guard just before it, and the phase object's virtual table that owns the queueing function. |
| passnames.js | <pass fn...>: named strings reachable from a pass: in its call tree (depth 3) and in the functions that create the globals it reads. |
| patched.js | <file.patched> [name or address...]: what WinMac changed in the title's code (written by layer/standin.rs), by kind; and every change inside the functions of layer/sga_abi.rs (hooks), with their real ends. |
| pickt.js | picks a 1024x1024 BC7 sRGB one-slice streamed texture and prints where its bytes are |
| pools.cpp | Pools: name hash and default count passed to the config lookup, then element size and the global that keeps the pool. Also component column -> pool. |
| prologue.js | for every direct function in layer/sga_abi.h, how many whole instructions cover a 5-byte jump, and whether they can be moved (no rip-relative access, no branch). |
| reachjs.js | Static call graph from .text: exports calls(fn) -> list of direct callees, find(addr). |
| readers.js | <address>...: instructions that load from a fixed address (8, 4 or 1 bytes, integer or float), with their function. |
| reads.cpp | reads f:38,f:64,d:78,... <min> : functions that load these fields from one base register. f = float load, d = integer load. Marks virtual functions. |
| rip.js | <address...>: every instruction operand in .text that points at the address (reads too). Prints function start. |
| seps.cpp | include <cstdio> |
| setters.cpp | Component descriptors: functions that store a pool address for one global component slot, the vtables holding them, and the small getters beside them. |
| sgaheader.js | writes layer/sga_abi.h, everything a direct layer needs to hook and read, taken from the exe (slot tables, states, code hashes) and docs/graphics-interface/layer-spec.md (slot meanings). |
| slotcall.js | slotcall <hexoffset...>: functions with an indirect call through that table offset |
| slotguards.js | compiler shortcuts ("if the table entry is the expected sga function, run an inlined copy"). Counts lea [rip] of every slot function per slot, then tests each inlined command seen in run/data/callsites.txt: does its function hold a guard for slot 44 (dispatch)? |
| states.js | every sga resource state -> sync, access, layout, read from the jump tables of 0x144E3A780, 0x144E3A820 and 0x144DBFFB0. |
| tailsites.js | for every command in run/data/callsites.txt whose caller the header does not cover: which function does the call instruction right before the return address go to? A covered target means the caller only looks like the source, because that function ends with a jump into D3D12. |
| texlist.js | writes list.tsv: one-slice streamed textures, spread over formats, for the untile tool |
| toolindex.js | writes docs/tools.md, one line per script of run/ and work/, from the comment at its top. |
| up.js | up <addr> [levels]: direct callers, then code that takes the address, upward until nothing is left. |
| viewsets.js | For each function that uses the view pool: constants written to the view fields that matter, and globals the view pointer is stored in. |
| w20.js | # 20. Open |
| w21.js | ## 21.1 The file format, decoded and proven [C] |
| w22.js | ## 21.3 What to drop in our own layer |
| whoreach.js | <fn...>: render passes that reach a function by direct calls (depth 6), its direct callers up to 3 levels, and shader or resource names in it. |

Without a comment: run/accepted.js, run/cmp.js, run/dist.js, run/lever2.js, run/lists.js, run/lod2.js, run/node.js, run/patch.js, run/phaselist.js, run/rtlever.js, run/rtlod.js, run/rtscenes.js, work/fix24.js, work/fix24b.js, work/fix24c.js, work/fix24d.js, work/fix24e.js, work/fix25.js, work/fix25b.js, work/fix27.js, work/fix28.js, work/fix29.js, work/fix30.js, work/fn.js, work/gpujobs.js, work/mem.js, work/mem2.js, work/mem3.js, work/missing.js, work/new-bound.rs, work/phases.js, work/pick.js, work/vocab2.js, work/w18.js, work/w23.js, work/w24.js
