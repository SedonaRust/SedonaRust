#!/usr/bin/env bash
# Regenerates the sedonacert oracle in crates/sedonacert/tests/data/oracle/.
#
# The oracle is the ORIGINAL sedonacert (reference/sedona/lib/sedonacert.jar, run as
# bin/sedonacert.sh does: java -Dsedona.home=<home> -cp '<home>/lib/*' sedonacert.Main)
# certifying a device that runs the RUST VM (target/release/svm).
#
# The device is set up the way a real platUnix installation is:
#   <work>/home     a scratch copy of reference/sedona (the Sedona home of the tool: kits,
#                   manifests, platforms/db, lib), bin/svm replaced by the Rust VM
#   <work>/device   the device's working directory: svm (a copy of the VM), kits.scode
#                   (= scode/platUnix.scode) and app.sab (= apps/platUnix.sab), running
#                   `svm --plat`.  In platform mode the VM moves kits.scode.stage /
#                   app.sab.stage over kits.scode / app.sab and reloads them after the
#                   app's restart action (ERR_RESTART): that is what the prov tests use.
#                   The VM runs with TZ=UTC (as the C VM in docker does): the app's
#                   DateTimeServiceStd has osUtcOffset=true, so the utcOffset saved in
#                   app.sab (sedona-cert/provInit.sab) depends on the time zone.
#                   The app's admin user has an empty password (apps/platUnix.sax:
#                   cred = base64(sha1("admin:"))).
#   <work>/run      the working directory of sedonacert (it writes ./sedona-cert)
# and runs `sedonacert localhost admin ""`.
#
# sedonacert itself runs with TZ=America/Panama (UTC-5 all year, named EST by Java in the
# en_US / en_CA locales): the zone name of its timestamps is compared by the gate, and a
# zone without DST keeps the recorded name valid in every season.
#
# The VM binds UDP port 1876, so the whole run holds the machine-wide VM lock
# $TMPDIR/sedona-vm.lock (an flock, see scripts/vm-lock.sh).
#
# Output (in OUT, default crates/sedonacert/tests/data/oracle):
#   sedonacert.out       stdout+stderr of sedonacert, the scratch dir replaced by <work>
#   sedonacert.exit      its exit code
#   device.out           the VM's output, the scratch dir replaced by <work>
#   sedona-cert/...      the files sedonacert wrote into ./sedona-cert
#   cli/<case>.out/.exit the CLI edge cases (no args, -ver, -help, ...), run in an empty dir
# The gate tests (tests/cert_gate.rs, tests/cli.rs) compare the Rust port with these after
# normalizing timestamps and the lines the port omits by design (tests/common/mod.rs).
# Everything is written into a scratch directory first and moved into OUT only when the
# run passed, so a failed setup or run never touches the committed oracle (on failure the
# scratch directory is kept and named).
#
# Usage: crates/sedonacert/tests/java/run-oracle.sh
#        SVM=/path/to/svm ...   use this VM instead of building target/release/svm
#        OUT=/some/dir ...      write there instead of tests/data/oracle
#        KEEP=1 ...             keep the scratch dir
#        SERVER=svm32 ...       cross-check: the device runs the ORIGINAL 32-bit C VM (docker
#                               image sedona-svm32, qemu-i386 bin/svm32 --plat) instead;
#                               default OUT is then tests/data/oracle/svm32
#        CERT=rust ...          run the Rust sedonacert (target/release/sedonacert) instead
#                               of the Java one (for comparing by hand)
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
SERVER="${SERVER:-rust}"
CERT="${CERT:-java}"
if [ "$CERT" = rust ] && [ -z "${OUT:-}" ]; then
  echo "CERT=rust needs OUT=<dir> (it must not overwrite the oracle)" >&2; exit 2
fi
case "$SERVER" in
  rust)  OUT="${OUT:-$ROOT/crates/sedonacert/tests/data/oracle}" ;;
  svm32) OUT="${OUT:-$ROOT/crates/sedonacert/tests/data/oracle/svm32}" ;;
  *) echo "SERVER must be rust or svm32" >&2; exit 2 ;;
esac
TMP="${TMPDIR:-/tmp}"
TMP="${TMP%/}"

if [ "$CERT" = java ]; then
  [ -f "$ROOT/reference/sedona/lib/sedonacert.jar" ] \
    || { echo "missing $ROOT/reference/sedona/lib/sedonacert.jar (run scripts/setup-reference.sh)" >&2; exit 2; }
  command -v java >/dev/null || { echo "java is not on PATH" >&2; exit 2; }
fi
[ -d "$ROOT/reference/sedona/lib" ] || { echo "missing $ROOT/reference/sedona (run scripts/setup-reference.sh)" >&2; exit 2; }
command -v python3 >/dev/null || { echo "python3 is not on PATH (needed for the VM lock)" >&2; exit 2; }

if [ -z "${SVM:-}" ]; then
  cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedona-vm --bin svm || exit 1
  SVM="$ROOT/target/release/svm"
fi
if [ "$CERT" = rust ]; then
  cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedonacert --bin sedonacert || exit 1
fi

WORK="$(mktemp -d "$TMP/sedonacert-oracle.XXXXXX")" || exit 1
WORK="$(cd "$WORK" && pwd -P)" || exit 1
# the outputs, moved into OUT at the end (outside WORK: kept when the run fails)
STAGE="$(mktemp -d "$TMP/sedonacert-oracle-out.XXXXXX")" || exit 1
. "$ROOT/scripts/vm-lock.sh"
VM_PID=
cleanup() {
  [ -n "$VM_PID" ] && kill "$VM_PID" 2>/dev/null && wait "$VM_PID" 2>/dev/null
  [ "$SERVER" = svm32 ] && docker rm -f "sedonacert-oracle-svm32-$$" >/dev/null 2>&1
  release_vm_lock
  # STAGE is gone after a passed run; an empty one (interrupted before any output) is
  # removed, a partial one is kept and named
  if [ -d "$STAGE" ] && ! rmdir "$STAGE" 2>/dev/null; then echo "outputs kept in $STAGE" >&2; fi
  if [ -z "${KEEP:-}" ]; then rm -rf "$WORK"; else echo "kept $WORK" >&2; fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# --- scratch home, device and run dirs ------------------------------------------------
setup_failed() { echo "setup failed: $*" >&2; rm -rf "$STAGE"; exit 1; }
cp -R "$ROOT/reference/sedona" "$WORK/home" || setup_failed "copy of reference/sedona"
rm -rf "$WORK/home/test"
cp "$SVM" "$WORK/home/bin/svm" || setup_failed "copy of $SVM"
mkdir -p "$WORK/device" "$WORK/run" "$WORK/cli" "$STAGE/cli" || setup_failed "mkdir"
cp "$SVM" "$WORK/device/svm" || setup_failed "copy of $SVM"
cp "$WORK/home/scode/platUnix.scode" "$WORK/device/kits.scode" || setup_failed "copy of platUnix.scode"
cp "$WORK/home/apps/platUnix.sab" "$WORK/device/app.sab" || setup_failed "copy of platUnix.sab"

cert() {
  if [ "$CERT" = rust ]; then
    TZ=America/Panama SEDONA_HOME="$WORK/home" "$ROOT/target/release/sedonacert" "$@"
  else
    TZ=America/Panama java -Dsedona.home="$WORK/home" -cp "$WORK/home/lib/*" sedonacert.Main "$@"
  fi
}
scrub() { sed -e "s#$WORK#<work>#g" -e "s#/private<work>#<work>#g"; }

# The whole run holds the VM lock: the device binds UDP 1876, and the CLI case
# "extra-args" connects to localhost:1876, where no VM may answer.
take_vm_lock || setup_failed "VM lock"

# --- CLI edge cases -------------------------------------------------------------------
run_cli() {
  local name="$1"; shift
  ( cd "$WORK/cli" && cert "$@" ) > "$STAGE/cli/$name.raw" 2>&1
  echo $? > "$STAGE/cli/$name.exit"
  scrub < "$STAGE/cli/$name.raw" > "$STAGE/cli/$name.out"; rm "$STAGE/cli/$name.raw"
}
run_cli noargs
run_cli ver -ver
run_cli help -help
run_cli qmark '-?'
run_cli bad-colon-first :1876 admin ""
run_cli bad-colon-last localhost: admin ""
run_cli bad-port localhost:abc admin ""
run_cli bad-port-range localhost:99999999999 admin ""
run_cli negative-port localhost:-5 admin ""
run_cli unknown-option -foo
run_cli unknown-option-then-ok -foo -ver
run_cli not-enough-1 localhost
run_cli not-enough-2 localhost admin
run_cli help-after-args localhost admin -help
run_cli extra-args localhost admin "" extra
run_cli unknown-host no.such.host.invalid admin ""

# --- the device -------------------------------------------------------------------------

if [ "$SERVER" = svm32 ]; then
  cp "$WORK/home/bin/svm32" "$WORK/device/svm32" 2>/dev/null || cp "$ROOT/reference/sedona/bin/svm32" "$WORK/device/svm32"
  docker run --rm -i --init --name "sedonacert-oracle-svm32-$$" -p 127.0.0.1:1876:1876/udp \
    -v "$WORK/device":/device -w /device sedona-svm32 qemu-i386 /device/svm32 --plat \
    > "$WORK/device.raw" 2>&1 < /dev/null &
  VM_PID=$!
  sleep 8
else
  ( cd "$WORK/device" && TZ=UTC exec ./svm --plat ) > "$WORK/device.raw" 2>&1 < /dev/null &
  VM_PID=$!
  sleep 2
fi

# --- sedonacert ---------------------------------------------------------------------
( cd "$WORK/run" && cert localhost admin "" ) > "$WORK/cert.raw" 2>&1
echo $? > "$STAGE/sedonacert.exit"
scrub < "$WORK/cert.raw" > "$STAGE/sedonacert.out"

kill "$VM_PID" 2>/dev/null; wait "$VM_PID" 2>/dev/null; VM_PID=
scrub < "$WORK/device.raw" > "$STAGE/device.out"
cp -R "$WORK/run/sedona-cert" "$STAGE/sedona-cert"

if grep -q 'Certification Passed!' "$STAGE/sedonacert.out"; then
  echo "sedonacert: Certification Passed! (exit $(cat "$STAGE/sedonacert.exit"))" >&2
else
  echo "sedonacert: FAILED (see $STAGE/sedonacert.out; not written to $OUT)" >&2
  exit 1
fi

# (only our own outputs: OUT may hold the svm32 subdirectory)
mkdir -p "$OUT" || exit 1
rm -rf "$OUT/cli" "$OUT/sedona-cert" "$OUT/sedonacert.out" "$OUT/sedonacert.exit" "$OUT/device.out"
for f in cli sedona-cert sedonacert.out sedonacert.exit device.out; do
  mv "$STAGE/$f" "$OUT/$f" || exit 1
done
rmdir "$STAGE"
