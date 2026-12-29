# How the code of the layer is written

The user, 24 Dec 2026: "make sure that it keeps following our conventions like separations of
concerns, high quality code, etc." This page is what a delivery is held to before it is merged.

**Separate concerns**
- A file does one thing, which its first lines say. Past about 500 lines without its tests it
  says why, or it is split.
- `metal4` knows Metal and nothing of the game. `seams` decides; it does not make Metal objects.
  Native code does as it is told and decides nothing about the game.
- What touches the running game (hooks, raw memory, Windows) is thin and lies in `live` and
  `platform`. What it calls can be tested on the Mac without the game.
- Whoever makes an object holds it and gives it back. One owner, said where the object is made.

**Only what this game needs**
- No method, format or option the game does not use. No switches for "maybe".
- No second way kept in case. What ours replaces is deleted in the same delivery, in the layer
  and in the host.
- Nothing taken over from WinMac because it was there: the reason is known, or it stays out.
- Nothing about the game's image is written down in code: no addresses. Discovery finds them.

**Honest at the edges**
- What we cannot do is refused with a named reason and counted. Never a guess, never silence.
- An `unsafe` block says why it holds, unless the function around it has said so.
- A number that was not measured says so.

**Names and tests**
- Names say what a thing is, in whole words, without D3D12's or WinMac's vocabulary where ours
  is clearer. Comments say why; the code says what.
- Logic has tests that name the rule they hold. GPU cases are small and bounded.

**Known debts, to be gone before the layer is called done**
- What held ours against WinMac's is deleted in `src/` (`checking/`, `coexistence/`, the shadowing and
  the watching of the host), and so are the switches, their modes and what only compared.
- `live/table_fills_heard.rs` and `live/table_objects_heard.rs` let the GAME's own code fill a table
  and then tell the heap of views; they go when the game's fill is ours.
- `takeover`'s counting of calls per gate (`CallCounting::Counted`) is asked by nothing but its tests.
- Too large for one concern: `live/render_pass.rs`, `live/streamed_textures_of_the_layer.rs`,
  `rays/builder.rs`, `pass/render_run/draws.rs`, `live/target_textures_of_the_layer.rs`.
