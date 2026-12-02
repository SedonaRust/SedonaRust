#!/bin/bash
# Regenerates crates/sedonac/tests/data/docs/cases from the original sedonac.jar
# (compileDocs: TableOfContents, CheckHtmlLinks).
# Run from the repository root:  crates/sedonac/tests/java/gen-docs.sh
#
# The Sedona home is built in $TMPDIR: lib/sedona.properties, the golden kits, the
# repository's doc/ as doc/ and tests/data/docs as docs/.  Every case runs `sedonac` with
# the home as working directory and records, in cases/<case>/: stdout.txt (stdout +
# "exit=<code>"; the home written $HOME, the output dir $OUT, stack frames dropped) and
# out/ (every file the run wrote into the output directory).
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-docs.XXXXXX")
TMP=$(cd "$TMP" && pwd -P)
H="$TMP/home"
mkdir -p "$H/lib" "$H/kits"
cp lib/sedona.properties "$H/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$H/kits/$n"; cp "$k" "$H/kits/$n/$f"
done
cp -R doc "$H/doc"
cp -R crates/sedonac/tests/data/docs "$H/docs"
rm -rf "$H/docs/cases"
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
DATA="$ROOT/crates/sedonac/tests/data/docs/cases"
rm -rf "$DATA"
mkdir -p "$DATA"

run() {
  name=$1; shift
  out="$TMP/out/$name"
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

run doc-none -outDir '$OUT' doc/toc.xml
run doc-doc -doc -outDir '$OUT' doc/toc.xml
run doc-md -md -outDir '$OUT' doc/toc.xml
run doc-all -doc -md -www -v -outDir '$OUT' doc/toc.xml
run links -doc -outDir '$OUT' docs/links/toc.xml
run links-www -doc -www -md -v -outDir '$OUT' docs/links/toc.xml
run tocerr -doc -outDir '$OUT' docs/tocerr/toc.xml
run badtoc -doc -outDir '$OUT' docs/badtoc.xml
rm -rf "$TMP"
echo "wrote $DATA"
