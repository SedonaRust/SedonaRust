#!/bin/bash
# Regenerates crates/sedonac/tests/data/kitgate/cases from the original sedonac.jar
# (kit back end: Assemble, BuildManifest, OptimizeIr, WriteKit, WriteDoc, WriteMd).
# Run from the repository root:  crates/sedonac/tests/java/gen-kit-gate.sh
#
# The Sedona home is built in $TMPDIR: lib/sedona.properties and the golden kits (the
# dependencies the kits compile against).  The kit sources are read from the repository's
# src/kits (read only; with -outDir the original writes nothing next to its input).  Every
# case runs `sedonac` with the home as working directory and records, in cases/<case>/:
# stdout.txt (stdout + "exit=<code>"; the home written $HOME, the output dir $OUT, the
# repository $ROOT, stack frames dropped) and out/ (the files the run wrote into the output
# directory; for the -doc / -md cases only out/api, the kit and manifest are covered by
# the kit gate).  tests/data/kitgate/src holds fixture kits (asmerr: CodeAsm errors;
# longname: a type name too long for a file name, WriteDoc / WriteMd "Cannot write file";
# joinrevert: OptimizeIr.join's revert path).
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-kitgate.XXXXXX")
TMP=$(cd "$TMP" && pwd -P)
H="$TMP/home"
mkdir -p "$H/lib" "$H/kits"
cp lib/sedona.properties "$H/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$H/kits/$n"; cp "$k" "$H/kits/$n/$f"
done
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
DATA="$ROOT/crates/sedonac/tests/data/kitgate/cases"
rm -rf "$DATA"
mkdir -p "$DATA"

# run <case> <api-only:0|1> <args...>
run() {
  name=$1; shift
  apionly=$1; shift
  out="$TMP/out/$name"
  args=()
  for a in "$@"; do a="${a//\$OUT/$out}"; args+=("${a//\$ROOT/$ROOT}"); done
  set +e
  (cd "$H" && java -Dsedona.home="$H" -cp "$CP" sedonac.Main "${args[@]}") > "$TMP/stdout.txt" 2>/dev/null
  rc=$?
  set -e
  mkdir -p "$DATA/$name/out"
  { sed -e "s|$out|\$OUT|g" -e "s|$H|\$HOME|g" -e "s|$ROOT|\$ROOT|g" "$TMP/stdout.txt" \
      | grep -v -e '^	at ' -e '^	\.\.\. [0-9]* more$' || true; echo "exit=$rc"; } > "$DATA/$name/stdout.txt"
  if [ "$apionly" = 1 ]; then
    if [ -d "$out/api" ]; then cp -R "$out/api" "$DATA/$name/out/api"; fi
  elif [ -d "$out" ]; then
    cp -R "$out/." "$DATA/$name/out/"
  fi
}

run doc-sys 1 -doc -outDir '$OUT' '$ROOT/src/kits/sys'
run md-sys 1 -md -outDir '$OUT' '$ROOT/src/kits/sys'
run doc-control 1 -doc -outDir '$OUT' '$ROOT/src/kits/control'
run md-control 1 -md -outDir '$OUT' '$ROOT/src/kits/control'
run docmd-www-control 1 -doc -md -www -v -outDir '$OUT' '$ROOT/src/kits/control/kit.xml'
run doc-www-inet 1 -doc -www -outDir '$OUT' '$ROOT/src/kits/inet'
run noopt-sys 0 -noOptimize -outDir '$OUT' '$ROOT/src/kits/sys'
run noopt-inet 0 -noOptimize -v -outDir '$OUT' '$ROOT/src/kits/inet'
run kitver-datetimeStd 0 -kitVersion 1.2.30 -outDir '$OUT' '$ROOT/src/kits/datetimeStd'
run kitver-noopt-soxcert 0 -kitVersion 7.0.1 -noOptimize -outDir '$OUT' '$ROOT/src/kits/soxcert'
run asmerr 0 -outDir '$OUT' '$ROOT/crates/sedonac/tests/data/kitgate/src/asmerr'
run longname-doc 1 -doc -outDir '$OUT' '$ROOT/crates/sedonac/tests/data/kitgate/src/longname'
run longname-md 1 -md -outDir '$OUT' '$ROOT/crates/sedonac/tests/data/kitgate/src/longname'
run joinrevert 0 -outDir '$OUT' '$ROOT/crates/sedonac/tests/data/kitgate/src/joinrevert'
rm -rf "$TMP"
echo "wrote $DATA"
