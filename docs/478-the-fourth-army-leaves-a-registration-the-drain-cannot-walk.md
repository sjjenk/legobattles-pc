# 478 — The fourth army leaves a registration the drain cannot walk

The seat works. The load dies. `docs/263`-era notes in `lb_patches.cpp` said
only that a four-army match "faults ~60 times in the game's own object
construction (`0x020F8AF8..0x020F8B98` reading and writing through a base
pointer that holds data, not an object)". This pass names the object, the
container and the exact word that goes wrong.

## The fault, exactly

Sixty-four unmapped reads, always the same chain, in every four-army run:

```
[bus] ARM9 unmapped read 0xFFE4FFE2 w=2 (→0)
[bus]   at pc 020F8AF8 lr 020F91D4 r0 027E36B8 r1 FFE4FFE1 r2 020F9634
        r3 0000004D sp 027E36B8;
        callers (depth 6): 020F91D4 020F96E8 0204CA80 0203D898 020F6940 02000C10
```

Unrolled, with the routines lifted from `port/generated`:

```
0x02000C10  the mission-load pump
  0x020F68AC  ldr r5,[pc,#0x2b4]      ; [0x020F6B6C] = 0x02158A58, the slot
  0x020F692C  ldr r7,[r5]             ; the object, null-terminated list
  0x020F693C  bl  0x0203d864          ; FUN_0203d864(r7)               teardown
    FUN_0203d864 (0x0203D864)                                    unregister-all
      0x0203D888  add r0,r5,#0x17c ; bl 0x020eeee0               pop one entry
      0x0203D890  cmps r0,#0 ; beq 0x0203d898                    only if non-empty
      0x0203D898  mov r1,r7 ; bl 0x0204ca50                      the callback pair
        0x0204CA80  bl 0x020f96d8                                [obj][vtable+4]
          0x020F9634  ldr r0,[r0,#4] ; bx 0x020f91b8             thunk
            0x020F91B8  sub r4,r1,#0x10 ; mov r1,r4 ; bl 0x020f8af8
                        ^^^^^^^^^^^^^^ the node's allocation header
```

`0x020F8AF8` walks an array of pairs. It is entered with `r1 = node - 0x10`.
When the node is fine `r1 = 0x02255ADC`; when it fails `r1 = 0xFFE4FFE1`. The
bad nodes seen were `0xFFE4FFF1`, `0xE3510000`, `0xE350FFF0` — all three are
**ARM instruction encodings**, not addresses.

## The container is `Battles::PtrArray`

`tools/lb_rtti.py` names the vtable at the head of the container
(`obj + 0x178`) as `Battles::PtrArray` (`0x0214FAC8`), and the shape is

```
+0x178  00000000
+0x17C  0214FAC8   PtrArray vtable
+0x180  data       element array (words)
+0x184  count
```

Its three methods, all in `lb_arm9_11.c`:

```
0x020EEEB0  push_back:  count+=1; bl 0x020eef40 (capacity);
                        str r4, [base, count-1, lsl #2]   ; 0x020EEED8
0x020EEEE0  remove(i):  r4 = [base, i, lsl #2]            ; 0x020EEEF8
                        bl 0x020ef0b0 (shift the tail down)
                        count-=1; return r4
0x020EF0B0  shift:      ldr r0,[r3],#4 / str r0,[ip],#4   ; 0x020EF104/0x020EF10C
```

Registration is symmetric with that: `0x0203D814` allocates a 12-byte node
holding `{callback, field, 0}`, stamps the object's counter at `+0x1A4`, and
pushes the node onto the `PtrArray`. `FUN_0203d864` drains the same array.

## Four armies reach a branch three armies never reach

Same ROM, same map, same route, same save layout; only the seat count differs.

```
LB_AI_OPPONENTS=2  (three armies)
  bus faults:                       0
  break at 0x0203D890:              NOT reached in 20,000,000 scheduler rounds
  ARM9 cycles run:                  12,886,867,586   (11,476 frames)

LB_AI_OPPONENTS=3 + LB_AIOPP_FOUR=1  (four armies)
  bus faults:                       64
  break at 0x0203D890:              reached
  popped entry (r0):                E3510000   mapped = False
```

`0x0203D890` is the instruction right after the pop, so it is reached only when
the array has something in it. Three armies tear the object down and the array
is empty every time; four armies leave one entry behind, and that entry is not
a pointer at all. `0xE3510000` is the encoding of `cmp r1, #0`. The other runs
gave `0xFFE4FFF1` and `0xE350FFF0` — again encodings (`cmp pc, #0xF0`).

The word that is wrong is therefore *inside* the `PtrArray`'s element buffer,
and it is an instruction, not a pointer.

## Where that buffer lives: the 4 MB main-RAM mirror

`LB_WATCH_PC` filtered the bus watch to the three instructions that ever write a
`PtrArray` element (`0x020EEED8` push, `0x020EF0E4`/`0x020EF10C` the shift loop)
and writes only. Three armies:

```
W pc 020EEED8 addr 0231C2F0 val 0231C3D4 lr 020EEECC
W pc 020EF10C addr 0231C238 val 022AFB54 lr 020EEF0C
```

heap address, pointer value — healthy. Four armies, at the mission load
(cyc 3,025,650,047+, the same window in which the faults appear):

```
W pc 020EF10C addr 024EF070 val E28DD004 lr 020EEF0C
W pc 020EF10C addr 024EF074 val E5840004 lr 020EEF0C
W pc 020EF10C addr 024EF078 val E8BD8018 lr 020EEF0C
W pc 020EF10C addr 024EF07C val E58D0000 lr 020EEF0C
```

`bus.cpp:600` decodes main RAM as `0x02000000-0x02FFFFFF` **mirrored every
4 MB** (`addr & 0x003FFFFF`). So `0x024EF070` is the same cell as `0x020EF070`,
and that is inside `Battles::PtrArray`'s own code:

```
020EF06C  E5943020   ldr  r3,[r4,#0x20]
020EF070  EBFD768D   bl   #0x204caac     <- written: E28DD004
020EF074  E28DD004   add  sp,sp,#4       <- written: E5840004
020EF078  E5840004   str  r0,[r4,#4]     <- written: E8BD8018
020EF07C  E8BD8018   pop  {r3,r4,pc}     <- written: E58D0000
```

Each write carries the word that lives four bytes higher. That is
`PtrArray::remove` compacting an element array whose `data` pointer is the
mirror alias of a code section — a one-word left-shift of the game's own
instructions. The three-army run does the same operation on a heap buffer and
nothing breaks.

## What is proven and what is not

Proven: the chain, the container's identity and shape, the branch asymmetry, the
popped word being an instruction encoding, and the alias arithmetic.

**Not proven: that the alias shift is the first corruption.** Breaking at the
first call of `0x020F8AF8`, and at the first call of `0x020F8B14`, each landed
on a *healthy* call (`r1 = 0x02255ADC`, node `0x02255AEC`) with zero shift
writes recorded and zero faults logged. So the shift is not a precondition of
every call, and the ordering still decides between two different bugs:

- shift **first** — the element buffer was aimed at the code alias, `remove`
  shifted live instructions, and all sixty-four faults are downstream;
- shift **after** — the alias traffic is damage, and the bad node was written
  into the array earlier, by whatever the fourth seat makes the game allocate
  differently.

## The experiment that settles it

Watch the *header*, not the shift. Both `watch_range` and `watch_val` are
runtime-settable (`debug_server.cpp:1481,1486`), so in one run per config:

1. `watch_range` on the four words `{vptr, data, count}` of the registration
   array, `LB_WATCH_RW=w`;
2. run the load, let it fault, read the ring;
3. diff the two sequences.

The header writes name every `data` pointer the array ever held. The
four-army run will show a `data` of `0x024E_xxxx` being installed; the `pc`/`lr`
on that one event is the writer, which is the thing being looked for. Reading
the live words at `0x020EF060-0x020EF080` after the load, against the pristine
`EBFD768D E28DD004 E5840004 E8BD8018` above, says in one comparison whether the
code really was overwritten.

One attempt at that last comparison has already been wasted, so note why: with
`--fault-cycles 300000000` the two runs (`code4`, `code3`) never got past the
title screen — the ring's newest event was still at cyc 1,299,606,299, well
before the load. Both prints of `0x020EF060..0x020EF120` are identical because
both runs are sitting in the menu, not because the code survived. `--fault-only`
skips the warp loop entirely (`lb_ai4_probe.py:223` runs before it); it
reproduces at all only because `--save .../ai4-probe.sav` holds a saved
mid-mission state, so the mission load replays at boot. That load starts around
cyc 3.0 B, which is why the reproducing runs use `--fault-cycles 1500000000`.

## Harness traps found on the way

- `run_to_pc` **terminally halts** the CPU when it hits; the handler loops on
  `scheduler_cpu_terminal_halted` and nothing resumes it. A second `run_to_pc`
  in the same boot answers at once with the same registers, which reads as a
  repeated hit and is in fact a corpse being re-read. One stop per boot. For a
  failure that lands on the Nth call, run past it and read the rings instead.
- The bus watch ring holds **16,384** events (`kWatchSize`, `bus.cpp:251` — the
  comment records that it "was 512, small enough to invent findings"), and
  `bus_debug_watch_copy` is **non-destructive**: `g_watch_count` is never reset,
  so repeated copies show an accumulating window, not a fresh one. The probe
  copies at most `--watch-max` (the server caps it at 8,192) and defaults to 512
  — that 512, not the ring, is what truncated an earlier pass. One
  `PtrArray::remove` over a large array writes hundreds of words, so filter by
  PC and direction at **process start** (`LB_WATCH_PC`, `LB_WATCH_RW=w`,
  `LB_WATCH=lo:hi`); `watch_range`, `watch_val` and `watch_clear` are all
  runtime commands (`debug_server.cpp:1476-1491`).
- The ARM9 stack and heap live above `0x02400000` (`sp = 0x027E36B8`). A probe
  that bounds RAM at `0x02000000-0x02400000` calls the game's own stack
  unmapped — and `lb_patches.cpp`, `lb_cunits.cpp`, `lb_balance.cpp` and
  `lb_music.cpp` all use exactly that bound for their `guest_ptr()` style
  guards, which is worth a look of its own.
- Settling the warp through the mission load runs the entire failure before a
  break can be armed; the last route steps have to be shortened.

Tools left in the ignored `build/`: `lb_asm.py` (guest ARM/THUMB assembler over
`port/generated` mnemonics), `lb_dis.py` (capstone disassembly/hexdump of the
static image; capstone is in the `/tmp/lbvenv` venv) and `lb_ai4_probe.py`
(boot, warp, break, dump, rings).
