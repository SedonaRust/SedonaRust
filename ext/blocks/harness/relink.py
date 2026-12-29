"""Copy an original kit zip for the tests: rename the kit, and rewrite its depends
for linking against the upstream kits.

usage: relink.py <in.kit> <out.kit> [--rename old=new] name=newspec ...
       (e.g. --rename <original name>=fbLib sys="sys 1.2")

--rename gives the kit its rewrite's name: the name attribute and the type
comments of manifest.xml, and every "old::" qualified name in the .ir entries
(the IR refers to its own kit's types and slots that way; it holds the kit name
nowhere else, and no string literal of the kits contains it).  name=newspec
replaces the spec of each <depend on="name ..."> line.  The .ir and manifest
entries are otherwise copied unchanged; other entries (source/, the JSVM
.class files) are dropped, as the tests do not use them.
"""
import re, sys, zipfile

args = sys.argv[1:]
rename = None
if '--rename' in args:
    i = args.index('--rename')
    rename = args[i + 1].split('=', 1)
    del args[i:i + 2]
src, dst, *maps = args
m = dict(a.split('=', 1) for a in maps)


def renamed(text):
    if rename is None:
        return text
    old, new = rename
    return re.sub(r'\b%s::' % re.escape(old), new + '::', text)


with zipfile.ZipFile(src) as zi, zipfile.ZipFile(dst, 'w', zipfile.ZIP_DEFLATED) as zo:
    for info in zi.infolist():
        n = info.filename
        if n != 'manifest.xml' and not n.endswith('.ir'):
            continue
        data = zi.read(n).decode('utf-8')
        if n == 'manifest.xml':
            def sub(mo):
                name = mo.group(1).split()[0]
                return '<depend on="%s"' % m.get(name, mo.group(1))
            data = re.sub(r'<depend on="([^"]*)"', sub, data)
            if rename is not None:
                data = re.sub(r'(\n\s*name=")%s"' % re.escape(rename[0]), r'\g<1>%s"' % rename[1], data, count=1)
        data = renamed(data)
        zo.writestr(info, data.encode('utf-8'))
