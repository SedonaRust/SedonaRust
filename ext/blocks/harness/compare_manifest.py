"""Compare the manifest.xml of an original kit and of its rewrite.

usage: python3 -B compare_manifest.py <original.kit> <rewritten.kit>

The original is the relinked copy (harness/relink.py --rename), which has the
rewrite's kit name.  They must be equal except buildHost, buildTime, vendor and
description (the rewrites have their own), the <depend> lines (the rewrite
links against the upstream sys and fbSys), the checksum, which sedonac
computes over the depends too, and sizeof: the vendor's fork's sys::Component is
bigger than the upstream one, so every type of a kit is smaller by the same
number of bytes (28 for sys 2.0.0.x).  The sizeof differences must all be that
one number; the field layout itself is checked by compare_ir.py.  The entries
of each <facets> element are compared as a set, for the reason given in
compare_ir.py (Java 7 vs Java 8 HashMap order).  Exit 1 and
print a diff otherwise.
"""
import difflib, re, sys, zipfile


SIZEOF = re.compile(r' sizeof="(\d+)"')


def lines(path):
    with zipfile.ZipFile(path) as z:
        text = z.read('manifest.xml').decode('utf-8')
    out, sizes = [], []
    facets = None
    for l in text.splitlines():
        if facets is not None:
            if l.strip() == '</facets>':
                out.extend(sorted(facets)); facets = None
                out.append(l)
            else:
                facets.append(l)
            continue
        if l.strip() == '<facets>':
            facets = []
            out.append(l)
            continue
        if re.match(r'\s*(buildHost|buildTime|checksum|vendor|description)=', l) or re.match(r'\s*<depend on=', l):
            continue
        m = SIZEOF.search(l)
        if m:
            sizes.append(int(m.group(1)))
            l = SIZEOF.sub(' sizeof="*"', l)
        out.append(l)
    return out, sizes


(a, sa), (b, sb) = lines(sys.argv[1]), lines(sys.argv[2])
deltas = sorted(set(x - y for x, y in zip(sa, sb)))
if len(sa) == len(sb) and len(deltas) > 1:
    print('sizeof differences are not one constant: %s' % deltas)
    sys.exit(1)
if deltas:
    print('sizeof: every type %d bytes smaller (the sys::Component size difference)' % deltas[0])
if a != b:
    sys.stdout.writelines(difflib.unified_diff([x + '\n' for x in a], [x + '\n' for x in b], 'original', 'rewrite', n=1))
    sys.exit(1)
