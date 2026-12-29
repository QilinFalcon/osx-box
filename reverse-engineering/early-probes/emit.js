const fs=require('fs');const rd=f=>fs.readFileSync(f,'utf8').trim().split('\n');const n={},src={};for(const l of rd('sysnames.tsv')){const [h,x]=l.split('\t');n[h]=x;src[h]=1}
for(const l of rd('skhits2.txt')){const [h,k,x]=l.split(' ');if(!n[h]&&!/compute|_s$|persistence_modifier/.test(x)){n[h]=x.replace(/_/g,'');src[h]=2}}
const rows=rd('skeleton.tsv').map(l=>l.split('\t'));const all=[...new Set(rows.map(r=>r[5]))];const named=all.filter(h=>n[h]);
const shared={};for(const r of rows)(shared[r[4]]??=new Set).add(r[5]);
const kind=r=>({'init':'init','shutdown?':'shutdown','update1':'update1','update2':'update2'})[r[1]];const bn=[];const used=new Set;
for(const r of rows)if(n[r[5]]&&/^14/.test(r[4])&&shared[r[4]].size===1){const nm='sys_'+n[r[5]]+'_'+kind(r).replace(/\d/,'');if(!used.has(r[4])){used.add(r[4]);let u=nm,i=2;while(bn.some(b=>b[1]===u))u=nm+'_'+i++;bn.push([r[4],u])}}
bn.push(['14589f0e0','skeleton_register_all'],['141bb1cf0','skeleton_register_init'],['141bb1c30','skeleton_register_shutdown'],['141bb1b00','skeleton_register_update'],['141bb1b60','skeleton_begin_update_group'],['14589f3d0','skeleton_end_update_group'],['141bb1bd0','skeleton_add_dependency'],['141ad0fd0','sys_create_thread'],['141ad0ef0','sys_create_thread_on_core'],['142215ea0','sys_thread_entry'],['140812620','game_main_frame'],['1453ebfe0','game_app_phase_switch'],['140813660','game_set_app_phase'],['1421b6ca0','game_update'],['141d83960','game_state_machine_step'],['141ac7760','game_set_state'],['1454267a0','skeleton_run_updates'],['142225870','skeleton_run_init'],['1421b7680','game_load_world_maybe'],['1421b77c0','game_start_session_maybe'],['1421b8960','game_start_systems'],['1423cf6a0','game_sync_render_thread_maybe']);
fs.writeFileSync('names-sys.tsv',bn.map(b=>b.join('\t')).join('\n')+'\n');
const col=(h,k)=>[...new Set(rows.filter(r=>r[5]===h&&kind(r).startsWith(k)).map(r=>r[4]))].join(' ')||'';
const B='/Users/you/Downloads/gta6-ports/binja/';const tbl=l=>l.map(h=>`| ${h} | ${n[h]||''} | ${col(h,'init')} | ${col(h,'shutdown')} | ${col(h,'update')} |`).join('\n');
const upd=f=>{let d=0;return rows.filter(r=>r[0]===f).map((r,i)=>`${i+1}. ${n[r[5]]||r[5]}${r[4]==='(group)'?' (group)':' 0x'+r[4]}`).join('\n')};
fs.writeFileSync(B+'ENGINE-MAP.md',`# Engine map

Draft 4, 2026-12-23. Sources: the exe in Binary Ninja, and recorded runs. [C] confirmed, [L] likely.
The build has no class names left. Names here are cracked from hashes (joaat, lowercase), so capitals are lost: ccovermanager = CCoverManager.
Expect about 5 of the ${named.length} system names to be coincidences. A function's behaviour should confirm a name before you rely on it.

## 1. Boot
- Entry 0x1456A1EC8, C runtime start 0x1456A1D54. [C]
- 0x14221EDC0 sets up platform and base services. [L]
- Graphics startup 0x142478440, reached from 0x1419F4DF0. [C]

## 1b. Main loop
0x1453EBFE0 is the app's phase switch. Phase 1 calls 0x14081B200, phase 2 calls 0x14081B270 (start all systems), phase 3 calls 0x140812620 once per frame. Setting the next phase: 0x140813660. [C]

One frame, 0x140812620, in order:
1. 0x142361910, 0x142246930: start of frame.
2. 0x1423C1540: store the frame start time (ring of 5). [C]
3. 0x1421B6CA0: **the game update**. [C]
   - 0x141D83960 steps the game state machine.
   - 0x1454267A0(registry, 1) runs update list 1.
   - 0x1428BC4A0, then 0x1454267A0(registry, 2) runs update list 2.
   - 0x1407B5A80, 0x1406C5350, 0x142622120, 0x140B3E560: work after the lists.
4. 0x1423CB230, then 0x1423CF6A0(1): wait for the render thread and hand the frame over. [L]
5. 0x1423C1660: store how long that wait took. [C]
6. 0x1422264D0, 0x142434490, 0x1421C2E60, then exit checks. 0x142434490 runs only when 0x1497DFE50 is 1.
7. 0x1423C15D0, 0x142246970, 0x1409EF0E0: end of frame.

Game state machine: state at 0x1498F828C, set by 0x141AC7760. It repeats within one frame until the state stops changing. [C]

| State | Function | What it does |
|---|---|---|
| 0, 10 | none | Running normally |
| 1 | 0x14582A8D0 | Goes to 3 |
| 2 | 0x1421B7060 | Goes to 1 |
| 3 | 0x1421B7070 | Waits on startup loads (up to 60 s for the last one), then 4 |
| 4, 5, 6 | 0x1421B71A0, 0x1421B71E0, 0x1421B7200 | Startup steps |
| 7, 8 | 0x1421B7240 | Load the world (modes 4, 8), start the session (16, 32), then 0 |
| 9 | 0x1421B7300 | Goes to 10 |
| 11, 12 | 0x1421B7310, 0x1421B7430 | Wait on a condition, then 0 (11 can go to 12) |
| 13 | 0x1421B7530 | Load the world only, then 0 or 16 |
| 14 | 0x1421B7620 | Tear down, load the world, start the session, then 0 |
| 16 | 0x1421B7670 | Goes to 0 |

## 2. System registry
Every game system is registered by hash in one place, 0x14589F0E0. [C]

| Function | Role |
|---|---|
| 0x141BB1CF0(function, hash, flag) | Register an init function |
| 0x141BB1BD0(entry, hash, mode) | Make one init wait for another |
| 0x141BB1C30(function, hash) | Second function per system, most likely shutdown [L] |
| 0x141BB1B00(function, hash) | Register an update function |
| 0x141BB1B60(hash) / 0x14589F3D0 | Open / close an update group |

- Run by 0x142225870(registry, mode). Each system's function is called with the mode number. [C]

| Mode | When it runs | Runner |
|---|---|---|
| 2 | App start | 0x1421B8960 |
| 4, then 8 | Loading the world; state goes to 1 | 0x1421B7680 |
| 16, then 32 | Starting a session; state goes to 2 | 0x1421B77C0 |

- State number 0x1471275B8. The first script update runs at the end of the session start (0x140B1AE10, cTheScripts). [C]
- "World" and "session" are my words for what these runners do. [L]
- The registration code also has four stages per mode, which order the work. The second list has its own modes 1, 4, 8. [C]
- ${rows.length} entries, ${all.length} systems, ${named.length} named (${Math.round(100*named.length/all.length)}%).

## 3. Update order
First list (0x14589F120):
${upd('14589f120')}

Second list (0x14589F200):
${upd('14589f200')}

## 4. Threads
All made by 0x141AD0FD0(function, argument, stack, priority, nameHash). The hash also looks up priority and core settings in a loaded table (0x141B67CD0). [C]

| Hash | Name | Thread function | Notes |
|---|---|---|---|
| 08ee0c0f | render | 1423cefb0 | [C] name is a single word |
| ee295129 | | 142481e90 | GPU submission [C] |
| 94ec3de8 | mediadecoderthread | 1433a45c0 | uses Media Foundation [C] |
| cbdef60f | resourceplacementthread | 142592c50 | [L] |
| 25ab0b59 | nettaskworker | 1441eb4f0 | [L] |
| e293d4e0 | ainavdispatchthread | 145b6bf10 | [L] |
| by core | | 1425785c0 | aiNavThread workers, name string in exe [C] |
| 6ca5d587 | | 1441f18b0 | waits on sockets [C] |
| 0aaf0c57 | | 141e95040 | time critical, likely audio mixing [L] |
| 9c05fa82 | | 1443adc40 | time critical, likely audio mixing [L] |
| f235b049 | | 141da8740 | time critical, same audio object [L] |
| none | | 142215a60 | time critical timer |
| none | | 1428c70a0 | beside the DirectStorage code, likely streaming [L] |
| none | | 14221c1f0 | job workers, one per slot [L] |
| ec9fe6d3, e2a9721d, 4dae2c6c, e191d9f7, cdcf5f59, c2236321 | | 142a8b060, 142a8b700, 1425a56f0, 143da3d60, 1443b1350, 1441ec190 | not identified |

## 5. Systems
### Named
| Hash | Name | Init | Shutdown | Update |
|---|---|---|---|---|
${tbl(named.sort((a,b)=>n[a]<n[b]?-1:1))}

### Names confirmed by the files each system loads
| System | File |
|---|---|
| water | common:/data/watertune.xml |
| cstreaming | platformcrc:/data/streaming |
| lightemittersystem | platform:/data/lighting/meshlightemitters |
| lights | platform:/data/lighting/GoboIntensityMultipliers |
| lightpopulation | platform:/data/lighting/cameraLight |
| cdeeplinkprocessor | platform:/data/deeplinks/DeepLinkTypeParserData |
| cvisualeffects | platform:/data/effects/ptxCurlNoiseVectors |
| crenderer, postfx | platform:/shaders/v2 |

Unnamed systems with a clue: 1ee0812b loads particle data and shaders; e782a671 loads cover tuning; 124794d9 reaches the facial clip sets; fc9e83f2 reaches the animal physics data.

### Not named yet
| Hash | Name | Init | Shutdown | Update |
|---|---|---|---|---|
${tbl(all.filter(h=>!n[h]))}

## 6. Hidden strings
Many strings are stored scrambled: each byte is offset by a key that counts down, and is decoded just before use. A scan found 590 such loops and
decoded about 200 distinct strings. They label functions, listed in engine-labels.tsv (function, string). Some start late, so the first letters can be missing.
URLs with access tokens are left out on purpose.

${rd('labels.tsv').map(l=>l.split('\t')).filter(x=>/[Tt]un|Tasks|Manager|Events|Analysis|Component|Evaluator|Scanner|Conductor|Intell|Personality|Formation|Targett/.test(x[1])).sort((a,b)=>a[1]<b[1]?-1:1).filter((x,i,a)=>!i||a[i-1][1]!==x[1]).map(x=>'- '+x[1]+' 0x'+x[0]).join('\n')}
## 7. Data structures
The exe carries descriptors for the structures it can load from data files. [C]
- game-structs.h: 15,693 structures, 72,003 fields with offset, type and size. About 35% of fields and 766 structures are named.
- game-enums.h: 2,421 enums, 33,745 values. About 13% named.
- Not included: structures that exist only in code, with no descriptor.
- Name spelling matters here: joaat of the exact PascalCase name. System, thread and pass names use lowercase.
- Structure prefixes seen: C, rage__fw, none. Enum types start with e.

Layout of a descriptor at S: +0x08 pointer P to the member block, +0x10 name hash, +0x14 size, +0x1A field offsets (u32 each).
Member block P: +1 count (u16), +3 record positions (u16 each). Name hash of a field is at P + 0x18 + position, then type (u8), subtype (u8).
The type codes were checked against the spacing between fields: 21,526 of 22,748 floats take 4 bytes, for example.
`);console.log(named.length,all.length,bn.length)
