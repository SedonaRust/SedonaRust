"""Generate a harness test kit from the manifests of a set of kits.

(The per-type headers and the exit status are added by run.py, which runs each
type's test in its own VM process.)

usage: python3 -B gen_harness.py <out dir> <harness kit name> <kit file>...

For every concrete component type of the given kits the harness has one test
class.  Its test calls loaded() and start() (as App does), then drives the type's writable properties through STEPS steps with
values chosen deterministically from the step and slot number (defaults, small
and large numbers, negatives, NaN, infinity), calls an action now and then,
calls execute(), and prints every property after each step:

    <step> <slot>=<value> ...

"T" marks a type whose code reads Sys.ticks (directly, through a base class or
through a call).  Its test calls Sys.sleep(H.dt(k)) before each step; run with
the Rust VM's virtual clock (SVM_VIRTUAL_CLOCK set) that advances the clock
without waiting, so the output is deterministic.  The harness is the same
whether the kits are the original IR kits or the rewritten source kits;
scripts/blocks-test.sh runs it against both and compares the transcripts.

Only the manifests and the IR of the kits are read; nothing is written outside
<out dir>.
"""
import os, re, sys, zipfile
import xml.etree.ElementTree as ET

STEPS = 30
# types whose execute() or actions act on the whole VM (restart, reboot, save)
SKIP = {'rebootApp', 'restrtApp', 'SaveApp'}


def load_kit(path):
    with zipfile.ZipFile(path) as z:
        man = ET.fromstring(z.read('manifest.xml'))
        irs = {n: z.read(n).decode('utf-8', 'replace') for n in z.namelist() if n.endswith('.ir')}
    return man, irs


def facets(el):
    out = {}
    f = el.find('facets')
    if f is not None:
        for x in f:
            out[x.get('name')] = (x.tag, x.get('val'))
    return out


def ticks_types(kits):
    """Qualified names of classes whose code reaches Sys.ticks."""
    body, calls, base = {}, {}, {}
    for kname, (man, irs) in kits.items():
        for n, text in irs.items():
            if n.startswith('test/'):
                continue
            m = re.search(r'^\s*(?:[a-z]+ )*class (\w+)(?: extends ([\w:]+))?', text, re.M)
            if not m:
                continue
            q = kname + '::' + m.group(1)
            body[q] = 'sys::Sys.ticks' in text
            calls[q] = set(re.findall(r'(\w+::\w+)\.\w+', text))
            base[q] = m.group(2)
    tainted = {q for q, t in body.items() if t}
    changed = True
    while changed:
        changed = False
        for q in body:
            if q in tainted:
                continue
            if base[q] in tainted or calls[q] & tainted:
                tainted.add(q)
                changed = True
    return tainted


def is_component(q, types):
    seen = set()
    while q and q not in seen:
        seen.add(q)
        if q == 'sys::Component':
            return True
        t = types.get(q)
        if t is None:
            return False
        q = t.get('base')
    return False


def num_range(fac, lo, hi):
    if 'range' in fac:
        n = len([x for x in fac['range'][1].split(',')])
        return 0, max(0, n - 1)
    a = int(float(fac['min'][1])) if 'min' in fac and fac['min'][0] in ('int', 'float') else lo
    b = int(float(fac['max'][1])) if 'max' in fac and fac['max'][0] in ('int', 'float') else hi
    return max(a, lo), min(b, hi)


def lit(t, v):
    if t == 'float':
        if v in ('nan', 'null'): return 'H.fnan()'
        return repr(float(v)) + 'f'
    if t == 'double':
        if v in ('nan', 'null'): return 'H.dnan()'
        return repr(float(v)) + 'd'
    if t == 'long':
        return str(int(v)) + 'L'
    if t == 'bool':
        return 'true' if v == 'true' else 'false'
    return str(int(v))


def default(slot):
    t = slot.get('type')
    d = slot.get('default')
    if t == 'bool':
        return 'true' if d == 'true' else 'false'
    if t in ('byte', 'short', 'int'):
        try: return str(int(d))
        except (TypeError, ValueError): return '0'
    if t == 'long':
        try: return str(int(d)) + 'L'
        except (TypeError, ValueError): return '0L'
    if t in ('float', 'double'):
        if d is None: return '0.0f' if t == 'float' else '0.0d'
        if d in ('nan', 'null'): return 'H.fnan()' if t == 'float' else 'H.dnan()'
        try: return lit(t, d)
        except ValueError: return '0.0f' if t == 'float' else '0.0d'
    return None


def value_expr(slot, j):
    t = slot.get('type')
    fac = facets(slot)
    cfg = 'c' in (slot.get('flags') or '') or 'config' in fac
    d = default(slot)
    c = 'true' if cfg else 'false'
    if t == 'bool':
        return 'H.b(k, %d, %s, %s)' % (j, d, c)
    if t in ('byte', 'short', 'int'):
        lo, hi = {'byte': (0, 255), 'short': (-32768, 32767), 'int': (-2147483648, 2147483647)}[t]
        lo, hi = num_range(fac, lo, hi)
        # -2147483648 as a literal trips a sedonac bug (it writes "--2147483648"
        # to the IR, as the original Java compiler does): use the defines
        los = 'Sys.minInt' if lo == -2147483648 else str(lo)
        his = 'Sys.maxInt' if hi == 2147483647 else str(hi)
        return 'H.i(k, %d, %s, %s, %s, %s)' % (j, d, c, los, his)
    if t == 'long':
        return 'H.l(k, %d, %s, %s)' % (j, d, c)
    if t == 'float':
        return 'H.f(k, %d, %s, %s)' % (j, d, c)
    if t == 'double':
        return 'H.d(k, %d, %s, %s)' % (j, d, c)
    return None


def print_expr(slot):
    t = slot.get('type')
    n = slot.get('name')
    if t == 'bool': return 'Sys.out.printBool(c.%s)' % n
    if t in ('byte', 'short', 'int'): return 'Sys.out.printInt(c.%s)' % n
    if t == 'long': return 'Sys.out.printLong(c.%s)' % n
    if t == 'float': return 'H.pf(c.%s)' % n
    if t == 'double': return 'H.pd(c.%s)' % n
    if t == 'sys::Buf':
        return 'H.pstr(c.%s)' % n if 'asStr' in facets(slot) else 'H.pbuf(c.%s)' % n
    return None


HELPER = r'''//
// Generated by ext/blocks/harness/gen_harness.py.  Do not edit.
//

**
** H: value pools and printing for the generated tests.
**
class H
{
  static float fnan() { return Sys.bitsToFloat(0x7fc00000) }

  ** Time to let pass before step k of a time-dependent type.
  static long dt(int k)
  {
    switch ((k * 7 + 3) % 13)
    {
      case 0: return 0L
      case 1: return 10ms
      case 2: return 100ms
      case 3: return 250ms
      case 4: return 1sec
      case 5: return 2sec
      case 6: return 5sec
      case 7: return 30sec
      case 8: return 60sec
      case 9: return 10min
      case 10: return 1hr
      case 11: return 500ms
    }
    return 3sec
  }
  static double dnan() { return Sys.bitsToDouble(0x7ff8000000000000L) }

  ** Mix the step and the slot number into a pool index.
  static int mix(int k, int j)
  {
    int h = k * 31 + j * 17 + (k * j) % 7 + (k / 3) * 5
    if (h < 0) h = -h
    return h
  }

  static bool b(int k, int j, bool d, bool cfg)
  {
    if (cfg && k % 5 != 4) return d
    int h = mix(k, j)
    if (h % 3 == 0) return d
    return (h / 3) % 2 == 0
  }

  static int i(int k, int j, int d, bool cfg, int lo, int hi)
  {
    int v = d
    if (cfg)
    {
      // config ints are often periods, sizes or divisors: keep them positive
      if (k % 5 == 4)
      {
        switch (mix(k, j) % 6)
        {
          case 1: v = 1; break
          case 2: v = 2; break
          case 3: v = 3; break
          case 4: v = 5; break
          case 5: v = 10; break
        }
      }
    }
    else
    {
      int h = mix(k, j)
      switch (h % 12)
      {
        case 0: v = d; break
        case 1: v = 0; break
        case 2: v = 1; break
        case 3: v = 2; break
        case 4: v = 3; break
        case 5: v = -1; break
        case 6: v = 4; break
        case 7: v = 5; break
        case 8: v = 10; break
        case 9: v = 100; break
        case 10: v = 7; break
        default: v = d + 1; break
      }
    }
    if (v < lo) v = lo
    if (v > hi) v = hi
    return v
  }

  static long l(int k, int j, long d, bool cfg)
  {
    if (cfg && k % 5 != 4) return d
    int h = mix(k, j)
    switch (h % 6)
    {
      case 0: return d
      case 1: return 0L
      case 2: return 1000L
      case 3: return -1L
      case 4: return 86400000L
    }
    return 123456789012L
  }

  static float f(int k, int j, float d, bool cfg)
  {
    if (cfg && k % 5 != 4) return d
    int h = mix(k, j)
    switch (h % 20)
    {
      case 0: return d
      case 1: return 0.0f
      case 2: return 1.0f
      case 3: return -1.0f
      case 4: return 0.5f
      case 5: return 2.5f
      case 6: return -3.75f
      case 7: return 10.0f
      case 8: return 50.0f
      case 9: return 100.0f
      case 10: return -100.0f
      case 11: return 1000.0f
      case 12: return 1000000.0f
      case 13: return fnan()
      case 14: return 25.5f
      case 15: return 72.3f
      case 16: return 0.001f
      case 17: return -0.001f
      case 18: return 99.99f
    }
    return d + 1.0f
  }

  static double d(int k, int j, double dv, bool cfg)
  {
    if (cfg && k % 5 != 4) return dv
    int h = mix(k, j)
    switch (h % 8)
    {
      case 0: return dv
      case 1: return 0.0d
      case 2: return 1.0d
      case 3: return -1.5d
      case 4: return 123456.789d
      case 5: return dnan()
      case 6: return 0.25d
    }
    return dv + 1.0d
  }

  static void pf(float x) { Sys.out.print(Sys.hexStr(Sys.floatToBits(x))).print(":").printFloat(x) }
  static void pd(double x) { Sys.out.print(Sys.longHexStr(Sys.doubleToBits(x))).print(":").printDouble(x) }

  static void pbuf(Buf b)
  {
    Sys.out.printInt(b.size).print("[")
    for (int i = 0; i < b.size; ++i)
    {
      if (i > 0) Sys.out.print(",")
      Sys.out.print(Sys.hexStr(b.bytes[i] & 0xff))
    }
    Sys.out.print("]")
  }

  static void pstr(Buf b)
  {
    Sys.out.print("\"")
    for (int i = 0; i < b.size && i < b.bytesLen; ++i)
    {
      int ch = b.bytes[i] & 0xff
      if (ch == 0) break
      if (ch < 0x20 || ch > 0x7e) Sys.out.print("\\x").print(Sys.hexStr(ch))
      else Sys.out.writeChar(ch)
    }
    Sys.out.print("\"")
  }
}
'''


def main():
    out, harness, paths = sys.argv[1], sys.argv[2], sys.argv[3:]
    kits = {}
    versions = {}
    for p in paths:
        man, irs = load_kit(p)
        kits[man.get('name')] = (man, irs)
        versions[man.get('name')] = man.get('version')
    types = {}
    for kname, (man, _) in kits.items():
        for t in man.findall('type'):
            types[kname + '::' + t.get('name')] = t
    tainted = ticks_types(kits)

    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, 'H.sedona'), 'w') as f:
        f.write(HELPER)

    listing = []
    for kname in sorted(kits):
        man, _ = kits[kname]
        src = ['//', '// Generated by ext/blocks/harness/gen_harness.py.  Do not edit.', '//', '']
        for t in man.findall('type'):
            q = kname + '::' + t.get('name')
            if 'a' in (t.get('flags') or '') or not is_component(q, types) or t.get('name') in SKIP:
                continue
            # slots of the whole inheritance chain, base first
            chain, b = [], q
            while b and b != 'sys::Component' and b in types:
                chain.append(types[b])
                b = types[b].get('base')
            slots = [s for tt in reversed(chain) for s in tt.findall('slot')]
            props = [s for s in slots if 'a' not in (s.get('flags') or '')]
            acts = [s for s in slots if 'a' in (s.get('flags') or '')]
            mark = ' T' if q in tainted else ''
            cls = 'T_%s_%s' % (kname, t.get('name'))
            listing.append(q + mark)
            src.append('class %s extends Test' % cls)
            src.append('{')
            src.append('  static inline %s c' % q)
            src.append('')
            src.append('  static void test()')
            src.append('  {')
            src.append('    Sys.out.nl()')
            # what App does for a component of a running app before its first scan
            src.append('    c.loaded()')
            src.append('    c.start()')
            src.append('    for (int k = 0; k < %d; ++k)' % STEPS)
            src.append('    {')
            for j, s in enumerate(props):
                if 'readonly' in facets(s):
                    continue
                e = value_expr(s, j)
                if e is not None:
                    src.append('      c.%s := %s' % (s.get('name'), e))
            for j, s in enumerate(acts):
                at = s.get('type')
                n = s.get('name')
                call = 'c.%s()' % n if at == 'void' else None
                if at != 'void':
                    e = value_expr(s, 100 + j)
                    if e is None:
                        continue
                    call = 'c.%s(%s)' % (n, e)
                src.append('      if ((k + %d) %% 7 == 6) %s' % (j, call))
            if mark:
                # time-dependent: the run uses the VM's virtual clock
                # (SVM_VIRTUAL_CLOCK), which only Sys.sleep advances
                src.append('      Sys.sleep(H.dt(k))')
            src.append('      c.execute()')
            src.append('      Sys.out.printInt(k)')
            for s in props:
                pe = print_expr(s)
                if pe is not None:
                    src.append('      Sys.out.print(" %s=")' % s.get('name'))
                    src.append('      ' + pe)
            src.append('      Sys.out.nl()')
            src.append('    }')
            src.append('  }')
            src.append('}')
            src.append('')
        with open(os.path.join(out, 'Gen_%s.sedona' % kname), 'w') as f:
            f.write('\n'.join(src))

    depends = '\n'.join('  <depend on="%s %s" />' % (k, versions[k]) for k in sorted(kits))
    with open(os.path.join(out, 'kit.xml'), 'w') as f:
        f.write('''<!-- Generated by ext/blocks/harness/gen_harness.py.  Do not edit. -->
<sedonaKit
 name = "%s"
 vendor = "Community"
 description = "Differential test harness for the original kits"
 includeSource = "false"
 doc = "false"
>
  <depend on="sys 1.2+" />
  <depend on="datetime 1.2+" />
  <depend on="datetimeStd 1.2+" />
  <depend on="fbSys 1.2+" />
%s
  <source dir="." testonly="true" />
</sedonaKit>
''' % (harness, depends))
    with open(os.path.join(out, 'types.txt'), 'w') as f:
        f.write('\n'.join(listing) + '\n')
    print('%d types (%d time-dependent)' % (len(listing), sum(1 for x in listing if x.endswith(' T'))))


if __name__ == '__main__':
    main()
