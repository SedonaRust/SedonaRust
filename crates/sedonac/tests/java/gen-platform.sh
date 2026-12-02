#!/bin/bash
# Regenerates crates/sedonac/tests/data/platform/cases from the original sedonac.jar
# (platform staging: InitStagePlatform, StageNatives, GenNativeTable, StagePlatform).
# Run from the repository root:  crates/sedonac/tests/java/gen-platform.sh
#
# The Sedona home is built in $TMPDIR (never in reference/sedona): lib/sedona.properties,
# the golden kits, src/kits and platforms from the repository, src/native from
# reference/sedona, and the fixtures as fixtures/ (plus the empty directory
# fixtures/empty).  Every case runs `sedonac` with the home as working directory and
# records, in cases/<case>/:
#   stdout.txt  stdout + "exit=<code>"; the home is written $HOME, the stage dir $OUT,
#               stack frames of printed exceptions are dropped
#   files.txt   every file of the staged tree: "<path> <size> <crc32>" for copied files,
#               "<path> generated" for generated ones (their content is in gen/<path>
#               with the timestamp lines written as $TIMESTAMP), "<path> zip" for pm.zip
#               and platformManifest.c (deflate output and zip times are not reproducible;
#               the test checks their content instead)
set -e
ROOT=$(pwd -P)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/sedonac-platform.XXXXXX")
TMP=$(cd "$TMP" && pwd -P)
H="$TMP/home"
mkdir -p "$H/lib" "$H/kits" "$H/src"
cp lib/sedona.properties "$H/lib/"
for k in testdata/golden/kits/*.kit; do
  f=$(basename "$k"); n=${f%%-*}
  mkdir -p "$H/kits/$n"; cp "$k" "$H/kits/$n/$f"
done
cp -R src/kits "$H/src/kits"
cp -R reference/sedona/src/native "$H/src/native"
cp -R platforms "$H/platforms"
cp -R crates/sedonac/tests/data/platform/fixtures "$H/fixtures"
mkdir -p "$H/fixtures/empty"
CP="$ROOT/reference/sedona/lib/sedona.jar:$ROOT/reference/sedona/lib/sedonac.jar"
DATA="$ROOT/crates/sedonac/tests/data/platform/cases"
rm -rf "$DATA"
mkdir -p "$DATA"

run() {
  name=$1; shift
  out="$TMP/out/$name"
  mkdir -p "$TMP/out"
  args=()
  for a in "$@"; do args+=("${a//\$OUT/$out}"); done
  set +e
  (cd "$H" && java -Dsedona.home="$H" -cp "$CP" sedonac.Main "${args[@]}") > "$TMP/stdout.txt" 2>/dev/null
  rc=$?
  set -e
  mkdir -p "$DATA/$name"
  { sed -e "s|$out|\$OUT|g" -e "s|$H|\$HOME|g" "$TMP/stdout.txt" \
      | grep -v -e '^	at ' -e '^	\.\.\. [0-9]* more$' || true; echo "exit=$rc"; } > "$DATA/$name/stdout.txt"
  python3 - "$out" "$DATA/$name" <<'PY'
import os, re, sys, zlib
out, data = sys.argv[1], sys.argv[2]
gen = re.compile(r'(nativetable\.c|sedonaPlatform\.h|.*_native_stubs\.c|\.par/platformManifest\.xml)$')
ts = re.compile(r'^(// (auto generated sedonac )?)\d\d-[A-Za-z]{3}-\d{4} \d\d:\d\d$', re.M)
lines = []
if os.path.isdir(out):
  for d, _, fs in os.walk(out):
    for f in fs:
      p = os.path.join(d, f); rel = os.path.relpath(p, out)
      b = open(p, 'rb').read()
      if rel in ('pm.zip', 'platformManifest.c'):
        lines.append(rel + ' zip')
      elif gen.match(rel):
        lines.append(rel + ' generated')
        g = os.path.join(data, 'gen', rel)
        os.makedirs(os.path.dirname(g), exist_ok=True)
        open(g, 'w').write(ts.sub(r'\1$TIMESTAMP', b.decode('utf-8')))
      else:
        lines.append('%s %d %08x' % (rel, len(b), zlib.crc32(b) & 0xffffffff))
open(os.path.join(data, 'files.txt'), 'w').write(''.join(l + '\n' for l in sorted(lines)))
PY
}

UNIX=platforms/src/generic/unix/generic-unix.xml
WIN=platforms/src/generic/win32/generic-win32.xml
run unix -outDir '$OUT' $UNIX
run unix-sim -stageSim -outDir '$OUT' $UNIX
run unix-v -v -outDir '$OUT' $UNIX
run win32 -outDir '$OUT' $WIN
run win32-sim -stageSim -outDir '$OUT' $WIN
run stubs -stageSim -v -outDir '$OUT' fixtures/stubs.xml
run noid -outDir '$OUT' fixtures/noid.xml
run nooutdir $UNIX
run badpath -outDir '$OUT' fixtures/badpath.xml
run missingsrc -outDir '$OUT' fixtures/missingsrc.xml
run emptydir -outDir '$OUT' fixtures/emptydir.xml
run nofile -outDir '$OUT' fixtures/nofile.xml
run missingkit -outDir '$OUT' fixtures/missingkit.xml
run badvendor -outDir '$OUT' fixtures/badvendor.xml
run badprefix -outDir '$OUT' fixtures/badprefix.xml
run badendian -outDir '$OUT' fixtures/badendian.xml
run badinclude -outDir '$OUT' fixtures/badinclude.xml
run badid -outDir '$OUT' fixtures/badid.xml
# java.io.File normalization of -outDir and of nativeSource paths
run normpath -v -outDir '$OUT//' fixtures/normpath.xml
run outdirslash -outDir '$OUT/' $UNIX
# GenNativeTable failures: the datetimeStd kit replaced by a variant from
# tests/data/platform/kits/<variant> (same file name)
KIT="$H/kits/datetimeStd/datetimeStd-fc5628d7-1.2.29.kit"
cp "$KIT" "$TMP/datetimeStd.kit"
for v in noid bigmethod bigkit negmethod; do
  cp "$ROOT/crates/sedonac/tests/data/platform/kits/$v/datetimeStd-fc5628d7-1.2.29.kit" "$KIT"
  run "natives-$v" -outDir '$OUT' fixtures/natives.xml
done
cp "$TMP/datetimeStd.kit" "$KIT"
rm -rf "$TMP"
echo "wrote $DATA"
