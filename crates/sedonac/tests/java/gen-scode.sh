#!/bin/bash
# Regenerates crates/sedonac/tests/data/scode from the original sedonac.jar (track E, image
# compile; see crates/sedonac/tests/scode_gate.rs).  Run from the repository root:
#   crates/sedonac/tests/java/gen-scode.sh
#
# For every scode/*.xml, the original compiles the image against the GOLDEN kits
# (testdata/golden/kits, installed in a temporary Sedona home) plus the kits in
# tests/data/scode/kits (communityWebServer, which has no golden kit and which webServer.xml
# needs: compiled here from src/kits by the original), once plain and once with -layout:
#   <name>.scode       the image
#   <name>.out         stdout of the plain run
#   <name>-layout.out  stdout of the -layout run
# The temporary home is written as $HOME, the output directory as $OUT and the scode
# directory of the repository as $SCODE; stack frames of printed exceptions are dropped.  The reference tree is never written to.
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-scode.XXXXXX")
mkdir -p "$TMP/home/lib" "$TMP/home/kits" "$TMP/out"
HOME_DIR=$(cd "$TMP/home" && pwd -P)
OUT_TMP=$(cd "$TMP/out" && pwd -P)
cp lib/sedona.properties "$HOME_DIR/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$HOME_DIR/kits/$n"; cp "$k" "$HOME_DIR/kits/$n/$f"
done
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
DATA=crates/sedonac/tests/data/scode
mkdir -p "$DATA/kits"
# extra kits compiled by the original from src/kits
for k in communityWebServer; do
  java -Duser.language=en -Duser.country=US -Dsedona.home="$HOME_DIR" -cp "$CP" \
    sedonac.Main "$ROOT/src/kits/$k/kit.xml" > /dev/null
  rm -f "$DATA/kits/$k"-*.kit
  cp "$HOME_DIR/kits/$k/"*.kit "$DATA/kits/"
done
# stack frames of a printed exception are dropped (the port prints only its first line)
norm() {
  sed -e "s|$HOME_DIR|\$HOME|g" -e "s|$OUT_TMP|\$OUT|g" -e "s|$ROOT/scode|\$SCODE|g" \
    | grep -v -e '^	at ' -e '^	\.\.\. [0-9]* more$' || true
}
for x in scode/*.xml; do
  name=$(basename "$x" .xml)
  set +e
  java -Duser.language=en -Duser.country=US -Dsedona.home="$HOME_DIR" -cp "$CP" \
    sedonac.Main -outDir "$OUT_TMP" "$ROOT/$x" > "$TMP/plain.txt" 2>/dev/null
  echo "exit=$?" >> "$TMP/plain.txt"
  java -Duser.language=en -Duser.country=US -Dsedona.home="$HOME_DIR" -cp "$CP" \
    sedonac.Main -layout -outDir "$OUT_TMP" "$ROOT/$x" > "$TMP/layout.txt" 2>/dev/null
  echo "exit=$?" >> "$TMP/layout.txt"
  set -e
  norm < "$TMP/plain.txt" > "$DATA/$name.out"
  norm < "$TMP/layout.txt" > "$DATA/$name-layout.out"
  if [ -f "$OUT_TMP/$name.scode" ]; then cp "$OUT_TMP/$name.scode" "$DATA/$name.scode"; fi
done

# Extra image inputs (tests/data/scode/inputs/*.xml: other endianness, block and ref
# sizes, armDouble, and error cases), plain runs only; the inputs directory is written
# as $IN.
IN_ABS=$ROOT/$DATA/inputs
for x in "$IN_ABS"/*.xml; do
  name=$(basename "$x" .xml)
  rm -f "$OUT_TMP/$name.scode"
  set +e
  java -Duser.language=en -Duser.country=US -Dsedona.home="$HOME_DIR" -cp "$CP" \
    sedonac.Main -outDir "$OUT_TMP" "$x" > "$TMP/plain.txt" 2>/dev/null
  echo "exit=$?" >> "$TMP/plain.txt"
  set -e
  norm < "$TMP/plain.txt" | sed -e "s|$IN_ABS|\$IN|g" > "$DATA/inputs/$name.out"
  rm -f "$DATA/inputs/$name.scode"
  if [ -f "$OUT_TMP/$name.scode" ]; then cp "$OUT_TMP/$name.scode" "$DATA/inputs/$name.scode"; fi
done

# The standalone scode tools (tests/scode_tools.rs): stdout of SCodeParser and
# SCodeValidator on the recorded images, and the files SCodeGen writes from the original's
# opcode data (src/sedonac/src/sedonac/util/scode.txt, read in place) and the templates in
# tests/data/scode/tools.  The tools' paths are written as $DATA.
TOOLS=$DATA/tools
DATA_ABS=$ROOT/$DATA
tool() {
  out=$1; shift
  (cd "$ROOT" && java -cp "$CP" "$@") 2>/dev/null | sed -e "s|$DATA_ABS|\$DATA|g" > "$TOOLS/$out"
}
tool parser-x86-test.out sedonac.util.SCodeParser "$DATA_ABS/x86-test.scode"
tool parser-platWin32.out sedonac.util.SCodeParser "$DATA_ABS/platWin32.scode"
tool validator-x86-test.out sedonac.util.SCodeValidator "$DATA_ABS/x86-test.scode"
tool validator-x86-test-1a0.out sedonac.util.SCodeValidator "$DATA_ABS/x86-test.scode" 1a0
tool validator-platUnix-400.out sedonac.util.SCodeValidator "$DATA_ABS/platUnix.scode" 400
tool validator-x86-test-40000000.out sedonac.util.SCodeValidator "$DATA_ABS/x86-test.scode" 40000000
tool validator-x86-test-7ffffff0.out sedonac.util.SCodeValidator "$DATA_ABS/x86-test.scode" 7ffffff0
# SCodeGen reads a copy of the original's scode.txt (tests/data/scode/tools/scode.txt);
# its stdout is recorded with the output directory written as $OUT
cp "$ROOT/reference/sedona/src/sedonac/src/sedonac/util/scode.txt" "$TOOLS/scode.txt"
GEN=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-scodegen.XXXXXX")
GEN=$(cd "$GEN" && pwd -P)
for lang in java h; do
  java -cp "$CP" sedonac.util.SCodeGen $lang "$DATA_ABS/tools/scode.txt" \
    "$DATA_ABS/tools/$lang.tmpl" "$GEN/gen.$lang" | sed -e "s|$DATA_ABS|\$DATA|g" -e "s|$GEN|\$OUT|g" > "$TOOLS/gen-$lang.stdout"
  cp "$GEN/gen.$lang" "$TOOLS/gen-$lang.out"
done
rm -rf "$GEN"
rm -rf "$TMP"
