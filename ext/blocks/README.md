# Function block kits, rewritten in Sedona source

These are control and math function block kits from a controller vendor's
programming tool (version 3.2.4). The tool ships many Sedona kits, and most of
them are tied to the vendor's devices: they call device natives or depend on a
device's core kit. The kits here do neither. They only use `sys`, `datetime`
and `datetimeStd`, so they run on any Sedona VM, ours included. Each one has a
neutral `fb` name in place of its original name; `kits.txt` identifies each original by its sha256.

| Kit | Version | Types | What |
|---|---|---|---|
| `control` | 2.0.0.17 | 52 | a fork of Tridium's function blocks (math, logic, timing, conversions) |
| `fbControl` | 2.0.0.61.24 | 19 | filters, totalizers, PWM, lookup tables, command failure, … |
| `fbFTControl` | 1.0.45.16.1 | 12 | the older line of fbControl |
| `fbLimKit` | 2.0.0.61.25 | 27 | limits, latches, byte/word conversions, refrigerant tables, … |
| `fbFTConversion` | 1.0.45.16.0 | 16 | conversions and latches (older line) |
| `fbLib` | 2.0.0.61.0 | 5 | analog invert/limit, high/low select, thermostat |
| `fbSub` | 2.0.0.61.1 | 5 | count, low pass, min/max, time average, timer |
| `fbLastWrite` | 2.0.0.61.1 | 4 | last-write-wins objects |
| `fbLim2` | 2.0.0.1 | 4 | latches, priority select, rate limit |
| `fbUnitary` | 2.0.0.9 | 5 | flow balance, numeric latch, … |
| `fbSchedule` | 2.0.0.61.6 | 3 | simple schedule objects |

The vendor's math kits (sin, cos, pow, …) are not here. They compute through a
device native, so they need that native in the VM first.

Most of these kits ship as compiled IR only. Each one here is Sedona source that
`sedonac` compiles to **the original's IR, byte for byte**. The only exception
is the calls to the own members of the vendor's sys fork, which go to `fbSys`. This
is the same kind of port as the rest of the repository: behaviour identical,
bugs included.

## Status

All 11 kits pass `scripts/blocks-test.sh`. Their 154 IR files are identical to
the originals' (39 of them only up to facet order), their manifests are equal,
and the harness transcripts of their 145 tested types match the oracle's. On the
originals, the C VM and the Rust VM give the same transcripts for the 99 types
that do not depend on time.

## Layout

| Path | What |
|---|---|
| `kits/<name>/` | the rewritten kits (`kit.xml` + `.sedona`), one per original |
| `kits/fbSys/` | the members the vendor's fork adds to `sys` (`Sys.nullInt`, `isIntValid`, `isFloatValid`, `isDoubleValid`, `Buf.concat`, `Str.concat`), as a kit on the upstream `sys` |
| `kits.txt` | the original kits: each rewrite's name, checksum and version, sha256 (the import finds them by hash) |
| `original/` | the original kits, copied by `scripts/blocks-import.sh` (git-ignored: they are the vendor's) |
| `original/ref/` | older builds that carry Sedona source, as references |
| `oracle/` | builds the oracle `sys`: upstream `src/kits/sys` plus the fork's additions |
| `harness/` | the differential test: harness generator, runner, comparers |

## Using them

The kits build like any other kit:

```sh
sedonac ext/blocks/kits/fbSys/kit.xml
sedonac ext/blocks/kits/control/kit.xml
```

Each kit keeps its original's name and version. `control` 2.0.0.17 can sit
next to the upstream `control` 1.2.29 in `kits/`, and an image picks one with
its `<depend>`. Two things differ from the originals:

- **Depends.** The kits depend on `sys 1.2` and `fbSys` instead of the fork's
  `sys 2.0.0.x`.
- **Checksums.** sedonac computes the checksum over the depends too, so it
  differs. A `.sab` made by the vendor's tool against the original kits names their checksums
  and will not load with these kits. Convert the app's `.sax` again instead.

## Tests

```sh
scripts/blocks-import.sh <tool>/SedonaDataFolders   # once: copy the originals
scripts/blocks-test.sh                       # every kit
KITS=fbLib scripts/blocks-test.sh        # one kit
VM=both scripts/blocks-test.sh oracle        # the originals on the C VM too
```

The test builds two scratch Sedona homes:

- **oracle:** the original IR kits, with their depends rewritten to `sys 1.2`
  (IR links by name), on an oracle `sys`. That `sys` is the upstream one plus
  the fork's five additions, translated from the fork's IR.
- **rewrite:** the source kits on the upstream `sys` and `fbSys`.

It then checks each kit:

| Check | Passes when |
|---|---|
| `ir` | every `.ir` of the rewrite equals the original's. The only exceptions are the mapped `fbSys` calls and facet order (`harness/compare_ir.py`). |
| `manifest` | `manifest.xml` is equal. It may differ only in build host and time, depends, checksum, facet order, and a constant `sizeof` offset (see below). |
| `rewrite` | the generated harness gives the same transcript on both homes. |
| `repeat` | two oracle runs give the same transcript. |
| `c-vm` | with `VM=both`: the originals give the same transcript on the original 32-bit C VM as on the Rust VM. |

Two of these differences need explaining:

- **Facet order.** sedonac keeps a declaration's facets in a Java `HashMap`
  and writes them in its iteration order. The 2023 builds of the originals were compiled
  on Java 7, whose `HashMap` orders keys differently from Java 8's. Our sedonac
  follows Java 8, as upstream does, and no source order gives the Java 7 order.
  The comparers therefore compare the facets of one declaration as a set. The
  order has no effect: facets are not in the scode image.
- **`sizeof`.** It is smaller by a constant per kit: 28 bytes for the FT kits
  (built on sys 1.0.45), 44 for `fbUnitary` (sys 2.0) and 52 for the rest
  (sys 2.0.0.16+). The constant is the size difference of `sys::Component`
  between the fork and upstream. The field layout itself is covered by `ir`.

The harness comes from the original manifests (`harness/gen_harness.py`). For
each component type, its test:

1. calls `loaded()` and `start()`, as App does;
2. drives every writable property through 30 steps of deterministic values
   (defaults, small and large numbers, negatives, NaN);
3. calls the actions now and then;
4. calls `execute()`;
5. prints every slot.

Types whose code reads `Sys.ticks` call `Sys.sleep` between steps. They run on
the Rust VM's virtual clock (`SVM_VIRTUAL_CLOCK=1`): `Sys.ticks` moves only when
`Sys.sleep` is called, and then without waiting, so their output is
deterministic too. The C VM has no virtual clock, so that comparison skips them.
`rebootApp`, `restrtApp` and `SaveApp` act on the whole VM and are not run.
Their IR is still compared.

## Rewriting a kit from IR

Read `original/<name>/<file>.kit` (`unzip -p <kit> <Type>.ir`) and write source
that compiles back to it. Where a reference with source exists, start from it:

- `original/ref/control/…1.0.45.17.kit`, which contains `source/*.sedona`;
- `original/ref/fbLim2/…`;
- the shipped source in `fbUnitary` and `fbFTControl`;
- in the tool's install, older `fbControl` builds (1.0.45.50.22 to
  2.0.0.60.24) carry `source/`; 2.0.0.60.24 has the same IR as 2.0.0.61.24;
- upstream `src/kits/control`.

What decides the IR:

- **Declaration order.** Fields, properties, actions, methods and facets keep
  their order, and the order of facets inside `@…` annotations matters.
- **`=` and `:=` on a property.** They are different instructions: `:=` calls
  the setter and fires `changed`, `=` stores. Keep whichever the original uses.
  sedonac warns "Should use ':=' assignment operator for properties" on `=`,
  and the test allows that warning for these kits.
- **Literal forms.** A `define` is referenced by name, a `const` field is
  loaded, a literal is inlined. Write units as the IR does (`@unit="percent"`,
  or `Units.percent`).
- **Expressions and branches.** Their exact shape decides the opcodes and jump
  offsets. sedonac runs no optimizer over the IR it writes, so the source has
  to say what the IR says.
- **Defaults.** `property float x = 1.0` puts the value in the manifest and an
  instance initializer in the IR.
- **Slot comparisons.** Our sedonac compiles `slot == Type.x` and `Type.x.id` to
  slot-id compares (`LoadSlotId`). The original compiler kept `LoadSlot` +
  `ObjEq`, which you get back with a cast: `slot == (Slot)Type.x`.
- **Comments are free.** The IR has no line numbers, so doc comments and
  layout do not change it.

Keep the original's bugs, and say so in a comment: `Note: (as in the original)
…`. Fixing a bug belongs in a separate change, after the rewrite passes.
