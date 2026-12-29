<p align="center">
  <img src=".github/readme/banner.svg" alt="SedonaRust: a faithful Rust port of the Sedona Framework" width="100%">
</p>

<p align="center">
  <a href="LICENSE.md"><img alt="License: AFL-3.0" src="https://img.shields.io/badge/license-AFL--3.0-3fc1b0?style=flat-square"></a>
  <img alt="Rust 1.89+" src="https://img.shields.io/badge/rust-1.89%2B-ff7a3d?style=flat-square&logo=rust&logoColor=white">
  <img alt="Sedona 1.2.29" src="https://img.shields.io/badge/sedona-1.2.29-5d6b98?style=flat-square">
  <img alt="VM tests: 66,710 passing" src="https://img.shields.io/badge/VM%20tests-66%2C710%20passing-2ea043?style=flat-square">
  <img alt="unsafe: 7 blocks, all documented" src="https://img.shields.io/badge/unsafe-7%20blocks%2C%20documented-8b93a8?style=flat-square">
</p>

---

**SedonaRust** is a Rust port of the [Sedona Framework](https://github.com/linsong/sedona), a
component-oriented language and VM for small embedded control devices. The port covers the
compiler, the virtual machine, the SOX/DASP networking stack and the certification tool, from
the community branch (commit `406b11f`, version 1.2.29).

The goal is a **faithful** port. It reads and writes the same file formats, speaks the same
wire protocols and prints the same CLI output as the original, bugs included. Every claim of
equality in this README is checked by a test against output of the original tools.
Improvements come later, as separate changes.

## Highlights

- **Byte-for-byte compatible.** The compiler emits the same `.kit`, `.scode` and `.sab` files
  as the Java original. Existing apps and kits work unchanged.
- **32-bit images on 64-bit hosts.** The original C VM only supports 4-byte references, so it
  needs a 32-bit target. `svm` runs those same images natively on 64-bit machines.
- **Float math to the last bit.** Float and double arithmetic reproduces the original's 32-bit
  x87 build, including double rounding and NaN handling. It was checked against 1.85 M
  vectors from i686 gcc.
- **Java behaviour where it reaches the output.** The port reproduces:
  - `HashMap` iteration order and `int` overflow;
  - `Float.toString`;
  - JDK 21 time-zone names and locale rules;
  - exception messages.
- **Small and safe.** About 84k lines of Rust and four external dependencies (`flate2`,
  `libc`, `rustix`, `socket2`). There are 7 `unsafe` blocks, each explained in a SAFETY
  comment.

## How the pieces fit

<p align="center">
  <img src=".github/readme/architecture.svg" alt="sedonac compiles Sedona source into kits and kits into a scode image, and converts apps between sax and sab; svm runs them; sedona-sox and sedonacert talk to the running VM over SOX/DASP on UDP 1876; everything builds on the sedona core crate" width="100%">
</p>

| Crate | Port of | Produces |
|---|---|---|
| [`crates/sedona`](crates/sedona) | `sedona.jar` core: `sedona`, `sedona.util`, `sedona.xml`, `sedona.kit`, `sedona.manifest`, `sedona.platform`, `sedona.offline` | library |
| [`crates/sedonac`](crates/sedonac) | the compiler `sedonac.jar` | `sedonac` |
| [`crates/svm`](crates/svm) (package `sedona-vm`) | the C VM `src/native/vm` and the kits' native methods | `svm` |
| [`crates/sedona-sox`](crates/sedona-sox) | `sedona.dasp`, `sedona.sox`, `sedona.web` | library |
| [`crates/sedonacert`](crates/sedonacert) | `sedonacert.jar` | `sedonacert` |

Each Rust module mirrors one Java package or C file group, with the same names in
snake_case, so the counterpart of any file is easy to find. The design notes are in
[`crates/sedonac/DESIGN.md`](crates/sedonac/DESIGN.md) and
[`crates/sedona-sox/DESIGN.md`](crates/sedona-sox/DESIGN.md).

## Quick start

You need a stable Rust toolchain (1.89 or newer). Nothing else is required to build.

```sh
git clone https://github.com/SedonaRust/SedonaRust.git
cd SedonaRust
cargo build --workspace --release
```

The repository root is also a Sedona home, so the tools work from it directly. Compile every
kit, link the test image, convert the test app and run the VM's test suite:

```sh
target/release/sedonac src/kits/dir.xml          # 22 kits    -> kits/, manifests/
target/release/sedonac scode/x86-test.xml        # image      -> scode/x86-test.scode
target/release/sedonac apps/test.sax             # app        -> apps/test.sab
target/release/svm scode/x86-test.scode -test    # -- All svm tests passed
```

Run an app:

```sh
target/release/svm scode/x86-test.scode apps/test.sab
```

<details>
<summary><b>More commands</b></summary>

| Command | What it does |
|---|---|
| `sedonac <dir \| kit.xml \| scode.xml>` | compile kits, or link a scode image |
| `sedonac app.sax` / `sedonac app.sab` | convert an app between XML and binary |
| `sedonac -doc` / `-md` | generate HTML or Markdown kit docs |
| `sedonac -test` | the compiler's own test suite, including SOX and DASP against a live VM |
| `svm --plat` | platform mode: `kits.scode` and `app.sab` in the working directory, with staging and restart |
| `svm <image> -utest <kit\|type>` | run one kit's or type's unit tests |
| `sedonacert <host[:port]> <user> <pass>` | certify a running device |

Each binary prints its usage with `-?` (`--?` for `svm`). The tools find the Sedona home from
`SEDONA_HOME`, then `sedona_home`, then the nearest ancestor directory of the executable or
of the working directory that contains `lib/sedona.properties`.

</details>

## How it is verified

<p align="center">
  <img src=".github/readme/verification.svg" alt="The original Java tools and 32-bit C VM and the Rust port get the same inputs and their outputs are compared: 22/22 kits identical, 4/4 images and apps byte-identical, 66,710 VM assertions with 0 failures, 1,679 SOX/DASP verifies, 14/14 certification tests, 423 Rust tests" width="100%">
</p>

The original source is the spec, and the original tools are the oracle.
[`scripts/setup-reference.sh`](scripts/setup-reference.sh) clones and builds the original
under `reference/sedona`. It needs git, a JDK, python3, gcc and Docker. The original 32-bit
C VM runs under qemu in a Docker image. `testdata/golden` holds the original tools' outputs.

| Gate | Passes when |
|---|---|
| kits | every entry of all 22 `.kit` zips and every manifest equals the original's (only `buildHost` / `buildTime` may differ) |
| images | `.scode` files are byte-identical to the original's |
| apps | `.sax` → `.sab` is byte-identical; `.sab` → `.sax` equals the original's output |
| VM | `svm x86-test.scode -test` prints the same test lines and counts as the original C VM |
| SOX / DASP | the original Java tests pass against the Rust VM, and Rust and Java clients produce the same transcripts |
| certification | the original `sedonacert` passes against a device running the Rust VM, and the Rust `sedonacert` gives the same output and files |

```sh
cargo test --workspace     # unit, differential and gate tests (some need target/release/svm)
scripts/vm-gate.sh         # full VM suite against the original's output, ~2.5 min
scripts/sedonac-gate.sh    # kits -> image -> apps -> VM -> sedonac -test, ~5 min
```

Most differential tests also need the reference tree and JDK 21 on `PATH`. Tests that start
a VM bind fixed ports, so they share a machine-wide lock: an flock on
`$TMPDIR/sedona-vm.lock` ([`scripts/vm-lock.sh`](scripts/vm-lock.sh)). The kernel releases it
when its holder dies.

## Extensions

Additions that go beyond the original live under `ext/`, separate from the faithful port. They
are written in Sedona, need no new natives, and run on both the Rust VM and the original C VM.

- **[Function block kits](ext/blocks/README.md):** 11 device-independent control and math kits
  from a controller vendor's programming tool (`control` 2.0.0.17, `fbControl`, `fbLimKit`,
  `fbFTConversion`, …; 145 component types), rewritten as Sedona source from their compiled IR
  under neutral `fb` names. Each compiles to the original's IR, and a generated harness gives
  the same output as the originals on the VM (`scripts/blocks-test.sh`). The original kits are
  not in the repository: `scripts/blocks-import.sh` copies them from the tool's install for the
  test.

- **[`webApi`](ext/kits/webApi/README.md):** an HTTP JSON API on the app's own web server. It
  reads components and slot values (one at a time or in bulk), writes properties and invokes
  actions, with the same users and permissions as SOX. Components are addressed by their path
  of names (`/play/adder.out`) or by numeric id. Work per request is capped, so it does not
  load the device. Tested with `scripts/webapi-test.sh` on both VMs (1224 HTTP checks each,
  byte-identical responses).

  ```sh
  curl -u admin:pass http://device:8080/api/path/play/adder.out
  curl -u admin:pass "http://device:8080/api/values?refs=play/adder.out,/play/rampA.out"
  curl -u admin:pass -X POST "http://device:8080/api/path/play/adder.in1?v=21.5"
  ```

## Known differences

These differences are deliberate or unavoidable. The design notes and the code document
each one.

- **No JVM.** `-ver` and the certification report have no `java.*` lines, and stack traces
  print only the exception's `toString()`.
- **Translation to C** (`InitTranslate` / `Translate`) is not ported. It is unreachable in the
  original, whose compiler throws before it runs.
- **The embedded platform manifest** (`pm.zip`) is compared by content, not bytes. It holds a
  timestamp, and a different zlib deflates it.
- **C undefined behaviour** (crashes, buffer overflows, SIGFPE) is not copied. Each case is
  documented in the code.
- **No https** in the `sedonadev` download and upload helpers.
- **Time-zone names** come from JDK 21's data, embedded in the crate. The Linux default-locale
  path has not been checked against a JVM.

## Repository layout

```text
crates/            the five Rust crates
src/kits/          Sedona kits (Sedona language, copied from upstream; the compiler's input)
apps/ scode/       sample apps (.sax) and image definitions (.xml)
platforms/ lib/    platform definitions and sedona.properties
doc/               the original Sedona documentation
testdata/golden/   outputs of the original tools: the ground truth for the gates
scripts/           reference setup, gates and the VM lock
ext/               extensions beyond the original (the webApi kit, the function block kits)
```

`kits/`, `manifests/`, `scode/*.scode` and `apps/*.sab` are build outputs, ignored by git.

## Acknowledgements

The Sedona Framework was created by Tridium, Inc. This port follows the community-maintained
branch at [linsong/sedona](https://github.com/linsong/sedona). SedonaRust is an independent
project, not affiliated with or endorsed by Tridium. "Sedona Framework" is a trademark of
Tridium, Inc.

## License

Sedona is licensed under the Academic Free License 3.0; see [`LICENSE.md`](LICENSE.md).
SedonaRust is distributed under the same license.
