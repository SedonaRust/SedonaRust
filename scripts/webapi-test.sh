#!/usr/bin/env bash
# Tests of the webApi kit (ext/kits/webApi) on the Rust VM and the original C VM.
#
#   1. builds, in a scratch Sedona home under $TMPDIR (nothing is written to the
#      repo): the upstream kits (src/kits/dir.xml), the webApi kit, the image
#      ext/scode/webApiDemo.xml and the app ext/apps/webApiDemo.sax (with its web
#      port changed to a free one);
#   2. runs the unit tests, `svm webApiDemo.scode -utest webApi`, on each VM;
#   3. runs the demo app on each VM and sends it the HTTP checks below (python3,
#      stdlib only), asserting status, headers and JSON of every response;
#   4. when both VMs ran, asserts that they gave byte-identical responses to every
#      request.
#
# Usage: scripts/webapi-test.sh [both|rust|c]     (default both; or VM=rust ...)
#        SEDONAC=... SVM=...    use these binaries (default target/release/*,
#                               built with cargo if missing)
#        WEBAPI_PORT=18080      first web port to try (the next 19 are tried too)
#        KEEP=1                 keep the scratch directory
#
# The C VM is reference/sedona/bin/svm32 run with qemu-i386 in the docker image
# sedona-svm32 (see CLAUDE.md).  The app binds UDP 1876 (SOX) as well as the web
# port, so each run holds the machine-wide VM lock (scripts/vm-lock.sh) in a
# subshell; do not call this script from a shell that holds the lock.  The checks
# take about 15 s per VM, most of it in the waits of the rate limit and login
# lockout tests.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WHICH="${1:-${VM:-both}}"
case "$WHICH" in both|rust|c) ;; *) echo "usage: $0 [both|rust|c]" >&2; exit 2 ;; esac

SEDONAC="${SEDONAC:-$ROOT/target/release/sedonac}"
SVM="${SVM:-$ROOT/target/release/svm}"
SVM32="$ROOT/reference/sedona/bin/svm32"
for b in "$SEDONAC" "$SVM"; do
  if [ ! -x "$b" ]; then
    cargo build --release --manifest-path "$ROOT/Cargo.toml" -p sedonac -p sedona-vm || exit 1
    break
  fi
done

WORK="$(mktemp -d "${TMPDIR:-/tmp}/webapi-test.XXXXXX")"
VMPID=""
CONTAINER=""
cleanup() {
  [ -n "$VMPID" ] && { kill "$VMPID" 2>/dev/null; wait "$VMPID" 2>/dev/null; }
  [ -n "$CONTAINER" ] && docker rm -f "$CONTAINER" >/dev/null 2>&1
  if [ -z "${KEEP:-}" ]; then rm -rf "$WORK"; else echo "kept $WORK"; fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

FAILED=0
fail() { echo "FAIL: $*"; FAILED=1; }

# ---------------------------------------------------------------- build

port_free() {
  ! lsof -nP -iTCP:"$1" -sTCP:LISTEN >/dev/null 2>&1 &&
  ! python3 -B -c 'import socket,sys; s=socket.socket(); s.settimeout(0.3); sys.exit(0 if s.connect_ex(("127.0.0.1", int(sys.argv[1]))) == 0 else 1)' "$1"
}
PORT=""
BASE="${WEBAPI_PORT:-18080}"
for p in $(seq "$BASE" $((BASE + 19))); do
  if port_free "$p"; then PORT=$p; break; fi
done
[ -n "$PORT" ] || { echo "no free web port in $BASE..$((BASE + 19))"; exit 1; }
echo "== scratch home $WORK, web port $PORT"

export SEDONA_HOME="$WORK/home"
mkdir -p "$SEDONA_HOME/scode" "$SEDONA_HOME/apps"
cp -R "$ROOT/lib" "$SEDONA_HOME/"
build() {  # sedonac <input>, quiet unless it fails or warns
  local out
  out="$(cd "$SEDONA_HOME" && "$SEDONAC" "$@" 2>&1)"
  if ! printf '%s\n' "$out" | grep -q '^\*\*\* Success! \*\*\*'; then
    printf '%s\n' "$out"; echo "FAIL: sedonac $*"; exit 1
  fi
  if printf '%s\n' "$out" | grep -q 'WARNING'; then
    printf '%s\n' "$out" | grep WARNING; echo "FAIL: sedonac $* has warnings"; exit 1
  fi
}
build "$ROOT/src/kits/dir.xml"
build "$ROOT/ext/kits/webApi/kit.xml"
cp "$ROOT/ext/scode/webApiDemo.xml" "$SEDONA_HOME/scode/"
build scode/webApiDemo.xml
sed "s/<prop name=\"port\" val=\"18080\"\/>/<prop name=\"port\" val=\"$PORT\"\/>/" \
  "$ROOT/ext/apps/webApiDemo.sax" > "$SEDONA_HOME/apps/webApiDemo.sax"
grep -q "val=\"$PORT\"" "$SEDONA_HOME/apps/webApiDemo.sax" || { echo "FAIL: port not set in the app"; exit 1; }
build apps/webApiDemo.sax
echo "== built kits, scode/webApiDemo.scode and apps/webApiDemo.sab"

VMS=""
case "$WHICH" in both) VMS="rust c" ;; *) VMS="$WHICH" ;; esac
if [[ " $VMS " == *" c "* ]]; then
  docker image inspect sedona-svm32 >/dev/null 2>&1 || { echo "FAIL: docker image sedona-svm32 missing"; exit 1; }
  [ -f "$SVM32" ] || { echo "FAIL: $SVM32 missing (scripts/setup-reference.sh)"; exit 1; }
fi

# docker run arguments for the C VM; the working directory is mounted at /w
c_vm() {  # c_vm <dir> <name> [docker args] -- <svm args>
  local dir="$1" name="$2"; shift 2
  local dargs=()
  while [ "$1" != "--" ]; do dargs+=("$1"); shift; done; shift
  docker run --rm --init --name "$name" ${dargs[@]+"${dargs[@]}"} \
    -v "$dir":/w -v "$SEDONA_HOME/scode":/scode:ro -v "$SVM32":/opt/svm32:ro -w /w \
    sedona-svm32 qemu-i386 /opt/svm32 "$@"
}

# ---------------------------------------------------------------- unit tests

for vm in $VMS; do
  log="$WORK/utest-$vm.out"
  if [ "$vm" = rust ]; then
    (cd "$SEDONA_HOME" && "$SVM" scode/webApiDemo.scode -utest webApi) > "$log" 2>&1
    rc=$?
  else
    CONTAINER="webapi-utest-$$"
    c_vm "$SEDONA_HOME" "$CONTAINER" -- /scode/webApiDemo.scode -utest webApi > "$log" 2>&1
    rc=$?
    CONTAINER=""
  fi
  ok=$(sed -n 's/^Assert Successes *= *//p' "$log")
  bad=$(sed -n 's/^Assert Failures *= *//p' "$log")
  tests=$(grep -c '^-- svm test webApi::' "$log")
  if [ $rc -eq 0 ] && [ "$bad" = 0 ] && grep -q 'All svm tests passed' "$log"; then
    echo "== unit tests on $vm VM: $tests tests, $ok asserts passed, $bad failed"
  else
    cat "$log"; fail "unit tests on $vm VM (exit $rc)"
  fi
done

# ---------------------------------------------------------------- HTTP checks

cat > "$WORK/checks.py" <<'PYEOF'
# HTTP checks of the webApi demo app; argv: port transcript-file
import base64, hashlib, json, socket, sys, time

PORT = int(sys.argv[1])
TRANSCRIPT = open(sys.argv[2], "wb")
ADMIN, OPER, VIEWER = "admin:admin123", "oper:oper123", "viewer:view123"
CREDS = ["dyks0yAxrXfvFZ7G5BN0+ZUcGCE=", "3ypljlILLmVrA/75DuFlvAmLVWY=", "aSYYV3HhCe7oPH1lATG0I7ZEuL8="]
failures = 0
checks = 0

class Res:
    pass

def http(method, path, auth=None, raw_auth=None, headers=(), label=None):
    """Send one request (empty body) and return the parsed response."""
    lines = ["%s %s HTTP/1.0" % (method, path), "Host: 127.0.0.1"]
    if auth is not None:
        lines.append("Authorization: Basic " + base64.b64encode(auth.encode()).decode())
    if raw_auth is not None:
        lines.append(raw_auth)
    lines.extend(headers)
    if method == "POST":
        lines.append("Content-Length: 0")
    data = ("\r\n".join(lines) + "\r\n\r\n").encode()
    s = socket.create_connection(("127.0.0.1", PORT), timeout=30)
    s.sendall(data)
    chunks = []
    while True:
        b = s.recv(65536)
        if not b:
            break
        chunks.append(b)
    s.close()
    raw = b"".join(chunks)
    TRANSCRIPT.write(b"### %s %s\n" % (method.encode(), (label or path).encode()) + raw + b"\n")
    r = Res()
    r.raw = raw
    head, _, r.body = raw.partition(b"\r\n\r\n")
    hl = head.decode("latin-1").split("\r\n")
    r.status_line = hl[0]
    r.status = int(hl[0].split(" ")[1]) if len(hl[0].split(" ")) > 1 else 0
    r.headers = {}
    for h in hl[1:]:
        k, _, v = h.partition(":")
        r.headers[k.strip().lower()] = v.strip()
    r.json = None
    if r.headers.get("content-type") == "application/json":
        try:
            r.json = json.loads(r.body.decode("ascii"), parse_constant=reject_constant)
        except Exception as e:
            r.json = ("INVALID JSON", str(e))
    return r

def reject_constant(c):
    """json.loads accepts NaN and Infinity, which are not JSON."""
    raise ValueError("not JSON: " + c)

REASONS = {200: "OK", 204: "No Content", 400: "Bad Request", 401: "Unauthorized", 403: "Forbidden",
           404: "Not Found", 405: "Method Not Allowed", 413: "Payload Too Large", 429: "Too Many Requests"}

def check(name, cond, r=None):
    global failures, checks
    checks += 1
    if not cond:
        failures += 1
        print("  FAIL %s" % name)
        if r is not None:
            print("    got: %r" % r.raw[:600])

def expect(method, path, status, body=None, auth=ADMIN, contains=None, headers=None, req_headers=(),
           raw_auth=None, label=None):
    """Request and check the status line, the JSON body (exact when body is a
    dict, or the listed key/values when contains is a dict) and headers."""
    r = http(method, path, auth=auth, raw_auth=raw_auth, headers=req_headers, label=label)
    name = "%s %s" % (method, label or path)
    check(name + " -> status %d (got %r)" % (status, r.status_line), r.status_line == "HTTP/1.0 %d %s" % (status, REASONS[status]), r)
    if status != 204:
        # every weblet response but 204 is JSON (r.json is None without the header)
        check(name + " -> valid JSON", r.json is not None and not (isinstance(r.json, tuple)), r)
    if body is not None:
        check(name + " -> body %s" % json.dumps(body), r.json == body, r)
    if contains is not None:
        for k, v in contains.items():
            check(name + " -> %s=%s" % (k, json.dumps(v)), isinstance(r.json, dict) and r.json.get(k) == v, r)
    for k, v in (headers or {}).items():
        check(name + " -> header %s: %s" % (k, v), r.headers.get(k.lower()) == v, r)
    return r

def get(path, status=200, body=None, **kw):
    return expect("GET", path, status, body, **kw)

def post(path, status=200, body=None, **kw):
    return expect("POST", path, status, body, **kw)

def err(msg):
    return {"err": msg}

def section(title):
    print("-- " + title)

def wr(cid, slot, v, typ, value, extra=None):
    """Write a property and expect 200 with the given value."""
    body = {"id": cid, "slot": slot, "type": typ}
    body.update(extra or {})
    body["value"] = value
    return post("/api/comp/%d/%s?v=%s" % (cid, slot, v), 200, body)

def bad(cid, slot, v, msg="bad value"):
    return post("/api/comp/%d/%s?v=%s" % (cid, slot, v), 400, err(msg))

# ------------------------------------------------------------------ auth
section("authentication")
r = get("/api", 401, err("auth required"), auth=None,
        headers={"WWW-Authenticate": 'Basic realm="sedona"', "Content-Type": "application/json",
                 "Cache-Control": "no-store"})
INFO = {"api": "webApi", "ver": 1, "app": "webApiDemo", "device": "demo", "user": "admin", "maxItems": 64,
        "anonRead": False, "allowWrite": True, "allowInvoke": True}
BAD_LOGINS = (dict(auth="admin:wrong"), dict(auth="ghost:"), dict(auth="nobody:x"), dict(auth="admin"),
              dict(auth=None, raw_auth="Authorization: Basic !!!!", label="/api (bad base64)"),
              dict(auth=None, raw_auth="Authorization: Bearer abc", label="/api (Bearer)"),
              dict(auth=None, raw_auth="Authorization: Basic", label="/api (Basic, no credentials)"),
              dict(auth="admin:" + "x" * 200, label="/api (long credentials)"))
# login lockout: 5 failures, each within 10 s of the one before, lock logins for
# 10 s; the successes in between do not reset the count (a user who can log in
# cannot brute-force another user's password by interleaving valid logins)
for kw in BAD_LOGINS[:4]:
    get("/api", 401, err("bad credentials"), **kw)
    get("/api", 200, INFO)
get("/api", 200, dict(INFO, user="viewer"), auth=VIEWER)
get("/api", 401, err("bad credentials"), **BAD_LOGINS[4])          # the 5th failure
get("/api", 429, err("auth locked"), headers={"Retry-After": "10"})
get("/api", 429, err("auth locked"), auth=VIEWER)
get("/api", 429, err("auth locked"), auth="admin:guess")
get("/api", 401, err("auth required"), auth=None)
time.sleep(10.5)
get("/api", 200, INFO)
# 3 failures: below the limit.  Later sections add only one more (anonRead), so
# they never hit the lockout; keep it that way when adding checks.
for kw in BAD_LOGINS[5:]:
    get("/api", 401, err("bad credentials"), **kw)
    get("/api", 200, INFO)
get("/api/", 200, INFO, label="/api/")
get("/api", 200, INFO, auth=None, raw_auth="authorization: bAsIc  " + base64.b64encode(ADMIN.encode()).decode(),
    label="/api (lower case header and scheme)")
get("/api", 200, dict(INFO, user="oper"), auth=OPER)
get("/api", 200, dict(INFO, user="viewer"), auth=VIEWER)
post("/api/comp/13/out?v=1", 401, err("auth required"), auth=None)

# ------------------------------------------------------------------ methods
section("methods")
for m in ("PUT", "DELETE", "HEAD", "OPTIONS"):
    expect(m, "/api", 405, err("method not allowed"), headers={"Allow": "GET, POST"})
post("/api", 405, err("method not allowed"), headers={"Allow": "GET"})
post("/api/comp/13", 405, err("method not allowed"), headers={"Allow": "GET"})
post("/api/values/13", 405, err("method not allowed"), headers={"Allow": "GET"})
post("/api/values?refs=13.out", 405, err("method not allowed"), headers={"Allow": "GET"})
post("/api/path/play", 405, err("method not allowed"), headers={"Allow": "GET"})

# ------------------------------------------------------------------ components
section("components")
APP = {"id": 0, "name": "app", "type": "sys::App", "parent": None, "path": "/",
       "props": {"meta": 1, "deviceName": "demo", "appName": "webApiDemo", "scanPeriod": 50, "guardTime": 5,
                 "timeToSteadyState": 0, "hibernationResetsSteadyState": False},
       "actions": ["save", "hibernate", "quit", "restart", "reboot"],
       "children": [{"id": 1, "name": "service", "type": "sys::Folder"},
                    {"id": 11, "name": "play", "type": "sys::Folder"},
                    {"id": 24, "name": "secret", "type": "sys::Folder"}],
       "more": False}
get("/api/comp/0", 200, APP)
get("/api/path", 200, APP)
RAMP = {"id": 12, "name": "rampA", "type": "func::Ramp", "parent": 11, "path": "/play/rampA",
        "props": {"meta": 1, "out": 12.5, "min": 12.5, "max": 100.0, "period": 0.0, "rampType": True},
        "actions": [], "children": [], "more": False}
get("/api/comp/12", 200, RAMP)
get("/api/path/play/rampA", 200, RAMP)
get("/api/comp/0012", 200, RAMP)
CERT_V = {"meta": 1, "z": True, "b": 171, "s": 52719, "i": -889275714, "l": -3819410105021120785,
          "f": 2.04, "d": 256.0, "buf": ""}
get("/api/comp/17", 200, {"id": 17, "name": "cert", "type": "sox::SoxCert", "parent": 11, "path": "/play/cert",
                          "props": CERT_V, "actions": ["av", "ai", "ad", "abuf", "name2buf"], "children": [],
                          "more": False})
get("/api/comp/16", 200, contains={"props": {"meta": 1, "out": 16.0, "in1": 12.5, "in2": 3.5}})
for p in ("/api/comp/999", "/api/comp/abc", "/api/comp/-1", "/api/comp/70000", "/api/comp/",
          "/api/comp/12/nope", "/api/comp/12/out/x", "/api/path/play/nope", "/api/path/nosuchname",
          "/api/nope", "/api/values/999", "/api/values/1/2", "/api/comp//out"):
    get(p, 404, err("not found"))

section("children paging")
KIDS = [{"id": 19 + i, "name": "c%d" % (i + 1), "type": "types::ConstInt"} for i in range(5)]
def kids(path, children, more, **kw):
    r = get(path, 200, **kw)
    check("GET %s -> children" % path, isinstance(r.json, dict) and r.json.get("children") == children, r)
    check("GET %s -> more" % path, isinstance(r.json, dict) and r.json.get("more") == more, r)
kids("/api/comp/18", KIDS, False)
kids("/api/path/play/many", KIDS, False)
kids("/api/comp/18?start=1&max=2", KIDS[1:3], True)
kids("/api/comp/18?max=2&start=3", KIDS[3:5], False)
kids("/api/comp/18?start=4", KIDS[4:], False)
kids("/api/comp/18?start=9", [], False)
kids("/api/comp/18?max=0", [], True)
kids("/api/comp/18?max=1000", KIDS, False)
kids("/api/comp/18?start=%31&max=1", KIDS[1:2], True)
for q in ("start=x", "max=-1", "start=", "max=70000", "start=%zz"):
    get("/api/comp/18?" + q, 400, err("bad request"))

section("slots and values")
get("/api/comp/12/out", 200, {"id": 12, "slot": "out", "type": "float", "config": False, "value": 12.5})
get("/api/comp/12/min", 200, {"id": 12, "slot": "min", "type": "float", "config": True, "value": 12.5})
get("/api/comp/16/in1", 200, {"id": 16, "slot": "in1", "type": "float", "config": False, "linked": True, "value": 12.5})
get("/api/comp/0/appName", 200, {"id": 0, "slot": "appName", "type": "Buf", "asStr": True, "config": True,
                                 "value": "webApiDemo"})
get("/api/comp/17/buf", 200, {"id": 17, "slot": "buf", "type": "Buf", "asStr": False, "config": False, "value": ""})
get("/api/comp/17/ai", 200, {"id": 17, "slot": "ai", "type": "int", "action": True})
get("/api/comp/17/av", 200, {"id": 17, "slot": "av", "type": "void", "action": True})
get("/api/comp/17/abuf", 200, {"id": 17, "slot": "abuf", "type": "Buf", "asStr": False, "action": True})
get("/api/values/17", 200, {"id": 17, "v": CERT_V})
get("/api/values/12", 200, {"id": 12, "v": RAMP["props"]})
get("/api/values?refs=12.out,16.out,16.in2,4.cred,99.x,abc,17.av,12.nope,x.out,.out,12.,%2C",
    200, {"v": [{"c": 12, "s": "out", "v": 12.5}, {"c": 16, "s": "out", "v": 16.0}, {"c": 16, "s": "in2", "v": 3.5},
                {"c": 4, "s": "cred", "err": "denied"}, {"c": 99, "s": "x", "err": "not found"},
                {"ref": "abc", "err": "bad ref"}, {"c": 17, "s": "av", "err": "not a property"},
                {"c": 12, "s": "nope", "err": "not found"}, {"p": "x", "s": "out", "err": "not found"},
                {"ref": ".out", "err": "bad ref"}, {"c": 12, "s": "", "err": "not found"},
                {"ref": "", "err": "bad ref"}, {"ref": "", "err": "bad ref"}]})
get("/api/values?refs=13.out%2C14.out%2c15.out", 200,
    {"v": [{"c": 13, "s": "out", "v": 3.5}, {"c": 14, "s": "out", "v": True}, {"c": 15, "s": "out", "v": 42}]})
get("/api/values", 400, err("missing refs"))
get("/api/values?refs=", 400, err("missing refs"))
get("/api/values?refs=%4", 400, err("bad encoding"))
# 64 references (maxItems) that do not fit the 255 byte decode buffer
get("/api/values?refs=" + ",".join(["15.out"] * 64), 413, err("too long"), label="/api/values?refs=15.out*64")
get("/api/values?ref=12.out", 400, err("missing refs"))
# 34 references in a 250 byte URI: a response of several WebRes buffers
refs = ",".join(["12.out"] * 34)
r = get("/api/values?refs=" + refs, 200, {"v": [{"c": 12, "s": "out", "v": 12.5}] * 34})
check("long response (several WebRes buffers)", len(r.body) > 900, r)
get("/api/comp/12/" + "x" * 230, 404, err("not found"), label="/api/comp/12/xxx..(230)")

# ------------------------------------------------------------------ users and permissions
section("users and cred")
USER_ADMIN = {"id": 4, "name": "admin", "type": "sys::User", "parent": 3, "path": "/service/users/admin",
              "props": {"meta": 1, "perm": 2147483647, "prov": 255}, "actions": [], "children": [], "more": False}
get("/api/comp/4", 200, USER_ADMIN)
get("/api/values/4", 200, {"id": 4, "v": {"meta": 1, "perm": 2147483647, "prov": 255}})
get("/api/comp/4/cred", 403, err("denied"))
get("/api/comp/4/perm", 200, {"id": 4, "slot": "perm", "type": "int", "config": True, "value": 2147483647})
kids("/api/comp/3", [{"id": 4, "name": "admin", "type": "sys::User"}, {"id": 5, "name": "oper", "type": "sys::User"},
                     {"id": 6, "name": "viewer", "type": "sys::User"}, {"id": 7, "name": "ghost", "type": "sys::User"}],
     False)
kids("/api/comp/3", [], False, auth=VIEWER)
kids("/api/comp/3", [], False, auth=OPER)
get("/api/comp/4", 403, err("denied"), auth=VIEWER)
get("/api/comp/4", 403, err("denied"), auth=OPER)
get("/api/values?refs=4.perm,5.meta", 200, {"v": [{"c": 4, "s": "perm", "err": "denied"},
                                                  {"c": 5, "s": "meta", "err": "denied"}]}, auth=VIEWER)

section("viewer (or + ar in group 0)")
VIEW_APP = dict(APP, children=APP["children"][:2])
get("/api/comp/0", 200, VIEW_APP, auth=VIEWER)
get("/api/comp/12", 200, RAMP, auth=VIEWER)
get("/api/comp/24", 403, err("denied"), auth=VIEWER)
get("/api/path/secret/sval", 403, err("denied"), auth=VIEWER)
get("/api/path/secret/nosuch", 403, err("denied"), auth=VIEWER)   # no name under /secret is revealed
get("/api/path/secret", 403, err("denied"), auth=VIEWER)
get("/api/comp/25/out", 403, err("denied"), auth=VIEWER)
get("/api/values/25", 403, err("denied"), auth=VIEWER)
get("/api/values?refs=25.out,13.out", 200, {"v": [{"c": 25, "s": "out", "err": "denied"},
                                                  {"c": 13, "s": "out", "v": 3.5}]}, auth=VIEWER)
post("/api/comp/13/out?v=1", 403, err("denied"), auth=VIEWER)
post("/api/comp/17/av", 403, err("denied"), auth=VIEWER)
get("/api/comp/25/out", 200, {"id": 25, "slot": "out", "type": "float", "config": True, "value": 99.0})
# a visible component under a hidden one: its path is null, so the hidden name is not revealed
wr(25, "meta", "1", "int", 1)
get("/api/comp/25", 200, contains={"parent": 24, "path": None}, auth=VIEWER)
get("/api/path/secret/sval", 403, err("denied"), auth=VIEWER)
get("/api/comp/25", 200, contains={"parent": 24, "path": "/secret/sval"})
wr(25, "meta", "2", "int", 2)

section("oper (or ow oi; no upstream slot is @operator)")
get("/api/comp/12", 200, dict(RAMP, props={}), auth=OPER)
get("/api/comp/12/out", 403, err("denied"), auth=OPER)
get("/api/comp/17/av", 200, {"id": 17, "slot": "av", "type": "void", "action": True}, auth=OPER)
get("/api/values/12", 200, {"id": 12, "v": {}}, auth=OPER)
post("/api/comp/13/out?v=1", 403, err("denied"), auth=OPER)
post("/api/comp/17/av", 403, err("denied"), auth=OPER)
get("/api/comp/13/out", 200, {"id": 13, "slot": "out", "type": "float", "config": True, "value": 3.5})

# ------------------------------------------------------------------ writes
section("writes")

wr(13, "out", "7.25", "float", 7.25)
time.sleep(0.4)  # let Add2 execute
get("/api/comp/16/out", 200, {"id": 16, "slot": "out", "type": "float", "config": False, "value": 19.75})
wr(16, "in1", "5", "float", 5.0, {"linked": True})
wr(17, "z", "false", "bool", False)
wr(17, "z", "null", "bool", None)
wr(17, "z", "1", "bool", True)
bad(17, "z", "maybe"); bad(17, "z", "TRUE"); bad(17, "z", "")
wr(17, "b", "255", "byte", 255)
wr(17, "b", "0", "byte", 0)
bad(17, "b", "256"); bad(17, "b", "-1"); bad(17, "b", "1.0")
wr(17, "s", "65535", "short", 65535)
bad(17, "s", "65536")
wr(17, "i", "-2147483648", "int", -2147483648)
wr(17, "i", "%2B2147483647", "int", 2147483647)
bad(17, "i", "2147483648"); bad(17, "i", "0x10"); bad(17, "i", "1e3")
wr(17, "l", "-9223372036854775808", "long", -9223372036854775808)
wr(17, "l", "9223372036854775807", "long", 9223372036854775807)
bad(17, "l", "9223372036854775808")
wr(17, "f", "1e20", "float", 1.0e20)
wr(17, "f", "-0.00025", "float", -2.5e-4)
wr(17, "f", "1e%2B3", "float", 1000.0)
wr(17, "f", "null", "float", None)
wr(17, "f", "3.4e38", "float", 3.4e38)
bad(17, "f", "1e39"); bad(17, "f", "abc"); bad(17, "f", "1e+3"); bad(17, "f", "NaN")
wr(17, "d", "1.5e300", "double", 1.5e300)
wr(17, "d", "-0.0001", "double", -1.0e-4)
wr(17, "d", "123456.789", "double", 123456.789)
wr(17, "d", "null", "double", None)
bad(17, "d", "1e400")
wr(17, "buf", "AQID%2Fw%3D%3D", "Buf", "AQID/w==", {"asStr": False})
wr(17, "buf", "", "Buf", "", {"asStr": False})
bad(17, "buf", "AQIDBAU%3D")       # 5 bytes in a Buf(4)
wr(17, "buf", "AQID", "Buf", "AQID", {"asStr": False})
bad(17, "buf", "AQI")               # not padded
r = get("/api/values/17", 200)
check("values after writes", isinstance(r.json, dict) and r.json.get("v") == dict(
    CERT_V, z=True, b=0, s=65535, i=2147483647, l=9223372036854775807, f=3.4e38, d=None, buf="AQID"), r)
wr(0, "deviceName", "Hi%20%22W%22%5C%0A%09%7F%C3%A9", "Buf", 'Hi "W"\\\n\t\x7f\xc3\xa9', {"asStr": True})
wr(0, "deviceName", "a+b", "Buf", "a b", {"asStr": True})
wr(0, "deviceName", "x" * 15, "Buf", "x" * 15, {"asStr": True})
bad(0, "deviceName", "x" * 16, "too long")
wr(0, "deviceName", "demo", "Buf", "demo", {"asStr": True})
wr(4, "perm", "2147483647", "int", 2147483647)
# set ghost's cred (SHA-1 of "ghost:boo", base64): it can log in now; the answer has no value
post("/api/comp/7/cred?v=" + base64.b64encode(hashlib.sha1(b"ghost:boo").digest()).decode().replace("+", "%2B")
     .replace("/", "%2F").replace("=", "%3D"), 200, {"id": 7, "slot": "cred", "type": "Buf", "asStr": False},
     label="/api/comp/7/cred?v=<sha1>")
get("/api", 200, dict(INFO, user="ghost"), auth="ghost:boo")
post("/api/comp/7/cred?v=A", 400, err("bad value"))
# a cred is 20 bytes or empty: any other size would lock the user out
post("/api/comp/6/cred?v=AAAA", 400, err("bad value"))
post("/api/comp/6/cred?v=" + "A" * 28, 400, err("bad value"))      # 21 bytes
get("/api", 200, dict(INFO, user="viewer"), auth=VIEWER)
post("/api/comp/7/cred?v=", 200, {"id": 7, "slot": "cred", "type": "Buf", "asStr": False})   # cleared
get("/api/comp/7/cred", 403, err("denied"))
post("/api/comp/13/out", 400, err("missing v"))
post("/api/comp/13/out?x=1", 400, err("missing v"))
post("/api/comp/13/out?v=%zz", 400, err("bad encoding"))
post("/api/comp/13/out?v=1%00", 400, err("bad encoding"))
post("/api/comp/13/nope?v=1", 404, err("not found"))
post("/api/comp/999/out?v=1", 404, err("not found"))
# a value longer than the 255 byte decode buffer
post("/api/comp/0/deviceName?v=" + "x" * 256, 413, err("too long"), label="/api/comp/0/deviceName?v=xxx..(256)")
post("/api/comp/0/deviceName?v=" + "x" * 255, 400, err("too long"), label="/api/comp/0/deviceName?v=xxx..(255)")

section("cross-site POST")
# a browser form on another site sends Origin and cannot add X-Requested-With
post("/api/comp/15/out?v=777", 403, err("cross-site request"),
     req_headers=("Origin: http://evil.example", "Content-Type: application/x-www-form-urlencoded"))
post("/api/comp/15/out?v=777", 403, err("cross-site request"), req_headers=("origin: null",))
post("/api/comp/17/av", 403, err("cross-site request"), req_headers=("Origin: http://127.0.0.1",))
get("/api/comp/15/out", 200, {"id": 15, "slot": "out", "type": "int", "config": True, "value": 42},
    req_headers=("Origin: http://evil.example",))
post("/api/comp/15/out?v=43", 200, {"id": 15, "slot": "out", "type": "int", "value": 43},
     req_headers=("Origin: http://127.0.0.1", "X-Requested-With: XMLHttpRequest"))
post("/api/comp/15/out?v=42", 200, {"id": 15, "slot": "out", "type": "int", "value": 42})

# ------------------------------------------------------------------ invokes
section("invokes")
def inv(cid, slot, q="", status=200, body=None, **kw):
    if body is None and status == 200:
        if "asStr" in kw:
            body = {"id": cid, "slot": slot, "type": "Buf", "asStr": kw.pop("asStr"), "ok": True}
        else:
            body = {"id": cid, "slot": slot, "type": kw.pop("typ"), "ok": True}
    return post("/api/comp/%d/%s%s" % (cid, slot, q), status, body, **kw)
inv(17, "av", typ="void")
get("/api/comp/17/z", 200, {"id": 17, "slot": "z", "type": "bool", "config": True, "value": False})
inv(17, "av", "?v=ignored", typ="void")
inv(17, "ai", "?v=5", typ="int")
inv(17, "ai", "?v=-10", typ="int")
get("/api/comp/17/i", 200, {"id": 17, "slot": "i", "type": "int", "config": False, "value": 2147483642})
inv(17, "ai", "", 400, err("missing v"))
inv(17, "ai", "?v=1.5", 400, err("bad value"))
inv(17, "ad", "?v=2.5", typ="double")
get("/api/comp/17/d", 200, {"id": 17, "slot": "d", "type": "double", "config": False, "value": None})
wr(17, "d", "256", "double", 256.0)
inv(17, "ad", "?v=1.5", typ="double")
get("/api/comp/17/d", 200, {"id": 17, "slot": "d", "type": "double", "config": False, "value": 257.5})
inv(17, "abuf", "?b64=CQgH", asStr=False)
get("/api/comp/17/buf", 200, {"id": 17, "slot": "buf", "type": "Buf", "asStr": False, "config": False, "value": "CQgH"})
inv(17, "abuf", "?v=ab", asStr=False)
get("/api/comp/17/buf", 200, {"id": 17, "slot": "buf", "type": "Buf", "asStr": False, "config": False, "value": "YWIA"})
inv(17, "abuf", "?b64=***", 400, err("bad value"))
inv(17, "abuf", "", 400, err("missing v"))
inv(17, "name2buf", typ="void")
get("/api/comp/17/buf", 200, {"id": 17, "slot": "buf", "type": "Buf", "asStr": False, "config": False, "value": "Y2VyAA=="})
inv(14, "setFalse", typ="void")
inv(13, "set", "?v=2.5", typ="float")
get("/api/values?refs=14.out,13.out", 200, {"v": [{"c": 14, "s": "out", "v": False}, {"c": 13, "s": "out", "v": 2.5}]})
inv(13, "setNull", typ="void")
get("/api/comp/13/out", 200, {"id": 13, "slot": "out", "type": "float", "config": True, "value": None})
inv(13, "set", "?v=1e39", 400, err("bad value"))
for a in ("quit", "restart", "reboot", "hibernate"):
    inv(0, a, "", 403, err("app control disabled"))
for a in ("restart", "reboot"):                     # the platform service's do the same
    inv(2, a, "", 403, err("app control disabled"))
inv(0, "save", typ="void")
inv(0, "save", "", 429, err("save rate limited"), headers={"Retry-After": "10"})
inv(0, "save", "", 403, err("denied"), auth=OPER)

# ------------------------------------------------------------------ weblet config through the API
section("maxItems")
wr(10, "maxItems", "3", "int", 3)
get("/api/values?refs=13.out,14.out,15.out,16.out", 413, err("too many items"))
get("/api/values?refs=13.out,14.out,15.out", 200)
kids("/api/comp/18", KIDS[:3], True)
kids("/api/comp/18?max=5", KIDS[:3], True)
get("/api/values/12", 200, {"id": 12, "v": {"meta": 1, "out": 12.5, "min": 12.5}, "truncated": True})
r = get("/api/comp/17", 200)
check("props and actions capped", isinstance(r.json, dict) and len(r.json["props"]) == 3 and
      r.json["actions"] == ["av", "ai", "ad"] and r.json.get("truncated") is True, r)
wr(10, "maxItems", "0", "int", 0)
get("/api", 200, dict(INFO, maxItems=1))
wr(10, "maxItems", "64", "int", 64)

section("allowInvoke")
wr(10, "allowInvoke", "false", "bool", False)
inv(17, "av", "", 403, err("invoke disabled"))
wr(10, "allowInvoke", "true", "bool", True)

section("anonRead")
wr(10, "anonRead", "true", "bool", True)
get("/api", 200, dict(INFO, user=None, anonRead=True), auth=None)
get("/api/comp/12", 200, RAMP, auth=None)
kids("/api/comp/3", [], False, auth=None)
get("/api/comp/4", 403, err("denied"), auth=None)
get("/api/values?refs=4.meta,12.out", 200, {"v": [{"c": 4, "s": "meta", "err": "denied"},
                                                  {"c": 12, "s": "out", "v": 12.5}]}, auth=None)
get("/api", 401, err("bad credentials"), auth="admin:wrong")
post("/api/comp/13/out?v=1", 401, err("auth required"), auth=None)
get("/api", 200, dict(INFO, anonRead=True))
# anonPerm (default 9: or + ar in group 0) applies the security groups:
# /secret (group 1) stays hidden, as it is from viewer
get("/api/comp/0", 200, VIEW_APP, auth=None)
get("/api/comp/24", 403, err("denied"), auth=None)
get("/api/comp/25/out", 403, err("denied"), auth=None)
get("/api/path/secret", 403, err("denied"), auth=None)
get("/api/values?refs=25.out", 200, {"v": [{"c": 25, "s": "out", "err": "denied"}]}, auth=None)
wr(10, "anonPerm", "%d" % 0x0909, "int", 0x0909)
get("/api/comp/25/out", 200, {"id": 25, "slot": "out", "type": "float", "config": True, "value": 99.0}, auth=None)
wr(10, "anonPerm", "%d" % 0x0101, "int", 0x0101)                 # or only: components, no values
get("/api/comp/12", 200, dict(RAMP, props={}), auth=None)
get("/api/comp/12/out", 403, err("denied"), auth=None)
wr(10, "anonPerm", "0", "int", 0)
get("/api/comp/12", 403, err("denied"), auth=None)
wr(10, "anonPerm", "9", "int", 9)
wr(10, "anonRead", "false", "bool", False)
get("/api", 401, err("auth required"), auth=None)

section("cors")
wr(10, "cors", "true", "bool", True, None)
r = expect("OPTIONS", "/api/comp/13/out", 204, auth=None,
           headers={"Access-Control-Allow-Origin": "*", "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
                    "Access-Control-Allow-Headers": "Authorization, X-Requested-With",
                    "Access-Control-Max-Age": "600"})
check("OPTIONS has no body", r.body == b"", r)
get("/api", 200, INFO, headers={"Access-Control-Allow-Origin": "*"})
get("/api", 401, err("auth required"), auth=None, headers={"Access-Control-Allow-Origin": "*"})
expect("PUT", "/api", 405, err("method not allowed"), headers={"Allow": "GET, POST, OPTIONS"})
wr(10, "cors", "false", "bool", False)
r = expect("OPTIONS", "/api", 405, err("method not allowed"))
check("no CORS header when off", "access-control-allow-origin" not in r.headers, r)

section("urlPrefix")
wr(10, "urlPrefix", "v1", "Buf", "v1", {"asStr": True})
get("/v1", 200, INFO)
r = http("GET", "/api", auth=ADMIN)
check("old prefix gone (upstream 404)", r.status_line == "HTTP/1.0 404 404", r)
post("/v1/comp/10/urlPrefix?v=api", 200, {"id": 10, "slot": "urlPrefix", "type": "Buf", "asStr": True, "value": "api"})
bad(10, "urlPrefix", "x" * 12, "too long")
for q in ("", "a%2Fb", "a%3Fb", "a%25b", "a+b", "a%26b"):     # "", a/b, a?b, a%b, "a b", a&b
    bad(10, "urlPrefix", q)
get("/api", 200, INFO)

section("rate limit")
wr(10, "maxReqPerSec", "2", "int", 2)
time.sleep(1.2)
get("/api", 200, INFO)
get("/api", 200, INFO)
get("/api", 429, err("rate limited"), headers={"Retry-After": "1"})
get("/api", 429, err("rate limited"), auth=None)
time.sleep(1.2)
wr(10, "maxReqPerSec", "0", "int", 0)
get("/api", 200, INFO)

# ------------------------------------------------------------------ names and paths
section("slots by path")
# GET /api/path/{n1}/../{nk}.{slot} answers exactly what /api/comp/{id}/{slot} does
SAME = (("play/rampA.out", 12, "out"), ("play/constI.out", 15, "out"), (".appName", 0, "appName"),
        ("play/.meta", 11, "meta"), ("play/rampA/.out", 12, "out"), ("play/cert.ai", 17, "ai"),
        ("play/cert.abuf", 17, "abuf"), ("play/many/c3.out", 21, "out"), ("play/adder.in1", 16, "in1"),
        ("service/users/admin.perm", 4, "perm"), ("service/users/admin.cred", 4, "cred"),
        ("play/rampA.nope", 12, "nope"), ("secret.meta", 24, "meta"))
def same(p, cid, slot, auth=ADMIN):
    a = http("GET", "/api/comp/%d/%s" % (cid, slot), auth=auth)
    b = http("GET", "/api/path/" + p, auth=auth)
    check("GET /api/path/%s answers as /api/comp/%d/%s (%s)" % (p, cid, slot, auth.split(":")[0]),
          a.raw == b.raw and a.status in (200, 403, 404), b)
for p, cid, slot in SAME:
    same(p, cid, slot)
get("/api/path/play/rampA.out", 200, {"id": 12, "slot": "out", "type": "float", "config": False, "value": 12.5})
get("/api/path/.appName", 200, {"id": 0, "slot": "appName", "type": "Buf", "asStr": True, "config": True,
                                "value": "webApiDemo"})
get("/api/path/play/many/c3.out", 200, {"id": 21, "slot": "out", "type": "int", "config": True, "value": 3})
get("/api/path/play/cert.ai", 200, {"id": 17, "slot": "ai", "type": "int", "action": True})
get("/api/path/service/users/admin.cred", 403, err("denied"))
for p in ("play/nope.out", "nope.out", "play/rampA.nope", "play/rampA.", ".", ".nope", "play//rampA.out",
          "play/rampA.out.x", "play.x/rampA.out", "play/ramp.out", "play/rampAB.out", "play/rampA/x.out",
          "play/rampA/.", "service/users/nobody.perm"):
    get("/api/path/" + p, 404, err("not found"))

section("writes and invokes by path")
post("/api/path/play/constI.out?v=77", 200, {"id": 15, "slot": "out", "type": "int", "value": 77})
get("/api/comp/15/out", 200, {"id": 15, "slot": "out", "type": "int", "config": True, "value": 77})
post("/api/path/play/constI.out?v=42", 200, {"id": 15, "slot": "out", "type": "int", "value": 42})
post("/api/path/play/adder.in1?v=5", 200, {"id": 16, "slot": "in1", "type": "float", "linked": True, "value": 5.0})
post("/api/path/.deviceName?v=demo", 200, {"id": 0, "slot": "deviceName", "type": "Buf", "asStr": True,
                                          "value": "demo"})
post("/api/path/play/cert.ai?v=5", 200, {"id": 17, "slot": "ai", "type": "int", "ok": True})
post("/api/path/play/cert.av", 200, {"id": 17, "slot": "av", "type": "void", "ok": True})
post("/api/path/play/cert.abuf?b64=CQgH", 200, {"id": 17, "slot": "abuf", "type": "Buf", "asStr": False, "ok": True})
get("/api/path/play/cert.buf", 200, {"id": 17, "slot": "buf", "type": "Buf", "asStr": False, "config": False,
                                     "value": "CQgH"})
post("/api/path/play/constB/.setTrue", 200, {"id": 14, "slot": "setTrue", "type": "void", "ok": True})
get("/api/path/play/constB.out", 200, {"id": 14, "slot": "out", "type": "bool", "config": True, "value": True})
post("/api/path/.quit", 403, err("app control disabled"))
post("/api/path/service/plat.reboot", 403, err("app control disabled"))
post("/api/path/play/constI.out", 400, err("missing v"))
post("/api/path/play/constI.out?v=x", 400, err("bad value"))
post("/api/path/play/nope.out?v=1", 404, err("not found"))
post("/api/path/play/constI.nope?v=1", 404, err("not found"))
post("/api/path/service/users/viewer.cred?v=AAAA", 400, err("bad value"))
post("/api/path/play/constI.out?v=1", 403, err("cross-site request"), req_headers=("Origin: http://evil.example",))
post("/api/path/play/constI.out?v=1", 401, err("auth required"), auth=None)
post("/api/path/play", 405, err("method not allowed"), headers={"Allow": "GET"})

section("path depth and URI length")
# at most 16 names: 400 before any lookup, so it says nothing about the names
D16, D17 = "a/" * 15 + "b", "a/" * 16 + "b"
get("/api/path/" + D16 + ".out", 404, err("not found"))
get("/api/path/" + D17 + ".out", 400, err("path too deep"))
get("/api/path/" + D16 + "/.out", 404, err("not found"))          # the empty last name is not counted
get("/api/path/" + D17 + "/.out", 400, err("path too deep"))
get("/api/path/secret/" + D16 + ".out", 400, err("path too deep"), auth=VIEWER)
post("/api/path/" + D17 + ".out?v=1", 400, err("path too deep"))
get("/api/path/" + "a/" * 40 + "b.out", 400, err("path too deep"), label="/api/path/a/..(41 names).out")
# the web kit keeps 32 segments (31 with a trailing '/'); 29 or more names are rejected so a
# truncated path is never served, with or without the trailing '/'
get("/api/path/" + "a/" * 27 + "b", 404, err("not found"), label="/api/path/a/..(28 names)")
get("/api/path/" + "a/" * 27 + "b/", 404, err("not found"), label="/api/path/a/..(28 names)/")
get("/api/path/" + "a/" * 28 + "b", 400, err("path too deep"), label="/api/path/a/..(29 names)")
get("/api/path/" + "a/" * 28 + "b/", 400, err("path too deep"), label="/api/path/a/..(29 names)/")
get("/api/path/" + "a/" * 29 + "b", 400, err("path too deep"), label="/api/path/a/..(30 names)")
get("/api/path/" + "a/" * 30 + "b/", 400, err("path too deep"), label="/api/path/a/..(31 names)/")
get("/api/path/" + "a/" * 35 + "b.out/", 400, err("path too deep"), label="/api/path/a/..(36 names).out/")
# a 255 byte path (the longest the web kit answers): 15 names of 7 characters and a long slot name
p = "/api/path/" + "abcdefg/" * 15 + "abcdefg." + "x" * 117
check("255 byte path", len(p) == 255)
get(p, 404, err("not found"), label="/api/path/abcdefg/..(255 bytes)")
p = "/api/path/play/rampA." + "x" * 234
check("255 byte slot path", len(p) == 255)
get(p, 404, err("not found"), label="/api/path/play/rampA.xxx..(255 bytes)")

section("permissions by path")
get("/api/path/play/rampA.out", 200, {"id": 12, "slot": "out", "type": "float", "config": False, "value": 12.5},
    auth=VIEWER)
same("secret.meta", 24, "meta", auth=VIEWER)
same("secret.nope", 24, "nope", auth=VIEWER)
same("secret/.out", 24, "out", auth=VIEWER)
same("service/users/admin.perm", 4, "perm", auth=VIEWER)
get("/api/path/secret.meta", 403, err("denied"), auth=VIEWER)
get("/api/path/secret/sval.out", 403, err("denied"), auth=VIEWER)
get("/api/path/secret/nosuch.out", 403, err("denied"), auth=VIEWER)    # no name under /secret is revealed
get("/api/path/secret/sval/.out", 403, err("denied"), auth=VIEWER)
post("/api/path/secret/sval.out?v=1", 403, err("denied"), auth=VIEWER)
post("/api/path/play/constI.out?v=1", 403, err("denied"), auth=VIEWER)
post("/api/path/play/cert.av", 403, err("denied"), auth=VIEWER)
# a visible component under a hidden one: by id it answers, by path it does not
wr(25, "meta", "1", "int", 1)
get("/api/comp/25/out", 200, {"id": 25, "slot": "out", "type": "float", "config": True, "value": 99.0}, auth=VIEWER)
get("/api/path/secret/sval.out", 403, err("denied"), auth=VIEWER)
get("/api/values?refs=/secret/sval.out,25.out", 200,
    {"v": [{"p": "secret/sval", "s": "out", "err": "denied"}, {"c": 25, "s": "out", "v": 99.0}]}, auth=VIEWER)
wr(25, "meta", "2", "int", 2)
get("/api/path/secret/sval.out", 200, {"id": 25, "slot": "out", "type": "float", "config": True, "value": 99.0})
get("/api/path/play/rampA.out", 403, err("denied"), auth=OPER)
get("/api/path/play/cert.av", 200, {"id": 17, "slot": "av", "type": "void", "action": True}, auth=OPER)
post("/api/path/play/constI.out?v=1", 403, err("denied"), auth=OPER)
post("/api/path/play/cert.av", 403, err("denied"), auth=OPER)
get("/api/path/service/users/admin.meta", 403, err("denied"), auth=OPER)

section("bulk path references")
r = get("/api/values?refs=play/rampA.out,/play/constI.out,15.out,/.appName,play/.meta,%2Fplay%2Fmany%2Fc5.out", 200,
        {"v": [{"p": "play/rampA", "c": 12, "s": "out", "v": 12.5}, {"p": "play/constI", "c": 15, "s": "out", "v": 42},
               {"c": 15, "s": "out", "v": 42}, {"p": "", "c": 0, "s": "appName", "v": "webApiDemo"},
               {"p": "play/", "c": 11, "s": "meta", "v": 1}, {"p": "play/many/c5", "c": 23, "s": "out", "v": 5}]})
get("/api/values?refs=play.meta,secret.meta,play/rampA.out,Play.meta", 200,
    {"v": [{"p": "play", "c": 11, "s": "meta", "v": 1}, {"p": "secret", "c": 24, "s": "meta", "v": 2},
           {"p": "play/rampA", "c": 12, "s": "out", "v": 12.5}, {"p": "Play", "s": "meta", "err": "not found"}]})
check("bulk path entry key order", r.body.startswith(b'{"v":[{"p":"play/rampA","c":12,"s":"out","v":12.5},'), r)
get("/api/values?refs=play/nope.out,play/rampA.nope,/play/cert.av,/service/users/admin.cred,play//rampA.out,"
    "play.x/y.z,/.out,//play.meta,a/b,/," + D17 + ".out," + D16 + ".out", 200,
    {"v": [{"p": "play/nope", "s": "out", "err": "not found"}, {"p": "play/rampA", "c": 12, "s": "nope", "err": "not found"},
           {"p": "play/cert", "c": 17, "s": "av", "err": "not a property"},
           {"p": "service/users/admin", "c": 4, "s": "cred", "err": "denied"},
           {"p": "play//rampA", "s": "out", "err": "not found"}, {"p": "play", "c": 11, "s": "x/y.z", "err": "not found"},
           {"p": "", "c": 0, "s": "out", "err": "not found"}, {"p": "/play", "s": "meta", "err": "not found"},
           {"ref": "a/b", "err": "bad ref"}, {"ref": "/", "err": "bad ref"},
           {"p": D17, "s": "out", "err": "path too deep"}, {"p": D16, "s": "out", "err": "not found"}]})
get("/api/values?refs=/secret/sval.out,/secret/nosuch.out,/secret.meta,/secret.nope,/play/rampA.out,"
    "/service/users/admin.perm,/service/users.meta", 200,
    {"v": [{"p": "secret/sval", "s": "out", "err": "denied"}, {"p": "secret/nosuch", "s": "out", "err": "denied"},
           {"p": "secret", "s": "meta", "err": "denied"}, {"p": "secret", "s": "nope", "err": "not found"},
           {"p": "play/rampA", "c": 12, "s": "out", "v": 12.5},
           {"p": "service/users/admin", "s": "perm", "err": "denied"},
           {"p": "service/users", "c": 3, "s": "meta", "v": 1}]}, auth=VIEWER)
get("/api/values?refs=/play/rampA.out,/play/cert.av", 200,
    {"v": [{"p": "play/rampA", "c": 12, "s": "out", "err": "denied"},
           {"p": "play/cert", "c": 17, "s": "av", "err": "not a property"}]}, auth=OPER)
# path references fit in the 255 byte decode buffer: 17 of "play/rampA.out" (254 bytes), not 18
get("/api/values?refs=" + ",".join(["play/rampA.out"] * 17), 200,
    {"v": [{"p": "play/rampA", "c": 12, "s": "out", "v": 12.5}] * 17}, label="/api/values?refs=play/rampA.out*17")
get("/api/values?refs=" + ",".join(["play/rampA.out"] * 18), 413, err("too long"),
    label="/api/values?refs=play/rampA.out*18")
# the deepest references that fit: 7 of 16 names of 1 character
get("/api/values?refs=" + ",".join([D16 + ".out"] * 7), 200,
    {"v": [{"p": D16, "s": "out", "err": "not found"}] * 7}, label="/api/values?refs=(16 names).out*7")
wr(10, "maxItems", "3", "int", 3)
get("/api/values?refs=/play/rampA.out,play/rampA.out,12.out,/.appName", 413, err("too many items"))
get("/api/values?refs=/play/rampA.out,play/rampA.out,12.out", 200)
wr(10, "maxItems", "64", "int", 64)

section("allowWrite (last: it cannot be undone through the API)")
wr(10, "allowWrite", "false", "bool", False)
post("/api/comp/13/out?v=1", 403, err("writes disabled"))
post("/api/comp/10/allowWrite?v=true", 403, err("writes disabled"))
get("/api", 200, dict(INFO, allowWrite=False))

# ------------------------------------------------------------------ cred never leaks
TRANSCRIPT.close()
data = open(sys.argv[2], "rb").read()
for c in CREDS + [base64.b64encode(hashlib.sha1(b"ghost:boo").digest()).decode()]:
    raw = base64.b64decode(c)
    check("cred %s never in a response (base64)" % c[:6], c.encode() not in data)
    check("cred %s never in a response (raw)" % c[:6], raw not in data)
    check("cred %s never in a response (hex)" % c[:6], raw.hex().encode() not in data.lower())
print("%d HTTP checks, %d failed" % (checks, failures))
sys.exit(1 if failures else 0)
PYEOF

run_http() {  # run_http <vm>: start the demo app, run the checks, stop it
  local vm="$1" dir="$WORK/run-$1"
  mkdir -p "$dir"
  cp "$SEDONA_HOME/apps/webApiDemo.sab" "$dir/app.sab"
  (
    trap 'exit 130' INT TERM
    # shellcheck source=vm-lock.sh
    . "$ROOT/scripts/vm-lock.sh"
    take_vm_lock || exit 1
    port_free "$PORT" || { echo "FAIL: port $PORT taken"; exit 1; }
    if [ "$vm" = rust ]; then
      (cd "$dir" && exec "$SVM" "$SEDONA_HOME/scode/webApiDemo.scode" app.sab) > "$dir/vm.out" 2>&1 &
      VMPID=$!
    else
      CONTAINER="webapi-http-$$"
      c_vm "$dir" "$CONTAINER" -p "127.0.0.1:$PORT:$PORT" -- /scode/webApiDemo.scode app.sab > "$dir/vm.out" 2>&1 &
      VMPID=$!
    fi
    trap '[ -n "$CONTAINER" ] && docker rm -f "$CONTAINER" >/dev/null 2>&1; kill $VMPID 2>/dev/null; wait $VMPID 2>/dev/null' EXIT
    ready=""
    for _ in $(seq 1 300); do
      if grep -q 'sys::App\] running' "$dir/vm.out" 2>/dev/null &&
         curl -s -o /dev/null --max-time 2 "http://127.0.0.1:$PORT/api"; then ready=1; break; fi
      kill -0 $VMPID 2>/dev/null || break
      sleep 0.2
    done
    if [ -z "$ready" ]; then cat "$dir/vm.out"; echo "FAIL: $vm VM did not start"; exit 1; fi
    python3 -B "$WORK/checks.py" "$PORT" "$WORK/http-$vm.txt"
    rc=$?
    kill -0 $VMPID 2>/dev/null || { echo "FAIL: $vm VM died"; cat "$dir/vm.out"; rc=1; }
    exit $rc
  )
}

for vm in $VMS; do
  echo "== HTTP checks on $vm VM"
  if run_http "$vm"; then echo "== HTTP checks on $vm VM passed"; else fail "HTTP checks on $vm VM"; fi
done

if [ "$VMS" = "rust c" ] && [ -f "$WORK/http-rust.txt" ] && [ -f "$WORK/http-c.txt" ]; then
  if cmp -s "$WORK/http-rust.txt" "$WORK/http-c.txt"; then
    echo "== Rust and C VM responses are byte-identical ($(grep -c '^### ' "$WORK/http-rust.txt") requests)"
  else
    diff -a "$WORK/http-rust.txt" "$WORK/http-c.txt" | head -40
    fail "Rust and C VM responses differ"
  fi
fi

if [ $FAILED -ne 0 ]; then echo "*** webApi tests FAILED ***"; exit 1; fi
echo "*** webApi tests passed ***"
