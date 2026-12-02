#!/bin/bash
# Regenerates crates/sedonac/tests/data/compile_dir/cases from the original sedonac.jar
# (CompileDir over app-conversion targets; the kit targets of src/kits/dir.xml need the
# kit pipeline).  Run from the repository root:
#   crates/sedonac/tests/java/gen-compile-dir.sh
#
# Home in $TMPDIR: lib/sedona.properties, the golden kits, the fixtures as cd/ with
# apps/test.sax and apps/platUnix.sax copied into it.  Every case runs `sedonac` with the
# home as working directory and records cases/<case>/stdout.txt (stdout + "exit=<code>";
# home written $HOME, output dir $OUT) and cases/<case>/out/ (the files written there).
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-cd.XXXXXX")
TMP=$(cd "$TMP" && pwd -P)
H="$TMP/home"
mkdir -p "$H/lib" "$H/kits"
cp lib/sedona.properties "$H/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$H/kits/$n"; cp "$k" "$H/kits/$n/$f"
done
cp -R crates/sedonac/tests/data/compile_dir/fixtures "$H/cd"
cp apps/test.sax apps/platUnix.sax "$H/cd/"
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
DATA="$ROOT/crates/sedonac/tests/data/compile_dir/cases"
rm -rf "$DATA"
mkdir -p "$DATA"

run() {
  name=$1; shift
  out="$TMP/out/$name"; mkdir -p "$out"
  args=()
  for a in "$@"; do args+=("${a//\$OUT/$out}"); done
  set +e
  (cd "$H" && java -Dsedona.home="$H" -cp "$CP" sedonac.Main "${args[@]}") > "$TMP/stdout.txt" 2>/dev/null
  rc=$?
  set -e
  mkdir -p "$DATA/$name/out"
  { sed -e "s|$out|\$OUT|g" -e "s|$H|\$HOME|g" "$TMP/stdout.txt" \
      | grep -v -e '^	at ' -e '^	\.\.\. [0-9]* more$' || true; echo "exit=$rc"; } > "$DATA/$name/stdout.txt"
  if [ -d "$out" ]; then cp -R "$out/." "$DATA/$name/out/"; fi
}

run dir -outDir '$OUT' cd/dir.xml
run dirinput -outDir '$OUT' cd
run nested -outDir '$OUT' cd/sub/dir.xml
run bad -outDir '$OUT' cd/bad.xml
run noname -outDir '$OUT' cd/noname.xml
rm -rf "$TMP"
echo "wrote $DATA"
