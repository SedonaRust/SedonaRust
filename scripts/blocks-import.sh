#!/usr/bin/env bash
# Copy the original kits listed in ext/blocks/kits.txt from the vendor's
# programming tool into ext/blocks/original/.
#
# Usage: scripts/blocks-import.sh <path to the tool's SedonaDataFolders>
#
# Each kit is found by its sha256 among the tool's *.kit files and copied as
# ext/blocks/original/<name>/<name>-<checksum>-<version>.kit, or under
# original/ref/ for the "ref" lines.  The file inside is unchanged.  The kits
# are the vendor's: *.kit is git-ignored, so they stay out of the repository.
# The rewritten kits (ext/blocks/kits) only need them for scripts/blocks-test.sh.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="${1:?usage: $0 <path to SedonaDataFolders of the tool>}"
DEST="$ROOT/ext/blocks/original"
[ -d "$SRC" ] || { echo "not a directory: $SRC" >&2; exit 1; }

# sha256 of every kit file of the tool
INDEX="$(mktemp "${TMPDIR:-/tmp}/blocks-import.XXXXXX")"
trap 'rm -f "$INDEX"' EXIT
find "$SRC" -type f -name '*.kit' -print0 | xargs -0 shasum -a 256 > "$INDEX"

mkdir -p "$DEST"
n=0
while read -r name cv sha kind; do
  case "$name" in ''|'#'*) continue ;; esac
  f="$(awk -v s="$sha" '$1 == s { sub(/^[0-9a-f]+  /, ""); print; exit }' "$INDEX")"
  [ -n "$f" ] || { echo "no kit with sha256 $sha (for $name $cv) under $SRC" >&2; exit 1; }
  d="$DEST/$name"
  [ "${kind:-}" = ref ] && d="$DEST/ref/$name"
  mkdir -p "$d"
  cp "$f" "$d/$name-$cv.kit"
  n=$((n + 1))
done < "$ROOT/ext/blocks/kits.txt"
echo "copied $n kits to $DEST"
