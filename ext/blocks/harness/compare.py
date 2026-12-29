"""Compare two harness transcripts.

usage: python3 -B compare.py <expected> <actual> [kit ...]

A transcript is written by run.py: for each type a header "@@ <kit>::<Type>[ T]",
one line per step and a last "!! exit=..." line with the VM's exit status.  For the given kits (all if
none) every type of the expected transcript must be in the actual one with the
same lines, the time-dependent ("T") types included, since both runs of the
Rust VM use its virtual clock.  A type either transcript skipped (the C VM run
skips the T types) is not compared.  Exit 1 on any difference.
"""
import re, sys


def parse(path):
    blocks, cur = {}, None
    for line in open(path, encoding='utf-8', errors='replace'):
        line = line.rstrip('\n')
        if line.startswith('@@ '):
            parts = line[3:].split()
            cur = parts[0]
            blocks[cur] = {'t': len(parts) > 1 and parts[1] == 'T', 'lines': []}
        elif cur is not None and (re.match(r'^\d+( |$)', line) or line.startswith('!! ')):
            blocks[cur]['lines'].append(line)
    return blocks


def names(line):
    return [tok.split('=', 1)[0] for tok in line.split(' ')]


exp, act = parse(sys.argv[1]), parse(sys.argv[2])
kits = set(sys.argv[3:])
bad = checked = timed = skipped = 0
for q, b in exp.items():
    if kits and q.split('::')[0] not in kits:
        continue
    checked += 1
    a = act.get(q)
    if a is None:
        print('MISSING %s' % q); bad += 1; continue
    el, al = b['lines'], a['lines']
    if '!! skipped' in el or '!! skipped' in al:
        skipped += 1
        continue
    if b['t']:
        timed += 1
    if el != al:
        bad += 1
        print('DIFF %s' % q)
        for i, (x, y) in enumerate(zip(el, al)):
            if x != y:
                xs, ys = x.split(' '), y.split(' ')
                d = [(p, r) for p, r in zip(xs, ys) if p != r]
                print('  step %d: %s' % (i, '  '.join('%s -> %s' % (p, r.split('=', 1)[-1]) for p, r in d[:6])))
                break
        if len(el) != len(al):
            print('  %d vs %d lines' % (len(el), len(al)))
if not exp:
    print('expected transcript has no types'); bad += 1
print('%d types checked (%d time-dependent, %d skipped)' % (checked - skipped, timed, skipped))
print('%d differ' % bad)
sys.exit(1 if bad else 0)
