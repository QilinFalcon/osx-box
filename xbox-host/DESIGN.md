# The host

What stands around the game so that it runs on macOS: it starts the executable and answers
the Xbox's system. It is written from the game's own code, public documentation and headers, and
what Wine is seen to do. Since 25 December 2026 it is also written from WinMac's source, which is
under the GPL: its shader translation stays as it is, and these parts are rewritten from it in our
modules:

- `src/start/picture.rs`: which places of the game decide the size of the picture and the
  upscaler. What is written there is ours: it changes one instruction, one entry of a table, one
  call and one stop; WinMac's guard for a division is left out, as our answer is never 0.
- `src/start/world.rs` (the time for the map, the densities), `src/start/drawn_things.rs` (the
  table of drawn things), `src/audio/sound_thread.rs` with `native/src/keep_time.rs` (the
  mixer's sleep and its time), `ahead/src/shader_database.rs` (the form of the shader archive).
- `src/input/places.rs`, `src/input/player.rs`, `src/input/camera.rs`, `src/start/controls.rs`
  (what the player does, the mouse as the camera) and the times and buttons in
  `src/input/steering.rs` and `vehicles.rs`.
- `src/prompts/` and `src/start/prompts.rs` (the keys in the game's prompts): the numbers of the
  pictures, the form of the redrawn movie and its classes, the drawings and the two places where
  the game asks. Ours: the keys are found by asking the steering, one copy of the movie holds all
  looks, and a look for driving, flying and the map each.

All that changes the game's code runs behind the layer's start: the layer finds the game's
functions by their instructions, as they were built.

Marks: **[image]** read in the game's code; **[guess]** a name or meaning not proved yet;
**[test]** to be shown by a test before we build on it. Addresses here are evidence for a
reader. None goes into code.

## The main decision: Wine loads the game

The executable is a plain x86-64 program: import table, relocations, one TLS callback list,
exception table, no resources [image]. Mapping, relocating, binding, TLS and exception tables
are what Wine's loader does for every program, so we write no loader of our own.

- The missing Xbox modules are files of ours that Wine finds by name. Each holds only
  forwards into one library, `host.dll`, where all code and all state is.
- `host.dll` puts one detour at the entry point named in the image's header. When it is
  reached, all imports are bound and no code of the game's `main` has run. There the layer
  (`seams`) is installed; then the entry gets its bytes back and runs.
- The process is then the game's own: module handle, file name and command line are right
  without any help.

**Proved** under Wine for ARM64 with a small x86-64 program in the game's place
(`trial/run.sh`):

- *The base.* The game's executable allows any address, and Wine then takes another one
  than `0x140000000`. The launcher therefore starts a copy that differs in that one bit
  (`DYNAMIC_BASE`) and lies in our run folder; on APFS it takes no room. The original is only
  read. The copy lies at its base.
- *Before the first code.* The game has two TLS callbacks [image]. At the start of the process
  both return at once. At the start of a thread the first one clears that thread's variables,
  reads the clock and notes destructors, with the C heap alone. So nothing the host answers is
  called before the entry point. The game reads its thread variables without its index, as
  index 0: Wine gives the program that one.
- *Finding the modules.* They lie in `system32` of our own prefix, `host.dll` also in the
  folder `WINEDLLPATH` names, beside its macOS half `host.so`. `GameInput` needs an override,
  since Wine has one of its own. The game's folder is the current one, so its own libraries
  (Bink, libHttpClient, the C++ runtime) are found there. Nothing is written into it.
- *x86-64 code calling arm64ec code* and back: calls by import, by number, through forwards
  and through a detour. The names that begin with `api-ms-win` or `ext-ms-win` are Wine's own to
  resolve: a file of ours by such a name is not used (seen once, by hand).
- *Protections.* Code pages are made writable for the write and get their rights back; the
  image runs on. Exceptions in the program are caught by its own tables.

## What the game asks for

Counted in the image: 68 import modules. Wine answers the plain Windows and C runtime ones.

| Asked for | How much | Seen at | Who answers |
|---|---|---|---|
| kernel, C and C++ runtime, `bcrypt`, `WS2_32`, `WINHTTP`, `ADVAPI32` | 48 modules | | Wine |
| `ext-ms-win-rtcore-ntuser-*` (window and messages) | 7 | 142478440, 1424846d0 | Wine, which knows the names |
| `MFPlat`, `MFReadWrite` (media streams) | 7 | 1433a41d0, 1433a4c80 | Wine **[test]** |
| `api-ms-win-core-psm-appnotify` (suspend, constrained) | 4 | 141d10a30, 1455f6360 | Wine, which refuses; both places in the game go on without a notice |
| `xmem` | 12 | 141e1cf60, 141e86440, 141e6c110, 1422163d0, 140f2c470 | `memory` |
| `XCRDAPI`: `DStorageGetFactory`, then factory, file, queue and status objects | 1 | 141d8e4d0; methods used at 1428c8be0, 1428c9460, 1428c9cd0 | `files` |
| `xgameruntime.dll`, loaded at run time; one door, `QueryApiImpl`, to 18 interfaces | 161 methods | see below | `runtime` |
| `GameInput` | 1, then its object | 1459258a0, 14439e080 | `input` |
| `AcpHal` 9, `xapu` 5, `chad` 5 (the console's audio processor) | 19 | 1443aec40, 1400785d0, 140048390 | `audio` |
| `MMDeviceEnumerator` through COM (sound output) | 1 | 1443aea20 | Wine |
| `Bink2Scarlett` | 23 | 14442ea70, 1402ef0e0, 1415e3c10 | the game's own library, which lies in its folder |
| `libHttpClient.GDK` (Xbox services inside the game) | 38 | 1455ea1b0 | the game's own library; what it asks of the runtime and of `WINHTTP` is answered as offline |
| `d3d12_xs` 3, `XboxBvhBuilder` 7, `amd_fidelityfx_loader_xbox` 4 | 14 | 142478440, 1428ef1d0 | the layer, bound by `graphics`; the last two lie in the game's folder as well, and ours are found first |
| `xg_xs` (layout of textures) | 2 | 1403441f0, 144ecc940 | the host, from the layout `seams` knows |

The runtime's interfaces, by what their callers do:

| Interface id starts | Methods | What |
|---|---|---|
| 073b7dcb | 18 | task queues and asynchronous calls (public in libHttpClient's `XTaskQueue`, `XAsync`) |
| 01acd177, cef4fac0 | 21 | users, sign-in, privileges |
| b09d803c, 2d42fea5 | 44 | the store |
| 1bfff3af | 20 | game saves |
| 0b9d556e | 18 | [guess] installed packages and chunks |
| bf2346b2 | 10 | network state, security of an address, preferred port |
| d722b373 | 10 | [guess] capture or activity |
| eaf669df | 5 | the system's own panels: text entry, player card |
| 1861cf2e, b884675d | 4 | console id, sandbox, device type |
| the other seven | 11 | [guess] display, launch, title id, errors, local storage |

`XErrorReport`, `InitializeApiImpl*` and `UninitializeApiImpl` are found by name as well
(1455e2a70). No XAudio2 is used: sound is mixed for the audio processor.

### Memory, as the game uses it [image]

- `XMemVirtualAlloc(address, bytes, kind, attributes, protection)`: reserve and commit in one
  call, or reserve alone and map pages later. Pages of 64 KiB (`0x20400000`), the graphics
  protections of the public `winnt.h` (`0x400` to `0x20000`).
- One reservation is split into five with `VirtualFree(release | keep placeholder)` and each
  part is taken again with "replace placeholder" (141e86440).
- `XMemAllocatePhysicalPages(kind, &count, pages)`: one word a page. The game packs bits 4 to
  24 of it into 21 bits and shifts them back (141e6c110), so a page's word is its number
  times 16 and must stay below 2^25.
- `XMemMapPhysicalPages(address, count, pages)`; no list means "unmap". `...Scatter` takes one
  address for each page. The same page may be mapped at several addresses.
- Statistics are asked for selectors `0x2000000A` and `0x20000001`; the game reads the first
  two words as limit and use, and two halves at `+0x48`, `+0x4c`.

## Modules

    launcher (macOS)   starts Wine with the game's copy, our files, the converter's path
    trial (Windows)    stands in the game's place and checks what the host answers
    host.dll
      start            the order of the start: reports, memory, layer, pipelines, then the game; its end
      refusals         what is not done, by name and counted; one place, one report
      instructions     those of the console's processor the emulator does not know, replaced
                       before the game runs
      memory           reservations, commits, physical pages; tells the layer
      runtime          the door to xgameruntime: tasks, users, system, store, packages, network state
      files            DirectStorage requests: order | reading | unpacking, three separate parts
      graphics         the graphics modules bound to the layer; layouts of textures; the
                       upscaler's small questions
      shader_conversion  the game's pipeline description to what the layer makes Metal of
      saves            the user's containers, one file each
      calls            the record of the game's calls into the host
      input            keys, mouse and the Mac's controllers, as the one controller of the
                       game's input object
      audio            the sound hardware's memory, speech, waves
      settings         what the launcher says, read in one place
      native           the one way into the macOS half
    host_native (macOS)  the same pages at two addresses, controllers, the way to the converters
    host-converter (macOS)  a process with Apple's converter
    xma                the frame decoder of XMA2, not ours
    kept               the shader translation, the one part of WinMac that stays (GPL)
    profiles           the table of the programs that are translated with an option of their own

Dependencies go one way: `start` knows every module; every module may use `refusals` and
`native`, the edges of the others use the shape of objects and codes of `runtime`, and `files`
asks `memory` where physical pages lie. Asynchronous calls have one owner, `runtime::tasks`.
Only `start`, `graphics` and `shader_conversion` know `seams`. `memory` reports to a listener
that `start` gives it. In each module the rules are plain Rust tested on the Mac; what touches
Windows is one file, `edge.rs`.

Objects without state (the whole runtime) are static tables of functions by their offsets.
Objects with state use `windows-core` where the interface is public (`files`, `input`), and
one table of the same shape for the game's pipeline.

**What is missing.** Where the game reads the answer, a refusal is a code it knows. Where it does
not, or where nobody has seen it call, `refusals::give_up` ends the run with its record: a wrong
answer shows itself later and somewhere else.

**Files.** A request starts when the game submits its queue, and is not looked at before: the
game shows the pages a request goes to between the two. The game waits for a request and never
asks how it went, so one that fails ends the run with its record.

**What the game's files have given back.** Parts of the big files are holes; their bytes lie in
light packs. Both ways of reading (`files`, and `ReadFile` through a stand-in) go through one
`GameFile`, which gives the bytes from the pack where there are holes. A pack is never begun or
mended here.

**Sound.** The hardware's memory has a 32-bit address beside the usual one. Speech (Opus) and
waves (XMA2) are decoded. The convolver refuses to start a room, which the game takes.

**Waves.** The game shares a record of 64 bytes with the hardware for each stream (1400785d0) and
sends three commands: begin, end, and "I have taken so many blocks" (1443a73e0, 1443a7440). It
sees in the record how far the samples are, asks each frame of its mixer (140078120), and counts
for itself. So the host answers with the record alone: one thread decodes a frame at a time while
a stream has packets and room, and moves the place written to last. The ring is never filled
whole, since a full one looks empty. At a stream's end the game copies 512 bytes of the hardware's
memory to the next stream's place, so that the two join without a gap [image]; the host keeps
there only a name of what it has to hand on.

**Saves.** A container is one file with a hash of its content, replaced whole by renaming, so a
stop in the middle of writing leaves the save before it.

## Crates and system frameworks

Versions are pinned in `Cargo.lock`. "Cached" crates were on this Mac already; all are widely
used unless said otherwise. A row is added to `Cargo.toml` when its module is written.

| Job | Choice | Why | Licence |
|---|---|---|---|
| Loading the executable | Wine's loader | it does all of it | LGPL, separate program |
| Windows calls, COM objects | `windows`, `windows-core` | Microsoft's own; `#[interface]` and `#[implement]` give tables, counting and queries; arm64ec | MIT or Apache-2.0 |
| x86 decoding for the detour | the one in `seams` (`iced-x86`) | one place for detours | MIT |
| Free ranges of physical pages | `range-alloc` | small, does exactly this | MIT or Apache-2.0 |
| What is mapped where | `rangemap` | overwriting ranges is the hard part, solved | MIT or Apache-2.0 |
| zlib | `zlib-rs` | 872 MB/s a thread measured on the M6; Apple's was slower | Zlib |
| Workers | `rayon` pool of its own for unpacking | known; no own pool | MIT or Apache-2.0 |
| Channels, locks | `std` | enough since `mpsc` and `Mutex` are fast | |
| Settings | `toml`, reading only, with `serde` | known | MIT or Apache-2.0 |
| Command line | `lexopt` | few options; no tree | MIT |
| Errors | `thiserror` | names and texts in one place | MIT or Apache-2.0 |
| Names of programs and pipelines | `blake3`, pure Rust | names a program as the translator does | CC0, MIT or Apache-2.0 |
| Converted programs on the disk | `serde`, `postcard` | small, no form of our own | MIT or Apache-2.0 |
| What the converter says of a program | `serde_json` | it says it in JSON | MIT or Apache-2.0 |
| Compiling the converter's Objective-C | `cc` | the usual way | MIT or Apache-2.0 |
| Records of the game | `bytemuck` | reads bytes as records without `unsafe` | Zlib, MIT or Apache-2.0 |
| What an x86 instruction is | `iced-x86`, its decoder alone | a whole decoder, quick enough to be asked at the start | MIT |
| The game's configuration (XML) | `roxmltree` | read-only, no tree | MIT or Apache-2.0 |
| Flags | `bitflags` | | MIT or Apache-2.0 |
| Controllers | GameController framework, `objc2-game-controller` | Apple's own, pads and rumble | Zlib, MIT or Apache-2.0 |
| Sound output | Wine's WASAPI, which the game opens itself | nothing to write | |
| The letters on key caps | `ttf-parser`, with the Mac's Arial Bold and Apple Symbols | reads outlines, no dependency | MIT or Apache-2.0 |
| Opus | `opus-pure` | pure Rust, the one WinMac ran with; 15 us a packet in the arm64ec build | BSD-3-Clause |
| XMA2 | `xma/`, from github.com/HaydnTrigg/xma-rs at 8916faa | a port of FFmpeg's decoder, new and made with AI, so its samples were compared with FFmpeg's; its wrapper takes whole streams only and was left out, `lib.rs` and the end of `wmapro.rs` are ours; about 2.9 us a frame | LGPL-2.1-or-later (`xma/LICENSE`) |
| Web requests | none now: answered as offline | the game's own services are not asked | |
| Same pages at two addresses | `mach2` (`mach_vm_remap`) | bindings only | BSD, MIT or Apache-2.0 |
| COM-like tables of the runtime | `windows-core` | ids and slot order are from the image | |
| The Xbox's rules themselves | ours | nobody else's job | |

## What the shader conversion needs

Kept: the crate `winmac-shader` (needs only `thiserror` and `miniz_oxide`) and of the native
folder `converter`, which drives Apple's converter. The entries around it, the cache and the
putting together of the rectangle stages are ours.

The wave decoder: `xma/` is under the LGPL, which the GPL allows beside it.

Not needed: `winmac-pipeline`. It is a small file cache, and one line of it pulls in
`winmac-core`. The converted programs have a cache of their own already.

The kept code is GPL-3.0. Linked into `host.dll` it puts the whole under that licence if it is
ever given to anyone. Nothing is given out now; the user should know before that changes.

The imports of the game are looked up one by one under Wine, with its libraries mapped and
none of their code run (`trial/run.sh <executable>`): all 587 have an answer.

## Three answers of the graphics modules

- **Root signatures.** Both places that serialise one were read. One hands the bytes only to the
  layer's device, which does not read them (1455ac80a, used in 140fa09f0). The other looks in
  them for a part that only the game's shader compiler writes, and goes on without (14247fc80).
  So the answer is a container without parts, and Wine's `d3d12` is not loaded.
- **The upscaler.** The game's library would make shaders and textures of its own with the
  layer's device. The game asks it three small things beside the upscale (1428ef30f, 1428ef625,
  1428f0651), answered here by the public rule.
- **Ray structures.** The seven calls go to `seams::rays::live::BUILDER_CALLS`.

## Pipelines: what the player feels on a first start

A pipeline passes three steps: translated on several threads, converted by a few processes, made
by the layer on several threads. The converter is the narrow place, so each step always takes the first of one common order:

1. what a draw or dispatch was already left out for, first missed first;
2. what an earlier run drew with, so that loading prepares these before the thousands the game
   asks for and never draws with;
3. the rest, as asked.

A pipeline moves up between its steps too, and one the game releases leaves the line. Counted:
draws and dispatches left out, the pipelines they were left out for, and how far the line is,
which the layer shows. Converted programs are kept on the disk, and one that is there skips the
converter. `drawn_before` is a file of 16-byte keys, added to when a pipeline is first drawn with.

What is translated, converted and kept as one is a *part*: a program alone, a mesh program with
the pixel program that reads it, or a vertex program with what adds the fourth corner to its
rectangles. Pipelines share parts. A part is kept by a hash of its programs, their options, the
translator, the converter and the GPU's family, and holds all that the layer needs, so a second
start neither translates nor converts, and a pipeline is made again for other targets from there.

The converter runs in processes beside the game's (`host-converter`), one program at a time in
each: half as many as the Mac has performance cores, unless the settings say otherwise. The
macOS half starts them and speaks with them over pipes, so they end when the game does, and a
program the converter falls over costs that program and not the game. Two pipelines that share a
part never convert it twice. The 52 programs of the game's ray builder on the M6: 0.71 s with
one process, 0.32 s with three, 0.27 s with five, and the same bytes from each.

What the game describes is read by the public layout of a pipeline stream. Geometry, hull,
domain and amplification programs are refused by name; the game writes places for them.

## What the game may not write to

The game's folder is its current one, so a file it opens by a bare name would land there. The
launcher starts Wine under rules of macOS (`sandbox-exec`): no write into the game's folder, the
user's documents, or the folder where the host before this one kept its saves; the run folder is
free. The rules hold for Wine's server too, which is what opens files, and for every library,
whichever way it writes. The game sees "access denied". macOS writes each refusal into the
system's log, and the launcher listens there and names the file.

The same rules close the network, names of servers included. The runtime tells the game there is
no connection, and so it is for every library that would ask on its own.

## Settings and the end of a run

The launcher reads `settings.toml` in the run folder and tells the host over the environment;
`src/settings.rs` is the one place that reads it. A name it does not know is an error.

The game leaves every message of its window to Windows and has no way out of its own [image:
the window's function at 14247a660 only leads to `DefWindowProcA`]. So the host stands in for
that import: when the window is gone it writes its report down and ends the process. A save in work
is lost then, the one before it is not.

## Licences and sign-in

The store answers as a console without a connection: the licences of the installed package and
of the game itself are valid, those of any other package or durable are not, and the callbacks
for a change never run. No check in the game's own code is altered.
