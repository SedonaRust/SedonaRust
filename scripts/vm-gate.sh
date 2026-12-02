#!/usr/bin/env bash
# The VM gate (see README.md): runs the Rust VM on the golden test image
#
#   svm testdata/golden/scode/x86-test.scode -test
#
# and diffs its output against testdata/golden/svm32-test.out, the output of
# the original 32-bit C VM for the same image.  Exits non-zero on any
# difference, or if the VM does not exit with 0.
#
# Both outputs go through the same filter first, which removes what depends
# on when and how fast the run was (each was checked against the original
# VM under docker + qemu, which gives different values from run to run too):
#
#   buildDate: ...            compile time of the VM
#   Total Time = ...          wall clock of the run
#   freq.pps / freq.ppm       func::TickTockTest prints a measured frequency
#                             (the original: 6.666667 twice, 7.142857 once)
#   control time = N ms       func::LPTest prints a measured time (the
#                             original: 2830, 2820, 2820, 2820)
#   runs of dots              tests print one dot per polling iteration while
#                             they wait for a socket
#   timing::TimerTest.test    asserts once per 50 ms cycle for a fixed time
#                             on a 10 ms clock, so its number of verifies
#                             depends on how much Sys.sleep overshoots (the
#                             original: 249, 248, 249, 247 in four runs).  Its
#                             count is replaced by <timing> and taken out of
#                             "Assert Successes"; it must be in 215..257
#                             (257 = no cycle ever overruns).
#
# Everything else must be equal.  Note that the three pricomp tests count
# 100 ms polling cycles too; the original gives the same counts in every run
# (also with its container throttled), so they are compared exactly.  On a
# host whose sleeps return several ms late (seen on macOS while the machine
# was busy: 50 ms sleeps taking 55 ms) they come out lower (152/84 instead
# of 156/86) and the gate fails: run it again on a quiet machine.
#
# Usage: scripts/vm-gate.sh            build (release) and run
#        SVM=/path/to/svm scripts/vm-gate.sh    use an existing binary
#        SCODE=/path/to/x86-test.scode ...      run another image (sedonac-gate.sh)
#        KEEP=1 ...                    keep the scratch directory
#
# inet::TcpSocketTest binds TCP port 1972 and inet::UdpSocketTest UDP port 1973, so the
# run holds the machine-wide VM lock (scripts/vm-lock.sh; the SOX tests, sedonacert and
# crates/svm/tests/golden_suite.rs take the same lock).  Do not call this script from a
# shell that holds the lock itself: it would wait for itself.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCODE="${SCODE:-$ROOT/testdata/golden/scode/x86-test.scode}"
GOLDEN="$ROOT/testdata/golden/svm32-test.out"

if [ -z "${SVM:-}" ]; then
  cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedona-vm --bin svm
  SVM="$ROOT/target/release/svm"
fi

# the tests create files in the working directory
WORK="$(mktemp -d "${TMPDIR:-/tmp}/vm-gate.XXXXXX")"
if [ -z "${KEEP:-}" ]; then trap 'rm -rf "$WORK"' EXIT; fi

filter() {
  awk '
    /^buildDate: /        { next }
    /^Total Time       = / { next }
    /^    freq\.pp[sm] = / { next }
    /^-- svm test /       { test = $4 }
    {
      line = $0
      if (line ~ /^\.+$/) line = ""
      gsub(/\.\.+/, "<dots>", line)
      sub(/control time = [0-9]+ ms$/, "control time = <timing> ms", line)
      if (test == "timing::TimerTest.test" && match(line, /^ \[[0-9]+ verifies\]$/)) {
        timer = substr(line, 3) + 0
        if (timer < 215 || timer > 257) line = line "   <-- outside of 215..257"
        else line = " [<timing> verifies]"
      }
      if (line ~ /^Assert Successes = /) {
        total = substr(line, 20) + 0
        line = "Assert Successes = " (total - timer) " + timing::TimerTest"
      }
      print line
    }
  '
}

. "$ROOT/scripts/vm-lock.sh"
take_vm_lock
status=0
(cd "$WORK" && "$SVM" "$SCODE" -test > "$WORK/svm.out" 2> "$WORK/svm.err") || status=$?
release_vm_lock

filter < "$GOLDEN" > "$WORK/golden.txt"
filter < "$WORK/svm.out" > "$WORK/svm.txt"

fail=0
if ! diff -u "$WORK/golden.txt" "$WORK/svm.txt"; then
  echo "vm-gate: FAILED: output differs from $GOLDEN" >&2
  fail=1
fi
if [ -s "$WORK/svm.err" ]; then
  echo "vm-gate: FAILED: the VM wrote to stderr:" >&2
  cat "$WORK/svm.err" >&2
  fail=1
fi
if [ "$status" -ne 0 ]; then
  echo "vm-gate: FAILED: svm exited with $status" >&2
  fail=1
fi

echo "vm-gate: golden: $(grep -c '^-- svm test ' "$GOLDEN") tests, $(grep '^Assert Successes' "$GOLDEN"), $(grep '^Assert Failures' "$GOLDEN")"
echo "vm-gate: svm:    $(grep -c '^-- svm test ' "$WORK/svm.out") tests, $(grep '^Assert Successes' "$WORK/svm.out" || true), $(grep '^Assert Failures' "$WORK/svm.out" || true)"
echo "vm-gate: timing::TimerTest.test: $(awk '/^-- svm test /{t=$4} t=="timing::TimerTest.test" && /verifies\]$/{print}' "$WORK/svm.out") (golden: [249 verifies])"
if [ "$fail" -ne 0 ]; then exit 1; fi
echo "vm-gate: PASSED"
