#!/bin/bash
# Regenerates crates/sedonac/tests/data/namespace from the original sedonac.jar.
# Run from the repository root:  crates/sedonac/tests/java/gen-namespace.sh
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-ns.XXXXXX")
mkdir -p "$TMP/home/lib" "$TMP/home/kits" "$TMP/classes"
HOME_DIR=$(cd "$TMP/home" && pwd -P)
cp lib/sedona.properties "$HOME_DIR/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$HOME_DIR/kits/$n"; cp "$k" "$HOME_DIR/kits/$n/$f"
done
# fixture kits (sources in homekits/src; see tests/common/mod.rs)
for k in crates/sedonac/tests/data/namespace/homekits/*/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$HOME_DIR/kits/$n"; cp "$k" "$HOME_DIR/kits/$n/$f"
done
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
javac -nowarn -cp "$CP" -d "$TMP/classes" crates/sedonac/tests/java/GenNamespace.java
KITS=$( (ls src/kits/*/kit.xml; ls crates/sedonac/tests/data/namespace/kits/*/kit.xml) )
IMAGES=$( (ls scode/*.xml; ls crates/sedonac/tests/data/namespace/scode/*.xml) )
java -Duser.language=en -Duser.country=US -Dsedona.home="$HOME_DIR" -cp "$CP:$TMP/classes" \
  GenNamespace "$ROOT" "$HOME_DIR" crates/sedonac/tests/data/namespace $IMAGES -- $KITS

# Main: stdout and exit code of the command line cases (tests/cli.rs).  -ver: the
# java.home / java.version lines have no counterpart in the port and are dropped, and so
# are the stack frames ("\tat ...", "\t... N more") of a printed exception: the port
# prints only its first line.  The repository root is written as $ROOT.
OUT=crates/sedonac/tests/data/namespace/cli
mkdir -p "$OUT"
CWD=$(cd "$TMP" && pwd -P)
cli() {
  name=$1; shift
  set +e
  (cd "$TMP" && java -Dsedona.home="$HOME_DIR" -cp "$CP" sedonac.Main "$@") > "$TMP/out.txt" 2>/dev/null
  rc=$?
  set -e
  sed -e "s|$HOME_DIR|\$HOME|g" -e "s|$CWD|\$CWD|g" -e "s|$ROOT|\$ROOT|g" "$TMP/out.txt" \
    | grep -v -e '^java\.home' -e '^java\.version' -e '^	at ' -e '^	\.\.\. [0-9]* more$' > "$OUT/$name.out" || true
  echo "exit=$rc" >> "$OUT/$name.out"
}
cli noargs
cli help -?
cli help2 -help
cli ver -ver
cli missing-input does/not/exist.xml
cli bad-option -bogus
cli missing-outdir -outDir
cli missing-kitversion x.xml -kitVersion
cli no-input -v
cli extra-arg does/not/exist.xml extra.xml
cli bad-input-dir .
cli bad-kitversion x.xml -kitVersion abc
cli userutil sedona.util.UserUtil brian pass
cli userutil-usage sedona.util.UserUtil
cli no-such-class sedona.NoSuchClass a b
cli main-recursive sedonac.Main -bogus
NS=$ROOT/crates/sedonac/tests/data/namespace
cli failed "$NS/kits/missingdep/kit.xml"
cli internal-error "$NS/kits/cycle/kit.xml"
cli success-image "$NS/scode/img-deprecated.xml" -outDir "$CWD/out"

rm -rf "$TMP"
