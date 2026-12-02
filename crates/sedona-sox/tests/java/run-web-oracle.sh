#!/usr/bin/env bash
# Regenerates the sedona.web oracle files in crates/sedona-sox/tests/data/web/:
#
#   corpus.out        WebCorpus.java (package sedona.web, compiled against the ORIGINAL
#                     reference/sedona/lib/sedona.jar) run over corpus.txt; the Rust unit
#                     test src/web/corpus_tests.rs must print the same bytes
#   webutil-main.out  stdout+stderr and exit code of `sedonac.sh sedona.web.WebUtil`
#
# Nothing is written to reference/sedona: classes are compiled into a scratch directory.
# The outputs are written there too and moved into tests/data/web only when produced, so a
# failed setup (no reference tree, javac failing) never touches the committed files.
# No VM is started, so the VM lock is not needed.  The live WebServer comparison is the
# Rust integration test tests/web_server_diff.rs (it compiles WebServerDriver.java itself).
#
# Usage: crates/sedona-sox/tests/java/run-web-oracle.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
HERE="$ROOT/crates/sedona-sox/tests/java"
DATA="$ROOT/crates/sedona-sox/tests/data/web"
JAR="$ROOT/reference/sedona/lib/sedona.jar"
TMP="${TMPDIR:-/tmp}"
TMP="${TMP%/}/sedona-web-oracle-$$"
[ -f "$JAR" ] || { echo "missing $JAR (run scripts/setup-reference.sh)" >&2; exit 2; }
mkdir -p "$TMP/classes"
trap 'rm -rf "$TMP"' EXIT

if ! javac -nowarn -encoding UTF-8 -cp "$JAR" -d "$TMP/classes" "$HERE/WebCorpus.java" > "$TMP/javac.out" 2>&1; then
  cat "$TMP/javac.out" >&2
  echo "javac failed" >&2
  exit 1
fi
grep -v '^Note:' "$TMP/javac.out" || true
java -cp "$JAR:$TMP/classes" sedona.web.WebCorpus "$DATA/corpus.txt" > "$TMP/corpus.out"
mv "$TMP/corpus.out" "$DATA/corpus.out"
echo "wrote $DATA/corpus.out ($(grep -c '^> ' "$DATA/corpus.out") cases)"

# WebUtil.main through the original sedonac launcher, in a scratch copy of the home
REF="$TMP/sedona-ref"
cp -R "$ROOT/reference/sedona" "$REF"
set +e
"$REF/bin/sedonac.sh" sedona.web.WebUtil > "$TMP/main.out" 2>&1
code=$?
set -e
{ cat "$TMP/main.out"; echo "exit $code"; } > "$TMP/webutil-main.out"
mv "$TMP/webutil-main.out" "$DATA/webutil-main.out"
echo "wrote $DATA/webutil-main.out"
