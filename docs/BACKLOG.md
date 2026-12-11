# Backlog

Planned work that is not the current task. Items are removed when they ship,
not when they are started.

## Four armies load and then never build -- the AI never reaches a decision (was: sprite-sheet capacity)

Filed 2026-12-09 out of the fourth-army pass (`docs/478`), and deliberately a
separate item: the thing `docs/478` is about -- the level loader's
load-completion array being twelve words when four armies register sixteen -- is
**fixed and verified**. Four armies now load their 16 records with no bus fault,
the drain is never handed anything but the field view, and the same binary with
`LB_LOADARR_OFF=1` still reproduces the original 64-fault failure. What is left
is that a four-army match does not *play*.

Measured with `build/lb_ai4_play.sh` (35 s of game time; summaries
`build/logs/ai4-final/f-play4b.log` and `f-play3b.log`, full boots
`f-play4b-probe.log` and `f-play3b-probe.log`):

- **four armies:** all four seated and placed, level loads, 16 completion
  records, 0 bus faults, 0 shift runs -- and the port's production census is flat
  for the whole run. Teams 1, 2 and 3 hold 3 things and 600/500/500 bricks at 5 s
  and exactly the same at 35 s. Nothing is built and no bricks are spent.
- **three armies on the same route:** not flat. Team 1 goes 3 things/545 bricks
  at 5 s to 9 things/350 bricks at 35 s, team 2 goes 3/445 to 9/100.

The only difference visible at boot is sprite-sheet capacity, and treating it as
the cause is a **hypothesis, not a finding**. The four-army boot prints
`the armies want 12 three-sheet sprite sets, the pool holds 9: the rest go to the
extension table` (`lb_patches.cpp:15972`), 15 lines
`found no slot of the 33: extension slot 51..65` (`lb_patches.cpp:16281`) and 6
BR-0079 lines `found no slot and only 3 sheet object(s) are free: it shares slot
0's sheet` (`lb_patches.cpp:16269`). The three-army control prints none of those;
its census line reads `33 of 33 sprite slots used (army ranges 11/11/11 of 11);
0 sheet(s) in the extension table`. That the teams then never issue a build job is
not yet shown to *follow* from the missing sheets -- that link has to be
established before the pool is blamed.

Where to start:

- The pool is sized for three armies: 11 slots per army, 33 in all, and the
  overflow sheets go to the extension table `kSprExt` at `0x023FB000`
  (`lb_patches.cpp:16045`).
- BR-0079's sheet-object spares (`lb_patches.cpp:16163-16204`) and the sheet-heap
  low-water diagnostic (`lb_patches.cpp:16207`) are the existing instrumentation.
- `python3 build/lb_ai4_tally.py sprite` counts those lines in the archived logs;
  `build/lb_ai4_play.sh` re-runs the four-army/three-army pair.
- The documents the runner's own log lines cite -- `docs/479` for the extension
  table, `docs/485` for the low-water diagnostic -- are **not tracked in this
  checkout**; cite the code lines until they are.

First question worth answering: does a four-army team's AI reach its build-job
tick at all, and what does it refuse? A census of the job queue for one tick on
each boot would separate "the AI never asked" from "it asked and the build failed
for want of a sprite", and only the second one belongs to this pool.

**Answered 2026-12-10, and it is not the second one.** The AI census
(`LB_AI_CENSUS`, `lb_patches.cpp`) counts the queue call and the functions above
it by address; a three-army control on the same map, save and route was run
alongside the four-army boot. Numbers and method in `docs/478` ("Four armies
load, and the AI never reaches a decision"):

- four armies: the AI module's event handler runs (22 times), the AI list holds
  its three AI objects with their planner caps at their start values -- and the
  unit-production pass, the build-planning passes, every requester and the queue
  call itself run **zero** times. No request is ever made, so nothing can be
  failing for want of a sprite sheet.
- three armies: the same counters are 269 / 180 / 172 / 2 / 10 and the teams grow
  3 things to 9, so the census is not reading an empty window.

So the stop is above the job queue, and the sprite-pool difference stays a
separate observation -- real at boot, but not on this path unless the AI's
silence is itself downstream of an allocation failure during the load, which the
next probe would show.

Next probe, in order:

- ~~`FUN_020942E0` and `FUN_0208AD00`: hook both and count.~~ **Answered the same
  day, one rung higher: they never run, and nothing above them runs either.**
  `build/lb_xref.py` (new -- capstone-read branch scan of the ARM9; a hand-decoded
  T4 `BL` hides every far call, which is what made these look orphaned) turns the
  chain into a line: the production pass is called only from `FUN_0208AD00` (the
  masked think, five sites), which is called only from `FUN_0208AC28` (the phase
  driver, one site), which is called only from `FUN_0208B01C` (the AI update
  pass), which nothing branches to at all -- it is a task, entered through the
  pointer `0x0208B01D` stored at `0x0208AFF4`. Counting them on matched boots
  (`docs/478`, "The rung above the requesters"): three armies runs the update
  pass 1164 times, the driver 2324, the think 356/358/358/358 for masks
  1/2/4/8; four armies runs every one of them **zero** times.
- What stops it, measured, and now named one level higher: the "state machine"
  `FUN_0208AF58` is not a module walking a state. Every call into it comes from
  `0x02009C58` — the game's event drain `FUN_02009b30`, which pops a queued event,
  finds the registration chain for its type (`0xD` for the AI's, registered by an
  island at `0x0208AF38`) and calls each registration. The switched-on word
  `[event+0x104]` is the **stage of a `CreateGameEvent`** (the class word
  `0x0213B738` carries that name as RTTI), and `FUN_0208AF58` never writes it.
  Hooking the drain's queue pop: three armies queue stages `0x00`…`0x18`
  unbroken; four armies queue `0x00`…`0x15` and **never queues `0x16`, `0x17` or
  `0x18` at all**. Stage `0x17` is the one line that hands the update pass to the
  scheduler, so in a four-army match the task is never installed — because the
  round stopped advancing the create-game stage, not because of anything in the AI.
- The three gates inside the AI that the static read made plausible are all
  healthy in the stalled boot: `FUN_02086CA4`'s team lookup resolves for ids 1, 2
  and 3 (the pool at `[0x0215540C]` holds four teams, the fourth included),
  `[AI+0x31]` is 1 for all three AIs, and `[AI+0x35]` sitting still at 1 is the
  symptom of a driver that never ran, not a cause. The drain's registration chain
  is healthy too, and the scheduler hook now proves the installation call itself:
  `0x02089DE4` is ARM, and the hook sat under the Thumb mode flag, which
  `runtime_arm.cpp` filters on — fixed, it counts 29 task adds in the control
  (one of them from the state machine) and 23 in the stalled boot (**none** from
  the state machine).
- ~~So the next probe is one rung higher still: who advances and re-posts the
  `CreateGameEvent` stage. It is constructed by `0x02009F38` from one site
  (`0x0200A61C`, factory `0x0200A5F4`, called from `0x020A1A52`/`0x020A1B76`,
  posted with `blx FUN_020099E4`), and the single probe that closes it is an
  observer at that post call, filtered by the class word, printing stage and LR.~~
  **Answered 2026-12-11, and the lead changes: the walk stops at the level's load
  accounting.** Observers at the post call `FUN_020099E4`, at the walk's advancer
  `0x020A1B34`, at the level-completion poll `0x020362B8` and at the load countdown
  `0x02036B8C` (all `LB_AI_CENSUS` only), matched three/four-army boots — numbers
  and method in `docs/478`, "The walk is two events, and it stops at one sheet load
  that never lands":
  - The walk is **two** event classes passing a baton: `CreateGameEvent`
    (`0x0213B738`, type `0xD`) is a stage, `CreateGameResultEvent`
    (`0x0213B7D8`, type `0xE`) says that stage is done. The round's dispatcher at
    `0x020A2194` routes type `0xD` to `0x020A1A6C` and type `0xE` to the advancer
    `0x020A1B34`, which is the only site that moves the stage counter
    (`[round+0x158]`) and the only poster of every stage after the first.
  - Stage-by-stage, the two boots are identical up to stage `0x14`. After stage
    `0x15` the control posts one more result event (from `0x02036364`); the
    four-army boot posts none, so the advancer is called 25 times against 21 and
    leaves the counter at `0x19` against `0x15`.
  - That missing result event is posted by the level's completion poll
    (`0x020362B8`), and the poll only runs if the **load-ready test** at
    `0x02036424` passes. The stage-`0x15` case of the game's mission-load stage
    switch (`0x02034EC0` → `0x02034F88` → `0x02035004`) sets the request byte
    `[0x02151F40+8]`, runs the test at `0x02035010`, and pops without polling if it
    fails. Measured at that same site in both boots: three armies
    `[02] 1 [06] 0 [07] 1 [0A] 0` → **true**; four armies
    `[02] 1 [06] 0 [07] 1 [0A] 1` → **false**. One byte differs.
  - `[0x02151F40+0x0A]` is the level's **sheets still loading** count (the runner
    already labels it, `lb_patches.cpp:17932`). **Three armies: read at 35, reaches
    0, boot ends at 0. Four armies: read at 51, never reaches 0, boot ends at 1.**
    ~~One of the level's sheet loads never completes, and that is what keeps stage
    `0x17` — the stage that installs the AI update task — from ever being made.~~
    **Answered 2026-12-11, and no sheet load is missing.** A journal of both sides
    of the byte — every request made (the callback factory `0x0200302C`, the sheet
    it builds `0x0203266C`, the read queued `0x02032090`) against every landing
    (`0x02036B8C`, plus the pointer-installed `0x02036BC0` watched at its own
    entry) — balances at **50 promises and 50 landings** in the four-army boot
    while the byte ends at 1, and at 35/35 with three armies ending at 0. The extra
    is an **increment with no request behind it**: the level loader's mounted-sheet
    pass raises at `0x020351EC` *before* it asks for a slot at `0x020352AC`, and
    when the answer already holds a sheet it branches at `0x020352BC` and never
    installs the callback. All twelve sites that store that byte (not the two named
    above) come from `build/lb_writes.py 0x02151F40 0xA`; the pass is the only one
    of them that raises before it asks. Method, matched tables and the disassembly
    in `docs/478`, "The count, journaled: the one increment with no load behind it".
  - Both links that make that answer filled are the port's own, and both need four
    armies with the sprite pool on: the pass's fourth item starts its lookup scan at
    `11 x index` = 33 in a table 33 wide (`0x0202DEF4 mulne ip,r5,#0xb`,
    `0x0202DF00 bge #0x202df50`), so it inspects nothing and the pass raises; and
    the allocator has no slot left for it, so this file's `BR-0079` guard hands back
    slot 0 of the manager's table (`0x022447C0`), which already holds a
    still-loading sheet (`0x02242990`, `+0x89` = 1). With `LB_BIG_SPRITE_POOL=0`
    neither link fires — four armies then balance 36/36, the byte ends at 0, and the
    advancer reaches `0x19` (at 6 bus faults: the older symptom, a separate problem).
    The extension slots are upstream of it, not the answer: the census labels every
    answer it sees, and the leaking one is not an extension slot.
  - **Fixed 2026-12-11, and the option named first above is not the one that
    worked.** The cartridge's overflow answer was checked first: `FUN_0202DD18`
    returns the *address of the word at `0x02151DDC`* (`ldr r0,[pc,#0x10]` at
    `0x0202DE54`, literal at `0x0202DE6C`), a slot like any other rather than a
    sentinel, and the pass does install its callback through it (`0x020352E0`,
    `0x020352F4`, `str r0,[sl]` at `0x020352F8`) -- but only while that word is
    empty, and this file writes `kSprExt - 4` into it while the extension table is
    live (`spr_ext_go_live`), so handing it here would have taken the same filled
    branch as the bug. What the pass needs is what the cartridge's allocator
    returns when a band slot exists: **an empty slot** (`0x0202DE10` claims one and
    returns `base + 4 + 4*slot`). Implemented at one caller of one call site: the
    `BR-0079` share is skipped when `lr == 0x020352B0` unless `free_objs == 0`, so
    that ask gets a zeroed extension slot; the allocator's other five callers
    (`0x02035574`, `0x02035640`, `0x02035710`, `0x02035880`, `0x02035934` -- all of
    them, `build/lb_bl.py 0x0202DD18`) are untouched, because they ask before they
    raise and a filled slot costs them nothing.
  - Measured on the matched trio (`build/logs/probe-fixsheet3b.log`,
    `probe-fixsheet4b.log`, `probe-fixsheet4npb.log`): the four-army boot's ask is
    answered `023FB108` = `kSprExt + 4*66`, the pass journals request #51 `raised at
    020352E4`, it lands and takes the byte `1 -> 0`; **promises 51, landings 51,
    byte 0, nothing unmatched**, and the advancer leaves the stage counter at
    **`0x19`** instead of `0x15` -- stage `0x17` is made, so the AI update task is
    installed and the pass runs (`AI update pass since boot: ran x74`, phase driver
    x216 and masked think x132 over **three** distinct AI objects, build requests
    queued for owners 1 and 2). Three armies stays as it was (35/35, byte 0, `0x19`,
    0 bus faults). `build/lb_ai4_regress.sh --expect-fixed`: `== ok`, 1/2/3/4 armies
    at 0 faults and 0 shift-runs, `four-army-off` still 64/3, and those five boots
    print zero `[lb_aicensus]` lines.
  - **Two things this does not close, and neither is optional knowledge.** (a)
    Four-army *play* still does not happen: the three AI teams stand at 3 things
    and 545/445/455 bricks from 5 s to 35 s while the control's grow 3 -> 9 and
    spend bricks. The AI's requesting half runs, its build/production half still
    does nothing -- the AI build-job tick above, still open, and not caused by this
    change (the pool-off boot, which this fix cannot touch, behaves the same). (b)
    The sheet pools are now empty at the end of a four-army level: 51 heap-0 blocks
    (39 + BR-0079's 12 spares) against 51 sheets, and heap 1 likewise, both printing
    "the next sheet load gets a null object". Nothing asks after that in these
    boots, so nothing crashed -- but a level or match that loads one more sheet
    will get a null object, and the spares/extension-table sizing is owed a
    decision. Also still open: the 6 unmapped accesses (`0x1A000000/04/08`,
    `0x6AE00004`) a four-army match makes inside the first 5 s -- the same six as
    the pool-off boot's, and not reached at all by the 400 M-cycle regression boots.
  - The hook limit above has a second half: an observer only works at a **function
    entry**. One placed at `0x020351D4` (inside the pass) printed its own line 84
    times with the byte frozen and the pass never went on; three more inside the two
    lookups and the allocator printed nothing or one line in 48 calls; all five were
    removed. Infer such verdicts from the control flow (the second lookup at
    `0x0202DF64` is reached only down the path that has already raised), and note
    that an out pointer on the ARM9 stack (`0x027E3630`) sits outside
    `lb_census_ptr`'s window — those reads use `lb_census_ram`. New scans:
    `build/lb_bl.py` (ARM branch sites, which `lb_xref.py` misses),
    `build/lb_regscan.py` (what each `FUN_02009A3C` registration installs),
    `build/lb_lituse.py` (everything that touches one static block through its
    literal), `build/lb_writes.py` (every store to one address's byte).
  - One hook limit to remember: an override's post-call code does not always
    bracket the guest function's own last stores and call — for `0x020A1B34` the
    before/after read of the stage counter and the "am I inside this call" nesting
    marker both disagreed with the recorded LR (`0x020A1B82`, inside the advancer)
    for every post. Quote entries, posts and final values; do not quote a
    branch inferred from a register/field read at hook exit.
- `build/lb_sortcheck.py` (new) replays `lookup_in()` over the override table;
  run it after touching that table. It also caught a pre-existing inversion that
  had been hiding `ai_site_search_override` and `ai_upgrade_pick_override`;
  checking those two features in the settings panel is now owed, since the fix
  makes them reachable for the first time.


## Save manager panel in the overlay -- LOAD/EXPORT SHIPPED 2026-09-02

The **load and export** half is implemented: a "Saves" tab in the overlay that
exports the live save image to a path and imports one back, retagging it to
whatever region prefix the running build uses.

That retagging is the whole point, and the reference save proves it: this port
builds as `AFE_BATTLE_SAVES`, while that cartridge save is
**`AFN_BATTLE_SAVES`**. Without a retag this build rejects it and shows empty
profile slots with no error at all.

Verified: builds, the tab appears in the overlay tab bar, the overlay renders
in a live battle with no crash, and the AFN->AFE transformation is the same one
that produced the working seeded save the route loads profile "Tester" from every
run. NOT yet verified: the tab's own contents by eye -- driving an ImGui click
from the harness did not land, so a human should open it once.

Still owed: the **unlock-everything cheat buttons**, below.

## Save manager: unlock-everything buttons -- ALREADY IMPLEMENTED, elsewhere

Not blocked, and not needed in the save panel. `apply_unlocks()` in
`lb_patches.cpp` sets the unlock bits in the **live profile record in RAM**, so
the game recomputes its own checksum when it next saves. Exposed as the
`unlock_units` / `unlock_extras` settings. That route is unaffected by the
checksum finding.

What the checksum finding (docs/207) does govern: the save manager must never
offer to edit save bytes in place. Clearing the unlock streams in a file makes
the game report "The LEGO Battles data is corrupted and will be deleted" and
delete it.

Still open, from reading the reference save: the port's unlock table's highest
index is 110, but the reference save's field B stops being set around index 94.
Either field B is shorter than assumed or the table reaches past it. See
docs/207.

Original note follows.

**Do not implement this by flipping unlock bits.** Measured 2026-09-02: the four
bytes at the start of each profile record are a checksum and the game verifies
it. Clearing the unlock streams and leaving those bytes alone makes the game
report "The LEGO Battles data is corrupted and will be deleted" -- and delete
it. A naive unlock button would destroy the player's save.

Blocked on locating the checksum function. `func_0204b1d4` is the writer that
emits the tag, so it is computed somewhere on that path. The acceptance test is
already written: clear the unlock streams, recompute, and get past the title
screen instead of the corruption message.

Original note follows.

Planned 2026-09-01, while the adaptive-screen work was running.

An ImGui panel that can **load and export a LEGO Battles save from any region**,
so the port can be tested against other units and levels instead of whatever a
fresh profile happens to unlock.

A real DS save is the reference: it has **everything unlocked except the
three-player game achievement**. That makes it the ground truth for the
"unlock everything" cheat buttons — the correct bit pattern can be read off it
rather than assembled from the per-item table in `lb_patches.cpp`, which is
built from 52 individually measured codes and is known to have two deliberate
gaps (Catapult, and stream index 108 / probable Reveal Map).

The source save is read-only and never committed.

Region matters because the save tag differs per region — `tools/lb_save.py`
already translates tags (`XXX_BATTLE_SAVES`), so the panel should reuse that
rather than re-deriving it.

Related: `docs/181` (the two parallel unlock bitfields), `tools/lb_save.py`.
