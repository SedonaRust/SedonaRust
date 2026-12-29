#!/usr/bin/env bash
# Differential test of the rewritten function block kits (ext/blocks/kits/<name>) against
# the original kits (ext/blocks/original, see scripts/blocks-import.sh).
#
# Two scratch Sedona homes are built under $TMPDIR (nothing is written to the
# repo unless OUT is set):
#
#   oracle   the original IR kits, their depends rewritten from the vendor's
#            fork's "sys 2.0..." to "sys 1.2" (IR links by name), on an oracle
#            sys: upstream src/kits/sys plus the five members the fork adds
#            (ext/blocks/oracle).  datetime and datetimeStd are upstream.
#   rewrite  the rewritten source kits, on the upstream sys, datetime and
#            datetimeStd, plus fbSys (the fork's additions as a kit).
#
# For each checked kit a harness kit fbH<name> is generated from the original
# manifest (ext/blocks/harness/gen_harness.py) and built in both homes, with an
# image holding just that kit and its harness.  Every component type's test runs
# in its own VM process (harness/run.py) on the Rust VM with its virtual clock,
# so time-dependent types are deterministic too.  Checks, per kit:
#
#   ir        the rewrite's IR equals the original's (renamed to the rewrite's
#             kit name), but for the calls of the fork's sys members, which go
#             to fbSys, and facet order (compare_ir.py);
#   manifest  the rewrite's manifest.xml equals the original's (renamed to the
#             rewrite's kit name), except buildHost, buildTime, vendor,
#             description, the checksum (it covers the depends), the <depend>
#             lines, facet order and a constant sizeof offset
#             (compare_manifest.py);
#   repeat    two oracle runs give the same transcript (the harness is
#             deterministic);
#   rewrite   the rewrite's transcript equals the oracle's (compare.py);
#   c-vm      with VM=both: the oracle on the original C VM (svm32 in docker,
#             real clock, time-dependent types skipped) equals the Rust VM.
#
# Usage: scripts/blocks-test.sh [all|oracle|rewrite]   (default all)
#   KITS="control fbLib"   only these kits (default: every kit in kits.txt)
#   VM=rust|both               also run the oracle on the C VM (default rust)
#   OUT=dir                    copy transcripts, diffs and harness sources to dir
#   KEEP=1                     keep the scratch directory
#   SEDONAC=... SVM=...        binaries (default target/release/*)
#
# oracle runs only the oracle checks (repeat, c-vm); rewrite and all also build
# and compare the rewrites.  Exit 0 only if every check of every kit passed.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MODE="${1:-all}"
case "$MODE" in all|oracle|rewrite) ;; *) echo "usage: $0 [all|oracle|rewrite]" >&2; exit 2 ;; esac
VMS="${VM:-rust}"
BLK="$ROOT/ext/blocks"
H="$BLK/harness"
SEDONAC="${SEDONAC:-$ROOT/target/release/sedonac}"
SVM="${SVM:-$ROOT/target/release/svm}"
SVM32="$ROOT/reference/sedona/bin/svm32"
for b in "$SEDONAC" "$SVM"; do
  if [ ! -x "$b" ]; then
    cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedonac -p sedona-vm || exit 1
    break
  fi
done

# orig <kit>: path of the original kit file (kits.txt, not the "ref" lines)
orig() {
  awk -v n="$1" -v d="$BLK/original" '$1 == n && $4 != "ref" && $1 !~ /^#/ { print d "/" $1 "/" $1 "-" $2 ".kit"; exit }' "$BLK/kits.txt"
}
ALLKITS="$(awk '$1 !~ /^#/ && NF >= 3 && $4 != "ref" { print $1 }' "$BLK/kits.txt" | tr '\n' ' ')"
CHECK="${KITS:-$ALLKITS}"
for n in $CHECK; do
  f="$(orig "$n")"
  [ -n "$f" ] || { echo "unknown kit $n (see ext/blocks/kits.txt)" >&2; exit 2; }
  [ -f "$f" ] || { echo "missing $f: run scripts/blocks-import.sh <tool>/SedonaDataFolders" >&2; exit 1; }
done

WORK="$(mktemp -d "${TMPDIR:-/tmp}/blocks-test.XXXXXX")"
cleanup() { if [ -z "${KEEP:-}" ]; then rm -rf "$WORK"; else echo "kept $WORK"; fi; }
trap cleanup EXIT
trap 'exit 130' INT TERM
FAILED=0
fail() { echo "FAIL: $*"; FAILED=1; }

build() {  # build <home> <input> [allowed warning]: sedonac, quiet unless it fails or warns
  local out
  out="$(cd "$1" && SEDONA_HOME="$1" "$SEDONAC" "$2" 2>&1)"
  # the vendor's originals assign some properties with '=' (no changed event); the
  # rewrites keep that, so this warning is allowed for them
  [ -n "${3:-}" ] && out="$(printf '%s\n' "$out" | grep -v "$3" | sed 's/Success with [0-9]* warning(s)/Success!/')"
  if ! printf '%s\n' "$out" | grep -q '^\*\*\* Success! \*\*\*'; then
    printf '%s\n' "$out" | grep -v '^  ' | head -40 | sed 's/^/   /'
    echo "   (sedonac $2)"
    return 1
  fi
  if printf '%s\n' "$out" | grep -q 'WARNING'; then
    printf '%s\n' "$out" | grep WARNING | sed 's/^/   /'; echo "   (sedonac $2 has warnings)"; return 1
  fi
}

new_home() {  # new_home <dir> <sys kit.xml>: lib, sys, upstream datetime + datetimeStd
  mkdir -p "$1/scode"
  cp -R "$ROOT/lib" "$1/"
  build "$1" "$2" && build "$1" "$ROOT/src/kits/datetime/kit.xml" &&
    build "$1" "$ROOT/src/kits/datetimeStd/kit.xml"
}

kitver() { local v; v="$(basename "$1" .kit)"; echo "${v##*-}"; }
# the relinked copy of a kit's original, named <rewrite name>-<checksum>-<version>.kit
relinked() { local o; o="$(basename "$(orig "$1")")"; echo "$WORK/relinked/$1-${o#*-}"; }

image_xml() {  # image_xml <kit> <version>
  cat <<EOF
<sedonaCode endian="little" blockSize="4" refSize="4" main="sys::Sys.main" debug="true" test="true">
  <depend on="sys 1.2" />
  <depend on="datetime 1.2" />
  <depend on="datetimeStd 1.2" />
  <depend on="fbSys 1.2" />
  <depend on="$1 $2" />
  <depend on="fbH$1 1.2+" />
</sedonaCode>
EOF
}

# per-kit image in a home: harness kit + image t_<kit>.scode
build_image() {  # build_image <home> <kit>
  build "$1" "$WORK/harness/$2/kit.xml" || return 1
  image_xml "$2" "$(kitver "$(orig "$2")")" > "$1/scode/t_$2.xml"
  build "$1" "scode/t_$2.xml"
}

run_rust() {  # run_rust <home> <kit> <out>
  python3 -B "$H/run.py" rust "$SVM" "$1/scode/t_$2.scode" "$WORK/harness/$2/types.txt" "$3"
}
run_c() {  # run_c <home> <kit> <out>
  python3 -B "$H/run.py" c "$SVM32" "$1/scode/t_$2.scode" "$WORK/harness/$2/types.txt" "$3"
}

compare() {  # compare <expected> <actual> <label> <kit>
  if python3 -B "$H/compare.py" "$1" "$2" > "$WORK/cmp-$3-$4.txt"; then
    echo "   $4 $3: $(head -1 "$WORK/cmp-$3-$4.txt")"
  else
    sed 's/^/   /' "$WORK/cmp-$3-$4.txt" | head -30
    fail "$4: $3 transcripts differ"
  fi
}

# ---------------------------------------------------------------- relinked originals + harnesses
mkdir -p "$WORK/relinked" "$WORK/harness"
for n in $CHECK; do
  # the original under the rewrite's name (its own name is in its manifest)
  o="$(unzip -p "$(orig "$n")" manifest.xml | sed -n 's/^ *name="\([^"]*\)".*/\1/p' | head -1)"
  python3 -B "$H/relink.py" "$(orig "$n")" "$(relinked "$n")" --rename "$o=$n" \
    sys="sys 1.2" datetime="datetime 1.2" datetimeStd="datetimeStd 1.2" || exit 1
  if [ "$o" != "$n" ] && unzip -p "$(relinked "$n")" '*.ir' | grep -q "$o"; then
    fail "$n: the original kit name is still in the relinked IR"
  fi
  echo "== $n $(kitver "$(orig "$n")"): harness $(python3 -B "$H/gen_harness.py" "$WORK/harness/$n" "fbH$n" "$(relinked "$n")")"
done

# ---------------------------------------------------------------- oracle home
OH="$WORK/oracle"
python3 -B "$BLK/oracle/make-oracle-sys.py" "$ROOT" "$WORK/oracle-sys" || exit 1
# fbSys too: the harness kits depend on it (the rewrites need it)
new_home "$OH" "$WORK/oracle-sys/kit.xml" && build "$OH" "$BLK/kits/fbSys/kit.xml" ||
  { fail "oracle home does not build"; exit 1; }
for n in $CHECK; do
  mkdir -p "$OH/kits/$n"; cp "$(relinked "$n")" "$OH/kits/$n/"
done
for n in $CHECK; do
  if ! build_image "$OH" "$n"; then fail "$n: oracle image does not build"; continue; fi
  run_rust "$OH" "$n" "$WORK/oracle-$n.out"
  run_rust "$OH" "$n" "$WORK/oracle2-$n.out"
  compare "$WORK/oracle-$n.out" "$WORK/oracle2-$n.out" repeat "$n"
  if [ "$VMS" = both ] || [ "$VMS" = c ]; then
    if ! docker image inspect sedona-svm32 >/dev/null 2>&1 || [ ! -f "$SVM32" ]; then
      fail "C VM: docker image sedona-svm32 or $SVM32 missing (scripts/setup-reference.sh)"
    else
      run_c "$OH" "$n" "$WORK/oracle-c-$n.out"
      compare "$WORK/oracle-c-$n.out" "$WORK/oracle-$n.out" c-vm "$n"
    fi
  fi
done

# ---------------------------------------------------------------- rewrite home
if [ "$MODE" != oracle ]; then
  RH="$WORK/rewrite"
  if new_home "$RH" "$ROOT/src/kits/sys/kit.xml" && build "$RH" "$BLK/kits/fbSys/kit.xml"; then
    for n in $CHECK; do
      if [ ! -f "$BLK/kits/$n/kit.xml" ]; then fail "$n: not rewritten (no ext/blocks/kits/$n/kit.xml)"; continue; fi
      if ! build "$RH" "$BLK/kits/$n/kit.xml" "Should use ':=' assignment operator for properties"; then
        fail "$n: rewritten kit does not build"; continue
      fi
      r="$(ls "$RH/kits/$n/"*.kit 2>/dev/null | head -1)"
      if [ "$(kitver "$r")" != "$(kitver "$(orig "$n")")" ]; then
        fail "$n: rewritten kit version $(kitver "$r") is not $(kitver "$(orig "$n")")"; continue
      fi
      if python3 -B "$H/compare_ir.py" "$(relinked "$n")" "$r" > "$WORK/ir-$n.txt"; then
        echo "   $n ir: $(tail -1 "$WORK/ir-$n.txt")"
      else
        sed "s/^/   /" "$WORK/ir-$n.txt" | head -120; fail "$n: IR differs"
      fi
      if python3 -B "$H/compare_manifest.py" "$(relinked "$n")" "$r" > "$WORK/man-$n.txt"; then
        echo "   $n manifest: equal ($(head -1 "$WORK/man-$n.txt"))"
      else
        sed 's/^/   /' "$WORK/man-$n.txt" | head -30; fail "$n: manifest differs"
      fi
      if ! build_image "$RH" "$n"; then fail "$n: rewrite image does not build"; continue; fi
      run_rust "$RH" "$n" "$WORK/rewrite-$n.out"
      [ -f "$WORK/oracle-$n.out" ] && compare "$WORK/oracle-$n.out" "$WORK/rewrite-$n.out" rewrite "$n"
    done
  else
    fail "rewrite home does not build"
  fi
fi

if [ -n "${OUT:-}" ]; then
  mkdir -p "$OUT"; cp "$WORK"/*.out "$WORK"/*.txt "$OUT"/ 2>/dev/null; cp -R "$WORK/harness" "$OUT/" 2>/dev/null
  echo "== copied transcripts, diffs and harness sources to $OUT"
fi
if [ $FAILED -eq 0 ]; then echo "== PASS"; else echo "== FAILED"; fi
exit $FAILED
