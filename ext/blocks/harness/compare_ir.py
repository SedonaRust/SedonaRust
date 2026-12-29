"""Compare the IR of an original the vendor kit with the IR of its rewrite.

usage: python3 -B compare_ir.py <original.kit> <rewritten.kit>

<original.kit> is the relinked copy (harness/relink.py --rename), whose IR
already uses the rewrite's kit name.

Every .ir entry of the original must be in the rewrite, and no other: the
rewrite compiled from Sedona source by sedonac must give the original's IR text
exactly, except that the members of the vendor's sys fork that the upstream sys
lacks are called in fbSys instead (same arguments, same stack effect):

    sys::Sys.nullInt / isIntValid / isFloatValid / isDoubleValid
        -> fbSys::FbSys.<same name>
    sys::Buf.concat -> fbSys::FbSys.bufConcat
    sys::Str.concat -> fbSys::FbSys.strConcat

One more normalisation: the facet lines of one declaration (the run of "@..."
lines above a class or slot) are compared as a set, not in order.  sedonac
keeps facets in a Java HashMap and writes them in its iteration order; the
2023 builds of the originals were compiled on Java 7, whose HashMap orders keys
differently from Java 8's, which our sedonac follows (as upstream does).  No
source order reproduces the Java 7 order, and the order has no effect: facets
are not in the scode image, only in the IR and the manifest.

Identical IR means identical behaviour on the same sys, which the harness
transcripts (compare.py) then check on the VM.  Prints a diff of the first
differing entries and exits 1 on any difference.
"""
import difflib, re, sys, zipfile

MAP = [
    (r'\bsys::Sys\.(nullInt|isIntValid|isFloatValid|isDoubleValid)\b', r'fbSys::FbSys.\1'),
    (r'\bsys::Buf\.concat\b', 'fbSys::FbSys.bufConcat'),
    (r'\bsys::Str\.concat\b', 'fbSys::FbSys.strConcat'),
]


def sort_facets(text):
    """Sort each run of consecutive facet lines ("@name=..." / "@name")."""
    out, run = [], []
    for line in text.split('\n'):
        if line.lstrip().startswith('@'):
            run.append(line)
            continue
        out.extend(sorted(run)); run = []
        out.append(line)
    out.extend(sorted(run))
    return '\n'.join(out)


def irs(path):
    with zipfile.ZipFile(path) as z:
        return {n: z.read(n).decode('utf-8') for n in z.namelist() if n.endswith('.ir')}


orig, new = irs(sys.argv[1]), irs(sys.argv[2])
bad = reordered = 0
diffs = []
for n in sorted(set(orig) | set(new)):
    if n not in new:
        print('MISSING in rewrite: %s' % n); bad += 1; continue
    if n not in orig:
        print('EXTRA in rewrite: %s' % n); bad += 1; continue
    a = orig[n]
    for pat, rep in MAP:
        a = re.sub(pat, rep, a)
    if a != new[n]:
        reordered += 1
    a, b = sort_facets(a), sort_facets(new[n])
    if a == b:
        continue
    if a != b:
        bad += 1
        diffs.append(n)
        if bad <= 3:
            print('DIFF %s' % n)
            d = list(difflib.unified_diff(a.splitlines(), b.splitlines(), 'original', 'rewrite', n=2, lineterm=''))
            print('\n'.join(d[:80]))
            if len(d) > 80:
                print('... (%d more diff lines)' % (len(d) - 80))
        else:
            print('DIFF %s' % n)
same = len([n for n in orig if n in new]) - len([n for n in diffs])
print('%d of %d IR files identical (%d of them with facets in another order)' % (same, len(orig), reordered - len(diffs)))
sys.exit(1 if bad else 0)
