#!/usr/bin/env bash
# The end-to-end sedonac gate (see README.md, "How it is verified"): rebuilds everything from
# sources with the Rust tools, the way scripts/setup-reference.sh did with the
# originals (makedev compiled all kits, then sedonac scode/... and apps/...), in a
# scratch Sedona home, and compares the results with testdata/golden.
#
#   1) sedonac src/kits/dir.xml          every .kit entry equal to testdata/golden/kits
#                                        (only buildHost / buildTime in manifest.xml may
#                                        differ), every manifest equal to
#                                        testdata/golden/manifests (same exception)
#   2) sedonac scode/x86-test.xml        with THOSE kits: byte-identical to
#      sedonac scode/platUnix.xml        testdata/golden/scode
#   3) sedonac apps/test.sax             byte-identical to testdata/golden/apps
#      sedonac apps/platUnix.sax
#   4) svm x86-test.scode -test          the Rust VM on the image from 2): exit 0 and
#                                        "Assert Failures  = 0".  With VM_FULL=1 the
#                                        full VM gate instead (scripts/vm-gate.sh: output
#                                        equal to svm32-test.out modulo timings; its
#                                        pricomp counts depend on how late sleeps return,
#                                        so run it on a quiet machine).  The image is
#                                        byte-identical to the golden one once 2) passes,
#                                        so a difference there is the VM's (crates/svm).
#   5) sedonac -test                     exit 0, "ALL TESTS PASSED" and nothing on stderr;
#                                        the test lines ("-- <class>.<method> [N verifies]")
#                                        of every class but the SOX/DASP ones equal those of
#                                        testdata/golden/sedonac-test.out; for DaspTest,
#                                        SoxTest, SecurityTest and PstoreTest the output
#                                        equals the oracle transcripts
#                                        crates/sedona-sox/tests/data/oracle/<Test>.raw.out
#                                        (the original Java tests against the Rust VM; the
#                                        golden file has the original's "Cannot run program
#                                        svm" failures for them), both normalized by
#                                        crates/sedona-sox/tests/java/normalize_oracle.py:
#                                        the client lines (timings -> [<ms>], DROPPING seq
#                                        numbers -> offsets from the session's first, the
#                                        timing-dependent "DROPPING msgType=5" lines
#                                        compared by count, the scratch home -> <home>) and,
#                                        separately, the VM's "[s] " lines (buildDate ->
#                                        <date>; one block per VM run, whose final "closed"
#                                        line may be missing on either side).  The SOX tests
#                                        exec "svm" through PATH, which has <home>/bin (a
#                                        copy of target/release/svm) first, and hold the
#                                        machine-wide VM lock $TMPDIR/sedona-vm.lock
#                                        while a VM runs (UDP 1876).
#
# The VM runs of 4) hold the same lock (scripts/vm-lock.sh: TCP 1972 / UDP 1973): the
# direct run in a subshell that takes and drops it, VM_FULL through vm-gate.sh, which takes
# it itself.  This script never holds the lock otherwise, so neither vm-gate.sh nor the SOX
# tests of 5) wait for it.  Python runs with -B: normalize_oracle.py is imported from the
# repository, and no __pycache__ may be written there.
#
# Exits non-zero on any difference.  The scratch home holds copies of src/, lib/,
# platforms/, scode/*.xml and apps/*.sax, so the repository is not written to.
#
# Usage: scripts/sedonac-gate.sh            build (release) and run
#        KEEP=1 scripts/sedonac-gate.sh     keep the scratch home
#        SKIP_VM=1 ...                      steps 1)-3) only (5) needs the VM too)
#        VM_FULL=1 ...                      step 4) through scripts/vm-gate.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GOLDEN="$ROOT/testdata/golden"

cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedonac --bin sedonac
if [ -z "${SKIP_VM:-}" ]; then
  cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedona-vm --bin svm
fi
SEDONAC="$ROOT/target/release/sedonac"
SVM="$ROOT/target/release/svm"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/sedonac-gate.XXXXXX")"
WORK="$(cd "$WORK" && pwd -P)"
if [ -z "${KEEP:-}" ]; then trap 'rm -rf "$WORK"' EXIT; else echo "sedonac-gate: scratch home $WORK/home"; fi
HOME_DIR="$WORK/home"
mkdir -p "$HOME_DIR/scode" "$HOME_DIR/apps"
cp -R "$ROOT/src" "$ROOT/lib" "$ROOT/platforms" "$HOME_DIR/"
cp "$ROOT"/scode/*.xml "$HOME_DIR/scode/"
cp "$ROOT"/apps/*.sax "$HOME_DIR/apps/"
export SEDONA_HOME="$HOME_DIR"

fail=0
failed() { echo "sedonac-gate: FAILED: $*" >&2; fail=1; }

run_sedonac() {
  local log="$WORK/$1.log"; shift
  if ! (cd "$HOME_DIR" && "$SEDONAC" "$@" > "$log" 2>&1); then
    cat "$log" >&2
    failed "sedonac $* exited non-zero"
    return 1
  fi
}

# compare.py <kind> <expected> <actual>: kits by zip entries, manifests modulo build attrs
cat > "$WORK/compare.py" <<'PY'
import re, sys, zipfile
kind, exp, act = sys.argv[1:4]
strip = lambda b: re.sub(rb'(build(?:Host|Time)=")[^"]*"', rb'\1"', b)
def fail(msg):
    print("  " + msg); sys.exit(1)
if kind == "kit":
    ze, za = zipfile.ZipFile(exp), zipfile.ZipFile(act)
    ne, na = ze.namelist(), za.namelist()
    if ne != na: fail("entry list differs:\n    golden: %s\n    port:   %s" % (ne, na))
    bad = []
    for n in ne:
        e, a = ze.read(n), za.read(n)
        if n == "manifest.xml": e, a = strip(e), strip(a)
        if e != a: bad.append(n)
    if bad: fail("entries differ: %s" % bad)
else:
    if strip(open(exp, "rb").read()) != strip(open(act, "rb").read()): fail("manifest differs")
PY

# ---- 1) kits ----
echo "sedonac-gate: 1) sedonac src/kits/dir.xml"
if run_sedonac kits src/kits/dir.xml; then
  n=0
  for g in "$GOLDEN"/kits/*.kit; do
    f="$(basename "$g")"; name="${f%%-*}"
    a="$HOME_DIR/kits/$name/$f"
    if [ ! -f "$a" ]; then failed "kit $f not produced"; continue; fi
    python3 -B "$WORK/compare.py" kit "$g" "$a" || failed "kit $f"
    n=$((n+1))
  done
  extra="$(cd "$HOME_DIR/kits" && ls */*.kit | sed 's|.*/||' | sort)"
  want="$(cd "$GOLDEN/kits" && ls *.kit | sort)"
  [ "$extra" = "$want" ] || failed "set of kits differs from golden"
  m=0
  for g in "$GOLDEN"/manifests/*/*.xml; do
    rel="${g#$GOLDEN/manifests/}"
    a="$HOME_DIR/manifests/$rel"
    if [ ! -f "$a" ]; then failed "manifest $rel not produced"; continue; fi
    python3 -B "$WORK/compare.py" manifest "$g" "$a" || failed "manifest $rel"
    m=$((m+1))
  done
  echo "sedonac-gate:    compared $n kits, $m manifests"
fi

# ---- 2) scode ----
for s in x86-test platUnix; do
  echo "sedonac-gate: 2) sedonac scode/$s.xml"
  if run_sedonac "scode-$s" "scode/$s.xml"; then
    cmp "$GOLDEN/scode/$s.scode" "$HOME_DIR/scode/$s.scode" || failed "scode/$s.scode differs from golden"
  fi
done

# ---- 3) apps ----
for s in test platUnix; do
  echo "sedonac-gate: 3) sedonac apps/$s.sax"
  if run_sedonac "app-$s" "apps/$s.sax"; then
    cmp "$GOLDEN/apps/$s.sab" "$HOME_DIR/apps/$s.sab" || failed "apps/$s.sab differs from golden"
  fi
done

# ---- 4) VM ----
if [ -z "${SKIP_VM:-}" ]; then
  echo "sedonac-gate: 4) svm scode/x86-test.scode -test"
  img="$HOME_DIR/scode/x86-test.scode"
  if [ ! -f "$img" ]; then
    failed "no x86-test.scode to run"
  elif [ -z "${VM_FULL:-}" ]; then
    mkdir -p "$WORK/vm"
    # TCP 1972 / UDP 1973 are fixed: hold the VM lock in this subshell only
    ( . "$ROOT/scripts/vm-lock.sh" && take_vm_lock && cd "$WORK/vm" && exec "$SVM" "$img" -test > "$WORK/svm.out" 2>&1 ) \
      || failed "svm exited non-zero"
    grep -q '^Assert Failures  *= 0$' "$WORK/svm.out" || failed "svm: $(grep '^Assert' "$WORK/svm.out" | tr '\n' ' ')"
    grep '^Assert' "$WORK/svm.out" | sed 's/^/sedonac-gate:    /'
  else
    # the full VM gate (output equal to svm32-test.out modulo timings)
    SVM="$SVM" SCODE="$img" "$ROOT/scripts/vm-gate.sh" || failed "VM gate on the port's x86-test.scode"
  fi
fi

# ---- 5) sedonac -test ----
if [ -z "${SKIP_VM:-}" ]; then
  echo "sedonac-gate: 5) sedonac -test"
  mkdir -p "$WORK/test-cwd" "$HOME_DIR/bin"
  cp "$SVM" "$HOME_DIR/bin/svm"
  code=0
  # the SOX tests exec the bare name "svm" (a PATH lookup, as Runtime.exec does)
  (cd "$WORK/test-cwd" && PATH="$HOME_DIR/bin:$PATH" "$SEDONAC" -test > "$WORK/test.out" 2> "$WORK/test.err") || code=$?
  [ "$code" -eq 0 ] || failed "sedonac -test exited with $code"
  tail -n 1 "$WORK/test.out" | grep -q '^ALL TESTS PASSED ' || failed "sedonac -test: $(tail -n 1 "$WORK/test.out")"
  # the oracle transcripts were captured with stderr merged and have none; nor does any
  # other test class print to stderr
  if [ -s "$WORK/test.err" ]; then
    echo "sedonac-gate:    stderr of sedonac -test:"; sed 's/^/sedonac-gate:      /' "$WORK/test.err"
    failed "sedonac -test wrote to stderr"
  fi
  cat > "$WORK/compare_tests.py" <<'PY'
import difflib, re, sys
out, golden, oracle_dir, normalize_dir, home = sys.argv[1:6]
sys.path.insert(0, normalize_dir)
import normalize_oracle as N
ORACLE = ["DaspTest", "SoxTest", "SecurityTest", "PstoreTest"]

def sections(lines):
    """[(class, its lines)], split at the "-- sedonac.test.<Class>." headers"""
    secs = []
    for l in lines:
        m = re.match(r"-- sedonac\.test\.(\w+)\.", l)
        if m and (not secs or secs[-1][0] != m.group(1)):
            secs.append((m.group(1), []))
        if secs:
            secs[-1][1].append(l)
    return secs

def strip_summary(lines):
    """drop the trailing blank line + ALL TESTS PASSED / SOME TESTS FAILED summary"""
    if len(lines) >= 2 and lines[-2] == "" and re.match(r"(ALL|SOME) TESTS ", lines[-1]):
        return lines[:-2]
    return lines

def diff(exp, act, a, b):
    for d in difflib.unified_diff(exp, act, a, b, lineterm=""):
        print("    " + d)

# the port's client lines (the "[s] " lines, wherever they landed, go to `server`)
client, server = N.split_streams(N.read_lines(out))
port = sections(strip_summary(client))
gold = sections(strip_summary(N.read_lines(golden)))
fail = 0

# the classes without an oracle: their test lines equal the golden ones
pick = lambda secs: [l for c, ls in secs if c not in ORACLE for l in ls if l.startswith("-- ")]
if pick(port) != pick(gold):
    print("  the test lines differ from sedonac-test.out:")
    diff(pick(gold), pick(port), "golden", "port")
    fail = 1
n = len(pick(port))

# the SOX/DASP classes: the client side equal to the oracle's, as many keep-alive drops
port_secs = dict(port)
order = [c for c, _ in port if c in ORACLE]
for c in ORACLE:
    if c not in port_secs:
        print("  %s did not run" % c)
        fail = 1
        continue
    raw_client, _ = N.split_streams(N.read_lines("%s/%s.raw.out" % (oracle_dir, c)))
    exp, exp_drops = N.normalize_client(strip_summary(raw_client))
    act, act_drops = N.normalize_client(port_secs[c], home)
    if exp != act:
        print("  %s differs from the oracle %s/%s.raw.out (client side):" % (c, oracle_dir, c))
        diff(exp, act, "oracle", "port")
        fail = 1
    elif exp_drops != act_drops:
        print("  %s: %d %r lines, the oracle has %d" % (c, act_drops, N.KEEPALIVE_DROP, exp_drops))
        fail = 1
    else:
        n += 1

# the VM side: one VM run per class with a VM transcript, in the order they ran
exp_runs = []
for c in order:
    _, raw_server = N.split_streams(N.read_lines("%s/%s.raw.out" % (oracle_dir, c)))
    exp_runs += [(c, b) for b in N.normalize_server(raw_server)]
act_runs = N.normalize_server(server)
if len(exp_runs) != len(act_runs):
    print("  %d VM runs, the oracle has %d (%s)" % (len(act_runs), len(exp_runs), ", ".join(c for c, _ in exp_runs)))
    fail = 1
for (c, exp), act in zip(exp_runs, act_runs):
    if not N.same_vm_run(exp, act):
        print("  the VM output of %s differs from the oracle %s/%s.raw.out:" % (c, oracle_dir, c))
        diff(exp, act, "oracle", "port")
        fail = 1
print("sedonac-gate:    %d test methods compared (%s against the oracle, %d VM runs)"
      % (n, ", ".join(ORACLE), len(act_runs)))
sys.exit(fail)
PY
  python3 -B "$WORK/compare_tests.py" "$WORK/test.out" "$GOLDEN/sedonac-test.out" \
      "$ROOT/crates/sedona-sox/tests/data/oracle" "$ROOT/crates/sedona-sox/tests/java" "$HOME_DIR" \
    || failed "sedonac -test: output differs from sedonac-test.out / the oracle transcripts"
fi

if [ "$fail" -ne 0 ]; then echo "sedonac-gate: FAILED" >&2; exit 1; fi
echo "sedonac-gate: PASSED"
