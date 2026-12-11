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

The offset is what matters here, not the type: the drain calls the removal at
`obj + 0x17C` for whatever object its list hands it. For the object caught in the
failing run that member is **not** a `PtrArray` — see "Caught at the store".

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

## Settled: the destination is the game's own code page

The comparison in the previous section was run properly at last, as a pair —
`--warp --fault-only --fault-cycles 1200000000`, four armies and three, same
save, same route, reading `0x020EF060..0x020EF120` and the page write counter:

| | four armies (`sc4`) | three armies (`sc3`) |
|---|---|---|
| bus faults in the run log | 64 | 0 |
| stores recorded in the page holding `0x020EF070` | **4164** | **4096** |
| words there that differ from the cartridge image | **43** | **0** |

4096 is not a coincidence: it is one store per byte of a 4 KB page, which is
what the game's own ARM9 bootstrap leaves behind when it copies the image in
(`str`/`strb` at pc `0x020009B8`/`0x020009DC`, lr `0x020008A4`). So the
control's page holds *only* the loader's marks, and the failing run's page
holds 68 more. The live words are not what the cartridge shipped:

```
DIFFERS 020EF06C live=EBFD768D cartridge=E5943020
DIFFERS 020EF070 live=E28DD004 cartridge=EBFD768D
DIFFERS 020EF074 live=E5840004 cartridge=E28DD004
    ...
DIFFERS 020EF104 live=E2511001 cartridge=E4930004
DIFFERS 020EF10C live=E2511001 cartridge=E48C0004
```

Every differing word equals the image word four bytes higher. The block
`0x020EF060 .. 0x020EF110` — 48 words — was **moved down by one element**, in
place, over itself. That is not random splatter and it is not the mirror
happening to land there. It is one array operation: `dst[i] = src[i+1]`.

The instruction that does that is `0x020EF0B0`, the shift half of the container,
which is handed the header itself (`r0+4` = data, `r0+8` = count — the same
`{vptr, data, count}` triple the drain reads at `obj+0x17c`):

```
020EF0B0  ldr ip,[r0,#8]        ; count
020EF0B4  cmp ip,#1
020EF0B8  bxle lr               ; nothing to shift if count <= 1
020EF0C0  ldr ip,[r0,#4]        ; data
020EF0F0  add r0,r1,r3
020EF0F4  add r3,ip,r1,lsl #2   ; src = data + i*4
020EF0F8  add ip,ip,r0,lsl #2   ; dst = data + (i+delta)*4
020EF104  ldr r0,[r3],#4
020EF10C  str r0,[ip],#4        ; <-- dst[i] = src[i+1], the shifted block
```

So the removal shifted the game's own instructions down by one slot: the value
stored at each destination is the word four bytes above it, because RAM at that
moment still holds the image copy. The mirror question from the previous section
is answered in the direction that matters: the alias is not incidental, because
the aliased cell is occupied — it is the code that performs the shift.

The reading held at this point in the pass — that the drained array's `data`
already pointed inside the code page and that `count` was around 48 — was wrong,
and is corrected below under "Caught at the store": `data` is a heap pointer,
`count` is not a count at all, and the destination only *walks* as far as the
code page.

The writer is on the record. Watching the container's own store instructions
wherever they execute (`LB_WATCH_PC=20eeed8,20eeec4,20ef0e4,20ef10c`) journals
the removal as it happens — `pc 0x020EF10C` is `str r0,[ip],#4`, `lr 0x020EEF0C`
is the return point inside the removal at `0x020EEEE0`:

```
seq 561660173 cyc 3025560375 pc 020EF10C addr 024E7110 -> 020E7110 val 1C0F1C05 lr 020EEF0C
seq 561730409 cyc 3025649827 pc 020EF10C addr 024EF020 val 028DD004 lr 020EEF0C  [lands on 020EF020, replaces 13530000]
seq 561730415 cyc 3025649838 pc 020EF10C addr 024EF024 val 08BD8018 lr 020EEF0C  [lands on 020EF024, replaces 028DD004]
    ...one store per word, 0x024EF020 upward...
```

The values stored are the instructions four bytes above each destination, and
the stores are issued through the mirror window (`0x024E_xxxx`), which is why
every earlier attempt to watch the code page by its static address
(`LB_WATCH=020EF000:020EF200`) recorded only the boot loader's copy and nothing
else. The journal records runs rather than one array — the first sweeps 3,489
consecutive words from `0x024E7110`, a later one resumes at `0x024EF020` — which
reads as two arrays until the same header is caught below.

## The 4 MB pointer bound in the port's own guards

Separate question, answered without touching anything. The bound
`p >= 0x02000000 && p < 0x02400000` appears **79 times**: 64 in
`lb_patches.cpp`, 12 in `lb_cunits.cpp`, 2 in `lb_music.cpp`, 1 in
`lb_balance.cpp`. In `lb_patches.cpp` they sit in 41 functions, of which only
six are named predicates:

| predicate | line | what it guards |
|---|---|---|
| `guest_ptr` | 4426 | the general one — 464 call sites, every bus read/write a patch makes |
| `spawn_ram` | 1243 | spawn-record pointers |
| `bldg_ram` | 1918 | building records |
| `mine_ram_ptr` | 3988 | mine records |
| `aiopp_ram` | 25171 | the AI-opponent patch — walks the AI struct, the map, the start-spot table |
| `check_in_ram` | 2840 | checkmark state — **the only one that carves out the stack** (`0x027E0000..0x027E4000`, "the stack is in DTCM") |

The other 58 are per-function inline copies (`entity_of_handle`, `cast_log`,
`widget_rect_observer`, `fe_card_override`, `apply_minimap_box`, `lb_stackwatch`
and so on). Two facts about that bound, from this pass:

- It is the right bound for **main RAM**, and the port itself relies on it: its
  own scratch lives just under it — `kModelExt 0x023F9010`, `kMinesExt
  0x023F9A00`, `kSprExt 0x023FB000`, `kMarkCopy 0x023F9C00`, `kGatherBufs
  0x023FB800` (to `0x023FF800`), all described in the source as "the zero run
  above the heap". The game's heap ends below them.
- It rejects anything the bus would happily decode, because the bus maps
  `0x02000000-0x02FFFFFF` through `addr & 0x003FFFFF`. A guard that reads
  `0x027E36B8` (the ARM9 stack) or `0x024Exxxxx` refuses the access while the
  bus performs it. That mismatch can hide a bad pointer in patch code — but this
  pass found no such rejected access on the failure path, and nothing here
  *creates* the mirrored pointer the failure uses. Scanning live RAM for values
  in `0x024E0000..0x02500000` during a failing mission load turned up only ten
  words, none of them a container header.

So the bound audit stays an observation, not a fix: no control flow changed, and
the failing path's bad pointer comes from elsewhere.

## What is proven and what is not

Proven by this pass, in this order:

- The failing run **overwrites its own code**. In the four-army boot, 43 words
  in `0x020EF060..0x020EF10C` differ from the cartridge image, each equal to the
  image word four bytes higher; in the three-army control none differ.
- The page write counter separates the two cleanly: 4164 against 4096 (the
  loader's byte-wise baseline) on the page that holds `Battles::PtrArray`'s own
  shift loop.
- The writer is `0x020EF10C` (`str r0,[ip],#4`), reached from the removal at
  `0x020EEEE0` (`lr 0x020EEF0C`), and its stores are issued through the mirror
  window (`0x024E_xxxx`) onto code cells. Forty such runs were journaled in one
  boot, the first sweeping 3,489 consecutive words from `0x024E7110`.
- The three-army control journals **no** run that lands on an image cell. The
  difference between working and broken is exactly this.
- The title is DS-only (`unitcode 0x0000`, no ARM9i section), so `0x024Exxxx` is
  a mirror on hardware too: the game cannot legitimately be keeping a buffer
  there. The `data` pointer that decides it is the defect.

The header itself is caught red-handed further down ("Caught at the store"): it
is at `0x0224B64C` = `0x0224B4D0 + 0x17C`, and its vptr identifies it as a
`Battles::BitArray2D`, not a `PtrArray` — which is the whole mechanism. What
remains open is one level up: why the unregister-all loop was handed that object
at all.

The ordering question from the previous pass — shift first or damage after — is
answered in favour of "shift first": the journaled shift runs grow monotonically
across `0x024E7110 → 0x024EF110`, the first sweep damages the code that performs
the later ones, and the sixty-four faults read pointers of the kind a shifted
`remove` produces.

## Caught at the store: the container being drained is not a `PtrArray`

The bus journal carries the instruction ordinal of every store, and
`run_to_event insn9 N` stops the guest on it. Stopping a four-army boot at the
ordinal of the **first** corrupting store (`insn9 = 166,700,387`) lands exactly
there — `cyc9 3,025,560,378` against the journal's `3,025,560,375` — and the
machine is then read at full detail:

```
r0=1C0F1C05 r1=021AE810 r2=022536AB r3=024E7118 r4=00000003 r5=0224B64C
r6=0215CF68 r7=0224B4D0 r8=0000B0E8 r9=00000A68 sp=024E7114 lr=027E36D8

[r5=0224B64C] = 0214FA94  022536AC  022536AC     vptr        data   count
r3/src = 024E7118 -> cell 020E7118   (a cartridge cell)
r12/dst= 024E7114 -> cell 020E7114   (a cartridge cell)
```

Three numbers say everything:

- **`count` is a pointer.** The header's third word is `0x022536AC`, equal to
  `data` — not a length. `remove` does `ldr r2,[r5,#8]; sub r2,r2,#1`, so the
  shift's trip count becomes 36 million; `r1` still had 35,256,336 left at the
  stop. The pointers simply march upward from `0x022536AC`, and after ~675k
  words of marching the destination reaches `0x024E7114` — the mirror window —
  and every further store lands on a cartridge cell.
- **`r5` is `obj + 0x17C` with `obj = 0x0224B4D0`** (`0x0224B4D0 + 0x17C =
  0x0224B64C`), and the drain's frame at `sp` holds `0x0224B4D0`, `0x0203D890`
  and the teardown's return `0x020F6940`. So this really is the teardown's
  unregister-all loop reaching this member — exactly the chain in section one.
- **The vptr names the mistake.** The RTTI name string that follows each vtable
  in the image decodes it:

  ```
  0214FA9C: N7Battles10BitArray2DE     -> vtable 0x0214FA94 = Battles::BitArray2D
  0214FAD0: N7Battles8PtrArrayE        -> vtable 0x0214FAC8 = Battles::PtrArray
  ```

  The member at `0x0224B4D0 + 0x17C` is a **`Battles::BitArray2D`**, and the
  drain calls the `PtrArray` removal on it. `BitArray2D`'s second word is a
  buffer pointer, which read as a count is 36 million. (The same decode
  confirms the earlier pass: the containers that drain cleanly carry
  `0x0214FAC8` = `Battles::PtrArray`.)

The call chain to that store is entirely guest code — the removal's `lr` is
`0x020EEF0C`, inside the image's `0x020EEEE0`, and no port override exists at
`0x020F8B14`/`0x020F8B30`/`0x020F6914`/`0x020F6BCC` (the only overrides on this
path are `0x020F8AF8` and `0x020F8BB4`, `lb_patches.cpp:15055,15057`). The game
itself walks a table of member offsets and calls the `PtrArray` removal at each,
and with the fourth army registered it reaches an object whose member at that
offset is a `BitArray2D`. *(Both halves of that last sentence were wrong and are
corrected below: the offset is the constant `+0x17C`, and nothing is registered.)*

One fact decides whether a guard at the call is safe rather than a mask:
**`Battles::PtrArray` has no subclasses in this image.** Scanning every word of
the ARM9 image for a vtable whose typeinfo word is `0x0214FAB8` (PtrArray's
`type_info`) yields exactly one — `0x0214FAC8` — and no `__si_class_type_info`
entry names it. So `vptr == 0x0214FAC8` is a complete test for "this header is a
`PtrArray`": a guard on it cannot skip a legitimate removal of a derived
container, because there are none. That makes such a guard *safe* — it does not
make it right. Skipping the removal leaves a registration un-drained, which is a
different wrong; the object should not be in the list in the first place. No
guard has been added.




## The drain's "list" is a member, not a list — and its object is one global

Everything the previous section guessed about *how* the object got there is now
measured, and the question it posed ("enumerate the drain's list entries and
diff them") cannot be asked: there is no list of objects to enumerate. Re-derived
from the image, the drain and the registration are these:

```
FUN_0203d864 (0x0203D864), r0 = the object the caller chose
  0203D868  mov  r5,r0
  0203D870  str  r0,[r5,#0x1a4]        ; obj[0x1A4] = 0  (registration sequence)
  0203D874  ldr  r0,[r5,#0x184]        ; count   <- exactly one per call: the marker
  0203D87C  beq  0x203d8a8             ; nothing registered, leave
  0203D884  mov  r1,r4 (=0)            ; always index 0: pop the head, never scan
  0203D888  add  r0,r5,#0x17c          ; &container; container = obj + 0x17C
  0203D88C  bl   0x020eee0             ; Battles::PtrArray::remove(container, 0)
  0203D898  bl   0x0204ca50            ; hand the popped node to [0x021544C4]'s +0x30
  0203D89C  ldr  r0,[r5,#0x184] ; bne 0x203d884   ; until the count reaches 0
  0203D8AC  bl   0x020eedc8            ; then release the container

FUN_0203d814 (the registration), r0 = object, r1 = callback
  0203D82C  bl 0x204c6e4               ; node = alloc(0xc, 0x02144CD0, 0x11A8)
  0203D838  ldr r3,[r5,#0x1a4]         ; seq  = obj[0x1A4]
  0203D844  str r2,[r5,#0x1a4]         ; obj[0x1A4] = seq + 1
  0203D848  str r4,[r1]                ; node[0] = the callback object
  0203D84C  stmib r1,{r0,r3}           ; node[1] = 0, node[2] = seq
  0203D850  add r0,r5,#0x17c ; bl 0x20eeeb0    ; push_back(&obj[0x17C], node)

Battles::PtrArray::push_back (0x020EEEB0), r0 = container, r1 = value
  020EEEC4  str r1,[r5,#8]             ; count += 1        (container = addr-8)
  020EEED8  str r4,[r1,r0,lsl#2]       ; data[count-1] = value
```

So the layout is: the container is the object's member triple at `+0x17C` —
`{vptr, data, count}` at `+0x17C/+0x180/+0x184` — and each entry is a 12-byte
node `{callback, 0, sequence}`, with the running sequence also mirrored at
`obj + 0x1A4`. The earlier note that recorded the node as `{callback, field, 0}`
had the third word wrong; it is the sequence number, and it is what
`FUN_0203d814` increments.

There is no "unregister-all list of objects". `FUN_0203d864` is called from
**one** site with **one** object, the mission-load pump:

```
020F68A4  ldr  r6,[pc,#0x2b4]   ; literal 0x020F6B60 = 0x0215CF68
020F68A8  ldr  fp,[pc,#0x2b4]   ; literal 0x020F6B64 = 0x0215CE28  the callback
020F68AC  ldr  r5,[pc,#0x2b4]   ; literal 0x020F6B68 = 0x02152034  the object
020F692C  ldr  r7,[r5]          ; the object, read fresh every pass
020F693C  bl   0x0203d864       ; unregister-all(r7)
020F697C  bl   0x0203d814       ; register(r7, fp) - the same object, again
```

The pc-relative offsets are worth writing out exactly, because two earlier
passes in this document added them wrong and so named the wrong global. For
`ldr rX,[pc,#imm]` the literal sits at `pc + 8 + imm`: `0x020F68AC + 8 + 0x2B4 =
0x020F6B68`, which holds **`0x02152034`**. Decoding every pc-relative `ldr` in
the image and looking up the *value* at the literal (the literal's address is
not the global) gives:

- `0x02152034` — named by **82** literal words and read at **86** pc-relative
  sites (`build/lb_imgxref.py refs 0x02152034`, `... range 0x02152034
  0x02152038`; *Corrected at this audit:* an earlier pass of this document said
  "60 sites", and that figure does not reproduce with this scan). The port
  already knows the word: `lb_field.cpp:737`
  and `lb_widemap.cpp:44` both say `view = *(u32*)0x02152034`, "func_02039A5C
  stores it". **It is the field view pointer.**
- `0x0215CE28` — the callback, named by exactly **one** site: `0x020F68A8`, the
  pump. It belongs to this loop alone.
- `0x02158A58` — what an earlier pass called the object slot. It is the literal
  at `0x020F6B6C`, dereferenced at `0x020F68C0` (`ldr sb,[r0]`) for something
  else in the same function. Not the slot.

That also retires a sentence from the previous section: the game does not "walk a
table of member offsets and call the `PtrArray` removal at each". The offset is
the constant `+0x17C`, and the only variability is which object the global holds.

## The two ledgers that settle it

`0x0203D874` executes exactly once per drain call, and it is a load of
`obj + 0x184`, so one PC-filtered journal (`LB_WATCH_PC=203d874`) is a complete
census of the drain: `obj = addr - 0x184`, `count = value`. Paired with
`push_back`'s two stores (`20eeec4`, `20eeed8`), the same recorder gives every
insertion. Four boots, one per configuration, `build/lb_ai4_boots.sh`:

| | drain calls | objects and counts | `push_back` calls |
|---|---|---|---|
| four-army | 20 | 19 × `0x0224B4E8` count 0; **1 × `0x0224B4D0` count `0x022536AC`** | 4,086 |
| three-army | 205 | all `0x0224B4E8` count 0 | 3,993 |

The bad call is the last one in the four-army boot: `insn 163,997,791`,
`cyc 3,018,128,204`, `lr 0x020F6940` — the pump's own return address, so the
caller is confirmed rather than inferred. And in every configuration, the object
the pump tears down is the *same* one, `0x0224B4E8`, with an empty container.

Neither boot registers anything during the load: the `push_back` population comes
from two call sites (`lr 0x020EEECC`, the realloc helper `push_back` itself calls
at `0x020EEEC8`, and `lr 0x0210E95C`), and **neither is `0x0203D858`**, which is
what `FUN_0203d814`'s call would leave in `lr`. So "the fourth army leaves a
registration" — the title of this document — is false as stated. There is no
registration. What the fourth army leaves is a **pointer in the wrong global**,
and that is why a `BitArray2D` reaches `PtrArray::remove`.


## One write, and the array that made it

`0x02152034` is a static word, so a four-byte address watch on it
(`LB_WATCH=02152034:02152038`, `LB_WATCH_RW=w`) journals every write it ever
receives, with PC and LR. Over a whole boot — `build/lb_ai4_boots.sh`, tags
`sj4w` / `sj3w`:

| write | four-army | three-army |
|---|---|---|
| BSS zeroing | `pc 020008C8`, insn 10,777,155 | same, insn 10,777,155 |
| the view is installed | `0224B4E8` by `pc 02039A90` (lr `02038238`), insn 145,326,879 | `0224B4E8`, same PC, insn 145,319,224 |
| the view is overwritten | **`0224B4D0` by `pc 020366B8` (lr `020FD334`), insn 162,588,305, cyc 3,014,682,626** | *absent* |

That is the first divergence between the two configurations, and there is exactly
one of them. It lands between the pump's 19th and 20th pass (drain #19 at
`insn 162,576,643`, #20 at `insn 163,997,791`), which is why the 20th pass is the
one that fails.

The second write is the game's own allocation of the view, matching what the
port's comments already say about this global:

```
02039A78  mov r0,#0x1b0 ; bl 0x204c6e4     ; allocate 432 bytes
02039A88  bl  0x203810c                    ; construct it
02039A8C  ldr r1,[pc,#0xb4]                ; r1 = 0x02152030
02039A90  str r0,[r1,#4]                   ; [0x02152034] = the new view
```

The third write is not a store to a view pointer at all. Read at `0x0203669C`:

```
020366A0  ldr  r2,[pc,#0x2c]        ; r2 = 0x02152000
020366A4  ldrb r0,[r1,#5]           ; r1 = 0x02151F40: a pending-load counter
020366A8  sub  r0,r0,#1
020366AC  ands r3,r0,#0xff
020366B0  strb r0,[r1,#5]           ; one fewer load still outstanding
020366B4  ldr  r0,[sp]              ; the record that just finished loading
020366B8  str  r0,[r2,r3,lsl#2]     ; array[remaining] = record
```

A load-completion routine indexing an array by how many loads are still out
standing. The array's extent is pinned statically: `0x02152000` is named by
exactly two pc-relative sites — `0x020366A0` here and `0x020366F0` in
`FUN_020366D8`, the "all loads finished" pass that loops
`for i in 0..[0x02151F70]` over the same array, disposing each entry with the very
`FUN_0204CA50` the drain uses — while `0x02152030`, the next word, is named by
**12** literal words as a field of its own (`build/lb_imgxref.py refs
0x02152030`; *Corrected at this audit:* this document earlier said 28 sites,
which does not reproduce). So the array is `0x02152000 .. 0x0215202C`:
**twelve entries**, and `0x02152030` starts the block whose `+4` is the view.

The index is a count, and the count scales with the number of armies
(`build/lb_ai4_boots5.sh` / `boots6.sh`, tags `aw4b` / `aw3b` / `aw2b`; the total
is also read live at the pump stop):

| configuration | loads registered | highest completion store |
|---|---|---|
| two armies | 8 | `0x0215201C` — inside |
| three armies | **12** (`[0x02151F70] = 0x0C` live) | `0x0215202C` — the last legal entry |
| four armies | **16** (`[0x02151F70] = 0x10` live) | `0x0215203C` — **four words past the array** |

Four records per army; an array sized for three. The four-army overflow, verbatim:

```
pc 020366B8 addr 0215202C val 02255188   index 11 - the last legal entry
pc 020366B8 addr 02152030 val 02253480   index 12 -> the block's own counter
pc 020366B8 addr 02152034 val 0224B4D0   index 13 -> THE VIEW POINTER
pc 020366B8 addr 02152038 val 0224B3B4   index 14 -> the block's +8
pc 020366B8 addr 0215203C val 0224B2B4   index 15 -> the block's +0xC
```

and the same record, filed where it belongs, in the three-army control:

```
pc 020366B8 addr 02152020 val 0224B4D0   index 8 - inside the array, harmless
```

So `0x0224B4D0` is not an intruder and was never "registered" for anything. It is
a load record in both boots. Only its slot differs: index 8 with three armies,
index 13 with four — and index 13 *is* the view pointer.

## The two objects, side by side, at the same pump pass

Stopping each boot at its own 20th pump pass (`--drain-snapshot <ordinal>`) and
reading live RAM gives control and failure in one shape each:

```
three-army, insn9 163,696,031:  slot [02152034] = 0224B4E8
  object 0224B4E8   container 0224B664 = obj+0x17C:
                    vptr 0214FAC8  data 00000000  count 0
                    -> Battles::PtrArray (N7Battles8PtrArrayE): the premise holds
  obj[0x1A4] = 0                                -> nothing registered, drain leaves

four-army,  insn9 163,997,791:  slot [02152034] = 0224B4D0
  object 0224B4D0   container 0224B64C = obj+0x17C:
                    vptr 0214FA94  data 022536AC  count 022536AC
                    -> Battles::BitArray2D (N7Battles10BitArray2DE): count is a pointer
  obj[0x000] = 00000008                         -> not a vtable: not a polymorphic object
```

They sit `0x18` apart (`0x0224B4D0 + 0x18 = 0x0224B4E8`), and one peek puts both
headers in view at once:

```
live 0224B640..0224B680:
  0214FDF4 02253F3F 02250000 | 0214FA94 022536AC 022536AC | 0000002C 00000000 00000000
                                ^ the BitArray2D at 0224B4D0 + 0x17C
  0214FAC8 00000000 00000000 | ...
   ^ the PtrArray at 0224B4E8 + 0x17C, empty
```

And the two are not two objects. Reading the low words of `0x0224B4D0`:

```
0224B4D0: 00000008  0224D500  00005544  000001B0  02249608  0224B698
                                              ^ size        ^ one past the end
0224B4E8: 0224B92C  0224B6BC  0224B724  0224B78C  02143FB0  00000000
   ^ the view's own first word — the same words the peek shows at 0224B4D0 + 0x18
```

`+0x0C = 0x1B0` is the size `FUN_02039A5C` asked `FUN_0204C6E4` for, `+0x14 =
0x0224B698 = 0x0224B4E8 + 0x1B0`, and the payload begins at `+0x18`. So
`0x0224B4D0` is the **allocation header of the view itself**, not a second
object: header at `0x0224B4D0`, view at `header + 0x18`. The first word is small
(`8` with four armies, `9` with three — a live count, not a vtable), which is why
the earlier pass called the object "not polymorphic". It is polymorphic; the
pointer in the global is just one step too early.

That makes the failure a pure off-by-`0x18`: the pump asks for
`unregister-all(view)`, gets the header, and calls `PtrArray::remove` on
`header + 0x17C`, which is `view + 0x164` — the view's `BitArray2D`. A loaded
level asset legitimately owns a `BitArray2D` — the asset's grid. It is the *view*
that owns a `PtrArray`, at `+0x17C`. Handed the header instead, the drain reads
the grid's buffer pointer as a count, and the shift begins.

## The ordering, and why the bad pointer is a cause

| event | insn | cyc |
|---|---|---|
| the overflow store `array[13] = 0224B4D0` | 162,588,305 | 3,014,682,626 |
| the drain call on `0x0224B4D0` | 163,997,791 | 3,018,128,204 |
| the first store landing on a cartridge cell | 166,700,387 | 3,025,560,375 |

Separate boots of the same route — the cycle stamps agree across them to within a
few cycles, which is what makes the ordering safe to state. The bad pointer
precedes the first corrupting store by 4.1 million instructions and the drain
that consumes it by 1.4 million, so it is the cause and not a casualty.

## The store's routine, and what it holds

The routine that performs the overflow store is ARM code spanning roughly
`0x020365FC .. 0x020366CC` (conditional return at `0x020366C4`; no `push {lr}`
prologue exists anywhere in `0x02035000..0x020366C0`, so its entry is above that
range and is not pinned here). What it does around the store is a loop over the
load block:

```
020365F0  ldrb r7,[sl,#5]           ; sl = 0x02151F40: the same block
020365FC  add  r4,sl,#4             ; r4 = the block's table
02036600  ...                       ; per-entry: ldrb [sl,#5], ldrh [sl,#0xa],
                                    ; mla into the table, blx 0x02045AE8, bl 0x020851F8
02036660  and  r8,r0,#0xff ; cmp r8,r7 ; blo 0x2036600
02036670  ... bl 0x02101300         ; two attribute writes on fp
02036690  mov r0,r6 ; mov r1,fp ; bl 0x020FD318    ; build a 0x54-byte load-request
0203669C  ...                                       ; record from its own literals
020366B8  str r0,[r2,r3,lsl#2]      ; file the finished record
020366C8  bl  0x020366D8            ; "all loads finished": dispose the array
```

`FUN_020FD318` is not a caller: it fills a 0x54-byte request record (memset through
`0x02110510`, then stores two globals at `+0xC`/`+0x14` and the argument at `+4`).
Its `pop {r3,r4,r5,pc}` does not restore `lr`, so on return `lr` still holds
`0x020FD334`, the link inside it. That is why the journal's `lr` for the overflow
store reads `0x020FD334` in both boots — it is the nearest recorded link, not the
call edge. Stopping a four-army boot at `insn 162,588,305` shows the routine's
registers primed for exactly that store:

```
r0=0224B4D0  r1=02151F40  r2=02152000  r3=0000000D  sp=02150CCC
   record       block        array        index 13
```

and its trace window carries the edge `0x02036698 -> 0x020FD318` and the memset
loop that follows it.

The array is consumed by `FUN_020366D8`, which walks
`for i in 0..[0x02151F40+0x30]` and hands each entry to `FUN_0204CA50` — the same
disposing call the drain makes at `0x0203D898`. So the entries are the game's own
load-completion records, and the pump tears the level down through that same
disposer once the loads finish.

## Observed, and what is inference

Measured, with the recording that produced it:

- The layout of `FUN_0203d864` / `FUN_0203d814` / `push_back`, read from the
  image; the container is the member triple at `+0x17C`, not a separate list.
- One drain object in every configuration: `0x02152034`'s value, read fresh each
  pass by the pump at `0x020F692C`.
- Drain census: 20 calls (four-army) / 205 (three-army); the only call whose
  object is not `0x0224B4E8` is the four-army boot's last, on `0x0224B4D0`.
- `push_back` census: 4,086 (four-army) / 3,993 (three-army) insertions, from two
  call sites only — `0x020EEECC` (its own realloc helper) and `0x0210E95C`. **No
  insertion in either boot has `lr = 0x0203D858`**, the registration's call site,
  and no insertion targets `0x0224B64C` or `0x0224B664`.
- The view's container at `0x0224B4E8 + 0x17C` is empty (`vptr 0x0214FAC8`,
  `data 0`, `count 0`) and `obj[0x1A4] = 0` at the control's 20th pass.
- `0x02152034` is written three times (four-army) or twice (three-army), each with
  PC, LR and instruction ordinal.
- The array at `0x02152000` and its twelve-word extent; the completion count per
  configuration (8 / 12 / 16) and every completion store address.
- The live words of `0x0224B4D0` and of the other live entries, in both boots.

Inference, flagged as such:

- That `0x0224B4D0` is the **allocation header of the view block**. It is `0x18`
  below the payload pointer the allocator returned, its `+0x0C` is exactly the
  requested size `0x1B0`, and its `+0x14` is exactly `payload + 0x1B0`. Two other
  live entries (`0x02255188`, `0x0224B2B4`) satisfy the second relation but not
  the first, so `+0x0C`/`+0x14` are not proven to be (size, end) in general. The
  relation holds for the entry that matters; the record's general layout is not
  established.
- That the twelve-word extent is the array's real bound rather than an artefact of
  where the next static global happens to sit. Two independent facts pin it — the
  completion count never exceeds twelve without damage, and the first store past
  twelve lands on a word with 28 other named readers — but no symbol or size
  declaration for the array was found.
- That "four records per army" is a rule rather than a property of this map. It is
  measured at 8, 12 and 16 for two, three and four armies on one map (the stock
  Pond); other maps were not run.

## The recipe that works

Nothing here needs a rebuild. Per question, two boots:

```
# 1. journal the container's own stores and their instruction ordinals
build/lb_ai4_probe.py --tag jn5 --warp --fault-only --fault-cycles 200000000 \
    --watch-max 8192 \
    --lb-env 'LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;\
LB_WATCH=02000000:02800000;LB_WATCH_PC=20eef14,20ef0e4,20ef10c;LB_WATCH_RW=w'

# 2. stop the next boot at the printed ordinal, on the SAME route timing
build/lb_ai4_probe.py --tag st5 --warp --final-steps 1 --final-settle 100000 \
    --stop-insn 166700387 --trace-tail 80 \
    --lb-env 'LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5'
```

Only the *last* route step may be shortened, because that step is a pure wait
after the tap that starts the mission load; changing an earlier step's settle
moves every later tap and with it the instruction count of the failure. That
turned out to be more conservative than reality: shortening the last **two**
steps (`--final-steps 2 --final-settle 1000000`, i.e. dropping the settles after
"opponent: Start" and "settle in game") leaves the ordinals identical — the pump
pass recorded at `insn 163,997,791` by the full-route ledger is reached exactly on
the truncated route. Stopping short of the mission load is the only thing that
breaks the correspondence.

The three recipes that answered this question, each a separate boot:

```
# a. every drain call, whole boot: obj = addr - 0x184, value = count
build/lb_ai4_probe.py --tag ld4 --warp --fault-only --fault-cycles 400000000 \
  --ledger drain --ledger push \
  --lb-env 'LB_AIOPP_FOUR=1;...;LB_WATCH_PC=203d874,20eeec4,20eeed8;LB_WATCH_RW=w'

# b. every write the view pointer ever receives
build/lb_ai4_probe.py --tag sj4w --warp --fault-only --fault-cycles 400000000 \
  --ledger slot:02152034 \
  --lb-env '...;LB_WATCH=02152034:02152038;LB_WATCH_RW=w'

# c. stop at one pump pass and read the object, the array and the load block live
build/lb_ai4_probe.py --tag sn4bad --warp --final-steps 2 --final-settle 1000000 \
  --drain-snapshot 163997791 \
  --peek 02151f40:02151f50 --peek 02151f70:02151f74 \
  --peek 02152000:02152050 --peek 0224b4d0:0224b500 --peek 0224b640:0224b680 \
  --lb-env 'LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5'
```

`--ledger drain` counts calls through `0x0203D874` (`ldr r0,[r5,#0x184]`, one per
call); `--ledger slot:ADDR` journals any address; `--drain-snapshot <insn>` stops
on the ledger's own ordinal, which is why the snapshot and the ledger cannot
disagree about which pass they describe.




## The next question, narrowed to one

*(Resolved above — "The store's routine, and what it holds" and "The registration
never happens at all". Kept as written, because the question it posed — enumerate
the drain's entries and diff them — turned out to be unaskable: the drain has no
entry list.)*

Everything above is measured at the *removal*. What is still unexplained is why
the unregister-all loop reached this particular object at all. The drain takes
its entries from a list and calls `remove` at `obj + 0x17C` for each; for the
object it processes here (`0x0224B4D0`) that member is a `BitArray2D`, and the
object's own first word is `0x00000008` — not a vtable pointer — so it is not
the kind of object the drain was written for. It is already in the list before
any shift damage exists (the stop is at the first corrupting store).

The next probe is therefore one comparison: enumerate the entries the drain
iterates in a three-army boot and in a four-army boot, and diff them. An entry
present only with the fourth seat is the registration the title of this document
is about, and the one read that put it there is the last unknown.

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
- The ARM9 stack sits at `0x027E36B8`, which is *inside the mirror window*
  (it aliases `0x023E36B8`). A probe that bounds RAM at
  `0x02000000-0x02400000` calls the game's own stack unmapped — and
  `lb_patches.cpp`, `lb_cunits.cpp`, `lb_music.cpp` and `lb_balance.cpp` all use
  exactly that bound for their `guest_ptr()` style guards (79 sites;
  `check_in_ram` at `lb_patches.cpp:2840` is the one place that carves the stack
  out, with the comment "the stack is in DTCM", which this pass has not yet
  confirmed either way).
- `watch_addr` matches the address **as given** (`bus.cpp:469-498`,
  `lb_watch_extra` at `296-311`). A store issued through the mirror
  (`0x024E_xxxx`) is therefore invisible to a range written in the static window
  (`0x020E_xxxx`) and vice versa, even though both reach the same cell. Any
  address-range watch over mirrored RAM has to be paired with the PC filter
  (`LB_WATCH_PC`), which is address-agnostic — that is what finally caught the
  writer.
- Deep trace gates the entire watch path. `bus_write_u32`
  (`recompiler/armv4t/runtime_arm.h:303`) takes a fast path that `memcpy`s into
  the RAM image and bumps the page generation but never reaches `ring_push`; the
  fast path is taken exactly when `g_runtime_deep_trace` is 0. Serve mode leaves
  it on (`main.cpp:1966-1973`, only `NDS_DEEP_TRACE=0` clears it) while
  interactive play mode clears it at startup (`main.cpp:1917-1923`). A watch
  that records nothing while the page counter keeps moving is this, not a broken
  filter.
- The boot copy is a counter baseline: every image page ends boot with exactly
  one store per byte of its 4 KB, i.e. generation **4096** (byte stores at
  pc `0x020009B8`/`0x020009DC`, lr `0x020008A4`). Anything above 4096 is runtime
  traffic, and comparing that one number between a failing and a passing boot
  answers "was this code page written at all?" with no watch armed.
- There is **no conditional breakpoint**, but there is an exact stop by
  instruction count. `run_to_pc` is unconditional and terminal, and the `cmd ==`
  chain offers no predicate — so a repeated-stop probe can only ever observe the
  first hit of an address in a boot. What works instead: the bus journal carries
  `insn`, the ARM9 instruction ordinal of every recorded access, and
  `run_to_event insn9 N` stops the guest on that ordinal (`insn9` is
  `g_insn_count[0]`, `io.cpp:2314`). That is how the first corrupting store was
  caught with its registers.
- Stopping at an ordinal only works if the boot is the **same boot**. The route's
  taps, not the emulated speed, decide when the mission load starts; pausing
  mid-settle of an *earlier* step moves every later tap and the failure lands at
  a different instruction count. Only the final route step (a pure wait after the
  tap that starts the load) may be shortened.
- A journal that is not PC-narrow is a journal that is empty: during a mission
  load the container's own stores run at roughly 20-40 per entity, the ring
  holds 16,384 and the server copy caps at 8,192, so the interesting events are
  evicted long before the read.
- `runtime_trace` (`max` capped at 4,096) carries `r0-r5`, `r12`, `sp`, `lr` per
  event — the context the bus journal lacks — but 4,096 events is a window of a
  couple of thousand instructions, so it is only useful next to a stop placed by
  `run_to_event`.
- Settling the warp through the mission load runs the entire failure before a
  break can be armed; the last route steps have to be shortened.

- `--stop-insn` arms the stop **after** the warp, so it can only reach an ordinal
  the truncated route has not already passed. The full route settles through the
  mission load and is past `insn 358M` before any stop is armed; `--final-steps 2
  --final-settle 1000000` parks it near `insn 160M`, which is where a stop at
  `162,588,305` or `163,997,791` is reachable. An unreachable ordinal still
  answers `reached: True`, with the post-warp machine — the same trap as a
  terminal `run_to_pc` re-read.
- The bus journal's `insn` stamp and `run_to_event insn9` are not the same tick.
  Stopping at the ordinal a store reported landed about forty instructions short
  of it, inside a helper the storing routine had just called. Close enough to
  read the registers a store is about to use, not close enough to read the store.
  The gap is tens of instructions, never the millions that separate the events
  here, so the ordering conclusions stand.
- A journal's `lr` is **the last link the core recorded**, not the caller.
  `FUN_020FD318` returns with `pop {r3,r4,r5,pc}` — `lr` is not in the list — and
  it had itself called a memset, so every store in its caller carries
  `lr = 0x020FD334`. Read as a call edge that names a record-filling helper which
  calls nothing at all.

Tools left in the ignored `build/`: `lb_asm.py` (guest ARM/THUMB assembler over
`port/generated` mnemonics), `lb_dis.py` (capstone disassembly/hexdump of the
static image; capstone is in the `/tmp/lbvenv` venv), `lb_imgxref.py` (literal
and xref lookup over the static image — `pc + 8 + imm` for `ldr [pc,#imm]`, and
it prints the value at the literal, which is the global, not the literal's own
address), `lb_ai4_probe.py` (boot, warp, stop-by-ordinal, dump, rings, heap
scans; this pass added `--ledger drain|push|slot` for whole-boot censuses,
`--drain-snapshot <insn>` to stop at one pump pass, `--peek lo:hi` to read live
RAM at a stop and diff it against the cartridge, and `--snapshot-obj`),
`lb_ai4_boots.sh` and `lb_ai4_boots{2,4,5,6,7,8,9}.sh` (one configuration per
boot — each round is a separate script because every stop in a boot is
one-shot) and `lb_ai4_regress.sh` (four boots: three controls must stay at zero
shift-runs-on-code, the four-army case must still reproduce — `--expect-fixed`
once it does not).
`tools/lb_rtti.py` already names vtables; the RTTI name string sits right after
each vtable's method list in the image.

## The registration never happens at all

The cleanest recording is the smallest one. `FUN_0203d814`'s only store that can
identify it is the sequence bump at `0x0203D844` (`str r2,[r5,#0x1a4]`,
`obj[0x1A4] = seq + 1`), and `FUN_0203d864`'s is the reset at `0x0203D870`
(`str r0,[r5,#0x1a4]`, `obj[0x1A4] = 0`) — one per drain call, so it doubles as a
call census. Watching those two PCs and nothing else, over a whole boot, with a
range wide enough to cover the heap (`LB_WATCH=02151f40:02800000`,
`LB_WATCH_PC=203d844,203d870,203d874`, `LB_WATCH_RW=w`, `build/lb_ai4_boots9.sh`):

```
four-army:   0203D870 W x20    0203D844: none
three-army:  0203D870 W x205   0203D844: none
```

Twenty and two hundred and five drains, and **no registration in either boot** —
not for the view, not for any object in the heap. The pump does hold a
`bl 0x0203d814` at `0x020F697C`, but that path never reaches its counter store:
either it is not taken or the function returns before it. Which of the two is not
established; that nothing registers is.

This is the sentence the whole investigation turned on. The drain is not walking
a registration left behind by the fourth army; with the fourth army the drain is
walking **an object that was never meant to be drained**, because the global that
names it was overwritten by an array store.

## Summary: which kind of fault this is

Of the candidates offered, the evidence supports **something else**, and the
something else is specific:

- **Not a wrong object being registered.** Nothing is registered in either boot;
  the container the pump tears down is empty in both (`count 0`, `data 0`,
  `obj[0x1A4] = 0`), and no `push_back` in either boot comes from the
  registration's call site.
- **Not a wrong member being selected for registration.** No member is
  registered at all. The drain's `+0x17C` is the correct member for the view.
- **Not a wrong cleanup-list/container relationship.** The container is the
  object's own member triple, used identically by `FUN_0203d814` and
  `FUN_0203d864`.
- **It is a static-array overflow in the level loader, caused by the fourth
  army.**

The chain, end to end:

1. `LB_AIOPP_FOUR=1` seats a fourth army (`lb_patches.cpp:24081`).
2. The level's load block at `0x02151F40` registers **16** pending loads instead
   of 12 — four per army, measured at 8 / 12 / 16 for two / three / four armies,
   and read live as `[0x02151F70] = 0x10` against `0x0C`.
3. `FUN_020366D8`'s completion routine stores each finished record at
   `array[remaining]` with `remaining` counted down from that total, into the
   array at `0x02152000`, whose extent is twelve words: with 16 loads the last
   four stores are `0x02152030`, `0x02152034`, `0x02152038`, `0x0215203C`.
4. `0x02152034` is the field view pointer — the port's own code reads it as such
   in `lb_field.cpp`, `lb_widemap.cpp` and `lb_palette.cpp`. It now holds a load
   record, `0x18` below the view.
5. The mission pump at `0x020F692C` reads that global fresh and calls
   `unregister-all` on it at `0x020F693C`.
6. The drain takes `obj + 0x17C`, which is `view + 0x164` — a `BitArray2D` — and
   calls `Battles::PtrArray::remove` on it. The `BitArray2D`'s second word is a
   buffer pointer, read as a count: 36 million.
7. The shift walks upward through main RAM, crosses the 4 MB mirror, and writes
   over the cartridge's own code. 64 bus faults, 3 shift runs on code.
   (*Corrected, below under "Regression":* the "3" is how many times the harness
   printed its header line, once per ring sample; the damage journaled per sample
   was 40 runs. The figure safe to quote as a count is the 64 bus faults.)

Ordering, from separate boots of the same route: the overflow store at
`insn 162,588,305` / `cyc 3,014,682,626`; the drain call that consumes it at
`insn 163,997,791` / `cyc 3,018,128,204`; the first store landing on a cartridge
cell at `insn 166,700,387` / `cyc 3,025,560,375`. The bad pointer predates the
corruption by 4.1 million instructions, so it is the cause and not a casualty.

What remains open is only how deep to go: whether the array's twelve-word size is
a fixed constant to raise, whether the load count is what should be capped, and
whether `FUN_020366D8`'s completion store should be bounds-checked at all. None
of it has been changed — no fix, no `vptr` guard, no patch to the loader. The
four-army case still fails exactly as before, and the three controls are still
clean.
*(Superseded by the section below the rule, which is the fix and its
verification: the array's size is what was wrong, twelve words was raised to
thirty-two by moving it, and the four-army case no longer fails. This paragraph
records the state at the end of the investigation and is left as written.)*
---

## The fix: the array was twelve words, four armies need sixteen

*Written when the fix was implemented. Everything above is the investigation as
it ran and is unchanged; this section records what was established after it and
what was done.*

**Status, audited 2026-12-09: the load-completion overflow is fixed and
verified, and four-army play is still broken for a different reason.** With the
fix, four armies load 16 completion records with no bus fault and the drain is
never handed anything but the view; the same binary with `LB_LOADARR_OFF=1`
reproduces the original failure at 64 bus faults (every figure below names the
log it came from, under `build/logs/ai4-final/`, and
`python3 build/lb_ai4_tally.py` re-derives the tallies from those logs). Four
armies still do not build anything once the level has loaded. That is not this
overflow, it is not investigated here, and it is filed as a separate follow-up
in `docs/BACKLOG.md`. What this fix is claimed to cover is stated in
"Limitations, as of this audit" and nowhere beyond it.

### The array, end to end

Proven from the lifted code and from a bus watch over the twelve words for a
whole boot (`build/lb_imgxref.py`, `build/lb_ai4_probe.py --watch`):

- The loader's counters are one block at `0x02151F40`: `+0x05` the loads still
  expected, `+0x30` (`0x02151F70`) the loads the level has registered. The
  records sit at `block + 0xC0` = `0x02152000`.
- `FUN_02036550` is a load landing. It reads the pending count and stores the
  finished record at `array[count - 1]` — the `str r0,[r2,r3,lsl #2]` at
  `0x020366B8`. The index counts **down**, so a level that registers n loads
  fills indices n-1 down to 0.
- `FUN_020366D8` runs once, when the last load lands. It walks
  `array[0 .. [0x02151F40+0x30]-1]`, reads each entry (`0x020366F8`,
  `0x02036700`), frees the record, and stores zero back over the entry
  (`0x02036708`: `r5` is zeroed once before the loop). Measured on the moved
  array: the sixteen words all read back zero after the walk, and the walk is
  the array's last user — nothing reads it afterwards.
- Nothing else in the image *names* the array. Exactly two literal words hold
  `0x02152000`: `0x020366D4`, in the landing routine, and `0x02036728`, in the
  walk. No literal names any word `0x02152004..0x0215202C`, and no `movw`/`movt`
  pair anywhere builds an address in the range
  (`build/lb_imgxref.py range 0x02152000 0x02152030` reports 2 literal words,
  0 movw/movt pairs). A word scan of every extracted ARM9 image for a value that
  reaches the range through the bus's 4 MB mirror finds the same two and no
  others (`build/lb_imgxref.py mirror 0x02152000 0x02152030` → 2, in
  `section_static`; 95 images scanned: static, ITCM, DTCM and 92 overlays).
  *Corrected, and it matters:* an earlier pass of this document claimed no
  immediate-offset access from a base within `0x2000` below the range reaches
  into it either. That is wrong — the same scan reports **51** base-plus-offset
  pairs from bases within `0x2000` below it (96 such pairs counting far bases
  with large immediates), from bases at `0x021510D0`, `0x021510E8`, `0x02151344`,
  `0x02151350`, `0x02151354`, `0x02151358`, `0x02151DD8` and `0x02151EB8`. A
  static scan cannot rule those out, so the claim that only the loader touches
  these words rests on the runtime watch in the next bullet, not on the scan.
- A bus watch over all twelve words, with the array left where the cartridge has
  it (`LB_LOADARR_OFF=1`, three armies, whole boot,
  `build/logs/ai4-final/oldrd3.out`): 4,127 accesses, of which the only ones that
  ever saw a value that was not zero were `0x020366B8` (12 writes) and
  `0x020366F8` / `0x02036700` (12 reads each); `0x02036708` wrote zero back over
  all twelve. Every other access — 4,067 reads — read zero, because the array is
  the tail of a zero run in the cartridge image, which is why reading it looks
  harmless. (An earlier pass quoted 12,333 accesses and "twenty-five other PCs";
  that run's log is not on disk and the figures were not reproduced. The numbers
  above are from the boot named here, and were re-counted at this audit from the
  archived ring — deduplicated by sequence number, because the ring is copied
  non-destructively and the same event appears in every later sample
  (`python3 build/lb_ai4_tally.py oldrd`): 4,091 reads and 36 writes, 43 distinct
  PCs. The same watch on a fixed four-army boot (`oldrd.out`) is 4,451 reads and
  12 writes, 4,463 events from 40 distinct PCs — 39 readers plus the BSS
  initialiser `0x020008C8`, which is the only thing that ever writes those twelve
  words once the array has moved — and not one of the 4,463 accesses saw a value
  that was not zero.)
- Where "twelve" comes from: there is no declared capacity to read. `0x02152030`
  is named by twelve literals of its own, `0x02152034` — the field view — by
  eighty-two, `0x02152040` by one. Twelve words is the room between the array's
  base and the next named global. *Assumption, still unproven: that the original
  developers sized it to that room deliberately.*
- The array is per level, not per boot: the block's counters are set up with the
  level, the walk zeroes the entries, and the level's second load pass reuses
  the same twelve words.


### How many records the game produces

Two censuses: before the fix, reading `[0x02151F70]` live
(`build/lb_ai4_counts.sh`, `build/lb_ai4_counts2.sh`); after it, the check
described below printing the same number (`build/lb_ai4_maps.sh`, and the same
line in the regression).

| Map | map file | real starts | armies seated | records | peak index |
|---|---|---:|---:|---:|---:|
| The Pond | `mp01` | 4 | 2 | 8 | 7 |
| The Pond | `mp01` | 4 | 3 | 12 | 11 |
| The Pond | `mp01` | 4 | 4 | **16** | 15 |
| the forest mine | `z/01` | 4 | 3 | 12 | 11 |
| the forest mine | `z/01` | 4 | 4 | **16** | 15 |
| Lost Lagoon | `mp23` | 3 | 3 | 12 | 11 |
| Dryside | `mp21` | 3 | 3 | 12 | 11 |
| The North Lands | `mp16` | 3 | 3 | 12 | 11 |
| The Divide | `mp15` | 4 | 4 | **16** | 15 |

The count is **four records per army seated**, and it does not move with
terrain, object count, unit composition, faction, or this port's own features:
stock factions 0-5, Custom (saved team) and Randomizer armies, allied and
free-for-all, the larger sprite pool on and off, and the hero-sheet feature on
and off all gave 16 at four armies and 12 at three. A map with three start
spots seats three armies, which is why four of the rows above stop at 12 even
when a fourth army is asked for.

The highest count observed is 16, and 16 is the ceiling for the shipped game:
the match setup's record has four seats and this port's extra-opponent patch
caps at three computers plus one human. What is **not** established is anything
outside that: the campaign and multiplayer paths were not measured, and no map
with more than four start spots was found in the Free Play list.

### The three storage options, weighed

- **A. A larger static array where it is.** Not available. The array's extent is
  the gap to the next named global at `0x02152030`, and the thirteenth word is
  the field view at `0x02152034`. Extending in place *is* the defect; moving the
  globals that follow it is forbidden by the brief and would break the code that
  reads them by absolute address.
- **B. Dynamic storage.** The address exists only as two literal words in the
  cartridge's own code; the level's first load pass registers records before
  any port hook could allocate; and the array has to survive until the walk.
  Making it dynamic still means rewriting those same two literals, and adds an
  allocation whose failure must be handled and whose lifetime spans the level
  load — more moving parts for the same effect.
- **C. Redesign the bookkeeping.** Unnecessary: the count is known, the format
  and the completion semantics are unchanged, and nothing else uses the array.

**Chosen: a correctly-sized static array, moved.** The records keep their
format, their order, the count that indexes them and the level's reset; what
changes is where the words live. This is BR-0081's pattern on the same loader
with the same shape of problem — the two literals pointed at a wider block in
docs/412's zero run, claimed only while that block is zero.

Width: 16 is what four armies needs. What is installed is 32 words — 128 bytes
at `0x023F9540`, between the model-record extension at `0x023F9010..0x023F94C0`
and the teal block at `0x023F9800`. 32 rather than exactly 16 mirrors the
doubling BR-0081 chose for the model records, and costs 128 bytes that are zero
in the image. It is not a guess at a larger unknown maximum: the maximum is 16,
measured, and the check below says out loud if a level ever exceeds the width
installed.

### What changed, exactly

One file, `port/runner/src/lb_patches.cpp` (+152 lines, no deletions; 63 of them
comments). Line numbers as of this audit:

- 14103-14110 — `kLoadArrLitDone` (`0x020366D4`), `kLoadArrLitSweep`
  (`0x02036728`), `kLoadArrRom` (`0x02152000`, 12 words), `kLoadSweep`
  (`0x020366D8`), `kLoadCounts` (`0x02151F40`), `kLoadArrExt` (`0x023F9540`,
  32 words).
- 14125 `loadarr_move()` — retargets the two literals once per boot, and only
  when both still name the cartridge's array and the whole 32-word extension
  reads zero; otherwise it says so and leaves everything as the cartridge has it
  (three distinct messages, all in the binary). It is called from
  `model_load_override` (17445), the level's model-load pass at `0x02035C48`.
  That the base moves before the level's first record lands is measured, not
  assumed: in `build/logs/ai4-final/ext-w.out` the first write attributed to
  `0x02035C48` inside the extension is guest instruction 549,191,616, the first
  landing store by `0x020366B8` is 555,321,043, and the walk's first zeroing
  store by `0x02036708` is 563,389,329 — the claim precedes the records, which
  precede the sweep.
- 14190 `load_sweep_observer()`, hooked at `0x020366D8` (14803) — the walk.
  `LB_LOADARR_DIAG=1` prints the level's record count against the width
  installed; it is off by default, and the harnesses set it. If the count exceeds
  the width, one line says so, at most four times a boot, and nothing else
  changes. `LB_LOADARR_OFF=1` declines the move so the same binary can be shown
  failing.
  *Corrected:* an earlier draft said the landing store and the walk both index off
  `[0x02151F40+0x30]`. They do not. The landing store at `0x020366B8` indexes off
  the count still in, `[0x02151F40+5]`; the walk at `0x020366D8` indexes off the
  count registered, `[0x02151F40+0x30]`. The observer reads `+0x30` because every
  load of the level has registered by the time the walk runs.
- The record format, the order the records are written in, the counters, the
  level's reset, the free-each-then-zero walk: untouched. Nothing else was
  changed — not the drain at `0x0203D864`, not `PtrArray::remove`, no vptr
  guard, no change to the 4 MB mirror or to the field view's address.

### Regression (`build/lb_ai4_regress.sh --expect-fixed`)

Run against the current build on 2026-12-09 (`build/logs/ai4-final/f-reg.log`);
the same five configurations run on 2026-12-08
(`build/logs/ai4-final/prev-reg4.log`) give the same six numbers, so the fix has
not drifted between builds. All five boot into The Pond (`mp01`).

The `four-army-off` line is the control that makes the four-army zero mean
something: same binary, same route, same four armies, only `LB_LOADARR_OFF=1` so
the array stays at the cartridge's twelve words.

| Configuration | bus faults | "shift-runs-on-code" | records the level registered |
|---|---:|---:|---:|
| one opponent | 0 | 0 | 8 |
| two opponents | 0 | 0 | 8 |
| three-army control | 0 | 0 | 12 |
| four armies | 0 | 0 | 16 |
| four armies, array left at 12 | 64 | 3 | none — the walk never ran |

The two stock controls both seat two armies, so both register 8 records; the
port's seat settings are what take it to 12 and 16. In the `off` boot the level
never completes — the walk at `0x020366D8` is not reached — so the census line
the fix prints is absent, which is itself a symptom.

*Corrected:* "3 shift runs on code" mis-states what the harness counts. It greps
for the journal's header line, and that line appears **once per ring sample** —
three samples per boot — each printing `40 shift runs landing on image cells`.
The control's damage is 40 journaled runs per sample (the first sweeping 3,489
consecutive words, `0x020E7110..0x020EA790`, from `pc 020EF10C`, `lr 020EEF0C`,
issued through the mirror at `0x024E7110`), not three runs. The number safe to
quote as a count is the 64 bus faults; the 3 is a line count.

Across more maps (`build/lb_ai4_maps.sh`, same two measures; current build,
`build/logs/ai4-final/f-maps.log`): The Pond, the forest mine, Lost Lagoon,
Dryside, The North Lands and The Divide — 0 bus faults and 0 shift-run lines on
every one, with 16 records on the four-seat maps and 12 on the three-seat ones,
and a three-army control on the forest mine at 12/0/0. `random-4` is The Pond
again with Custom and Randomizer armies instead of two stock factions, also 16
records. The map with three start spots seats three armies no matter what the
harness asks for, which is why its census stops at 12.

### The field view, and what the drain is handed

This is the part the original failure turns on, and it is now measured in both
directions instead of inferred. `build/lb_ai4_view.sh` (new, read-only) watches
two instructions and rewrites nothing: the mission-load pump loading the global
(`0x020F692C`, `ldr r7,[r5]` on `0x02152034`) and the drain loading its count
(`0x0203D874`, `ldr r0,[r5,#0x184]`, so `obj = addr - 0x184`). It has to set an
`LB_WATCH` range: with only `LB_WATCH_PC`, `watch_addr` falls through to
`bus.cpp`'s firmware defaults and the ring records neither read. **That is why
boot C of `build/lb_ai4_verify.sh` printed "0 drain calls" — it watched nothing.
That boot's ledger is void, and the script now says so at its head.**

From `build/logs/ai4-final/f-view2.log`, last ring sample of each boot:

| | fixed (32 words) | `LB_LOADARR_OFF=1` (12 words) |
|---|---|---|
| pump reads of `[0x02152034]` | 379 × `0x0224B4E8`, 1,276 × `0` | 19 × `0x0224B4E8`, **1 × `0x0224B4D0`**, 1,276 × `0` |
| drain calls (`obj`, `count`) | 379 × (`0x0224B4E8`, `0`) | 19 × (`0x0224B4E8`, `0`), **1 × (`0x0224B4D0`, `0x022536AC`)** |
| pointer-shaped count | none in 379 calls | yes, from instruction 163,997,791 |
| bus faults | 0 | 64 |

With the fix the pump always reads the view and every drain call is handed the
view. With the array at twelve words the thirteenth landing store puts a load
record's own address (`0x0224B4D0`) into the global, the pump reads it, the drain
is handed it, and its `+0x184` is a pointer (`0x022536AC`) instead of a count —
the mechanism this document traced, reproduced on demand by one environment
variable.

`slot-fixed.out` / `slot-off.out` (in the same directory) watch writes to
`0x02152034` and name the writers:

- fixed: `0x020008C8` writes `00000000` (the image's own global init) and
  `0x02039A90` writes `0x0224B4E8` (the view's constructor). Nothing else.
- off: those two, **plus `0x020366B8` — the loader's completion store — writing
  `0x0224B4D0`**.
- reading the object each way: with the fix the container at `obj+0x17C`
  (`0x0224B664`) has vptr `0x0214FAC8`, `Battles::PtrArray`, count 0 — "the
  drain's assumption holds". With the array too small, `obj+0x17C` (`0x0224B64C`)
  has vptr `0x0214FA94`, `Battles::BitArray2D`, count `0xE246F35E` — "NOT a
  Battles::PtrArray, and the drain calls PtrArray::remove on it anyway". So the
  container-mismatch claim is now read off live RAM, not inferred from a fault.

`rw-fixed.out` shows what the sixteen records are: the landing stores write
pointers (`0x0224B2B4` … `0x022B6558`) into `0x023F957C` down to `0x023F9540`,
descending, and `0x02036708` writes zero back over those same sixteen words.
Nothing lands in `0x023F9580..0x023F95BF`.

### The 128 bytes the array moved into

Static, against the extracted image (`build/lb_imgxref.py range 0x023F9540
0x023F95C0`): no literal-pool word in the ARM9 image holds any address in the
range, no pc-relative load reads such a word, no block+offset pair reaches it and
no `movw`/`movt` pair builds it. A word scan of the ARM9 static image, the
ITCM/DTCM sections and all 92 ARM9 overlays for any value that — through the 4 MB
mirror — aliases `0x023F9540..0x023F95BF` finds **0**
(`build/lb_imgxref.py mirror 0x023F9540 0x023F95C0`, 95 images scanned; the same
scan over the cartridge's old twelve words finds exactly 2, which is the check
that the scan reports what it claims to). The range is also past the
end of both static images: ARM9 ends at `0x02150880` (`arm9_ram_address +
arm9_size`), ARM7's static at `0x023A6F28`.

Runtime, watching writes over `0x023F9000..0x023FA000` for a whole four-army load
(`ext-w.out`): the only instructions that write inside `0x023F9540..0x023F95BF`
are `0x02035C48` (this port zeroing the block it is claiming), `0x020366B8` (the
16 landing stores) and `0x02036708` (the 16 zeroing writes). Every other access
to that 4 KB is a read, and every read that is not one of the loader's own is
zero. Over 35 s of play past the load (`extplay.out`, ~3.4 B cycles) the same
three PCs are still the only writers, and the block reads back all zero.

Neighbourhood, from the port's own claims: model-record extension
`0x023F9010..0x023F94C0` (BR-0081), this array `0x023F9540..0x023F95C0`, teal
block `0x023F9800`, tall-map row table `0x023F9900`, mines extension
`0x023F9A00`, map-mark copy `0x023F9C00..0x023FAC00`, sprite extension
`0x023FB000`, gather buffers `0x023FB800..0x023FF800`. No overlap; 576 bytes of
slack below the teal block, 120 above the model records.

What is **not** proven is that nothing can ever allocate here. That whole run of
zeros above the heap is shared by eight port features under the same rule —
claim only while it reads zero — and the port keeps no registry of reservations.
The teal block's own comment measures the heap top at `0x023F9005` in a running
game, 1,339 bytes below this array; a path that grows the heap further would walk
into it, and nothing bounds that. The defences are the claim-only-when-zero rule
and the width check, and the `LB_LOADARR_OFF` control above is what would surface
the damage if the rule ever failed.

### Other fixed-size blocks in the loader's statics

`build/lb_ai4_block.sh` watches `0x02151F00..0x02152400` for writes on a
four-army boot and a three-army boot. Its two earlier passes reported nothing
because the awk read the wrong ring columns — the ring line is
`seq N cyc T W w=4 pc P addr A val V lr L`, so `$10` is the cell and `$8` the
writer. Run correctly (`f-block2.log`):

- four armies: 334 distinct cells written; three armies: 358.
- **cells the four-army boot writes that the three-army boot does not: none.**
- the highest cell any loader instruction (`0x02035xxx..0x02037xxx`) writes is
  `0x02151F74` in both boots — `[0x02151F40+0x34]`, four bytes past the
  registered count. In neither boot does the loader reach past the counters.
- the 24 cells `0x021523A2..0x021523FE` written only in the three-army boot come
  from `0x020A33xx`/`0x020A34xx` — map/object code, not the loader — plus the
  global initialiser `0x020008C8`. That is a shorter match reaching less, not an
  overflow.
- neither ring was truncated (773 and 1,081 events against a 16,384-entry ring).

Re-derived at this audit straight from the archived rings rather than from the
harness's own summary (`python3 build/lb_ai4_tally.py blockcensus`, reading
`blk4.out` and `blk3.out`): 334 and 358 cells, 0 cells unique to the four-army
boot, 24 unique to the three-army boot spanning `0x021523A2..0x021523FE`, and the
highest cell written by loader code `0x02151F74` in both. It also names the
highest cell written at all in each boot — `0x021523FC`, written by the global
initialiser `0x020008C8`, with the array moved, and `0x021523FE`, written by map
code at `0x020A34C8`, in the control. `f-block2.log` itself preserves only the
cells written three or more times plus the two cell counts, so those last figures
come from the rings.

This census finds no second overflow. It is one address window over one route, so
it cannot rule one out elsewhere.

### Build

`cmake --build port/runner/build --target nds_runner -j 2` from
`port/runner/tree/runner`, which `build.sh` assembles by copying
`port/runner/src/*` into it: succeeds, **0 errors**, 14 warnings, all of them
pre-existing `lb_patches.cpp` diagnostics at lines 209, 1084-1086, 1653-1655,
13444, 15257, 16867, 18057, 20102 and 2240 — none inside the 14100-14210 this fix
added. The new `nds_runner` carries eight `movz #0x9540` / `movk #0x023F, lsl #16`
pairs, which is how this build materialises the `0x023F9540` immediate, and all
six `[lb_loadarr]` message strings.

`build/LegoBattles` was **not** redeployed or re-signed, per the brief. A stripped
copy of it and a stripped copy of the freshly built `nds_runner` are both
60,075,136 bytes and differ in **two bytes**, `0x661` and `0x662`, which lie
inside a Mach-O load command at `0x640` (`cmd 0x19`, `LC_BUILD_VERSION`) rather
than in any `__text`. So the deployed binary and the current source agree on this
fix: the deployment predates only the comment changes of this audit, and the two
bytes are tool-version metadata, not code.

### What is still open

- **Four armies load; they do not yet play.** `build/lb_ai4_play.sh` runs one
  match for 35 s of game time. With four armies all four are seated and placed —
  each team has its builder, its starting units and its bricks — and the boot has
  no faults and no shift runs. But the port's production census, printed every
  10 s, is flat across the whole run: teams 1, 2 and 3 hold 3 things and
  600/500/500 bricks at 5 s and exactly the same at 35 s (`f-play4b.log`). The
  three-army control on the same route is not flat: team 1 goes 3 things/545
  bricks at 5 s to 9 things/350 bricks at 35 s, team 2 goes 3/445 to 9/100
  (`f-play3b.log`, matching the 2026-12-08 run in `prev-play3.log`).
  The four-army boot's sprite-sheet census is the obvious suspect, and it is a
  different capacity: `the armies want 12 three-sheet sprite sets, the pool holds
  9: the rest go to the extension table (docs/479)`, then 15 lines taking docs/479
  extension slots (`found no slot of the 33: extension slot 51..65`) and 6 BR-0079
  lines saying a sheet `found no slot and only 3 sheet object(s) are free: it
  shares slot 0's sheet`. The three-army control prints neither: its census line
  reads `33 of 33 sprite slots used (army ranges 11/11/11 of 11); 0 sheet(s) in
  the extension table` with no "found no slot" lines at all. Those lines are in
  the full boot logs, archived beside the summaries as `f-play4b-probe.log` and
  `f-play3b-probe.log` (`python3 build/lb_ai4_tally.py sprite` counts them: 15 and
  6 against 0 and 0). (*Corrected:* an
  earlier draft quoted that `33 of 33` line as if it came from the four-army
  boot; it is the control's line, and the "six BR-0079 lines" figure is right
  while the "21 found no slot" total is 15 + 6.) This fix removed the code
  corruption; it did not make the fourth army's sheets fit, and that is where a
  four-army match now stops. **Sprite-sheet capacity is a hypothesis about why
  they do not build, not an established cause** — nothing here shows the flat
  production follows from the missing slots. It is filed as its own follow-up in
  `docs/BACKLOG.md` and is not investigated in this document.
- **The maximum is measured, not proved.** 16 records is four armies times four,
  observed on the five regression boots and the eight map boots above, and — read
  live from the counter, before any fix existed — in seven pre-four-army-fix boots
  now archived here as `d-c05.out`, `d-c34.out`, `d-c67.out`, `d-c67m1.out`,
  `d-c67s.out`, `d-c76.out` and `d-hero4.out`: the journaled writes to
  `[0x02151F40+0x30]` climb to **16** in every one, across faction pairs 0/5, 3/4,
  6/7 and 7/6, Custom and Randomizer armies, and the larger sprite pool and hero
  sheets on or off. The control archived beside them, `d-sp3.out` (two computers,
  big pool on), stops at **12**. `python3 build/lb_ai4_tally.py counts` re-reads
  those peaks from the logs. All eight ran on The Pond; the 16 on the forest mine
  and The Divide comes from the post-fix map boots in `f-maps.log`. It is
  the shipped game's ceiling because the match setup has four seats, but that is
  an argument about the setup screen, not a bound the loader enforces. If a mod
  map or a future seat change ever registers more than 32 loads, the array is
  wide enough for nothing and the check at `0x020366D8` prints the count — which
  is why 32 was installed rather than 16.
- **Only the Free Play path has been measured.** The count, the array's use and
  the drain's argument were all observed on the Free Play route this harness
  walks. Campaign missions, the multiplayer paths and a *second* level load in
  one boot (the pump re-entering, or a quick-save reload mid-mission) were never
  measured. `loadarr_move()` is once-per-boot by design and the extension is
  re-zeroed only when the port does not already own it, so a second level load
  reuses the moved array — plausible, unproven.
- **The twelve words left behind are unused, not reclaimed.** With the fix, a
  whole four-army boot writes `0x02152000..0x0215202C` only from the image's own
  global initialiser `0x020008C8` (`oldrd.out`: 12 writes, all zero; 4,451 reads,
  all zero, from 39 distinct PCs). So nothing is broken by the array having moved.
  But this port is now the only thing that knows those twelve words are dead.
  (*Corrected:* "twenty-five literal-free readers" was not reproducible; 39
  distinct reader PCs is what the boot above shows.)
- **`build/lb_ai4_verify.sh` boot C is void.** It sets `LB_WATCH_PC` without an
  `LB_WATCH` range, so the bus watches its firmware defaults and the ledger
  reports "0 drain calls" — an absence of data, not an absence of drain calls.
  Boot A and boot B do set ranges and are sound. `build/lb_ai4_view.sh` replaces
  boot C and is what the field-view section above rests on.

### Limitations, as of this audit

This fix is **not** claimed safe beyond the following. Everything in this list
was checked by absence rather than by construction: what is known is that no
measured boot exceeded these bounds, not that none can.

- **Only the Free Play route has been measured.** Every configuration in every
  table above is the harness's warp through Single Player → Free Play → map
  select. Campaign missions and the multiplayer paths were never run, so the
  record count and the array's behaviour on those paths are unknown, not
  assumed-safe.
- **A second level load inside one boot was never measured** — the pump
  re-entering, a quick-save reload mid-mission, or a mission chain.
  `loadarr_move()` runs once per boot, retargets the literals only while both
  still name the cartridge's array, and re-zeroes the extension only when the
  port does not already own it, so a second load should reuse the moved array.
  That is a reading of the code, not an observation.
- **No map with more than four start spots was found** in the Free Play list, and
  the three-start maps (Lost Lagoon, Dryside, The North Lands) seat three armies
  however many the harness asks for, so their count never rose past 12. The
  ceiling of 16 rests on four seats in the setup record, which is an argument
  about a menu, not a bound the loader enforces.
- **Nothing bounds a future heap expansion.** The teal block's own comment
  measures the heap top at `0x023F9005` in a running game. This array begins at
  `0x023F9540` — 1,339 bytes above that measured heap top — and the whole zero
  run above the heap is shared by eight port features under the same rule, with
  no registry of reservations anywhere in the port. A path that grows the heap
  past `0x023F9010` would walk into the model records first and this array next.
- **The two defences are defences, not proof.** `loadarr_move()` claims the block
  only while all 32 words read zero, and the walk at `0x020366D8` prints the
  level's count against the width installed. Neither can stop an overlap that
  arrives after the claim; the `LB_LOADARR_OFF=1` control is what would surface
  the damage if the rule ever failed, and no such failure has been observed.
- **Width 32 is measured headroom, not a proven maximum.** 16 is the largest
  count seen; 32 mirrors the doubling BR-0081 chose for the model records.
- **The deployed binary was not touched.** `build/LegoBattles` is not redeployed
  or re-signed; the fresh `nds_runner` sits in `port/runner/build/` (see
  "Build" above for the two-byte comparison that says why the deployed binary
  already matches this fix).

### Re-deriving every number in this document

```
# regression, maps, field view, block census, play
build/lb_ai4_regress.sh --expect-fixed
build/lb_ai4_maps.sh
build/lb_ai4_view.sh
build/lb_ai4_block.sh
LB_PLAY_TAG=play4final bash build/lb_ai4_play.sh

# the tallies, recomputed from the archived logs (read-only)
python3 build/lb_ai4_tally.py oldrd          # the twelve words, fixed and off
python3 build/lb_ai4_tally.py counts         # live registered-load counts, d-*.out
python3 build/lb_ai4_tally.py blockcensus    # 334/358 cells, from blk3/blk4.out
python3 build/lb_ai4_tally.py view           # the pump/drain ledgers
python3 build/lb_ai4_tally.py sprite         # sprite-slot lines in the play logs

# the static scans
python3 build/lb_imgxref.py refs  0x02152000
python3 build/lb_imgxref.py range 0x02152000 0x02152030
python3 build/lb_imgxref.py mirror 0x023F9540 0x023F95C0
```

All of it runs from the repository root and reads only the archived logs under
`build/logs/ai4-final/` and the extracted cartridge images in `out/eur/`; none of
it can change what a boot does. The scripts named here — `lb_ai4_tally.py`,
`lb_imgxref.py`, `lb_ai4_probe.py` and the `lb_ai4_*.sh` harnesses — live in the
git-ignored `build/` directory, so they exist on the machine this audit ran on
and are described here rather than shipped.


---

## Four armies load, and the AI never reaches a decision (2026-12-10)

The array fix did its half: a four-army Free Play match loads, is fault-free, and
reaches the port's own production census (`build/lb_ai4_play.sh`, `--fault-cycles
2400000000` ≈ 35 s of play). It still does not play: every team stands at the
three things it started with and no team spends a brick. Counting from the
outside was the next step, so the AI census (`LB_AI_CENSUS`, `lb_patches.cpp`)
now tallies the cartridge's own AI functions by address, plus the queue call's
arguments and its return address, and the requesters one and two rungs above it.
The addresses of the upper rungs are not guesses: they are the return addresses
the working match prints.

Same map (`Maps/mp01.map`, 4 real starts), same save and warp route, same 35 s,
three armies as the control:

| counted (address, what it is) | three armies, plays | four armies, stalls |
|---|---|---|
| `0208AF38` the AI module's event handler | 25 | **22** |
| `0208C204` the unit-production pass | 269 | **0** |
| `0208C564` the AI asking which building trains a unit | 221 | **0** |
| `0208C500` the answer to that question | 221 | **0** |
| `020944A4` build pass, the kind-10 branch | 180 | **0** |
| `0209526C` build pass, the kind-13 branch | 172 | **0** |
| `0209552C` build pass, the kind-11/12 branch | 2 | **0** |
| `02094BDC` requester, build kind 10 | 150 | **0** |
| `02095588` requester, build kind 11 | 2 | **0** |
| `02095A00` requester, build kind 12 | 2 | **0** |
| `02095E50` requester, build kind 13 | 33 | **0** |
| `02097374` the queue-a-build call itself | 10 (owner 1 ×6, owner 2 ×4) | **0** |
| `020881B0` mine-point occupancy score | 8 | **0** |
| `02092880` tower-upgrade pick | 0 | 0 |
| `02093AF8` building-site search | 0 | 0 |

Three things fall out of that table.

1. **The failure is not downstream of a request.** In the four-army match the
   queue call is never reached, because nothing above it is reached either. The
   AI is idle *before* its first decision, not blocked inside one.
2. **It is not the fourth army missing an AI.** The AI list at `[0x0215697C]`
   holds three AI objects in the four-army match (owner bytes 0, 1, 2 — the
   three computers the port seats), and every sample shows their planners at
   their start caps (mine want 1, bridge cap 1, failures 0). The decision ladder
   is dead for *every* army, not only the new one.
3. **The AI module is not absent, just unused.** Its event handler runs 22 times
   in the stalled match, so the computer players were built and wired; nothing
   ever asks them to think.

The last whole rung measured is the pair of build-pass branches. Their caller is
`FUN_020942E0` (98 bytes, one caller in the image) — it calls both the kind-10
branch (`020944A4`, from `0209431B`) and the kind-13 branch (`0209526C`, from
`02094337`). The unit-production pass is reached from `FUN_0208AD00` (from
`0208AD5F`). Those two are the next hooks to count: if `FUN_020942E0` runs in a
four-army match and never descends, the stop is a test inside it; if it never
runs, the stop is whatever drives the AI's periodic pass.

What the queue call's arguments look like in a match that plays, since the
census is the first thing to have read them: kinds `10`, `11`, `12`, `13`
(prio 80, 99, 50) at sites like `(51,51)`, `(52,15)`, `(49,45)` — base tiles,
not the map's four mine points `((19,19), (45,21), (19,44), (44,44))`. No kind 9
(mine) or `0x11` (bridge) request appeared in this window, so the earlier
expectation that the AI's opening requests are mines and bridges is not what the
cartridge does here; the vocabulary is wider than the two kinds SG-0032 worked
with. A requester also runs far more often than it asks: `02094BDC` ran 150
times and produced four kind-10 requests, so "the requester ran" is not the same
as "the AI wanted something built".

### One inversion in the override table, and two features that were not running

Measuring this exposed a second, unrelated defect, and it is worth recording
because it produced a false result before it was found.

`runtime_arm.cpp lookup_in()` binary-searches `kOverrideTable`, and the comment
above that table says an out-of-order entry does not merely misplace itself — it
silently makes *other* entries unfindable, with no log line. The table's
`static_assert` chains only a subset of the pairs, so a new inversion compiles.

* At HEAD the table held exactly one inversion: `kAiSiteSearch` (`0x02093AF8`,
  docs/508) sat before `0x02092880`, the `kAiUpgradePick` entry (docs/472).
  Replaying the search over every entry — `build/lb_sortcheck.py` does exactly
  that, same loop as `lookup_in()` — reports **both** overrides unreachable:
  asking the search for `0x02093AF8` lands on the queue observer, asking it for
  `0x02092880` lands on the site search. The census counts for the two functions
  are zero in every boot taken, which is what an unreachable override predicts,
  though on its own it cannot separate "never findable" from "in this 35 s the
  game never called them" — the game does not reach a tower upgrade or a
  shipyard-site query that early. The decisive check is a boot that does: with
  the order fixed, `ai_site_search_override`'s own `[lb_aiship]` line should
  appear for a player who trains a shipyard unit, and it never appeared in any
  boot taken before this change.
* The census's own hooks were first inserted after `0x02097374`, out of order
  against `0x0208C564`, and that hid `kAiQueueBuild` itself. The first
  four-army census therefore printed "no build request of any kind" for a reason
  in the harness rather than in the game. The A/B that caught it costs no
  rebuild: `LB_SKIP_OVERRIDES=2094bdc,2095588,2095a00,2095e50,208c564` leaves
  the five new hooks out, and the ten requests came straight back.
* Both inversions are gone — `python3 build/lb_sortcheck.py` says
  `168 entries, 0 inversion(s), 0 unreachable override(s)` — and the four-army
  numbers above are from a boot on the sorted table (`probe-cen4g.log`), not
  from the corrupted one.

The inversion fix is a behaviour change: two overrides the last build never
reached are reached now. Everything else in this section is diagnostics, and the
census hooks are registered only when `LB_AI_CENSUS` is set (the gate beside
`LB_SKIP_OVERRIDES` in the registration loop), so the shipped build pays nothing
for them.

### Reproducing the census

```
# from the repository root; LB_AI4_BIN points the harness at a fresh nds_runner
# without touching the deployed build/LegoBattles
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=cen4g LB_PLAY_PORT=19997 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_AI_CENSUS=300' \
  bash build/lb_ai4_play.sh
# the control: the same script with three armies
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=cen3g LB_PLAY_PORT=19996 \
  LB_PLAY_ENV='LB_AI_OPPONENTS=2;LB_AI_CENSUS=300' bash build/lb_ai4_play.sh

grep 'lb_aicensus' build/logs/probe-cen4g.log
python3 build/lb_sortcheck.py          # table order, and which overrides are findable
python3 build/lb_lrowners.py 0209431b  # a return address back to its function
```

### What this section does not establish

* **35 s, one map, one route.** Every number is the harness's warp into Free
  Play on `Maps/mp01.map`. A four-army match whose AI wakes later, on another
  map, or after another condition is not excluded — what is excluded is that the
  AI decides at all in the first 35 s.
* **The planner caps never move** across that window (six samples, identical),
  which is consistent with the planners never having run, but it is one map's
  worth of evidence.
* **Kinds 10-13 are named by their requester, not by meaning.** The census says
  which function asked and with what number; it does not say what the game
  builds for a 12.
* **The field/camera absence is untouched.** A four-army boot still never finds
  the field/camera object through `lb_field_camera()`, where a three-army boot
  does. Nothing here depends on that object, and nothing here explains it.


### The rung above the requesters: the update task, and the state that installs it (2026-12-10, later)

The question left open above — does `FUN_020942E0` run and stop inside, or never
run at all — is answered from the image first, and it is "never runs", all the
way up. `build/lb_xref.py` is new: it walks the ARM9 image with capstone and
reports every branch site for an address. Hand-decoding the Thumb T4 `BL/BLX`
shape was what made these functions look orphaned the first time round (the
`J1/J2` bits are not where they look), so the halfword pair only selects
candidates and capstone supplies the target. With that, the chain is a line, not
a guess:

```
0208C204  the unit-production pass  <- one branch site: 0208AD5A, inside FUN_0208AD00
0208AD00  (AI, mask) -> one phase   <- exactly five sites: 0208AC74, AC90, ACA6, ACBC, ACD6,
                                       all inside 0208AC28
0208AC28  the AI's phase driver     <- exactly one site: 0208B046, inside FUN_0208B01C
0208B01C  the AI update pass        <- NO branch site anywhere: it is a task, entered
                                       through the pointer 0x0208B01D, which the image
                                       stores at 0x0208AFF4
```

`FUN_0208AD00` is the masked think: the driver picks one mask per pass out of the
AI's own phase byte `[AI+0x35]` — mask 1 when that byte mod 6 is 0, mask 2 when
byte+2 mod 6 is 0, mask 4 when byte+3 mod 3 is 0, else mask 8 — then counts the
byte up, resetting it above `0xD`. Mask 1 goes to `[AI+0x4C]` = `FUN_020942E0`,
the build planner (the caller of the kind-10 and kind-13 branches), mask 4 to
`[AI+0x54]` = `FUN_0208C204`, the unit-production pass. Both the driver and the
think open with the same predicate: a `blx` to the ARM thunk `020875C8`, which
tail-calls `FUN_02086CA4(team_pool, obj)`; that returns 0 when `byte[obj]` is the
local player's id and otherwise `[[0x0215540C]+8][byte[obj]]` — the id's team
object. A 0 there closes the whole AI for that pass.

Counting all of it, matched boots, same map and route (`probe-gates3j` /
`probe-gates4j`, and `gates3k` / `gates4k` for the last two rows):

| counted | three armies, plays | four armies, stalls |
|---|---|---|
| `0208AF58` the AI module's state machine, calls | 25 (states `0`…`18`) | 22 (states `0`…`15`) |
| …of which state `0x17`, the task installer | **1** | **0** |
| `0208B01C` the AI update pass | 1164 | **0** |
| …its opening gate (`0208834C` → `FUN_0208336C`) answered a pointer | 1121 (43 zeros) | 0 |
| `0208AC28` the phase driver | 2324 | **0** |
| `0208AD00` the think, by mask | 1 ×356, 2 ×358, 4 ×358, 8 ×358 | all **0** |
| the team lookup asked by driver / think | 2324 / 1430, every one a team | 0 / 0 |

So the earliest gate measured is **state `0x17` of `FUN_0208AF58` never
happening**. One module object walks its `[obj+0x104]` state one step per call —
`022AF9D4` in the match that plays, `022AEC34` in the one that stalls — and the
two walks are identical up to `0x15`. The control then continues `0x16`, `0x17`
(the case that hands `0x0208B01D` to the scheduler and keeps the handle) and
`0x18`; the four-army boot's last entry is `0x15` and it never comes back to that
object inside 35 s. Every zero below that row — update pass, driver, think masks,
the production pass, both planner branches, the four requesters, the queue call —
follows from that one missing step.

What the four-army AI objects themselves look like, which rules out the three
gates that looked likeliest from the static read: three AI objects, ids
`[AI+0x36]` = 1, 2, 3 with owners 0, 1, 2; the participation byte `[AI+0x31]` is
1 in every sample; and the team lookup they would use resolves —
`[0x0215540C]` = `0224D308`, count 4, array `0224D5BC`, teams
`0224D460, 0224D65C, 0224D808, 0224D9B4`, the fourth team included. The phase
byte `[AI+0x35]` reads 1 in every four-army sample against 12, 6, … in the
control, but that is a symptom, not a cause: only the driver advances it, and the
driver never ran.

Three probes produced nothing and are recorded so nobody trusts them: an override
at the island `0x020092A8` is never consulted (0 hits while its caller ran 1164
times, so islands are not dispatch sites here — the arithmetic settles the
question anyway, 1164 passes giving 2324 driver entries is the AI list's two
objects per pass, nothing passed over); the scheduler hook at `0x02089DE4`
filtered on return address `0x0208AFE4` matched in neither boot, including the
one where state `0x17` ran; and the driver's "all phases" literal at `0x0208ADFC`
reads back `FDEEF005`, which is not a RAM address — that flag probe says nothing
as written.


The next rung to measure is therefore not inside the AI at all: **who calls
`FUN_0208AF58`, and what decides that the module gets its last three calls.** The
state field is `[obj+0x104]` (the `movs r0,#0x41; lsls r0,r0,#2; ldr r0,[r5,r0]`
at `0x0208AF5E`), the calls arrive one per state in order, and nothing in the
image branches to `FUN_0208AF58` either — the inventory gives it 0 callers, so it
too is reached through a pointer. That, not the AI's own tests, is where the
four-army silence begins.

```
# the caller graph, capstone-read (build/lb_xref.py, new)
python3 build/lb_xref.py callers 0208AC28 0208AD00 0208B01C 02086CA4
python3 build/lb_xref.py ptrs    0x0208B01D     # the task pointer's home: 0208AFF4
python3 build/lb_xref.py callees 0x0208AC28     # the five masked think calls

# the census run that produced the table, fresh runner only
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=gates3k LB_PLAY_PORT=19996 \
  LB_PLAY_ENV='LB_AI_OPPONENTS=2;LB_AI_CENSUS=300' bash build/lb_ai4_play.sh
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=gates4k LB_PLAY_PORT=19997 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_AI_CENSUS=300' \
  bash build/lb_ai4_play.sh
grep -E 'lb_aicensus\] (AI state machine|AI update|AI passes|team lookup)' build/logs/probe-gates4k.log
```

Checking the harness rather than the game: `python3 build/lb_sortcheck.py` says
`175 entries, 0 inversion(s), 0 unreachable override(s)` with the seven new
census hooks in their sorted places, `build/lb_ai4_regress.sh --expect-fixed`
passes (one/two/three/four-army 0 faults and 0 shift-runs-on-code; the
`four-army-off` control still 64 and 3, so the fix is still what is holding it),
the five regression boots print no `[lb_aicensus]` line at all — the new hooks
exist only under `LB_AI_CENSUS` — and the deployed `build/LegoBattles` is
untouched; everything above ran against `port/runner/build/nds_runner`.

One more thing this section does not establish: it does not say *why* the walk
stops at `0x15`. It says the walk stops there, that the stop is above every AI
test measured so far, and that the three candidate gates inside the AI (the team
lookup, `[AI+0x31]`, the phase byte) are demonstrably healthy in the same boot.



### Who drives that walk, and what the "state" really is (2026-12-10, later still)

The row above called `FUN_0208AF58` "the AI module's state machine, walking a
state field `[obj+0x104]`". Both halves of that description are wrong, and the
correct one moves the failure up and out of the AI entirely.

**The caller, measured rather than inferred.** Nothing branches to
`FUN_0208AF58`, so the state machine's observer prints the guest link register at
entry — the return address a `BL/BLX` left behind, which is always inside the
image. Every call in both boots comes from one address:

| | three armies | four armies |
|---|---|---|
| calls into `FUN_0208AF58` | 25 | 22 |
| return addresses seen (`state machine entered from`) | `02009C58` ×25 | `02009C58` ×22 |

`0x02009C58` is the instruction after `blx r2` at `0x02009C54`, inside
`FUN_02009b30` (ARM, 524 bytes, `0x02009B30`…`0x02009D3C`): the game's **event
drain**. Read from `0x02009C04`, the whole path is:

```
02009C10  bl   #0x20f151c        ; pop the next queued event          -> r5
02009C14  movs r5, r0 / beq out  ; the queue is empty
02009C24  ldr  r0, [r5, #0xc]    ; the event's TYPE (0xD for the AI's)
02009C28  add  r0, r4, r0, lsl #4; the registration row for that type
02009C2C  ldr  r1, [r0, #0x1c]   ; head of that row's registration chain
02009C38  ldrb r0, [r1, #0xc]    ; a per-registration skip byte
02009C3C  ldr  r6, [r1, #4]      ; the next registration
02009C40  cmp r0,#0 / bne skip
02009C48  ldr  r0, [r1, #0x14]   ; the registration's own argument
02009C4C  ldr  r2, [r1, #0x10]   ; the registration's handler -- the island
02009C50  mov  r1, r5            ; r1 = the queued event
02009C54  blx  r2                ; <- LR 0x02009C58, the measured caller
```

The handler is not a vtable method. The AI module's own setup registers it twice
(`0x0208AE06` loads the word `0x0208AF39` from its literal at `0x0208AE60`;
`movs r1,#0xd; blx FUN_02009A3C` at `0x0208AE0E`/`0x0208AE12`, and the same with
`0xF` at `0x0208AE28`/`0x0208AE2C`), and the registered island reads:

```
0208AF38  push {r3,lr}         0208AF3A  ldr r0,[r1,#0xc]  ; the event's type
0208AF3C  cmp r0,#0xd / beq 0x0208AF46                     ; -> bl #0x208af58
0208AF40  cmp r0,#0xf / beq 0x0208AF4E                     ; -> bl #0x208affc
0208AF44  pop {r3,pc}                                      ; anything else: no call
```

**And the "state field" belongs to the event, not to any module.** What
`FUN_0208AF58` receives in `r0` is the *event object*: it reads `[event+0x104]`
and branches on `4`, `0x12`, `0x17`, and it never writes that word — the whole
of `0x0208AF58`…`0x0208AFF0` contains no store to it, which the new
"state `A` -> `B` ACROSS the call" probe confirmed by printing nothing in either
boot. So there is no object whose state advances; the number is carried in.

Every such event carries the same first word, `0x0213B738`, in both boots — and
`build/lb_dis.py hex` shows what it is: a class-info block whose RTTI name, as
ASCII at `0x0213B740`, is `N7Battle…51CreateGameEventE`. These are
**`CreateGameEvent`** objects, the round's create-your-game-objects event, and
`[event+0x104]` is its **stage**. That also explains the repeating object
addresses in the old table (`0224B214` at stages 4 and 5, `022AF9D4` at `0xB`
and again at `0x12`…`0x17`): the events come back out of a pool, so the same
address reappears with a different stage inside.


**The fork, measured.** To tell "the stage was never queued" from "it was
queued and the AI's registration did not receive it", the drain's list pop
(`FUN_020F151C` — unlink head, decrement the count at `[list+0xC]`) is hooked
*unfiltered*, and an event is recognised by class word `0x0213B738` plus type
`0xD` (type alone is not an identity: many unrelated list nodes hold `0xD` at
`+0xC` and their `+0x104` is garbage):

| since boot | three armies | four armies |
|---|---|---|
| drain passes | 3695 | 3689 |
| `CreateGameEvent` pops (type `0xD`) | **25** | **21** |
| the stages, in queue order | `00 01 02 … 15 16 17 18` — unbroken | `00 … 08`, `0A … 15` |
| popped at the drain's own pop site | all at `02009C14` | all at `02009C14` |
| stages `0x16`, `0x17`, `0x18` | queued and popped | **never queued at all** |

So the four-army break is not in the registration chain — there is nothing in the
queue for the AI's registration to miss. The round stops advancing the
`CreateGameEvent` stage after `0x15`, and stage `0x17` is the one line that hands
`0x0208B01D` to the scheduler. Everything silent below it stays silent.

**The scheduler hook is fixed, and it now answers.** `0x02089DE4` is **ARM**, not
Thumb: the `blx #0x2089de4` at `0x0208AFE0` carries no Thumb bit, and Capstone
reads `0x02089DE4` in ARM as `push {r4,r5,r6,r7,r8,lr}`. The hook was registered
with the Thumb mode flag, and `runtime_arm.cpp` skips an entry whose mode differs
from the CPU's T bit (`if ((table[i].thumb != 0) != thumb) continue;`), so it
could never fire — that, not the game, is why "task adds" read 0 in the boot
where stage `0x17` demonstrably ran. With the mode corrected, matched boots give:

| since boot | three armies | four armies |
|---|---|---|
| calls into `FUN_02089DE4` (any caller) | 29 — 10 with a handle, 19 without | 23 — 8 with, 15 without |
| …**called by the state machine** (LR `0x0208AFE4`) | **1** | **0** |

**Who builds the event.** The constructor `0x02009F38` (it stores `0` to
`[obj+0x104]` at `0x02009F80`, and copies the source's `+0xEC` into the event's
`+0x104` through `FUN_0200A058` at `0x0200A06C`) is entered from exactly one
return address in both boots — `0x0200A61C`, inside the factory at `0x0200A5F4`
(`new` of `0x108` bytes, tag `0x87`), itself called from only `0x020A1A52` and
`0x020A1B76`, which post the event with `blx FUN_020099E4` at `0x020A1A5A`.
Both boots construct it the same way; the difference is in what happens after.

**The narrowest unresolved dependency, and the next single probe.** Something
advances the stage and re-posts the event — stage `0x15` is the last stage any
event carries in a four-army match, and stages `0x16`…`0x18` never appear. The
one probe that names it is an observer at the post call `FUN_020099E4`, filtered
by the same class word `0x0213B738`, printing the event, `[event+0x104]` at post
time and LR: that gives the stage sequence at the moment of posting and the
return address of whoever posts, which is the site that stops posting.

> That probe has since been run, and it answered. The stage walk turned out to be
> a *pair* of events — `CreateGameEvent` and `CreateGameResultEvent` — and the
> walk's producer is named in the section below, along with the condition that
> holds it. The two tables above stay as measured; what they left open is closed
> there, not here.

Hook limits, stated plainly:

- Of the 22 events the four-army boot demonstrably delivered to the island,
  **21 were seen at the pop**; the stage-`0x09` event (param `022AE534`, fired
  from `0x02009C58`, same class word and type) has no matching pop line, so one
  dispatch of `FUN_020F151C` was not routed through the override. It is a hook
  gap, not a second delivery path — the drain's fire-site is the same for all 22.
  It does not touch the conclusion, which rests on stages `0x16`…`0x18` appearing
  in *neither* the pop stream nor the state machine's own tally.
- `build/lb_xref.py callers` misses ARM `BL` sites: it found 1 of the at-least-3
  call sites of `FUN_020F151C` (`0x02009C10` and `0x02009C98` are ARM `bl`). Read
  "0 caller(s)" as "no Thumb branch site"; the claims here are backed by measured
  return addresses instead.
- `build/lb_fieldscan.py` (new) scans a struct offset three ways — ARM immediate,
  Thumb 32-bit immediate, and the Thumb `movs rN,#off/4 ; lsls rN,rN,#2 ;
  ldr/str rX,[rY,rN]` idiom that an immediate scan cannot see (it is how
  `FUN_0208AF58` reads `+0x104`). The first version reported "0 hits" for ARM
  because capstone's linear decode stops at the first non-instruction — in a
  Thumb image that means nothing; `md.skipdata = True` is what makes the ARM pass
  honest. With it, exactly one ARM site stores to `+0x104` in the event
  machinery: `0x02009F80`.

```
# matched pair that produced the tables above
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=state3u LB_PLAY_PORT=19996 \
  LB_PLAY_ENV='LB_AI_OPPONENTS=2;LB_AI_CENSUS=300' bash build/lb_ai4_play.sh
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=state4u LB_PLAY_PORT=19997 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_AI_CENSUS=300' \
  bash build/lb_ai4_play.sh
grep -E 'lb_aicensus\] (state machine entered|AI event fired|events the drain popped|CreateGameEvent|AI state machine)' \
  build/logs/probe-state4u.log
python3 build/lb_fieldscan.py 0x104                     # who touches the stage field
python3 build/lb_dis.py dis 0x02009BC0 0x02009CA8 arm   # the drain's dispatch loop
```

Harness again, after the four changes to the table (`0x02089DE4` mode fix, plus
`0x02009B30`, `0x020F151C`, `0x02009F38`): `python3 build/lb_sortcheck.py` says
`178 entries, 0 inversion(s), 0 unreachable override(s)`;
`build/lb_ai4_regress.sh --expect-fixed` prints `== ok` with one/two/three/four
army at 0 faults and 0 shift-runs-on-code and the `four-army-off` anti-control
still at 64 and 3; the regression boots print no `[lb_aicensus]` line at all, so
the observers are inert without `LB_AI_CENSUS`; and `build/LegoBattles` is
untouched — every run above used `port/runner/build/nds_runner`. Nothing was
committed, deployed or re-signed, and no probe forces the stage walk forward.

What this section still does not establish: **why the stage walk stops at `0x15`.**
It establishes that the drain, the registration chain and the scheduler are all
healthy in the stalled boot, that the four-army queue never contains stages
`0x16`…`0x18`, and that the last thing known to go wrong is whatever advances and
re-posts `CreateGameEvent`.


> Superseded as a stopping point, not as a measurement: the walk's advancer and
> its gate are both named in the next section, and the thing that "goes wrong"
> turns out to be one sheet load that never lands.

## The walk is two events, and it stops at one sheet load that never lands (2026-12-11)

In one line, before the detail: the `CreateGameEvent` walk continues only when the
game's previous stage posted a `CreateGameResultEvent`, and the stage-`0x15` case
posts one **only if the load-ready test at `0x02035010` passes**. Measured on
matched boots, that test is reached from the same site in both, with identical
`[0x02151F40+2]`, `[+6]` and `[+7]` — and it passes with three armies, where
`[+0x0A]` (sheets still loading) is 0, and fails with four, where `[+0x0A]` is 1 and
never reaches 0. One sheet load of the level's 51 is still outstanding at the end of
a four-army boot. Stage `0x16` is therefore never posted, and with it stage `0x17`,
the stage that installs the AI update task.

The post probe answered the question the pop stream could not: **who posts, what
stage it carries, and where the chain stops.** It also corrected a shape the
earlier sections assumed — the walk is not one event walking through stages, it
is two event classes passing the baton.

**The event family, named.** The class blocks carry their own mangled names, and
three adjacent blocks are this family (read with `build/lb_dis.py hex`):

| class word | name | type |
|---|---|---|
| `0x0213B738` | `N7Battles15CreateGameEventE` | `0xD` — a stage |
| `0x0213B7D8` | `N7Battles21CreateGameResultEventE` | `0xE` — "that stage is done" |
| `0x0213B818` | `N7Battles16DestroyGameEventE` | `0xF` — teardown |

**The round's own dispatcher.** `0x020A2194` switches on the event's **type**
through a halfword table at `0x020A21AC` (`adds r3,r2,r2 ; add r3,pc ;
ldrh r3,[r3,#6] ; add pc,r3`; decoded: target = `0x020A21AE + (int16)table[type]`).
Its type-`0xD` case is `bl #0x20a1a6c` and its type-`0xE` case is `bl #0x20a1b34`.
Fourteen registrations exist for type `0xD` (`build/lb_regscan.py`, new — the
handler is passed as a *stack* argument to `FUN_02009A3C`, which is why no xref
names it), one of them the AI's island at `0x0208AF39`; three for type `0xE`.

**The advancer is the producer.** `FUN_0x020A1B34` (thumb) is reached from exactly
one branch site — `0x020A21E6`, the dispatcher's type-`0xE` case — and it is the
only place that moves the stage counter:

```
020A1B3E strb r3(1),[r4,#0x15C]      ; a stage is in flight
020A1B40 ldr  r3,[r1,#0x18]          ; the result event's payload
020A1B42 cmp r3,#0 / bne 0x020A1B84  ; a payload takes the other path
020A1B46 ldrb r3,[r4,#0x15D] / cmp / bne 0x020A1B84
020A1B4E ldrb r3,[r4,#0x15E] / cmp / bne 0x020A1B84
020A1B58 ldr  r1,[r4,#0x158]         ; THE STAGE COUNTER
020A1B5E str  r1+1,[r4,#0x158]       ; the walk moves forward here, and only here
020A1B62 cmp r1,#0x19 / bne 0x020A1B6C          ; 0x19 = the walk is over, no post
020A1B76 blx #0x200a5f4              ; CreateGameEvent([this+0x6C]), then
020A1B7E blx #0x20099e4              ; post it
```

and the constructor copies `[src+0xEC]` into `[event+0x104]`, where
`[this+0x6C+0xEC]` *is* `[this+0x158]` — which is why the constructor count and
the stage list agree.


Measured, matched 35-second boots (`post3x` / `post4x`), round object
`0x02156A24` in both. Two further pairs — after the fifth hook (`post3g` / `post4g`)
and after the post line was widened to print the class word (`post3h` / `post4h`) —
reproduced every number below to the unit, so these are not single-run artefacts:

| since boot | three armies | four armies |
|---|---|---|
| posts of any event (`FUN_020099E4`) | 3481 | 648 |
| `CreateGameEvent` posts, and the stages carried | **25** — `00`…`18` | **22** — `00`…`15` |
| `CreateGameResultEvent` posts | **25** | **21** |
| entries of the advancer `0x020A1B34` | **25** | **21** |
| the counter it leaves behind | `0x19` | **`0x15`** |

**Stage → who posted the follow-up.** Pairing each stage event with the next
result post, the two boots are identical line for line until the cut:

| stage | poster of the result event (three armies) | four armies |
|---|---|---|
| `00` | `0x020A6F28` | same |
| `04` | `0x0208AFCE` (the AI's own handler) | same |
| `0D`, `12` | `0x020A1B26` | same |
| `14` | `0x020A2F00` | same |
| **`15`** | **`0x02036364`** | **nothing follows it** |
| `16`, `17`, `18` | `0x020887C0`, `0x02039B38`, `0x020A1B00` | never reached |

**The producer's decision, read in full.** `0x02036364` is the return address
inside a two-call wrapper at `0x02036344` — `CreateGameResultEvent(0)`, then post
it — and `build/lb_bl.py` (new; `lb_xref.py` sees no ARM `bl` — it finds 174 branch
sites into the post function alone) gives that wrapper exactly one caller:
`0x020362D8`, three instructions into `FUN_0x020362B8`:

```
020362BC bl  #0x2036424        ; the load-ready test: four getters ANDed, all on
020362C0 cmp r0,#0 / popeq     ;   the block at 0x02151F40 -- see below
020362CC ldrb r1,[r0,#8] / cmp / beq 0x020362f4   ; [+8]: which event to post
020362D8 bl  #0x2036344        ; [+8] set: post the result event -- the walk's next
020362E4 strb r1(0),[r0,#8]                       ;   step, then clear the request
020362F4 ldrb r0,[r0] / cmp / popeq               ; [+0] set instead: post the other
02036300 bl  #0x2036320                           ;   result event (payload 1)
```

Who calls that poll, and who else runs the same test: the test `FUN_0x02036424` has
exactly three call sites — `0x02034F58`, `0x02035010` and `0x020362BC` — and the
poll has four branch sites, `0x02034F64`, `0x0203501C`, `0x02036BB4` and `0x02036C40`.
The first two belong to a **stage switch on the `CreateGameEvent`'s own stage
word** (`0x02034F24` and `0x02034F88`, the latter reading `[event+0x104]` and
branching on `3`, `5`, `9` and `0x15`), reached through a jump table at `0x02034EC0`
(`sub r0,r0,#0xd ; cmp r0,#8 ; addls pc,pc,r0,lsl #2` — a hand-built table over the
stages `0x0D`…`0x15`), which itself has no branch site: it is entered by pointer.
And `0x02034EC0`'s stage-`0x15` entry is `0x02034EF8`, which calls `0x02034F88`,
whose stage-`0x15` case is the block that asks for the load:

```
02035004 ldr r0,[pc,#0x18]      ; -> 0x02151F40
0203500C strb r1(1),[r0,#8]     ; request: the poll is to post a result event
02035010 bl  #0x2036424         ; the load-ready test
02035014 cmp r0,#0 / popeq      ; FALSE here: pop -- no poll, no result event
0203501C bl  #0x20362b8         ; TRUE here: run the poll, which posts it
```

**The test, and its verdict measured on both boots.** `FUN_0x02036424` is an AND
chain over four getters, all on the same block:

```
02036428 bl #0x2035f50    ; [0x2151F40+6]  == 0
02036438 bl #0x2035f34    ; [0x2151F40+0xA] == 0   (sheets still loading)
02036448 bl #0x2036b7c    ; [0x2151F40+7]  != 0
02036458 bl #0x2035f6c    ; returns [0x2151F40+2]
```

Hooking the test's entry and printing those four bytes at every evaluation — the
verdict is computed here from the same four bytes, not read out of `r0` after the
original, since a post-call read is exactly what this pass cannot be trusted to
bracket — gives, per boot (`post3g` / `post4g`):

| evaluation | three armies | four armies |
|---|---|---|
| `test from 020362C0` (the poll's own, one per poll entry) | `[0A] 35` → **false**; `[0A] 0, [7] 0` → **false**; `[0A] 0, [7] 1` → **true**; `[0A] 0, [7] 1` → **true** | `[0A] 51` → **false**; `[0A] 1, [7] 1` → **false** |
| **`test from 02035014` (the stage-`0x15` request)** | `[02] 1 [06] 0 [07] 1 [0A] 0` → **TRUE** | `[02] 1 [06] 0 [07] 1 [0A] 1` → **FALSE** |
| since boot | 5 evaluations, 3 true | 3 evaluations, **0 true** |

Same site, same three bytes, one byte apart: `[0x02151F40+0x0A]`, **0 against 1**.
The number of test evaluations from `0x020362C0` also matches the number of poll
entries exactly (4 and 2), which is a check that the poll hook is not missing calls.

The poll's two remaining callers are the sheet-load countdowns, of which
`FUN_0x02036B8C` is the one that was measured:

```
02036B94 ldrb r1,[r0,#0xa] / sub r1,#1 / strb r1,[r0,#0xa]
02036BA0 tst r1,#0xff / popne                    ; sheets still loading: nothing
02036BA8 bl #0x2035f34 / popeq                   ; [0xA] must now be zero
02036BB4 bl #0x20362b8                           ; the last one landed: run the poll
```

**What byte `[0x02151F40+0x0A]` is, and everyone who moves it.** The runner
already names it: `lb_patches.cpp:17932` reads the same literal (`0x02035BE8`) and
comments the field "+10 the sheets still loading". `build/lb_lituse.py 0x02151F40
0xA` (new) lists every instruction that reaches it through a literal:

| effect | site | where |
|---|---|---|
| cleared to 0 | `0x020353CC` | the level load's setup (`FUN_0x020353B4`'s block) |
| cleared to 0 | `0x0203639C` | the sprite teardown `FUN_0x0203638C` (hooked: `kSprTeardown`) |
| `+1` | `0x02035B18` | a sheet request — `add r3,r3,#1` then `bl #0x2028234` |
| `+1` | `0x02035B80` | a sheet request — `add r3,r3,#1` then `bl #0x20f1710` |
| `−1` | `0x02036B9C` | `FUN_0x02036B8C`, the countdown above |
| `−1` | `0x02036C24` | `FUN_0x02036BC0` — no branch site anywhere, so pointer-installed like the countdown; not hooked |

**Matched measurement of the count and of the poll** (`post3g` / `post4g`):

| since boot | three armies | four armies |
|---|---|---|
| landings seen at the callback `0x02036B8C` | 35 | 50 |
| landings that took `[0x2151F40+0x0A]` to zero | **1** | **0** |
| the count, as read at each landing | `35 → 0` | `51 → 1` |
| the byte as read at the end of the boot | **0** | **1** |
| entries of the poll `0x020362B8` | 4 — from `0x02036720`, `0x02036BB8`, `0x02003170`, `0x02035020` | 2 — from `0x02036720`, `0x02003170` |
| …of which the entry that would post the result event | **1** (from `0x02035020`: `[8] 1 [0A] 0`) | **0** |

So the earliest confirmed divergence, in one line: **the level's outstanding
sheet-load count `[0x02151F40+0x0A]` reaches zero with three armies and never does
with four — it is read at 51 and left at 1 — so the load-ready test the stage-`0x15`
case runs at `0x02035010` fails, the poll is never entered from `0x0203501C`, no
`CreateGameResultEvent` follows stage `0x15`, the advancer is never called again,
and stage `0x17`, the stage that hands `0x0208B01D` to the scheduler, is never
made.** The countdown route to the same poll is missing for the same reason: no
landing ever takes the count to zero, so its `popne` at `0x02036BA4` always returns
early (the control's `0x02036BB8` poll entry is that route, and the four-army boot
has no entry from that return address).

That puts the AI's silence back where this document started: not in the AI, not
in the drain, not in the registration chain, but in the level's load accounting —
the same statics block (`0x02151F40`) the twelve load-completion records at
`0x02152000` are indexed through, whose `12 → 16` overflow is the fault already
fixed above. **Sharing the block is not the same as being the same bug**, and this
is a hypothesis rather than a finding: the two counts are different quantities
(`+0x30` words of records against the `+0x0A` byte of sheet loads), the record
array is wide and reports 16-into-32 here, and nothing measured ties the stuck
sheet count to that array.

**What is not established.** *Which* sheet load never lands. Every landing measured at
`0x02036B8C` arrived through the same caller, `0x02003170` — the asynchronous
loader's completion dispatcher — so that function is itself a callback, not a
step of the level load. The second `−1` site, `0x02036C24` in `FUN_0x02036BC0`, has
no branch site anywhere in the image (`build/lb_bl.py` finds none), which is what
a pointer-installed callback looks like; it was not hooked, so its decrements are
not in the counts above. The final read of the byte is what is solid: **1 still
outstanding at the end of a 35-second four-army boot**, against 0 in the control,
and it is a byte, so the count is a small number, not a wrap.

One lead, explicitly unproven: the four-army boot is also the boot that prints the
sprite-pool overflow lines the backlog records — `the armies want 12 three-sheet
sprite sets, the pool holds 9`, fifteen `found no slot of the 33: extension slot
51..65`, six BR-0079 `found no slot and only 3 sheet object(s) are free`. A sheet
that finds no slot is a plausible candidate for a sheet request that never
completes. Nothing measured connects them; the count is the level loader's own and
the extension table is this port's, so the link has to be established, not assumed.

The one probe that names it: hook the two `+1` sites (`0x02035B18`, `0x02035B80`)
and both completion callbacks (`0x02036B8C`, `0x02036BC0`), printing caller and the
sheet or record argument each takes, and diff the pairs — the unmatched `+1` names
the kind of load. A store journal on `0x02151F4A` would catch the same thing without
guessing which sites matter.

One measurement artefact, so the table above is read correctly: two of the
control's landing lines read the byte unchanged across the hook (`0A 27 -> 27`,
`0A 11 -> 11`) while the count still moved overall — the same bracketing limit
described below. The paths in the table are the sequence of readings, not a claim
that each entry is one decrement.

**A hook limit that must not be misread.** The advancer observer read the stage
counter before and after the original call; that pair is **not** a read of the
game's branch. All 25 (control) and all 22 (four armies) `CreateGameEvent` posts
were marked "not inside a stage-advancer call" even though every one of their LRs
is `0x020A1B82`, inside the advancer, and some entries read the counter unchanged
at hook exit while the next entry read it one higher. For this function the
override's post-call code does not bracket the guest's last stores and its last
call, so the "advanced / refused" counts off that pair are noise; the numbers to
quote are the entries, the posts and the final counter. The same caution applies
to the post observer's queue-word check: reading `[manager+0x14]` before and after
each post (`manager` = `0x02193574`, measured through the post's own `r0`) showed
no change in either boot, so that check did not validate — "posted and accepted"
rests on the post stream matching the pop stream (25 posts / 25 pops; 22 / 21),
not on it.

**Validation.** `python3 build/lb_sortcheck.py`: `183 entries, 0 inversion(s),
0 unreachable override(s)` — and it caught an inversion the moment the fifth
observer went into the table (`0x02036424` written after `0x020366D8`), which is
exactly what the `lookup_in()` binary search needs.
`build/lb_ai4_regress.sh --expect-fixed`: `== ok` — one/two/three/four army all at
0 faults and 0 shift-runs-on-code, and the `four-army-off` anti-control still at
64 and 3. The five regression boots print no `[lb_aicensus]` line at all, which is
the check that the new observers (`0x020099E4`, `0x020A1B34`, `0x020362B8`,
`0x02036424`, `0x02036B8C`) are not registered without `LB_AI_CENSUS` — not merely
that their strings are absent: `ai_census_only_addr()` is what holds them out of the
registration loop, and each of them calls the original through
`lb_dispatch_original` exactly once and returns its result untouched.
Mode: four of the five are ARM (mode 0) and the advancer at `0x020A1B34` is Thumb
(mode 1) — `runtime_arm.cpp` skips an entry whose flag differs from the CPU's T bit,
so a wrong flag is silent, which is the `0x02089DE4` mistake above; these five fire,
which is the mode check. `build/LegoBattles` untouched (same size, same 23:39
mtime); nothing committed, deployed or re-signed; and no probe forces the walk
forward, posts an event, installs the task or writes the counter block — the load
hooks read it only.

```
# the matched pair behind the tables above
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=post3g LB_PLAY_PORT=19996 \
  LB_PLAY_ENV='LB_AI_OPPONENTS=2;LB_AI_CENSUS=300' bash build/lb_ai4_play.sh
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=post4g LB_PLAY_PORT=19997 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_AI_CENSUS=300' \
  bash build/lb_ai4_play.sh
grep -E 'lb_aicensus\] (event posts|stage advancer since|level loads landed|' \
      'lb_aicensus\] (load-complete poll|the load-ready test|  test from)' \
  build/logs/probe-post4g.log
grep -h 'lb_aicensus\] post Create' build/logs/probe-post3x.log   # the stage/result pairing

python3 build/lb_bl.py 0x020099E4                        # every branch site that posts (174)
python3 build/lb_bl.py 0x02036424                        # the three sites that run the test
python3 build/lb_regscan.py 0xD 0xE                      # who registers for each event type
python3 build/lb_lituse.py 0x02151F40 0xA                # who touches the outstanding-load count
python3 build/lb_dis.py dis 0x020A1B34 0x020A1B96 thumb  # the stage advancer
python3 build/lb_dis.py dis 0x02034EC0 0x02035024 arm    # the stage-0x0D..0x15 table and its cases
python3 build/lb_dis.py dis 0x020362B8 0x02036310 arm    # the poll, and the result-event wrapper
python3 build/lb_dis.py dis 0x02036424 0x02036460 arm    # the load-ready test
python3 build/lb_dis.py dis 0x02036B8C 0x02036BBA arm    # the sheet-load countdown
```


### The count, journaled: the one increment with no load behind it (2026-12-11, later still)

The section above ended with `[0x02151F40+0x0A]` at 1 instead of 0 and "not yet
established: **which** sheet load never lands". The way to answer that is not to
watch the byte but to journal both sides of it: every **promise** the level makes
(a request that raises the byte must install a callback that will lower it) and
every **landing** (a callback that lowers it). Then the difference is a request,
with a name and a call site attached.

**What the journal is.** All of it is `LB_AI_CENSUS` only, held out of the
registration loop by `ai_census_only_addr`, bounded to a dozen or two lines per
process, host-side reads with the guest's own stores left alone:

| address | what it says |
| --- | --- |
| `0x0200302C` | a callback/request object is made -- one per promise, with its LR |
| `0x0203266C` | the sheet a request builds: its name, kind and the callback it was handed |
| `0x02032090` | the sheet's data read is queued -- the step that has to happen before any callback can fire |
| `0x02036B8C` | one load lands: byte `0A` comes down (the pointer-installed `0x02036BC0` is watched at its own entry, having no branch site) |
| `0x02035028` | the level loader's mounted-sheet pass, entered and exited, with the byte and the journal position at each end |
| `0x0202DE80`, `0x0202DF64` | the two lookups that pass makes, with kind, table, index and the pointer it answers through |
| `0x0202DD18` | the slot allocator: what it answered, whether that slot already held a sheet, and which call site asked |

**The write sites are more than the two the task brief named.**
`build/lb_writes.py 0x02151F40 0xA` walks every branch site in the lifted title
and keeps the stores whose base register provably holds `0x02151F40`. For byte
`0A` that is twelve, all in the level loader: the raises at `0x020351EC`,
`0x0203559C`, `0x02035668`, `0x02035738`, `0x020358A8`, `0x0203595C`,
`0x02035B18`, `0x02035B80`; the clears at `0x020353CC` and `0x0203639C`; and the
decrements at `0x02036B9C` (hooked) and `0x02036C24` (inside the pointer-installed
callback). `0x02035B18`/`0x02035B80`, the two named before, are two of the eight
raises, both inside the level's sheet step `0x020353B4`.

**Two orders, and only one of them can strand the byte.** The seven sites inside
`0x020353B4` ask the allocator first and raise only when the answer is empty:

```
02035574 bl  #0x202dd18                             ; ask
0203557C ldr r0,[sl] / cmp r0,#0 / bne #0x20355d8   ; filled: nothing raised, nothing done
0203559C strb r2,[r6,#0xa]                          ; empty: raise
020355B4 bl  #0x200302c                             ; ... and the callback follows
```

The site inside the mounted-sheet pass has it the other way round:

```
020351EC strb r0,[r4,#0xa]                          ; raise FIRST
020352AC bl  #0x202dd18                             ; then ask
020352B4 ldr r0,[sl] / cmp r0,#0 / 020352BC bne #0x2035304
                                                   ; filled: no callback and no sheet,
                                                   ;   and the +1 above stands for good
```

Measured, matched three against four armies, with the sprite pool on and off
(`build/logs/probe-sheet3g.log`, `probe-sheet4g.log`, `probe-sheet4g-np.log`):

| | three armies | four armies | four armies, pool off |
| --- | --- | --- | --- |
| slot asks (answered holding a sheet) | 60 (27) | **81 (33), one of them from `0x020352B0`** | 80 (0) |
| the pass's iterations | 3 (index 0,1,2) | **4 (index 0,1,2,3)** | 4 (index 0,1,2,3) |
| iterations that raised the byte | none | **index 3** | none |
| promises made / loads landed | 35 / 35 | 50 / 50 | 36 / 36 |
| byte `0A` at the end of boot | **0** | **1** | **0** |
| the load-ready test `0x02036424` | x5, true x3 | x3, true x0 | x5, true x3 |
| stage advancer `0x020A1B34` | 25 entries, left `0x19` | 21 entries, left `0x15` | 25 entries, left `0x19` |
| `BR-0079` sheet-object lines | 0 | **1** | 0 |
| bus faults | 0 | 0 | 6 |

So the byte is one above the journal in exactly one configuration, the journal
itself balances everywhere (50 promises, 50 landings -- nothing lost on the way
in), and the whole difference is a single raise that never got a callback.


**The one raise, line by line** (`build/logs/probe-sheet4g.log`, the four-army
boot; the pass runs once, late, after the level's 50 requests):

```
624 [lb_aicensus] the mounted loader's pass ran from 02035FA0 (arm): count 02151F40+0A now 50, requests journaled so far x50
626 [lb_aicensus] the pass made its first lookup: kind 4, records 022447BC, index 0, needle 027E3658, ...; count 02151F40+0A now 50 (from 020351D4)
627 ... index 1 ...
628 ... index 2 ...
629 ... index 3 ... count 02151F40+0A now 50
630 [lb_aicensus] the pass made its second lookup: kind 4, records 022447BC, index 3, ...; count 02151F40+0A now 51 (from 02035208)
631 [lb_sprpool] BR-0079: sheet "" (kind 4) found no slot and only 1 sheet object(s) are free: it shares slot 0's sheet
632 [lb_aicensus] a sheet slot was asked from 020352B0 (the mounted pass) (kind 4): answered 022447C0 (slot 0 of the table at 022447BC -- this file's BR-0079 share answer), which holds sheet 02242990 (loading 1); count 02151F40+0A now 51, requests made so far x50 -- a sheet is already there, so the pass skips its callback: the +1 it made first stands
```

Index 3 is the fourth of the pass's items, and the second lookup is what proves
the raise: `0x0202DF64` is reached on one path only -- the one that has already
run `0x020351DC..0x020351EC` -- and the byte reads one higher there than at the
first lookup of the same iteration (50 → 51). Indices 0, 1 and 2 never reach the
second lookup, in any configuration.

**Why the fourth lookup cannot find the sheet: the sheet table is three bands of
eleven.** All three scans -- both lookups and the allocator -- start either at
slot 0 or at eleven times a record number, and the table is 33 wide:

```
0202DEE8 ldr r0,[r0,#0x74]     ; how many records the manager holds
0202DEEC cmp r0,#0
0202DEF0 moveq ip,#0           ; none: scan the whole table
0202DEF4 movne r0,#0xb
0202DEF8 mulne ip,r5,r0        ; some: start at that index's band, 11 x index
0202DEFC cmp ip,#0x21
0202DF00 bge #0x202df50        ; at or past 33: answer "not mounted", scan nothing
```

The scan runs to the end of the table however it starts, so indices 0, 1 and 2
(bands 0, 11 and 22) still see every slot from their band onwards, while index 3
starts at 33 and inspects **nothing at all**. That is the fourth item answering
"not mounted" -- and the same rule drives the second lookup (`0x0202DFC8 mulne
r2,r6,#0xb`) and the allocator (`0x0202DD98 mul r0,r1,#0xb`).

**Why the allocator's answer was a slot that was already filled.** With the
sprite pool feature on, a sheet that finds no slot of the 33 is given an
extension slot (docs/479), and an extension slot costs a sheet object. The
four-army level needs twelve such sheets; by the time the pass asks, the 160-byte
sheet-object heap is down to **one** free object, which is under the floor this
file's `BR-0079` guard holds for the mounted loader (it still wants up to three),
so instead of the cartridge's overflow word the ask is answered with
`mgr + 4` = `0x022447C0` -- **slot 0 of the manager's own table**, which already
holds sheet `0x02242990` with its `+0x89` "still loading" byte at 1. A filled
answer is precisely the case the pass cannot survive: it branched at `0x020352BC`,
never ran the callback factory at `0x020352E0`, never built the sheet at
`0x020352F4`, and its own earlier `+1` has nothing to count it down. The byte
sits at 1, `0x02036424`'s fourth clause (`[+0A] == 0`) never passes, `0x020362B8`
never posts the result event, and the walk stops at stage `0x15` -- the stage
that would have made stage `0x17`, the one that installs the AI update task.

**The pool setting is on the causal path, twice.** With `LB_BIG_SPRITE_POOL=0`
and four armies seated (`build/logs/probe-sheet4g-np.log`): the pass still runs
its four iterations, but the second lookup is never reached -- no iteration
raises -- the byte goes 36 up and 36 down and ends at 0, the load-ready test
passes three times, and the advancer reaches `0x19`. No `BR-0079` line appears
at all, and no slot ask is answered with a sheet. Two separate things change with
that one setting: the manager's record count at `+0x74` becomes zero, so the
lookups scan from slot 0 instead of from a band that does not exist; and no
sheet-object shortage arises, so the filled-slot answer is never handed out.
Either one alone would have prevented this boot's stranded increment.

**What is not the cause.** The extension slots themselves: the census labels
every answer it sees (`still the overflow word`, `slot 0 of the manager's table`,
`an extension slot of this port's`, `another slot`), and the leaking answer is
not an extension slot. And none of the seven request sites inside `0x020353B4`
leaks -- the journal balances there in all three boots, and their filled answers
are harmless because those sites ask before they raise (the census prints those
filled answers too, 27 of 60 in the control).

**Three observer limits this pass found, all now written into the code.**

- A hook in this runner only works at a **function entry**. An observer placed at
  an instruction in the middle of a function either never fires or re-enters
  itself: an observer at `0x020351D4` (the `cmp r0,#0` after the pass's first
  lookup) printed its own line 84 times with the byte frozen at 50 and the pass
  never reached its second lookup, and observers at `0x0202DF04`, `0x0202DF50`
  and `0x0202DD9C` (inside the two lookups and the allocator) printed nothing or
  one line out of 48 calls. All five were removed. The hook that has always
  looked like a site hook, `0x02036B8C`, is in fact a function entry -- the
  literal pool of the getter before it ends at `0x02036B88`.
- The verdict of each lookup is therefore **inferred from the control flow**, not
  read: the second lookup's entry stands for "this iteration raised", and the byte
  read at the two entries (50 then 51) confirms it.
- An answer register is not readable after `original()` returns, and the out
  pointer these helpers answer through lives on the ARM9 stack (`0x027E3630`),
  outside the `0x02000000..0x02400000` window `lb_census_ptr` accepts -- which is
  why an earlier reading of it printed `00000000 -> 00000000` for every call. The
  reads now use a `lb_census_ram` range that covers guest RAM and the stack, and
  the comments say what an unchanged 0 does and does not prove.

**Validation.** `python3 build/lb_sortcheck.py`: `190 entries, 0 inversion(s), 0
unreachable override(s)` -- it caught the inversions the moment the six new
entries went in and again when the five broken ones came out.
`build/lb_ai4_regress.sh --expect-fixed` against this runner: `== ok` -- one,
two, three and four armies all at 0 bus faults and 0 shift-runs-on-code, the
`four-army-off` anti-control still at 64 and 3. Those five boots carry no
`LB_AI_CENSUS` and between them print **zero** `[lb_aicensus]` lines, which is the
check that the journal's hooks (`0x02035028`, `0x0202DE80`, `0x0202DF64` and the
census inside the pool override) are held out of the registration loop by
`ai_census_only_addr` and by `ai_census_every()`, not merely that their strings
are absent. Every one of them calls the original exactly once and returns its
result untouched; the allocator census reads the answer at the wrap return
(`wrap_state`/`wrap_finish`) rather than after a direct call. `build/LegoBattles`
untouched; nothing committed, deployed or re-signed; no probe writes the counter
block, forces the walk forward, posts an event or installs the task.

```
# the matched trio behind the tables above
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=sheet3g LB_PLAY_PORT=19981 \
  LB_PLAY_ENV='LB_AI_OPPONENTS=2;LB_AI_CENSUS=300' bash build/lb_ai4_play.sh
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=sheet4g LB_PLAY_PORT=19982 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_AI_CENSUS=300' \
  bash build/lb_ai4_play.sh
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=sheet4g-np LB_PLAY_PORT=19983 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_AI_CENSUS=300;LB_BIG_SPRITE_POOL=0' \
  bash build/lb_ai4_play.sh
grep -E 'lb_aicensus\] (the count, reconciled|the mounted pass raised|a sheet slot was asked|' \
      'lb_aicensus\] (the pass made its|the mounted loader.s pass ran|level loads landed since))' \
  build/logs/probe-sheet4g.log

python3 build/lb_writes.py 0x02151F40 0xA          # every store to the outstanding-load byte
python3 build/lb_dis.py dis 0x0202DE80 0x0202DF64 arm   # lookup 1, and its band rule
python3 build/lb_dis.py dis 0x0202DD18 0x0202DE80 arm   # the allocator: same rule, filled-slot answer
python3 build/lb_dis.py dis 0x02035194 0x02035230 arm   # the pass: raise, then ask, then skip
```

**What a fix would have to do -- proposed, not implemented.** *(Superseded the
same day: the fix is in, one section below. Candidate 1 is wrong as written --
`0x02151DDC` is not empty while the extension table is live -- and what was
implemented is candidate 2, with candidate 3 deliberately left undone.)*

The guest's own
ordering (`0x020351EC` before `0x020352AC`, skip at `0x020352BC`) is the shape
that turns a filled answer into a permanent increment, but it is not what this
boot ran out of: it ran out of **sheet objects**, and that shortage is what the
pool feature exists to survive. Three candidate fixes, in the order they should
be tried:

1. Let the allocator's `BR-0079` share answer stand for the *asker* while giving
   the mounted pass's ask (`lr == 0x020352B0`) the cartridge's overflow word
   instead: the pass then takes its empty-answer path, installs its callback and
   builds its sheet on the shared overflow draw, exactly as an unpatched cartridge
   would. Smallest change, and the journal predicts it lands the byte at 0.
2. Give the pass's ask a **free extension slot** rather than slot 0, so the answer
   is empty and the sheet has a slot of its own -- needs a sheet object, which is
   exactly what is short, so it has to come with a smaller extension table or a
   grown 160-byte sheet-object heap (docs/479's heap is what is down to one).
3. Grow the sheet-object heap so `BR-0079` never triggers, removing the link at
   the source. More invasive, and the four-army level's twelve extension sheets
   are the load that has to be sized for.

Until then the leading cause of the stalled walk is this: **the level loader's
mounted-sheet pass raises the outstanding-load byte before it asks for a slot,
and in a four-army boot with the sprite pool on, that ask is answered by this
port's `BR-0079` share with a slot that already holds a sheet -- so the pass
skips the callback that the increment needed.**


### The fix: the mounted pass gets an empty slot, not slot 0 (2026-12-11, implemented)

Candidate 1 above is **wrong, and was wrong before a line was written** -- it was
written from the name of the word rather than from what the word holds. The
cartridge's overflow answer was checked first, and it cannot be handed to this
pass in this port.

**What the cartridge's overflow answer actually is.** `FUN_0202DD18` scans a band
of the sheet table and gives up in two ways:

```
0202DD90 mov r0, #0xb / 0202DD98 mul r0, r1, r0    ; start = 11 x the caller's stack arg
0202DD9C cmp r0, #0x21 / 0202DDA0 bge #0x202de54   ; at or past 33: no band at all
...
0202DE10 ...                                       ; an EMPTY slot: claim it
0202DE34 str r5, [r4, r0, lsl #2]                  ;   write the needle word and ...
0202DE38 strb r3, [r2, r0]                         ;   ... the needle byte
0202DE00 add r1, r6, #4 / 0202DE3C add r0, r1, r0, lsl #2   ; return base + 4 + 4*slot
0202DE54 ldr r0, [pc, #0x10]                       ; give up: return this word's address
0202DE60 hex: 02151DE0 02151E04 02127B28 02151DDC  ; the literal at 0x0202DE6C = 02151DDC
```

So the answer is **the address of the word at `0x02151DDC`** -- not a sentinel and
not a separate object: it is a *slot*, in exactly the sense that a real slot is,
being the word immediately after the table pointer at `0x02151DD8`. A caller that
receives it does `ldr rX,[slot]` and `str rX,[slot]` on it like any other.
`python3 build/lb_lituse.py 0x02151DDC` finds two instructions, both the
allocator's own failure return, so nothing in the image reads that word by
literal; only a caller holding the answer ever touches it.

**Does the overflow path install a callback? Yes, once.** The pass reads the slot
it was given and branches on it:

```
020352B0 mov sl, r0 / 020352B4 ldr r0,[sl] / cmp r0,#0 / 020352BC bne #0x2035304
020352E0 bl #0x200302c        ; EMPTY: make the callback ...
020352F4 bl #0x203266c        ;          ... and the sheet (a 160-byte heap-0 object
020352F8 str r0,[sl]          ;          and a 12-byte heap-1 record), store it IN the slot
```

With `0x02151DDC` empty -- which it is at boot -- the pass installs its callback
and puts its sheet there, so the increment drains. Every *later* overflow ask sees
that sheet, skips both, and strands its own raise: the cartridge's overflow
handling is sound for one request and no more. Its lifetime is the whole game
(a static word), and it never touches another slot's sheet.

**Why handing it here would not fix this boot.** `spr_ext_go_live`
(`lb_patches.cpp:18170`) writes `kSprExt - 4` **into that very word** while the
extension table is live -- it is the one-word "the draw reads the extension table"
flag for the patched `Unit_BuildBillboard` read. So with the pool on,
`[0x02151DDC]` reads `0x023FAFFC`: the pass would take the filled branch at
`0x020352BC` exactly as it does today, and if it had taken the empty branch it
would have adopted a pointer to a non-sheet. Candidate 2 is the cartridge-shaped
answer: the allocator's own empty-slot return, manufactured.

**The change** -- one caller at one call site, inside `spr_slot_alloc_override`:

```cpp
const bool mounted = (w.lr & ~1u) == 0x020352B0u;   // bl #0x202dd18 at 0x020352AC
if (filled0 && free_objs >= 0 && free_objs < 4 && (!mounted || free_objs == 0)) {
    ...the BR-0079 share answer, unchanged for everyone else...
}
```

The mounted pass therefore falls through to the extension-slot branch and gets a
zeroed `kSprExt` slot. Its other five callers (`0x02035574`, `0x02035640`,
`0x02035710`, `0x02035880`, `0x02035934` -- every `bl` to this allocator in the
image, `build/lb_bl.py 0x0202DD18`) keep the share answer: they ask *before* they
raise, so a filled slot there means "nothing to do" and costs nothing. The pass is
the only caller that raises first, so it is the only one for which "filled" is a
lie about work already done.

The guard keeps its teeth for the one case where an empty slot could not be paid
for: the pass's sheet needs a heap-0 object (`0x020352F4` -> `FUN_0204CDA8`, whose
0 return the cartridge never checks -- that is BR-0079's original build-at-`0`
crash over the ITCM). With `free_objs == 0` the share is kept and says so
explicitly ("no sheet object left for the mounted pass"); that line has never
printed in any boot since.

**Before and after, matched boots on the same map, save and route**
(`build/logs/probe-sheet4g.log` against `probe-fixsheet4b.log`, control
`probe-fixsheet3b.log`, comparison `probe-fixsheet4npb.log`):

| | three armies | four armies, before | four armies, after | four armies, pool off |
| --- | --- | --- | --- | --- |
| slot asks, answered holding a sheet | 60 (27) | 81 (33) | **81 (32)** | 80 (0) |
| `BR-0079` share answers / extension slots | 0 / 0 | 6 / 15 | **5 / 17** | 0 / 0 |
| the mounted pass's asks / stranded | 0 / 0 | 1 / **1** | **1 / 0** | 0 / 0 |
| promises made / loads landed | 35 / 35 | 50 / 50 | **51 / 51** | 36 / 36 |
| `[02151F40+0A]` at the end of the load | 0 | **1** | **0** | 0 |
| journal left open | none | none | **none** | none |
| stage advancer, where it leaves the counter | `0x19` | **`0x15`** | **`0x19`** | `0x19` |
| bus faults | 0 | 0 (it never got out of the load) | 6 | 6 |

The pass's ask, after the fix (`probe-fixsheet4b.log`):

```
[lb_aicensus] a sheet slot was asked from 020352B0 (the mounted pass) (kind 4): answered 023FB108
  (an empty extension slot, which is what this pass needs), which holds sheet 00000000 (loading 0);
  count 02151F40+0A now 51, requests made so far x50 -- empty, so the pass installs its callback and
  builds its sheet in this slot (heap 0: 1 sheet object(s) free for that sheet)
[lb_aicensus] sheet load requested: #51 count 50 -> 51, done 02036B8C, raised at 020352E4 (arm)
[lb_aicensus]   for #51: its read was queued, sheet 023FB720 kind 2 name "", +89 (loading) now 1, ...
[lb_aicensus] a level load landed from 02003170 (arm): request #51, block byte 0A 1 -> 0
[lb_aicensus] the count, reconciled: promises made x51, landings x51, difference 0; block byte 0A now
  0 -> promises and landings account for the byte -- nothing unmatched in the journal
[lb_aicensus] the mounted pass asked the allocator x1 time(s): 0 of them were answered holding a
  sheet, so it skipped its callback (none stranded)
```

`023FB108` is `kSprExt + 4*66`; the callback is the `bl #0x200302c` at `0x020352E0`
(hence `raised at 020352E4`), and the request lands and takes the byte to 0. The
`UNMATCHED sheet load #N` lines a mid-load dump prints for **every** entry (#1..#51)
are a dump-timing artifact -- the same dump says `landings x0` -- and the closing
dump says `nothing unmatched in the journal`.

**The capacity boundary, since it is now at the edge.** The level's 50 requests
take 50 of the heap-0 pool's 51 blocks (the cartridge's 39 free plus the 12 spares
`spr_pool_topup` appends -- BR-0079), so at the pass's ask **one** object is free.
The pass's sheet spends it, and both pools then read empty:

```
[lb_sprpool] sheet heap 0: 0 free block(s) (lowest so far) -- the next sheet load gets a null object
[lb_sprpool] sheet heap 1: 0 free block(s) (lowest so far) -- the next sheet load gets a null object
```

Nothing asked for a sheet after that in these boots, so no null object was handed
out, nothing was built at address 0, and the `free_objs == 0` fallback never
printed. A three-army boot never gets near the line: it prints no low-water
warning at all, both pools staying at 8 or more.

**What that bought: the walk and the AI's task.** The stage walk now runs through
the load stage instead of stopping at its door -- the advancer is entered 25 times
and **leaves the counter at `0x19`** (advanced 21, refused 4) where the same boot
used to leave it at `0x15`, so stage `0x17`, the one that installs the AI update
task, is made. With it, the four-army boot finally shows the AI machinery running:

```
[lb_aicensus] AI update pass since boot: ran x74; opening gate answered 0 x2 / a pointer x72
[lb_aicensus] team lookup since boot: driver asked x216 (team x216, none x0); think asked x132 ...
[lb_aicensus] AI passes since boot: driver x216 mask1 x33 mask2 x33 mask4 x33 mask8 x33
[lb_aicensus] owner 1 build requests since boot: kind11 x1 kind12 x1
[lb_aicensus] owner 2 build requests since boot: kind11 x1 kind12 x1
```

with three distinct AI objects at the phase driver (`0224B32C`, `0225493C`,
`02259674`) and at the masked think call -- the three opponents, where the
three-army control has two.

**What it did not buy: the match still does not play.** The four-army teams do not
act. Their standing counts and brick piles are identical at 5 s and at 35 s:

```
[lb_aiopp]  5s in: team 1: 3 things (1 builders) 545 bricks; team 2: 3 things ... 445 bricks;
                   team 3: 3 things ... 455 bricks; team 0 (the player): 10 things 500 bricks
[lb_aiopp] 35s in: team 1: 3 things (1 builders) 545 bricks; team 2: 3 things ... 445 bricks;
                   team 3: 3 things ... 455 bricks; team 0 (the player): 10 things 500 bricks
```

against the control's `3 -> 7 -> 8 -> 9 things` with bricks spent (545 -> 235,
455 -> 165). So the AI's *requesting* half now runs and its build requests reach
the queue (owners 1 and 2, kinds 11 and 12), and its *executing* half still does
nothing: no brick is ever spent, nothing is built, nothing is trained, and only
two of the three AI owners request at all. That is the separate half of this
document's opening question -- the AI's build-job tick -- and it is **not**
caused by this fix: the pool-off four-army boot, which takes `original()` and is
untouched by it, reaches the same stage `0x19` and is equally static, and so is
every four-army boot at 35 s. The four-army match is therefore "loads and starts
to think", not "plays".

The six bus faults of the four-army play boot (`unmapped read/write` at
`0x1A000000/04/08` and `0x6AE00004`, all before the 5 s mark) are the same six,
same addresses and same counts, as the pool-off comparison boot's; three-army
boots have none. They are a downstream four-army issue, not this fix's -- but they
are also the first sign that the walk's end is not the match's end.

**Validation.** `python3 build/lb_sortcheck.py`: `190 entries, 0 inversion(s), 0
unreachable override(s)`. `build/lb_ai4_regress.sh --expect-fixed` against this
runner: `== ok` -- one, two, three and four armies each at **0 bus faults and 0
shift-runs-on-code**, the `four-army-off` anti-control still 64 and 3. Those five
boots carry no `LB_AI_CENSUS`: between them **zero** `[lb_aicensus]` lines, while
`[lb_sprpool]` and `[lb_loadarr]` (ungated feature and diagnostic loggers) still
print and the level still loads -- so the new census lines are gated by
`ai_census_every()`, not merely quiet. Note what those short boots do and do not
cover: the four-army one ends mid-load with extension slots stopping at 65 and
heap 0 still at 1 free, i.e. **the pass's ask has not happened yet there**, so
they show no regression in faults and shift-runs without themselves exercising the
new answer; the 35-second play boots above do. The build is clean and unchanged in
warning count (14 warnings, none in the edited lines). The behaviour change is one
added condition in `spr_slot_alloc_override` plus one added `free_objs == 0`
exception; the rest of the edit is census text. `build/LegoBattles` untouched,
nothing committed, deployed or re-signed.

```
# the matched trio behind the tables above (the b-tags are the final binary)
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=fixsheet3b LB_PLAY_PORT=19991 \
  LB_PLAY_ENV='LB_AI_OPPONENTS=2;LB_AI_CENSUS=300' bash build/lb_ai4_play.sh
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=fixsheet4b LB_PLAY_PORT=19992 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_AI_CENSUS=300' \
  bash build/lb_ai4_play.sh
LB_AI4_BIN="$PWD/port/runner/build/nds_runner" LB_PLAY_TAG=fixsheet4npb LB_PLAY_PORT=19993 \
  LB_PLAY_ENV='LB_AIOPP_FOUR=1;LB_AI_OPPONENTS=3;LB_AI_OPP_ARMY=1,4;LB_AI_OPP_COLOUR=2,5;LB_BIG_SPRITE_POOL=0;LB_AI_CENSUS=300' \
  bash build/lb_ai4_play.sh
grep -E 'the mounted pass asked|the count, reconciled|asked from 020352B0|stage advancer since|lb_aiopp\] [0-9]+s in:|free block' \
  build/logs/probe-fixsheet4b.log

python3 build/lb_lituse.py 0x02151DDC             # nothing reads the overflow word but the allocator
python3 build/lb_bl.py 0x0202DD18                # the allocator's six call sites
python3 build/lb_dis.py dis 0x0202DD18 0x0202DE80 arm   # the claim-an-empty-slot path and the give-up return
```

**Still owed.** (1) The capacity decision above: a four-army level now spends both
sheet pools to zero, so the next sheet after the level's own gets a null object.
(2) The AI's build/production half -- the reason a booted, thinking four-army match
still produces nothing, and the thing that has to be answered before four-army
play is claimed. (3) Whether the pass's sheet in an extension slot draws the fourth
army's mounted units correctly in the field: this fix proves the *count*, not the
pixels, and the field-camera and wrong-art caveats elsewhere in this file still
apply. (4) The six unmapped accesses of a four-army match.

