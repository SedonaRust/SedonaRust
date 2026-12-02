#!/bin/bash
# Regenerates crates/sedonac/tests/data/frontend/static-cli from the original sedonac.jar:
# stdout and exit code of `sedonac <kit.xml>` for every kit of the track C2 corpus
# (tests/data/frontend/static-cases) that the original stops on before Assemble (the
# cases whose static-out dump is not "OK").  As in gen-namespace.sh the stack frames of a
# printed exception are dropped (the port prints only its first line) and the repository
# root is written as $ROOT, the Sedona home as $HOME.
# Run from the repository root:  crates/sedonac/tests/java/gen-static-cli.sh
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-sacli.XXXXXX")
mkdir -p "$TMP/home/lib" "$TMP/home/kits" "$TMP/cwd"
HOME_DIR=$(cd "$TMP/home" && pwd -P)
CWD=$(cd "$TMP/cwd" && pwd -P)
cp lib/sedona.properties "$HOME_DIR/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$HOME_DIR/kits/$n"; cp "$k" "$HOME_DIR/kits/$n/$f"
done
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
CASES=crates/sedonac/tests/data/frontend/static-cases
DUMPS=crates/sedonac/tests/data/frontend/static-out
OUT=crates/sedonac/tests/data/frontend/static-cli
rm -rf "$OUT"
mkdir -p "$OUT"
for d in "$CASES"/*/; do
  name=$(basename "$d")
  if grep -qx OK "$DUMPS/$name.txt"; then continue; fi
  set +e
  (cd "$CWD" && java -Duser.language=en -Duser.country=US -Dsedona.home="$HOME_DIR" -cp "$CP" sedonac.Main "$ROOT/$CASES/$name/kit.xml") > "$TMP/out.txt" 2>/dev/null
  rc=$?
  set -e
  sed -e "s|$HOME_DIR|\$HOME|g" -e "s|$ROOT|\$ROOT|g" "$TMP/out.txt" \
    | grep -v -e '^	at ' -e '^	\.\.\. [0-9]* more$' > "$OUT/$name.out" || true
  echo "exit=$rc" >> "$OUT/$name.out"
done
rm -rf "$TMP"
