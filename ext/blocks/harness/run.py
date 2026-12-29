"""Run every harness test in its own VM process and write a transcript.

usage: python3 -B run.py rust <svm> <scode> <types.txt> <out>
       python3 -B run.py c <svm32> <scode> <types.txt> <out>

The Rust VM runs with its virtual clock (SVM_VIRTUAL_CLOCK=1), so the output of
the time-dependent ("T") types is deterministic.  The C VM has no virtual clock:
its run skips the T types (their tests would really sleep), recording
"!! skipped".

<types.txt> is written by gen_harness.py ("<kit>::<Type>[ T]" per line).  Each
type runs as `svm <scode> -utest ::T_<kit>_<Type>.test`, so a VM error (divide by
zero, null pointer...) ends only that type's test.  The transcript holds, per
type:

    @@ <kit>::<Type>[ T]
    <step lines printed by the test>
    !! exit=<status> <the VM's ERROR line, if any>

For the C VM (the original svm32, 32-bit) all types run in one container of the
sedona-svm32 docker image under qemu-i386.
"""
import os, re, subprocess, sys

vm, svm, scode, types_txt, out = sys.argv[1:6]
types = [l.rstrip('\n') for l in open(types_txt) if l.strip()]


def test_arg(entry):
    q = entry.split()[0]
    kit, t = q.split('::')
    return '::T_%s_%s.test' % (kit, t)


def block(entry, text, status):
    lines = ['@@ ' + entry]
    err = ''
    for l in text.splitlines():
        if re.match(r'^\d+( |$)', l):
            lines.append(l)
        elif l.startswith('ERROR') and not err:
            err = ' ' + l.strip()
        elif l.strip().startswith('method:') and err and 'method' not in err:
            err += ' ' + l.strip()
    # the C VM dies of SIGFPE on an integer divide by zero; the Rust VM stops
    # with this error instead (crates/svm, a documented deviation)
    if status == 136 or (status == 104 and 'Divide by zero' in err):
        lines.append('!! divide-by-zero')
    else:
        lines.append('!! exit=%d%s' % (status, err))
    return '\n'.join(lines) + '\n'


res = []
if vm == 'rust':
    d = os.path.dirname(os.path.abspath(scode))
    env = dict(os.environ, SVM_VIRTUAL_CLOCK='1')
    for e in types:
        try:
            p = subprocess.run([svm, os.path.abspath(scode), '-utest', test_arg(e)], cwd=d, env=env,
                               stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
            res.append(block(e, p.stdout.decode('utf-8', 'replace'), p.returncode))
        except subprocess.TimeoutExpired as x:
            res.append(block(e, (x.stdout or b'').decode('utf-8', 'replace'), -999))
else:
    loop = ''.join('echo "##BEGIN %d"; qemu-i386 /opt/svm32 /scode/%s -utest "%s"; echo "##EXIT $?"; '
                   % (i, os.path.basename(scode), test_arg(e)) for i, e in enumerate(types)
                   if not e.endswith(' T'))
    p = subprocess.run(['docker', 'run', '--rm', '--init',
                        '-v', os.path.dirname(os.path.abspath(scode)) + ':/scode:ro',
                        '-v', os.path.abspath(svm) + ':/opt/svm32:ro',
                        'sedona-svm32', 'sh', '-c', loop],
                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    text = p.stdout.decode('utf-8', 'replace')
    parts = re.split(r'^##BEGIN (\d+)\n', text, flags=re.M)
    got = {}
    for i in range(1, len(parts) - 1, 2):
        body = parts[i + 1]
        m = re.search(r'^##EXIT (\d+)$', body, re.M)
        got[int(parts[i])] = (body[:m.start()] if m else body, int(m.group(1)) if m else -998)
    for i, e in enumerate(types):
        if e.endswith(' T'):
            res.append('@@ %s\n!! skipped\n' % e)
            continue
        body, st = got.get(i, ('', -997))
        res.append(block(e, body, st))
with open(out, 'w') as f:
    f.writelines(res)
