#!/bin/bash
# Regenerates crates/sedonac/tests/data/frontend/static-out from the original sedonac.jar:
# the front end through StaticAnalysis (track C2) on every src/kits kit, the C1 cases and
# the static-cases corpus.  Run from the repository root:
#   crates/sedonac/tests/java/gen-front-end-static.sh
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-fes.XXXXXX")
mkdir -p "$TMP/home/lib" "$TMP/home/kits" "$TMP/classes"
HOME_DIR=$(cd "$TMP/home" && pwd -P)
cp lib/sedona.properties "$HOME_DIR/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$HOME_DIR/kits/$n"; cp "$k" "$HOME_DIR/kits/$n/$f"
done
# the fixture kits of the namespace track (tests/common installs them too)
for k in crates/sedonac/tests/data/namespace/homekits/*/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$HOME_DIR/kits/$n"; cp "$k" "$HOME_DIR/kits/$n/$f"
done
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
javac -nowarn -cp "$CP" -d "$TMP/classes" crates/sedonac/tests/java/GenFrontEnd.java
OUT=crates/sedonac/tests/data/frontend/static-out
rm -rf "$OUT"
KITS=$( (ls src/kits/*/kit.xml; ls crates/sedonac/tests/data/frontend/cases/*/kit.xml; ls crates/sedonac/tests/data/frontend/static-cases/*/kit.xml) )
java -Duser.language=en -Duser.country=US -Dfrontend.static=true -Dsedona.home="$HOME_DIR" -cp "$CP:$TMP/classes" \
  GenFrontEnd "$ROOT" "$HOME_DIR" "$OUT" $KITS
rm -rf "$TMP"
