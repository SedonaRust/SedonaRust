# webApi: an HTTP JSON API for Sedona apps

`webApi` adds a small JSON API to the web server of a Sedona app (`web::WebService`). With it
you can list components, read property values, write properties and invoke actions over HTTP.
Logins and permissions are checked the same way as in SOX.

The kit is written entirely in Sedona and needs no new native methods. The same image runs
unchanged on the Rust VM (`target/release/svm`) and on the original C VM.

- [Setup](#setup)
- [Requests and responses](#requests-and-responses)
- [Endpoints](#endpoints)
- [Values](#values)
- [Security](#security)
- [Limits](#limits)
- [The demo app and the tests](#the-demo-app-and-the-tests)

## Setup

1. Compile the kit:

   ```sh
   sedonac ext/kits/webApi/kit.xml
   ```

2. Add `<depend on="webApi 1.2" />` to the image XML. `ext/scode/webApiDemo.xml` is the platUnix
   image plus webApi.

3. Add `<kit name='webApi'/>` to the app's schema.

4. Put a `webApi::ApiWeblet` component anywhere in the app. By convention it goes under the
   WebService:

   ```xml
   <comp name="web" type="web::WebService">
     <prop name="port" val="8080"/>
     <comp name="api" type="webApi::ApiWeblet"/>
   </comp>
   ```

The weblet registers itself when it starts and unregisters when it stops or is deleted.

### Configuration properties

All of these are `@config` properties on `ApiWeblet`. They can be changed through SOX, or
through the API itself.

| Property | Default | Meaning |
|---|---|---|
| `urlPrefix` | `"api"` | First path segment the weblet answers. 1 to 11 of the characters `A-Z a-z 0-9 - _ .` (a write through the API with any other value gets `400 bad value`). |
| `anonRead` | `false` | Allow reads without credentials. See [Anonymous reads](#anonymous-reads). |
| `anonPerm` | `9` | Rights of an anonymous reader, in the `User.perm` format (one byte per security group). Only `or` and `ar` count. `9` is `or ar` in group 0. |
| `allowWrite` | `true` | Allow property writes. |
| `allowInvoke` | `true` | Allow action invokes. |
| `allowAppControl` | `false` | Allow the `App` actions `quit`, `restart`, `reboot` and `hibernate`, and the `PlatformService` actions `restart` and `reboot`. |
| `minSaveInterval` | `10` | Minimum number of seconds between two `App.save` invokes made through the API. |
| `maxItems` | `64` | Maximum number of items in one list of a response: properties, actions, children or bulk references. Values below 1 count as 1. |
| `maxReqPerSec` | `20` | Maximum number of requests in one fixed one-second window. `0` or less disables the limit. |
| `cors` | `false` | Send `Access-Control-Allow-Origin: *` and answer `OPTIONS` preflight requests. |

`urlPrefix` is not checked when it is set through SOX. A value the WebService can never match
(empty, or containing `/` or `?`) cuts the API off until it is fixed through SOX.

The weblet keeps a few internal counters (the rate window, failed logins, the time of the last
save). They are plain fields, not properties, so serving a request does not generate any SOX
COV events.

## Requests and responses

### Requests

- Only `GET` and `POST` are accepted, plus `OPTIONS` when `cors` is on. Any other method gets
  `405` with an `Allow` header.
- `web::Handler` never reads a request body. Values therefore go in the query string, for
  example `POST /api/comp/13/out?v=7.25`.
- Clients must send an empty body (`Content-Length: 0`). Body bytes that are sent but never read
  can make the server's close send a TCP RST, and the client then loses the response.
- Query values are percent-decoded, and `+` decodes to a space, as in HTML form encoding.
  - A literal `+`, such as in `1e+5`, must be sent as `%2B`.
  - `%00` is rejected.
- A `POST` that carries an `Origin` header must also carry `X-Requested-With` (any value), or it
  gets `403 cross-site request`. See [Cross-site requests](#cross-site-requests). Clients that
  are not browsers, such as curl, send no `Origin` and need nothing extra.

### Responses

Every response is `HTTP/1.0` and the connection is closed after it. There is no keep-alive and no
`Content-Length`. The headers are always:

```
Content-Type: application/json
Cache-Control: no-store
```

The body is one compact JSON object with no trailing newline. Errors are `{"err":"<message>"}`.

| Status | When | Messages |
|---|---|---|
| 200 OK | success | |
| 204 No Content | `OPTIONS` preflight (only when `cors` is on) | |
| 400 Bad Request | bad query parameter or value | `bad request`, `missing v`, `missing refs`, `bad value`, `bad encoding`, `too long` (a text longer than the Buf holds) |
| 401 Unauthorized | no credentials, or wrong credentials; sent with `WWW-Authenticate: Basic realm="sedona"` | `auth required`, `bad credentials` |
| 403 Forbidden | no permission, the operation is disabled, or a cross-site `POST` | `denied`, `writes disabled`, `invoke disabled`, `app control disabled`, `cross-site request` |
| 404 Not Found | unknown route, component or slot | `not found` |
| 405 Method Not Allowed | wrong method; sent with `Allow` | `method not allowed` |
| 413 Payload Too Large | more than `maxItems` bulk references, or a query value longer than 255 bytes after decoding | `too many items`, `too long` |
| 429 Too Many Requests | rate limit, login lockout or save limit; sent with `Retry-After` | `rate limited`, `auth locked`, `save rate limited` |

A path whose first segment is not `urlPrefix` never reaches the weblet. The upstream web kit
answers it with `HTTP/1.0 404 404` and an empty body.

## Endpoints

The examples use the demo app (see [below](#the-demo-app-and-the-tests)) on port 18080, with:

```sh
A='-u admin:admin123'
U=http://127.0.0.1:18080/api
```

### `GET /api`: summary

```sh
curl $A $U
```
```json
{"api":"webApi","ver":1,"app":"webApiDemo","device":"demo","user":"admin","maxItems":64,"anonRead":false,"allowWrite":true,"allowInvoke":true}
```

`user` is `null` for an anonymous reader.

### `GET /api/comp/{id}`: one component

```sh
curl $A $U/comp/12
```
```json
{"id":12,"name":"rampA","type":"func::Ramp","parent":11,"path":"/play/rampA",
 "props":{"meta":1,"out":12.5,"min":12.5,"max":100.0,"period":0.0,"rampType":true},
 "actions":[],"children":[],"more":false}
```

(The response is on one line; it is wrapped here for reading.)

- `parent`: `null` for the app (id 0).
- `path`: `"/"` for the app. It is `null` if the component is nested 16 or more levels deep, or
  if the user may not see one of the components on the way (their names are not revealed).
- `props`: only the properties the user may read. See [Permissions](#permissions).
- `actions`: the action names. Use `GET /api/comp/{id}/{action}` to get an action's argument type.
- `children`: each child as `{"id","name","type"}`. Only children the user may see are listed.
  - `?start=N` skips the first N visible children.
  - `?max=M` lists at most M children. M is capped by `maxItems`.
  - `more` is `true` if further visible children follow this page.
- `truncated: true` appears when the properties or actions were cut at `maxItems`.

```sh
curl $A "$U/comp/18?start=1&max=2"
# ... "children":[{"id":20,"name":"c2","type":"types::ConstInt"},{"id":21,"name":"c3","type":"types::ConstInt"}],"more":true}
```

### `GET /api/path/{n1}/{n2}/...`: a component by path

This returns the same object as `GET /api/comp/{id}`, for the component found by walking child
names from the app. `GET /api/path` returns the app itself. Every component on the way must be
visible to the user; the walk stops with `403 denied` at the first one that is not, so names
under a hidden component are never revealed.

```sh
curl $A $U/path/play/rampA
```

### `GET /api/comp/{id}/{slot}`: one slot

For a property:

```sh
curl $A $U/comp/16/in1
```
```json
{"id":16,"slot":"in1","type":"float","config":false,"linked":true,"value":12.5}
```

For an action, `type` is the argument type:

```sh
curl $A $U/comp/17/ai
```
```json
{"id":17,"slot":"ai","type":"int","action":true}
```

- A Buf slot also gets `"asStr":true` or `"asStr":false`.
- `linked` appears when a link writes the property. A value written to a linked property is
  overwritten on the next scan.

### `GET /api/values/{id}`: all readable property values

This is the cheapest way to poll one component.

```sh
curl $A $U/values/17
```
```json
{"id":17,"v":{"meta":1,"z":true,"b":171,"s":52719,"i":-889275714,"l":-3819410105021120785,"f":2.04,"d":256.0,"buf":""}}
```

### `GET /api/values?refs=id.slot,...`: bulk read

The request may carry at most `maxItems` references; more than that gets `413`.

A reference that cannot be read gets an `err` instead of `v`:

- `bad ref`: the text is not `id.slot`
- `not found`
- `denied`
- `not a property`

```sh
curl $A "$U/values?refs=12.out,16.out,4.cred,99.x,abc"
```
```json
{"v":[{"c":12,"s":"out","v":12.5},{"c":16,"s":"out","v":16.0},{"c":4,"s":"cred","err":"denied"},
      {"c":99,"s":"x","err":"not found"},{"ref":"abc","err":"bad ref"}]}
```

### `POST /api/comp/{id}/{prop}?v=...`: write a property

The value is parsed according to the property's type (see [Values](#values)) and set. The
response carries the new value.

```sh
curl $A -X POST "$U/comp/13/out?v=7.25"
```
```json
{"id":13,"slot":"out","type":"float","value":7.25}
```

- A write of a bool, number or float that does not change the value does not fire `changed()`,
  the same as `Component.setX`. A Buf write always fires it, the same as a SOX write
  (`Component.decodeBinary`).
- Writes are never saved. To persist them, invoke `App.save`.
- A browser page must add `X-Requested-With`; see [Cross-site requests](#cross-site-requests).

### `POST /api/comp/{id}/{action}[?v=...]`: invoke an action

```sh
curl $A -X POST "$U/comp/17/ai?v=5"           # int argument
curl $A -X POST "$U/comp/14/setFalse"         # void action (v is ignored)
curl $A -X POST "$U/comp/17/abuf?b64=CQgH"    # Buf argument as base64
curl $A -X POST "$U/comp/0/save"              # App.save: at most once per minSaveInterval
```
```json
{"id":17,"slot":"ai","type":"int","ok":true}
```

The Buf argument of an action can be given in two ways:

- `v=<text>`: the decoded text plus a terminating 0. The Buf's size includes the 0, as
  `Buf.copyFromStr` does.
- `b64=<base64>`: the decoded bytes.

`App.quit`, `restart`, `reboot` and `hibernate`, and `restart` and `reboot` on the
`PlatformService` (which `App.restart` and `App.reboot` call), answer `403 app control disabled`
unless `allowAppControl` is true.

### `OPTIONS` (only when `cors` is on)

The preflight request needs no credentials. The response is:

```
HTTP/1.0 204 No Content
Cache-Control: no-store
Access-Control-Allow-Origin: *
Access-Control-Allow-Methods: GET, POST, OPTIONS
Access-Control-Allow-Headers: Authorization, X-Requested-With
Access-Control-Max-Age: 600
```

## Values

| Type | JSON output | Accepted for writes and invokes |
|---|---|---|
| bool | `true`, `false`, `null` (the null bool) | `true`, `false`, `1`, `0`, `null` |
| byte, short | unsigned number | decimal, `0..255` / `0..65535` (property writes and action arguments) |
| int | number | decimal, full int range |
| long | number | decimal, full long range |
| float, double | number, or `null` for the null value (NaN) and infinities | decimal with optional fraction and exponent, or `null` |
| Buf `@asStr` | string | the decoded text; longer than capacity - 1 is rejected (`too long`), never truncated |
| Buf (binary) | base64 string | base64 (standard alphabet, padded); longer than the capacity is rejected. A `User.cred` must decode to 20 bytes, or be empty. |

The rules for numbers:

- Integers are decimal, with an optional sign. Overflow is rejected; there is no wrapping.
  Hexadecimal, white space and fractions are rejected.
- Floats and doubles: `NaN`, `Infinity` and values out of range are rejected. A double is
  parsed from up to 18 significant digits, and the result is not always correctly rounded
  (it can be off by a few units in the last place).

How floats and doubles are written:

- Zero, and magnitudes from 0.1 up to but not including 1e15, are written like C's `%f` with
  the trailing zeros removed: `12.5`, `20.0`, `56.720001`, `0.123457`. This keeps six decimals.
- Other values are written in scientific notation with up to seven significant digits:
  `1.0e20`, `-2.5e-4`, `1.2345e-3`.
- So every value keeps at least six significant digits, and at most seven or the six decimals.
  **Values are display precision.** A float needs nine digits and a double seventeen to
  round-trip, so reading a value and writing it back can change it slightly (`3.4028235e38`
  reads as `3.402823e38`). Write the value you mean, not the one you read.
- The VM's `%f` is never asked to format a value that could overrun its 32-byte buffer.

How strings are written:

- `"` and `\` are escaped with a backslash.
- Control characters, DEL and bytes 0x80 to 0xff are written as `\u00XX`.

Sedona strings are ASCII, so a byte above 0x7f is shown as the Latin-1 character with that code.
A UTF-8 `é` written through the API reads back as `"Ã©"`.

Values a JavaScript client should handle with care:

- A long above 2^53 loses precision in JavaScript.
- `null` stands for a null float, double or bool, not for a missing value.

## Security

### Authentication

Authentication is HTTP Basic, checked the same way as SOX:

- The user name is the name of a `sys::User` component that is a direct child of the
  `UserService`. User subclasses are not accepted, the same as SOX.
- SHA-1 of the UTF-8 bytes `user:password` must equal the user's 20-byte `cred`.
- A user without a `cred` can never log in.
- A `cred` written through the API must be 20 bytes (base64 of the SHA-1) or empty. Any other
  size gets `400 bad value`, since it would lock the user out.
- The decoded `user:password` is at most 72 bytes.

Header handling:

- The header name and the `Basic` scheme are case-insensitive.
- The base64 decoder is strict and bounded.
- The scratch buffers that held the password and its digest are zeroed after every check.

### Permissions

Every check goes through `User.has()`, so it uses the security groups in `meta`, and access to a
`User` component needs `ua`. The table gives the permission each operation needs.

| Operation | Permission |
|---|---|
| See a component (comp, path, values, children lists) | `or` |
| Read a property | `or` for an `@operator` property, `ar` otherwise |
| Write a property | `ow` for an `@operator` property, `aw` otherwise |
| Invoke an action | `oi` for an `@operator` action, `ai` otherwise |

Rules that follow from this, or that the weblet adds:

- Children the user may not see are left out of lists.
- Requesting such a component directly gets `403 denied`.
- `/api/path` needs `or` on every component along the way, and `path` is `null` when one of
  them is hidden.
- **`User.cred` is never written to a response.** It is left out of property lists and bulk
  reads, a direct read gets `403`, and the answer to a write omits the value.
- Writing `cred` (base64 of the 20-byte digest) needs `ua`, as in SOX. This is how an admin can
  set a password. An empty value clears it, so the user can no longer log in.
- Writing `meta` needs `aw`, as in SOX. That means a user with `aw` can change a component's
  security groups.
- The weblet's own configuration properties can be written by anyone with `aw` on the weblet.
  Put it in a security group of its own if that matters.
- Note that no upstream slot is `@operator`. A user with only operator rights can therefore see
  components but cannot read or change any of their slots.

### Anonymous reads

With `anonRead` true, a request without credentials is checked like a user whose `perm` is
`anonPerm`, keeping only its `or` and `ar` bits. The default `9` gives `or ar` in group 0, like
the demo's `viewer`. Security groups apply as for any user, so a component outside the groups in
`anonPerm` stays hidden. In addition:

- `User` components are never visible.
- `cred` is never readable.
- Writes and invokes always need credentials.

A request that carries credentials is still authenticated, and wrong credentials still get
`401`.

### Brute force and load

- After 5 failed logins, each within 10 seconds of the one before, every request that carries
  credentials gets `429 auth locked` for 10 seconds. A successful login does not reset the
  count, so a user who can log in cannot interleave valid logins to keep guessing another
  user's password. The count is global (the weblet does not see the client address), so an
  attacker can lock out everyone for 10 seconds at a time.
- At most `maxReqPerSec` requests are served per one-second window. The rate limit is checked
  before authentication.

### Cross-site requests

Browsers cache Basic credentials and send them with any request to the device, including a form
on another site posting to `/api/comp/.../...?v=...`. To stop such a forged write or invoke, a
`POST` that carries an `Origin` header (browsers send one with every `POST` they make for a
page) must also carry `X-Requested-With`, with any value; otherwise it gets `403 cross-site
request`.

- A cross-site form cannot add that header.
- A script on another site that adds it needs a CORS preflight. The preflight fails unless
  `cors` is on, and with `cors` on the `*` origin does not let the browser send its cached
  credentials.
- A page of your own adds it: `fetch(url, {method: "POST", headers: {"X-Requested-With": "x"}})`.

`GET` requests change nothing and are not checked. Very old browsers that send no `Origin` with a
form `POST` are not protected.

### What this does not protect

- Basic authentication sends the password in clear on every request, with no TLS. Use the API
  only on a trusted network.
- The digest comparison is not constant-time. SOX's is not either.
- The upstream `web::SpyWeblet` and `SpyRESTWeblet` have no authentication at all. Leave them
  out of apps that use this API.
- Every shipped upstream app has user `admin` with an **empty password**. Change it before
  exposing the API.

## Limits

These come from the upstream web kit, which this kit does not change:

- **URI length:** a URI whose path (the part before `?`) is 256 bytes or more is never
  answered. The handler waits until the client gives up, and the VM spins while it waits. The
  query string is limited only by the request size.
- **Request size:** a request (request line plus headers) larger than about 2 KB is closed
  without a response.
- **Headers: more than 32 request headers crash the VM.** `web::Handler` stores the 33rd header
  past the end of its 32-entry arrays and corrupts the response object, which stops the VM
  ("Invalid memory access" on the Rust VM, "Cannot run VM (100)" on the C VM). Any client can do
  this before authentication; this kit cannot prevent it because the weblet is called only
  after the headers are parsed. Do not expose the web port to untrusted networks. The fix
  belongs upstream: `Handler.work` should stop storing headers once `size == WebParams.max`.
- **Path segments:** at most 32.
- **Concurrency:** one connection is served at a time. An idle or slow client blocks the others,
  and the VM busy-waits.
- **Latency:** a request is answered within one scan, so the latency is about one scan period.
- **Lost output:** the response is written to a non-blocking socket. If the kernel's send buffer
  fills, the rest of the response is lost. This kit keeps responses small: every list is capped
  by `maxItems`, and output goes out in 256-byte writes with no per-line flushes.

The kit's own limits:

- At most 255 bytes of decoded value per parameter; more gets `413 too long`.
- A binary Buf write accepts at most 192 bytes.
- A Buf action argument holds at most 255 bytes of text.
- Bulk references fit in 255 bytes after decoding (`413 too long` otherwise), so in practice
  fewer than the default `maxItems` of 64 fit.

The scratch buffers are static and shared between ApiWeblet instances. This is safe because
WebService serves requests one at a time.

## The demo app and the tests

The demo consists of:

- `ext/scode/webApiDemo.xml`: the platUnix kits plus webApi, `refSize="4"`, tests included.
- `ext/apps/webApiDemo.sax`: an ApiWeblet on port 18080 with the rate limit off. Its
  components:
  - a Ramp held at 12.5
  - ConstFloat, ConstBool and ConstInt components
  - an Add2 linked from the Ramp and the ConstFloat
  - a `sox::SoxCert`, which has one property of each type and actions with every argument type
  - a folder with five children, for paging
  - a `/secret` folder in security group 1

The demo users:

| User | Password | Rights |
|---|---|---|
| `admin` | `admin123` | all permissions |
| `oper` | `oper123` | `or ow oi` |
| `viewer` | `view123` | `or ar` in group 0 only |
| `ghost` | (none) | no cred, so it cannot log in |

Run everything with:

```sh
scripts/webapi-test.sh          # both VMs; or: scripts/webapi-test.sh rust | c
```

The script works in a scratch Sedona home under `$TMPDIR`. It:

1. builds the upstream kits, this kit, the image and the app;
2. runs the unit tests (`svm webApiDemo.scode -utest webApi`) on the Rust VM and on the original
   C VM (docker `sedona-svm32` with qemu);
3. runs the demo app on each VM and sends it the HTTP checks;
4. requires the two VMs' responses to be byte-identical.

While an app runs, the script holds the machine-wide VM lock (`scripts/vm-lock.sh`). It picks a
free web port starting from 18080, or from `WEBAPI_PORT` if set.
