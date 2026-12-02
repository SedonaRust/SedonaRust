#!/usr/bin/env bash
# Builds the original (Java/C) Sedona framework under reference/sedona.
# It is the oracle the Rust port is checked against (see README.md).
# Needs: git, a JDK (8+), python3, gcc, and Docker for the 32-bit C VM.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REF="$ROOT/reference/sedona"
COMMIT=406b11f3816fb00db6482640f9cf3397b874b515

if [ ! -d "$REF" ]; then
  mkdir -p "$ROOT/reference"
  git clone https://github.com/linsong/sedona "$REF"
  git -C "$REF" checkout "$COMMIT"
fi
cd "$REF"

# Modern JDKs dropped -source/-target 1.6.
sed -i.bak 's/-source 1\.6/-source 8/; s/-target 1\.6/-target 8/' adm/compilejar.py
# macOS has no <endian.h>.
if ! grep -q 'machine/endian.h' src/native/vm/sedona.h; then
  python3 - <<'PY'
import re, pathlib
p = pathlib.Path("src/native/vm/sedona.h")
s = p.read_text()
s = s.replace("#include <endian.h>", "#ifdef __DARWIN__\n#include <machine/endian.h>\n#else\n#include <endian.h>\n#endif", 1)
p.write_text(s)
PY
fi

export sedona_home="$REF"
export java_home="${JAVA_HOME:-$(/usr/libexec/java_home 2>/dev/null || dirname "$(dirname "$(readlink -f "$(command -v javac)")")")}"
export PYTHONPATH="$REF/adm:$REF/adm/unix"
export PATH="$PATH:$REF/bin:$REF/adm:$REF/adm/unix"
chmod +x adm/*.py adm/unix/*.py bin/*.sh

# Jars, kits, test scode/app, and a host svm (the host svm is 64-bit and
# cannot run scode: the original VM only supports 32-bit references).
python3 adm/makedev.py -t none || true
bin/sedonac.sh scode/platUnix.xml
bin/sedonac.sh apps/platUnix.sax

# 32-bit C VM, cross-compiled and run under qemu-user inside Docker.
cat > build/Dockerfile.svm32 <<'DOCKER'
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends gcc-i686-linux-gnu libc6-dev-i386-cross qemu-user && rm -rf /var/lib/apt/lists/*
WORKDIR /sedona
DOCKER
docker build -q -t sedona-svm32 -f build/Dockerfile.svm32 build
docker run --rm -v "$REF":/sedona sedona-svm32 sh -c \
  'i686-linux-gnu-gcc -static -D__UNIX__=1 -DSOCKET_FAMILY_INET=1 -DPLAT_BUILD_VERSION=\"1.2.29\" build/temp/generic-unix/*.c -O2 -w -lm -o bin/svm32'
echo "Reference built. Run the original VM with:"
echo "  docker run --rm -v $REF:/sedona sedona-svm32 qemu-i386 bin/svm32 scode/x86-test.scode -test"
