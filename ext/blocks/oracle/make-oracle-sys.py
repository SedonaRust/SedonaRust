"""Write the oracle sys kit source: upstream src/kits/sys plus the vendor's additions.

usage: python3 -B make-oracle-sys.py <repo root> <dest dir>

The original kits call five members that only the vendor's fork of sys has
(Sys.nullInt, Sys.isIntValid, Sys.isFloatValid, Buf.concat, Str.concat).  To run
those kits unchanged on the upstream sys, the oracle home builds sys from a copy
of src/kits/sys with sys-additions/<Class>.part inserted before the closing brace
of each class.  Nothing in src/kits is modified.
"""
import os, shutil, sys

root, dest = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(__file__))
if os.path.exists(dest):
    shutil.rmtree(dest)
shutil.copytree(os.path.join(root, 'src', 'kits', 'sys'), dest)
for cls in ('Sys', 'Buf', 'Str'):
    path = os.path.join(dest, cls + '.sedona')
    with open(path, encoding='utf-8') as f:
        text = f.read()
    part = open(os.path.join(here, 'sys-additions', cls + '.part'), encoding='utf-8').read()
    # the class body ends at the last line that is exactly "}" at column 0 before
    # any following top-level declaration; Sys.sedona holds more than one class
    lines = text.split('\n')
    start = next(i for i, l in enumerate(lines) if l.startswith(('class ' + cls, 'final class ' + cls, 'const class ' + cls)))
    end = next(i for i in range(start, len(lines)) if lines[i].rstrip() == '}')
    lines[end:end] = part.rstrip('\n').split('\n')
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines))
