#!/usr/bin/env bash
# Regenerates the SOX/DASP oracle transcripts in crates/sedona-sox/tests/data/oracle/.
#
# The oracle is the ORIGINAL Java client and tests (reference/sedona/lib/sedona.jar and
# sedonac.jar, run as `sedonac -test <Class>`) talking to the RUST VM (target/release/svm)
# as the SOX server.  It works in a scratch copy of reference/sedona (never in the
# reference tree itself) whose bin/svm is replaced by the Rust VM.
#
# The VM binds UDP port 1876, so the whole run holds the machine-wide VM lock
# $TMPDIR/sedona-vm.lock (an flock, see scripts/vm-lock.sh).
#
# The transcripts are written into a scratch directory and moved into OUT only when every
# test passed, so a failed setup or run never touches the committed oracle (on failure the
# scratch directory is kept and named).
#
# Usage: crates/sedona-sox/tests/java/run-oracle.sh [TestClass...]
#          default: DaspTest SoxTest SecurityTest PstoreTest
#        SVM=/path/to/svm ...       use this VM instead of building target/release/svm
#        OUT=/some/dir ...          write the transcripts there instead of tests/data/oracle
#        KEEP=1 ...                 keep the scratch copy
#        SERVER=svm32 ...           cross-check: run the ORIGINAL 32-bit C VM (docker image
#                                   sedona-svm32, qemu-i386 bin/svm32) as the server instead of
#                                   the Rust VM; default OUT is then tests/data/oracle/svm32
#
# For each test it writes
#   <Test>.raw.out     stdout+stderr of `sedonac -test <Test>`, with the scratch home path
#                      replaced by <home> (otherwise as printed)
#   <Test>.out         the client side, normalized (see normalize_client below): the
#                      expected output of the Rust port of the test
#   <Test>.server.out  the VM's output, normalized (see normalize_server below)
# and exits non-zero if any test did not print "ALL TESTS PASSED".
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
SERVER="${SERVER:-rust}"
case "$SERVER" in
  rust)  OUT="${OUT:-$ROOT/crates/sedona-sox/tests/data/oracle}" ;;
  svm32) OUT="${OUT:-$ROOT/crates/sedona-sox/tests/data/oracle/svm32}" ;;
  *) echo "SERVER must be rust or svm32" >&2; exit 2 ;;
esac
TESTS=("$@")
[ ${#TESTS[@]} -eq 0 ] && TESTS=(DaspTest SoxTest SecurityTest PstoreTest)
TMP="${TMPDIR:-/tmp}"
TMP="${TMP%/}"

for f in "$ROOT/reference/sedona/lib/sedona.jar" "$ROOT/reference/sedona/lib/sedonac.jar"; do
  [ -f "$f" ] || { echo "missing $f (run scripts/setup-reference.sh)" >&2; exit 2; }
done
for c in java python3; do
  command -v "$c" >/dev/null || { echo "$c is not on PATH" >&2; exit 2; }
done

if [ -z "${SVM:-}" ]; then
  cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedona-vm --bin svm
  SVM="$ROOT/target/release/svm"
fi

# --- machine-wide VM lock (UDP 1876) ------------------------------------------------
HOME_COPY="$TMP/sedona-oracle-$$"
STAGE="$TMP/sedona-oracle-out-$$"
cleanup() {
  # kill a VM a crashed test may have left behind: only ours, i.e. an "svm kits.scode
  # app.sab" whose working directory is our scratch home's test dir
  local pid
  for pid in $(pgrep -f '^svm kits.scode app.sab' 2>/dev/null); do
    if lsof -a -d cwd -p "$pid" -Fn 2>/dev/null | grep -qx "n$HOME_COPY/test\|n/private$HOME_COPY/test"; then
      kill "$pid" 2>/dev/null || true
    fi
  done
  if [ "$SERVER" = svm32 ]; then docker rm -f "sedona-oracle-svm32-$$" >/dev/null 2>&1 || true; fi
  release_vm_lock
  if [ -z "${KEEP:-}" ]; then rm -rf "$HOME_COPY"; fi
  return 0
}
. "$ROOT/scripts/vm-lock.sh"
trap cleanup EXIT
trap 'exit 130' INT TERM
take_vm_lock

# --- scratch Sedona home with the Rust VM ---------------------------------------------
cp -R "$ROOT/reference/sedona" "$HOME_COPY"
rm -rf "$HOME_COPY/test"
cp "$SVM" "$HOME_COPY/bin/svm"
rm -rf "$STAGE"
mkdir -p "$STAGE"

# The tests copy bin/svm to <home>/test/svm (FileUtil.copyFile drops the exec bit) and
# exec "svm kits.scode app.sab" with <home>/test as working directory.  Runtime.exec
# looks a bare name up in PATH, so put <home>/bin (the same Rust VM, executable) first.
export PATH="$HOME_COPY/bin:$PATH"
if [ "$SERVER" = svm32 ]; then
  # A wrapper named svm, first in PATH, runs the original C VM in docker on the same files
  # (the scratch home is mounted at /sedona, the VM runs in /sedona/test) and publishes
  # UDP 1876 on the host's loopback.  Process.destroy() SIGTERMs the docker client, which
  # forwards it to the container (--init), and cleanup() removes the container anyway.
  mkdir -p "$HOME_COPY/svm32-wrapper"
  cat > "$HOME_COPY/svm32-wrapper/svm" <<WRAP
#!/usr/bin/env bash
exec docker run --rm -i --init --name sedona-oracle-svm32-$$ -p 127.0.0.1:1876:1876/udp \\
  -v "$HOME_COPY":/sedona -w /sedona/test sedona-svm32 qemu-i386 /sedona/bin/svm32 "\$@"
WRAP
  chmod +x "$HOME_COPY/svm32-wrapper/svm"
  export PATH="$HOME_COPY/svm32-wrapper:$PATH"
fi

# Normalization (normalize_oracle.py, also used by scripts/sedonac-gate.sh, which
# compares the Rust port with <Test>.raw.out itself; see the script for the rules):
#
#   <Test>.out         the client side (every line not starting with "[s] "), timings ->
#                      [<ms>], the scratch home -> <home>, DROPPING seq numbers -> their
#                      offset from the session's first one ("+<n>"), the timing-dependent
#                      "DROPPING msgType=5" lines removed and counted on a last
#                      "#normalize:" line
#   <Test>.server.out  the "[s] " lines (VM output, in order), buildDate -> <date>.  The last
#                      line ("closed <id> (...)") can be missing: the test kills the VM right
#                      after closing its session, and the copy thread may not have read it.
#                      The session ids ("opened 6700") come from the VM's rand and are the
#                      same for the Rust and the C VM.
#
# Checked: two runs against the Rust VM, and one against the original C VM (SERVER=svm32),
# give identical <Test>.out and <Test>.server.out (apart from that last line).
NORMALIZE="$ROOT/crates/sedona-sox/tests/java/normalize_oracle.py"
normalize_client() { python3 -B "$NORMALIZE" client; }
normalize_server() { python3 -B "$NORMALIZE" server; }

fail=0
for t in "${TESTS[@]}"; do
  echo "== $t" >&2
  raw="$STAGE/$t.raw.out"
  # a failing test is recorded, not fatal (its exit status is not the verdict)
  ( cd "$HOME_COPY" && java -Dsedona.home="$HOME_COPY" -cp "$HOME_COPY/lib/*" sedonac.Main -test "$t" ) 2>&1 \
    | sed -e "s#$HOME_COPY#<home>#g" -e "s#/private<home>#<home>#g" > "$raw" || true
  normalize_client < "$raw" > "$STAGE/$t.out"
  normalize_server < "$raw" > "$STAGE/$t.server.out"
  if grep -q '^ALL TESTS PASSED' "$raw"; then
    echo "   $(grep '^ALL TESTS PASSED' "$raw")" >&2
  else
    echo "   FAILED (see $raw)" >&2
    fail=1
  fi
done
if [ "$fail" -ne 0 ]; then
  echo "not written to $OUT: the transcripts are in $STAGE" >&2
  exit 1
fi
mkdir -p "$OUT"
for t in "${TESTS[@]}"; do
  mv "$STAGE/$t.raw.out" "$STAGE/$t.out" "$STAGE/$t.server.out" "$OUT/"
done
rmdir "$STAGE"
