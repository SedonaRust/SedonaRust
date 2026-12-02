# sedona-sox (Rust port) — design

Port of the client half of `sedona.jar`'s packages `sedona.dasp`, `sedona.sox` and
`sedona.web` (Java: `reference/sedona/src/sedona/src/sedona/{dasp,sox,web}`, ~8.6k lines).
The server half of SOX/DASP is Sedona code (kits `sox`, `inet`) running in the VM. Read
the top-level `README.md` first; this document is subordinate to "the reference is the spec".

Status: all three tracks (dasp, web, sox) are done; the crate-wide `#![allow(dead_code)]`
in `lib.rs` is gone (§7).  The shared pieces are `error.rs`, `dasp/dasp_exception.rs`,
`sox/sox_exception.rs`, `dasp/dasp_const.rs`, and `tests/common` (the VM lock).
Integrated (§10): the ports of `DaspTest`, `SoxTest`, `SecurityTest`, `PstoreTest` run in
the Rust `sedonac -test`, and `scripts/sedonac-gate.sh` step 5 compares them, client and VM
side, with the oracle transcripts.

---

## 1. The oracle

The original `sedonac -test` SOX tests fail in `testdata/golden/sedonac-test.out` only
because the original 64-bit host `svm` cannot run images. So the oracle for behaviour is
**the original Java client and tests talking to the Rust VM**:

```sh
REF="$TMPDIR/sedona-ref-$$"; cp -R reference/sedona "$REF"
cp target/release/svm "$REF/bin/svm"
. scripts/vm-lock.sh; take_vm_lock || exit 1          # see §8: port 1876 is shared
# AbstractSoxTest runs Runtime.exec("svm kits.scode app.sab") in $REF/test: the JDK
# resolves a bare "svm" through PATH, not the working directory, so put bin/ on PATH.
PATH="$REF/bin:$PATH" "$REF/bin/sedonac.sh" -test SoxTest      # or DaspTest, SecurityTest, PstoreTest
```

`DaspTest` needs no VM (client and server sessions are both Java), so it does not need
the lock. `tests/java/run-oracle.sh` does this for the four classes and stores the
transcripts in `tests/data/oracle/<Test>.raw.out` (stdout and stderr merged; `SERVER=svm32`
does the same against the original 32-bit C VM under qemu, `tests/data/oracle/svm32`: the
normalized transcripts are identical).  `tests/java/normalize_oracle.py` derives
`<Test>.out` / `<Test>.server.out` from them and is the normalization the gates use (the
same rules are ported in `crates/sedonac/tests/gate_test_suite.rs`): the client lines
(timings -> `[<ms>]`, the home -> `<home>`, `DROPPING <seq>` -> the offset from the
session's first sequence number, which is deterministic; the `DROPPING msgType=5`
keep-alive drops, whose position depends on timing, compared by count), and separately the
VM's `[s] ` lines (buildDate -> `<date>`, one block per VM run whose final `closed <id>`
line may be missing on either side, because the test kills the VM right after closing
its session).  Session ids come from the VM's `rand` and are compared.

## 2. Cross-cutting decisions

### 2.1 Naming

One module per Java class, snake_case, as in `crates/sedona` (`DaspSocketInterface` ->
`dasp::dasp_socket_interface`). Methods keep their Java names in snake_case. Overloads get
suffixes, following `crates/sedona`'s convention:

| Java overload | Rust |
|---|---|
| `connect(addr, port, user, pass)` / `connect(..., Hashtable)` | `connect` / `connect_with(.., Option<&DaspOptions>)` |
| `SoxClient.connect()` / `connect(Hashtable)` | `connect` / `connect_with` |
| `DaspSession.send(byte[])` / `send(byte[], off, len)` / protected `send(DaspMsg)` | `send` / `send_range` / `send_msg` (crate) |
| `DaspSession.close()` / `close(int, String)` | `close` / `close_with` (crate) |
| `ISoxComm.request(Msg)` / `request(Msg[])` | `request` / `requests` |
| `SoxClient.load(int)` / `load(int[])` / `load(int[], boolean)` | `load` / `load_many` / `load_checked` |
| `update/subscribe/unsubscribe(SoxComponent, mask)` / `(SoxComponent[], mask)` | `x` / `x_many` |
| `readProp/invoke/write(SoxComponent, ..)` / `(int compId, ..)` | `x` / `x_id` |
| `links(SoxComponent)` / `links(int)` | `links` / `links_id` |
| `applyToCache(Msg)` / `(Msg, boolean)` | `apply_to_cache` / `apply_to_cache_mask` |
| `SoxExchange.receive(Msg)` / `receive(long)` | `receive_response` / `receive` |
| `SoxFile.make(File)` / `make(Buf)` | `sox_file::make` / `sox_file::make_buf` |
| `CacheItem.stale()` / `stale(long)` | `stale` / `set_stale` |
| `WebMsg.get(name)` / `get(name, def)` | `get` / `get_or` |
| `WebUtil.getCompressor(String)` / `(int)` | `get_compressor_by_name` / `get_compressor_by_code` |
| `Compressor.decompress(int)` / `(String)` | `decompress_int` / `decompress_str` |
| `ByteUtil.hexDump(b)` / `(b, off, len)` / `(out, b, off, len)` | `hex_dump` / `hex_dump_range` / `hex_dump_to` |
| `dump()` / `dump(PrintWriter)` | `dump` / `dump_to(&mut dyn Write)` |
| `WebServer.loop()` (keyword) | `run_loop` |

### 2.2 Errors

`crate::Error` (`error.rs`, complete) keeps the exception classes apart because callers
branch on them: `catch (DaspException e) { e.errorCode }` (SoxTest, DaspTest),
`catch (SoxException e)` (SoxTest), `catch (Schema.MissingKitManifestException)`
(SoxClient.loadSchema), `catch (IllegalStateException e) { e.getMessage() }` (DaspTest).

| Java | Rust |
|---|---|
| `DaspException` (an `IOException`, with `errorCode`, `cause`) | `Error::Dasp(DaspException)`; `toString` appends ` (err=0x..)` |
| `SoxException` (a `RuntimeException`, with `cause`) | `Error::Sox(SoxException)` |
| `Schema.MissingKitManifestException`, `XException` from `Schema.load` | `Error::Schema(sedona::SchemaError)` |
| every JDK exception (`IOException`, `EOFException`, `IllegalArgumentException`, `IllegalStateException`, `NumberFormatException`, `NullPointerException`, `ClassCastException`, `ArrayIndexOutOfBoundsException`, `UnknownHostException`, ...) | `Error::Java(sedona::util::Exception)` (class name + message) |
| `std::io::Error` from sockets/files | `Error::Java` via `From` (the JDK class by kind); a socket **read timeout** is not an error, it is the original's `SocketTimeoutException` that the receiver loop swallows |

`web` throws only `IOException`s and is independent of the other two modules, so it uses
`sedona::util::Result` directly (it converts into `crate::Error` with `?`).

Checked-or-not makes no difference in Rust: every Java method that can throw returns
`Result`. Where the original *catches and prints* (`e.printStackTrace()`), the port prints
`Error::to_java_string()` (or `Exception::to_java_string()`) on stderr, without stack
frames, as `crates/sedonac` does. Never `unwrap` on input- or network-dependent paths; a
`todo!()`-free module must not panic on a malformed packet (the Java receiver threads
catch `Throwable` and keep running — so must ours: catch errors, print, continue).
Library output goes through `jprintln!` / `jeprintln!` (`java::system`), never `println!` /
`eprintln!`: a Java `PrintStream` ignores a write error (closed pipe) where `println!`
panics, which would kill the `SoxReceiver` and hang the next request. The web track's
`web::out_print` / `web::out_println` are the same thing plus a per-thread capture for tests
(and an explicit flush); web code uses those.

Fields that can be `null` in Java and are dereferenced unguarded (`client.util` after a
close, `comm.session()` in `FileTransfer` after a disconnect) become
`Error::null_pointer(..)` (`java.lang.NullPointerException`), not panics.

### 2.3 JDK stand-ins (`src/java`)

| Need | Item | Owner |
|---|---|---|
| `java.util.Random` shared by the socket (session ids, nonces, first sequence numbers); must be thread-safe | `java::random::JavaRandom` (48-bit LCG, `AtomicI64` seed) | (a) |
| `InetAddress.toString()` (`/1.2.3.4`, IPv6 uncompressed), `getByName`, `getLoopbackAddress` | `java::inet` | (a) |
| `java.util.Properties` **iteration order and `toString()`**: on the wire (FileTransfer request headers), in `VersionInfo.dump`, and printed by SoxTest. Since JDK 9 this is the `ConcurrentHashMap` order, not `Hashtable`'s; `sedona::util::Properties` is insertion-ordered and does not fit | `java::properties::JavaProperties` | (c) |
| reentrant `synchronized` (SoxClient's methods call each other and listeners call back) | `java::monitor::ReentrantMonitor` (no data, just the lock) | (c) |
| `System.out` / `System.err` that swallow write errors | `java::system` (`jprintln!`, `jeprintln!`) | all |

Other order-sensitive maps: `WebUtil`'s static `HashMap`s (`WebUtil.main` prints
`hdrCodesByName` in iteration order) use `sedona::util::java_hash_map::JavaHashMap`;
`WebMsg`'s `TreeMap(caseInsensitiveComparator)` is a `BTreeMap<HeaderName, String>`.
Maps whose order is never observed (DASP session table, options, the web `Cache`) are std
`HashMap`s.

Strings: DASP `Str` headers and SOX strings are ASCII on the wire; Java's `new String(..,
"UTF-8")` replaces malformed input instead of failing — use `String::from_utf8_lossy`.
`Msg.command()` / `replyNum()` are **signed** bytes (`replyNum=-1` in traces), and fail
with `ArrayIndexOutOfBoundsException` on a payload shorter than the index, as Java's
`bytes[0]` / `bytes[1]` do (that exception decides whether the session is closed). `int`
arithmetic wraps (`SendWindow.seqNum++`, `nextInt() & 0xffff`): use `wrapping_*`.

## 3. dasp (track a)

### 3.1 Threads

| Java thread | Rust |
|---|---|
| `DaspSocketInterface.Receiver` ("DaspSocketInterface.Receiver"), one per interface | `std::thread` with that name. Loop while `socket.is_alive`: `iface.receive(&mut packet)` into a reusable `ABS_MAX_VAL` packet, then `DaspSocket::dispatch`. A timeout (`WouldBlock`/`TimedOut`) is ignored; other errors are printed while alive. |
| `HouseKeeping` ("DaspSocket.HouseKeeping"), one per interface | `std::thread`: every ~100 ms (`snooze = 100 - elapsed`, sleep only if > 5) call `house_keeping()` on each session whose `iface` is this interface (`Arc::ptr_eq` on the data pointer). Errors printed while alive. |
| (caller threads) | `connect`, `send` (may block on a full send window), `receive` (blocks on the queue). |

Java threads here are not daemons and are stopped with `interrupt()` plus closing the
socket. Rust threads are detached; `stop()` clears the alive flag and they exit within one
poll interval: the default interface reads with a 250 ms timeout
(`DefaultDaspSocketInterface::RECEIVE_POLL_MS`) and house keeping sleeps ≤ 100 ms. A custom
`DaspSocketInterface::receive` must also return within a bounded time. `stop` does not
join: it drops the `JoinHandle`s, so it can run on one of those threads (`DaspSocket::close`
from a listener).

`wait/notify` -> `Mutex` + `Condvar`, one pair per Java monitor that is waited on
(`ReceiveQueue`, `SendWindow`). Where Java waits once with a timeout and `break`s
(`ReceiveQueue.dequeue`), do the same: one `wait_timeout`, so an early wake-up returns
`None` exactly like the original.

### 3.2 Ownership

* `DaspSocket` is `Arc<DaspSocket>`. Created by `open` / `new` (returns `Arc`); interface
  threads, sessions and `SoxClient`s hold it. It lives until `close()`.
* `DaspSession` is `Arc<DaspSession>` (socket table, house keeping, the `SoxExchange`, the
  caller, `DaspTestHooks`). Made with `Arc::new`; the constructor binds `test.session`
  strongly (`Mutex<Option<Arc<DaspSession>>>`), a session <-> hooks cycle that nothing
  breaks (a known leak). `session.socket` is a strong `Arc<DaspSocket>`: the
  socket <-> session cycle is broken by `shutdown` (`socket.free(self)`), and `close()`
  shuts every session down.
* `DaspSocketInterface` is `Arc<dyn DaspSocketInterface>`; its base holds the socket as a
  `Weak` (set by `start`), the threads hold a strong clone while running.
* `DaspMessage.session` is a `SessionRef`: `Weak` while the message sits in the session's
  own queue (set by `DaspSocket::dispatch` with `Arc::downgrade`), made `Strong` when it is
  dequeued or put on the socket's queue (`hold_session`).
* `DaspSession.host` is `Option<IpAddr>` only because the white-box tests construct a
  session with a `null` host.

### 3.3 Locks and their order

| Java | Rust |
|---|---|
| `synchronized (sessions)` | `DaspSocket.sessions: Mutex<HashMap<i32, Arc<DaspSession>>>` |
| `synchronized (interfacesLock)` | `DaspSocket.interfaces: Mutex<Vec<Arc<dyn ..>>>` |
| `volatile isAlive` | `AtomicBool` |
| `Random` (internally atomic) | `JavaRandom` (atomic) |
| `synchronized (sendPacket)` | `DaspSocketInterfaceBase.send_packet: Mutex<DatagramPacket>` |
| `DaspSession`: `synchronized (this)` in `shutdown`, `volatile isClosed` | `is_closed: AtomicBool` won by `compare_exchange` — exactly one caller runs the shutdown body |
| other session fields (plain fields shared by 3 threads) | atomics (`remote_id`, tuned sizes/timeouts, counters, `last_send/receive`), `Mutex` for strings/objects |
| `ReceiveQueue` monitor | `Mutex<state>` + `Condvar` |
| `ReceiveWindow` monitor | `Mutex<state>` |
| `SendWindow` monitor | `Mutex<state>` + `Condvar`; `is_alive` atomic |

Lock order (never acquire leftwards while holding rightwards):
`sessions | interfaces` (copy out, release) -> `send_window` -> `receive_window` ->
`send_packet`. `ReceiveQueue` is a leaf.

**No dasp lock is held while shutting a session down or calling a listener.** In Java a
failed send inside `SendWindow.sendRetries` (sendWindow monitor held) calls
`session.shutdown`, which re-enters the send window (`kill`) and calls the
`DaspSession.Listener` — fine with reentrant monitors, a deadlock with `Mutex`. So:

* `DaspSocketInterface::send_session_msg`, `DaspSocket::send_msg` and
  `DaspSession::send_msg` return `Result<(), String>` (the error message) instead of
  shutting down; the outermost caller, after releasing its locks, calls
  `shutdown(&msg)` (and, when `traceSend`, prints `ERROR: DaspSocket error on send - ..`
  where the original does).
* `SendWindow::kill` / `ReceiveQueue::kill` only flip the atomic and `notify_all`; a
  blocked waiter waits with a timeout (e.g. 100 ms) and re-checks the flag, so a
  notification racing with the check is never lost for long.
* `shutdown` and the listener run with nothing locked; the listener (`SoxExchange`'s)
  may call `close()` on the same session (returns at once: already closed).

### 3.4 Sockets and pluggability

`DaspSocketInterface` (abstract class) -> trait with the four abstract methods
(`routes`, `send`, `receive`, `close`) plus an embedded `DaspSocketInterfaceBase` for the
concrete state (the pattern of `sedona::ComponentBase`); concrete methods are inherent on
`dyn DaspSocketInterface` (`start(self: &Arc<Self>, ..)`, `stop`, `num_*`,
`send_session_msg`). `Any` is a supertrait (trait upcasting, Rust ≥ 1.86) so
`DaspSocket::port()` can downcast `interfaces[0]` to `DefaultDaspSocketInterface`.
`DaspSocket::route` picks the **last** added interface that routes the address.

`DefaultDaspSocketInterface` wraps a `UdpSocket` bound to `0.0.0.0:port` (ephemeral for
`-1`); the receiver reads from a `try_clone` with a read timeout; `close` marks it closed
and drops the send handle. `java.net.DatagramPacket` -> `dasp::DatagramPacket` (buffer,
length, address, port).

Protected extension points that nothing in the tree overrides
(`DaspSocket.createDaspSession`, `getDiscoveryAddress`; `DaspSession`'s protected
constructor, `receiveAny`, `send(DaspMsg)`) are ordinary methods; subclassing them is not
supported. `DaspSocket::new` and `DaspSession::new` are public for alternative interfaces
and the white-box tests.

### 3.5 Options and test hooks

`Hashtable options` (strings plus the `dasp.test` object) -> `DaspOptions { props, test }`.
`option(options, key, def)` reads `props`, then `sedona::env` (`Env.getProperty`); a
malformed number is `NumberFormatException` (session construction fails). `connect(..,
null)` uses `System.getProperties()` = `DaspOptions::system()` (empty: the JVM has no
`dasp.*` system properties unless given `-D`).

`DaspTestHooks` (a class tests subclass) -> trait `DaspTestHooks: Any + Send + Sync` with
`receive`/`send` provided methods and an embedded `DaspTestHooksBase` holding the bound
session (`Mutex<Option<Arc<DaspSession>>>`, strong, see §3.2: the same hooks object is rebound by each session that
receives it, as SoxTest's three connects do). `session()` and `send_seq_num()` are inherent
on `dyn DaspTestHooks`. Hooks take `&self` (called from receiver/house-keeping threads while
a test thread mutates the drop list): implementors use interior mutability. Tests get
their concrete type back from `session.test` by upcasting to `Arc<dyn Any + Send + Sync>`
and `downcast`.

`DaspTestHooks.runWhiteboxTests()` -> `dasp_test_hooks::run_whitebox_tests()`, which runs
the package-private `SendWindow::main` and `ReceiveWindow::main` (crate-private here).
Their lines are in the golden output: `  SendWindow Success: 152 verifies [..ms]`,
`  ReceiveWindow Success: 5600001 verifies [..ms]`.

### 3.6 Behaviour to keep (bugs included)

* `authenticate`: `algorithm != "SHA-1"` is a reference comparison — only an *absent*
  DIGEST_ALGORITHM header passes (`DaspMsg::digest_algorithm_is_default`).
* `dispatch`: a DISCOVER message prints `  Discover response:  host=/a.b.c.d  port=n` and
  adds to `discovered` (NPE in Java if `discover` was never called — keep as an error that
  the receiver loop prints), then *falls through* to the session lookup.
* HELLO without an acceptor: `IllegalStateException("Received hello with no acceptor")`,
  printed by the receiver loop.
* `close_with(-1, ..)` sends CLOSE twice, 50 ms apart; `i32::MAX` omits the error code.
* `ReceiveQueue.enqueue` accepts anything once killed; `SendWindow.sendRetries` ignores
  `maxSend` ("MG - do not implement maxSend timeouts right now").
* `trace` uses `SimpleDateFormat("HH:mm:ss.SSS")` in local time, `Buf.toString` for
  payloads, `(char)payload[0]`.

## 4. sox (track c, after a)

### 4.1 Handles and identity

* `SoxClient` is a clonable handle `SoxClient(Arc<SoxClientShared>)`, deref to the shared
  state for the public final fields (`client.username`, `client.port`, `client.socket`).
  `ptr_eq` is Java `==` (`checkMine`).
* `SoxComponent` is `Arc<SoxComponent>`; the tests compare by identity
  (`ca.parent() == capp`, `cb.children()[0] == cr`), which is `Arc::ptr_eq`. The client's
  cache holds components strongly; a component holds its client **strongly** (as Java's
  `final SoxClient client`), so a held component keeps its client working after the last
  handle is dropped; the cycle is broken when the exchange closes and replaces the cache.
  The exchange holds the client weakly; the client holds the exchange as
  `Arc<dyn ISoxComm>`.
* `SoxExchange` is `Arc<SoxExchange>` made with `Arc::new_cyclic` (`self_ref`) so it can
  pass `Arc<dyn ISoxComm>` of itself to a `FileTransfer`. The `SoxReceiver` thread holds
  a strong `Arc<SoxExchange>` until the exchange is closed.

### 4.2 SoxComponent and `sedona::Component`

`SoxComponent extends Component` in Java. Here the immutable part (`client`, `id`) is in
the `SoxComponent` and everything the caller's thread and the receiver thread both write
(name, parent, children, links, permissions, subscription, slot values, listener) is in one
`SoxComponentState` behind a `Mutex`. **`SoxComponentState` implements
`sedona::Component`** (it embeds the `sedona::ComponentBase` — type plus slot values — and
a copy of the id), so the inherited Java getters/setters are available on the guard:
`comp.lock().get_int_named("status")`, `comp.lock().get(&slot)`. The type is
`sedona::Type` (a cheap handle into the session's `sedona::Schema`); slots are
`sedona::Slot`, values `sedona::Value`, links `sedona::Link`.

Rules: the state mutex is held only to read/write state — never across a network call, a
`SoxComponentListener` callback (`fire_changed` runs after release) or a cache operation
(`set_children` computes removed ids under the lock, removes them from the cache after);
never two component locks at once.

`SoxUtil` (schema + version + apply logic) is `Clone` (handles and `Arc`s). The client
keeps it in `Mutex<Option<SoxUtil>>` and clones it out before applying, so listeners never
run under that mutex. `VersionInfo` is shared as `Arc<VersionInfo>` once its `props` are
filled. `SoxUtil.apply` with no cached component only creates one for a `'t'` message.

The `add` error message names the value's Java class (`sedona.Int`, ...). `Value`'s
`class_name` is private in `crates/sedona`; reproduce the mapping locally in `sox` rather
than changing `crates/sedona` (or, if changed, report it).

### 4.3 Threads and locks

| Java | Rust |
|---|---|
| `SoxReceiver` thread ("SoxReceiver"): `exchange.receive(1000)`, dispatch `'e'` -> `client.applyToCache`, `'k'`/`'z'` -> `fileTransfer`, else `exchange.receive(msg)` | `std::thread`; `kill()` sets a flag (Java `interrupt()`); loop ends when the exchange is closed or killed. A `'k'` with no transfer (Java NPE) is printed and ignored. Each iteration runs under `catch_unwind` (a panic is reported by the hook and the loop goes on); a `java.lang.Error` (`StackOverflowError` from `cache_remove` on a cyclic tree) is not caught by Java's `catch (Exception e)`, so it ends the thread with `Exception in thread "SoxReceiver" ..`. |
| `synchronized` SoxClient methods (reentrant; listeners may call back) | `SoxClientShared.lock: ReentrantMonitor`; every Java-`synchronized` public method enters it. `applyToCache`, `cache`, `close`, `session`, `isClosed`, `readPstoreFile`, listener management do **not** (as in Java). |
| `cache` array, `util`, `comm` fields | data `Mutex`es, held only for the access |
| `Vector listeners` + `synchronized (listeners)` | `listeners: Mutex<Vec<..>>` (held for the access) + `listeners_monitor: ReentrantMonitor` held by add/remove and across `closed()`'s callbacks, which walk the live list by index |
| `subscribeSyncLock` with `wait(250)` / `notifyAll` (batchSubscribe waits while holding the client monitor; the receiver notifies without it) | `subscribe_sync_lock: Mutex<()>` + `subscribe_sync_cond` |
| `volatile allTreeEvents` (plain in Java) | `AtomicBool` |
| `SoxComponent` `synchronized` setChildren/addChild/removeChild + unsynchronized fields | `SoxComponent.state: Mutex<SoxComponentState>` |
| `SoxExchange` monitor: `synchronized` `connect` / `getFile` / `putFile` / `renameFile`, the request batch (`wait(500)` / `notify`) and `receive(Msg)` | `monitor: ReentrantMonitor` with `wait_timeout` / `notify` (a wait releases every hold, as Java's); the batch data is `batch: Mutex<Batch>`, held only for the access. A get keeps the monitor while waiting for chunks, so a response-type datagram arriving then blocks the receiver, as in Java |
| `volatile closing` | `AtomicBool` |
| `FileTransfer.lock` (`wait(1000)`/`notifyAll`) + unsynchronized `chunkQueue` | `state: Mutex<FileTransferState>` + `Condvar`; not held across `comm.request` / `comm.send` |

Order: `SoxClient.lock` -> `SoxExchange.monitor` -> `FileTransfer.state` /
`SoxExchange.batch` -> data mutexes (`cache`, `util`, `comm`, component state) -> dasp locks.
The receiver thread takes `SoxExchange.monitor` (in `receive(Msg)`, as in Java), `batch`,
`file_transfer`, `FileTransfer.state`, data mutexes and `subscribe_sync_lock`, never the
client monitor.

Close sequence (`SoxExchange.close`, also reached from the DASP session listener on a
dasp thread): set `closing` (return if set), kill the receiver, close the session, reset
the client's cache (1024 empty entries), `allTreeEvents = false`, `util = None`, call
`client.close()` (comes back to `exchange.close()`, cut by `closing`), notify
`SoxClient.Listener`s, clear `closing`. After a close, `readSchema` fails with
`NullPointerException` like the original (util is gone).

### 4.4 Files

`SoxFile` -> trait (`Send`); `LocalFile` (a `File` opened like `RandomAccessFile`: `"w"`
means `"rw"` + truncate) and `MemoryFile` over a `SharedBuf = Arc<Mutex<Buf>>` that the
caller keeps (readPstoreFile, `tryResolveMissing`, tests read the buffer after the
transfer). The transfer takes the file by value (`Box<dyn SoxFile>`) because the receiver
thread writes chunks into it. Request headers and the returned response headers are
`JavaProperties` (order on the wire, see §2.3). `TransferListener` is
`Arc<dyn TransferListener>`.

### 4.5 Done (track c)

Tests: `tests/sox_vm.rs` runs one scripted session (connect, version, schema, tree,
update/dump, readProp, write, subscribe + events, add, rename, reorder, link/unlink/links,
delete, queryService, invoke `App.save`, all-tree-events, unsubscribe, file put/get with
chunkSize/offset/empty/local files, renameFile, close, and the errors of most of these)
with the Java client (`tests/java/SoxScript.java` on the original jar) and with the Rust
client, each against a fresh Rust VM through a recording proxy: the printed results and
the SOX payloads of both directions (requests, responses, events, chunks) are identical.
`tests/sox_main_cli.rs` runs `sedonac sedona.sox.Main ...` (and the `sedona.dasp` /
`sedona.web` mains) with the Java and the Rust `sedonac` and compares stdout, exit code and
the first stderr line.  `java::properties` is checked against JDK 21 (resizes included).

Additions inside track (c)'s files: `SoxComponent::with_client` (a component with a strong,
possibly absent, client: `SoxUtil::new(schema, ..)` has none), `SoxUtil::for_shared`,
`SoxComponent::raw_subscription` (the field without the allTreeEvents bit, which
`unsubscribe` and `applyEvent` read), `sox_client::lock`, `msg::{rd, jchar}` (crate).
Faithfully kept: `receiveClose` does not notify (a put waits for the 1 s timeout),
`applyToCache` of a non-tree event for an uncached component is the original's
`NullPointerException` (printed by the receiver as `ERROR: dispatching event`), the
`batchSubscribe` `currentTimeMillis` / `ticks` mix-up.

## 5. web (track b)

Independent of `dasp` and `sox`. `InputStream` -> a small trait (`read() -> -1 at end`,
`read_buf`, `available`) with `ByteArrayInputStream` and `BufferedInputStream`
(`BufReader<TcpStream>`; `available` = buffered bytes, plus what the socket has ready if
cheaply knowable — `WebReq.readText` sizes the body with it). `OutputStream` ->
`&mut dyn std::io::Write`. `WebReq` / `WebRes` embed a `WebMsg` and deref to it. Keep the
original's quirks: `WebRes.readText` rejects valid `HTTP/1.x` lines (inverted check),
`writeText` prints the body as hex on stdout instead of writing it, `writeHeader` silently
drops headers without a compressor (its `hc < 0` HDR_STR_UNC branch, which would also fall
through to a coded write, is unreachable: every name with a compressor has a code), and
`readStr` turns end-of-stream into `invalid char:` followed by the character U+FFFF.
`WebServer`: one accept thread plus a thread per connection; `stop` does not unblock
`accept` (neither does `interrupt()`).

Done (track b).  Signature change: `byte_util::hex_dump_range` and `hex_dump_to` return
`sedona::util::Result<()>` (the original's `ArrayIndexOutOfBoundsException` from
`System.arraycopy` when `offset + length` runs past the array; the stdout variant then
prints nothing, as the unflushed `PrintWriter` does).  Tests: `src/web/corpus_tests.rs`
(416-case corpus `tests/data/web/corpus.txt` vs the Java driver `tests/java/WebCorpus.java`
on the original jar, output `corpus.out`; `WebUtil.main` vs `webutil-main.out`; both
regenerated by `tests/java/run-web-oracle.sh`) and `tests/web_server_diff.rs` (Java and Rust
`WebServer` side by side via `tests/java/WebServerDriver.java` / `examples/web_server.rs`,
same raw requests, byte-identical responses, stdout and stack-trace lines).  The only
input the port cannot represent is a lone UTF-16 surrogate in a header/URI string.

## 6. Class -> Rust item table

| Java | Rust item | file | track |
|---|---|---|---|
| `sedona.dasp.DaspAcceptor` | trait `dasp::DaspAcceptor` | `dasp/dasp_acceptor.rs` | a |
| `DaspConst` | consts in `dasp::dasp_const` (+ `DaspSocket::SOCKET_QUEUING/SESSION_QUEUING`) | `dasp/dasp_const.rs` | done |
| `DaspException` | `dasp::DaspException`, `Error::Dasp` | `dasp/dasp_exception.rs` | done |
| `DaspMessage` | `dasp::DaspMessage` (deref `DaspMsg`) | `dasp/dasp_message.rs` | a |
| `DaspMsg` | `dasp::DaspMsg` | `dasp/dasp_msg.rs` | a |
| `DaspSession`, `DaspSession.Listener` | `dasp::DaspSession`, trait `dasp::DaspSessionListener` | `dasp/dasp_session.rs` | a |
| `DaspSocket` | `dasp::DaspSocket` | `dasp/dasp_socket.rs` | a |
| `DaspSocketInterface`, `.Receiver`, `.HouseKeeping` | trait `dasp::DaspSocketInterface` + `DaspSocketInterfaceBase`; threads inside | `dasp/dasp_socket_interface.rs` | a |
| `DaspTestHooks` | trait `dasp::DaspTestHooks` + `DaspTestHooksBase`, `DefaultDaspTestHooks`, `run_whitebox_tests` | `dasp/dasp_test_hooks.rs` | a |
| `DefaultDaspSocketInterface` | `dasp::DefaultDaspSocketInterface` | `dasp/default_dasp_socket_interface.rs` | a |
| `DiscoveredNode` | `dasp::DiscoveredNode` | `dasp/discovered_node.rs` | a |
| `ReceiveQueue`, `.FullException` | `dasp::receive_queue::{ReceiveQueue, FullException}` (crate) | `dasp/receive_queue.rs` | a |
| `ReceiveWindow` | `dasp::receive_window::ReceiveWindow` (crate) | `dasp/receive_window.rs` | a |
| `SendWindow`, `.Packet` | `dasp::send_window::SendWindow` (crate) | `dasp/send_window.rs` | a |
| `java.net.DatagramPacket` | `dasp::DatagramPacket` | `dasp/datagram_packet.rs` | a |
| `Hashtable` options | `dasp::DaspOptions` | `dasp/dasp_options.rs` | a |
| `sedona.sox.FileTransfer` | `sox::FileTransfer` | `sox/file_transfer.rs` | c |
| `ISoxComm`, `.TransferListener` | traits `sox::ISoxComm`, `sox::TransferListener` | `sox/isox_comm.rs` | c |
| `KitVersion` | `sox::KitVersion` | `sox/kit_version.rs` | c |
| `Main`, `.Progress` | `sox::main::{main, usage, command, version, get, put, Progress}` | `sox/main.rs` | c |
| `Msg` | `sox::Msg` (deref `sedona::Buf`) | `sox/msg.rs` | c |
| `SoxClient`, `.Listener` | `sox::SoxClient` (+ `SoxClientShared`), trait `sox::SoxClientListener` | `sox/sox_client.rs` | c |
| `SoxComponent` | `sox::SoxComponent` + `sox::SoxComponentState` (impl `sedona::Component`) | `sox/sox_component.rs` | c |
| `SoxComponentListener` | trait `sox::SoxComponentListener` | `sox/sox_component_listener.rs` | c |
| `SoxException` | `sox::SoxException`, `Error::Sox` | `sox/sox_exception.rs` | done |
| `SoxExchange` | `sox::SoxExchange` | `sox/sox_exchange.rs` | c |
| `SoxFile`, `.LocalFile`, `.MemoryFile` | trait `sox::SoxFile`, `sox_file::{LocalFile, MemoryFile, make, make_buf, SharedBuf}` | `sox/sox_file.rs` | c |
| `SoxReceiver` | `sox::sox_receiver::SoxReceiver` (crate) | `sox/sox_receiver.rs` | c |
| `SoxUtil` | `sox::SoxUtil` | `sox/sox_util.rs` | c |
| `VersionInfo` | `sox::VersionInfo` | `sox/version_info.rs` | c |
| `sedona.web.ByteUtil` | `web::byte_util::{hex_dump, hex_dump_range, hex_dump_to}` | `web/byte_util.rs` | b |
| `Cache` | `web::Cache` | `web/cache.rs` | b |
| `CacheItem` | `web::CacheItem` | `web/cache_item.rs` | b |
| `WebMsg` | `web::WebMsg` (+ `HeaderName`) | `web/web_msg.rs` | b |
| `WebReq` | `web::WebReq` | `web/web_req.rs` | b |
| `WebRes` | `web::WebRes` | `web/web_res.rs` | b |
| `WebServer` | `web::WebServer`, `web::web_server::main` | `web/web_server.rs` | b |
| `WebUtil`, `Compressor` + 5 subclasses | `web::web_util::*`, enum `web::web_util::Compressor` | `web/web_util.rs` | b |
| `java.io.InputStream` subset | trait `web::InputStream`, `ByteArrayInputStream`, `BufferedInputStream` | `web/input_stream.rs` | b |
| `java.util.Random` | `java::JavaRandom` | `java/random.rs` | a |
| `InetAddress` | `java::inet` | `java/inet.rs` | a |
| `java.util.Properties` order | `java::JavaProperties` | `java/properties.rs` | c |
| reentrant monitor | `java::ReentrantMonitor` | `java/monitor.rs` | c |

## 7. Ownership split

Three tracks, (a) and (b) in parallel, (c) after (a). Each track owns its files (the table
above) and **does not edit another track's files or the shared, complete ones**
(`lib.rs`, `error.rs`, `dasp_exception.rs`, `sox_exception.rs`, `dasp_const.rs`,
`tests/common/mod.rs`). Public signatures in the skeleton are the contract: a track may add
private helpers, private fields and `pub(crate)` items inside its own files, but changing a
`pub` signature another track uses needs a note in the final report (and this document).

| Track | Files | Depends on | Done when |
|---|---|---|---|
| (a) dasp | `src/dasp/*` (except the done files), `src/java/random.rs`, `src/java/inet.rs` | `crates/sedona` (Env, ticks, sha1, user_util, text_util, Buf) | `run_whitebox_tests` prints 152 / 5600001 verifies; a Rust port of `DaspTest` (both queuing modes, drops, bad user/pass, close) passes against itself; a Rust client connects to the Rust VM's sox service (lock held); interop with the Java DASP stack (Java client -> Rust server socket and vice versa, `DaspTest`-style) |
| (b) web | `src/web/*` | `crates/sedona` | `WebUtil.main` output equals the original's (`sedonac.sh sedona.web.WebUtil`); unit tests of the binary/text encodings against bytes produced by the Java classes; `WebServer` echo checked over a loopback TCP connection |
| (c) sox | `src/sox/*` (except `sox_exception.rs`), `src/java/properties.rs`, `src/java/monitor.rs` | (a), `crates/sedona` (Schema, Value, Component, ManifestDb, manifest_zip_util, Version, KitPart) | Rust ports of `SoxTest`, `SecurityTest`, `PstoreTest` against the Rust VM give the same lines/verifies as the oracle run (§1); `sox.Main version` against a running VM matches the Java client's output |

When a track is done it removes its module from the crate-level `#![allow(dead_code)]`
(replace the crate-wide allow by `#[allow(dead_code)]` on the modules still in progress, or
drop it when all three are done) and leaves no warnings.

Tests live in `crates/sedona-sox/tests/` (integration) and in-module `#[cfg(test)]`
(unit). Test files are named per track (`dasp_*.rs`, `web_*.rs`, `sox_*.rs`) so the tracks
do not collide.

## 8. VM lock and integration

**UDP port 1876**: the VM's sox service binds it and several agents may run VMs
concurrently (the VM test suite, `svm x86-test.scode -test`, binds TCP 1972 / UDP 1973 in
the same way). Any test or script that starts a VM on a fixed port must hold the
machine-wide lock: an `flock(2)` on the regular file `$TMPDIR/sedona-vm.lock`. The kernel
releases it when the holder exits or is killed, so there are no stale locks to take over;
the file is never removed. Rust tests use `tests/common::VmLock::acquire()` (released on
drop, including on panic; the same code is in `crates/sedonacert/tests/common`,
`crates/svm/tests/common` and `crates/sedonac/src/test/abstract_sox_test.rs`). Scripts
source `scripts/vm-lock.sh` and call `take_vm_lock`, which locks file descriptor 9 through
python3 (macOS has no `flock(1)`); the lock then stays held by fd 9 and the children that
inherit it until exit or `release_vm_lock`. A shell holding the lock must not start a Rust
test that takes it (a second open is a second lock, which waits). Tests that only use
ephemeral ports (DaspTest-style, web) do not take the lock.

After (c), `crates/sedonac` wires the port in (done, §10):

* `sedonac -test`: modules for `DaspTest`, `SoxTest`, `SecurityTest`, `PstoreTest` in
  `crates/sedonac/src/test/` (base `abstract_sox_test.rs`); the VM is the bare name `svm`
  resolved like the original through `PATH` (the gates put `<home>/bin`, holding a copy
  of `target/release/svm`, first), and those tests take the VM lock while a VM runs.
* (done by track (c), with a `sedona-sox` dependency in `crates/sedonac/Cargo.toml`)
  `crates/sedonac/src/cli.rs` class dispatch: `sedona.sox.Main` -> `sox::main::main`,
  `sedona.web.WebServer` -> `web::web_server::main`, `sedona.web.WebUtil` ->
  `web::web_util::main`. `sedona.dasp.SendWindow` / `sedona.dasp.ReceiveWindow` are
  package-private classes: the original prints `ERROR: Cannot run main: <class>` and
  `java.lang.IllegalAccessException: class sedonac.Main cannot access a member of class
  <class> with modifiers "public static"` — reproduce that text, do not run them.
* `crates/sedonacert` uses `SoxClient` (read/write/add/update/delete/link/invoke/
  queryService/getFile/putFile/renameFile/readVersion) — the API above covers it.

## 9. Known, accepted differences

* Stack traces: `toString()` only, no frames.
* A listener callback the original guards with `catch (Throwable e)` (`fireChanged`,
  `FileTransfer.progress`, `SoxExchange.close` -> `closed()`) is run under `catch_unwind`
  (`sox::catch_throwable`); the panic is printed as `java.lang.RuntimeException: <msg>`
  after Rust's own panic-hook line (the process-wide hook is left alone).
* `SoxClient.cacheRemove` on a cyclic component tree from the device: the JVM throws
  `StackOverflowError` at its stack limit; the port walks with an explicit stack and
  throws it at `CACHE_REMOVE_MAX_DEPTH` (10 000), since a Rust stack overflow aborts the
  process.
* Thread stop: by flags and bounded waits instead of `interrupt()`; a closed default
  interface frees its UDP port within one poll interval (250 ms) instead of at once.
* Random session ids / sequence numbers / nonces differ run to run (as between two Java
  runs).
* `InetAddress` host names are not carried (`/1.2.3.4` everywhere; Java prints
  `localhost/127.0.0.1` for `getLoopbackAddress()` — not printed by any ported path).

## 10. Integration (sedonac -test) status

* `crates/sedonac/src/test/{abstract_sox_test,dasp_test,sox_test,security_test,
  pstore_test}.rs` port the four Java tests.  Against the Rust VM they print the oracle's
  lines (§1 normalization) with the same verifies: 289 / 799 / 490 / 101, and the VM prints
  the same `[s] ` lines.  Checked by `scripts/sedonac-gate.sh` step 5 and
  `cargo test -p sedonac --test gate_test_suite`; both also require an empty stderr (the
  oracle has none).
* Kept from the original: the VM is started as `svm kits.scode app.sab` through a `PATH`
  lookup (with no `svm` on `PATH` the tests fail with the original's `Cannot run program
  "svm" (in directory ...): Exec failed, error: 2 (No such file or directory) `); it is
  stopped with SIGTERM (`Process.destroy()`, sent with kill(1)) and reaped; the thread that
  echoes its stdout is not joined, so its last lines may come after the test's next lines
  (the gates take the `[s] ` lines wherever they land, also mid-line).  `catch (Exception
  e)` blocks also catch unchecked exceptions: the port wraps those calls in
  `catch_exception` (`catch_unwind`), so a client panic counts as the thrown exception.
* Remaining differences: stack traces are `toString()` only (§9); the VM's stderr is not
  read (as in the original, which never reads it either).
