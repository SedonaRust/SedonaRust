//
// The scripted SoxClient session of crates/sedona-sox/tests/sox_vm.rs, run with the
// ORIGINAL sedona.jar: the oracle for the Rust port of sedona.sox.
//
//   java -Dsedona.home=<home with lib/sedona.properties and manifests/> \
//        -cp <classes>:reference/sedona/lib/sedona.jar SoxScript <port> <scratch dir>
//
// It talks to a VM running apps/platUnix.sab (user admin, empty password) on
// 127.0.0.1:<port> and prints one line per result.  tests/sox_vm.rs runs the same
// sequence with the Rust SoxClient (rust_script) and compares the lines; any change here
// must be made there too.  Only values that do not depend on time are printed (the ramps'
// outputs change all the time, so nothing subscribes to their runtime properties).
//

import java.io.*;
import java.net.*;
import java.util.*;
import java.util.zip.CRC32;
import sedona.*;
import sedona.dasp.*;
import sedona.sox.*;

public class SoxScript
{
  static void p(String s) { System.out.println(s); System.out.flush(); }

  static String err(Throwable e) { return "ERR " + e; }

  static String ids(int[] a)
  {
    StringBuffer s = new StringBuffer("[");
    for (int i=0; i<a.length; ++i) { if (i > 0) s.append(","); s.append(a[i]); }
    return s.append("]").toString();
  }

  static String links(Link[] a)
  {
    StringBuffer s = new StringBuffer("[");
    for (int i=0; i<a.length; ++i)
    {
      if (i > 0) s.append(",");
      s.append(a[i].fromCompId + "." + a[i].fromSlotId + "->" + a[i].toCompId + "." + a[i].toSlotId);
    }
    return s.append("]").toString();
  }

  static String props(Properties p) { return p == null ? "null" : p.toString(); }

  static String hex(Buf b)
  {
    StringBuffer s = new StringBuffer();
    for (int i=0; i<b.size; ++i)
    {
      int x = b.bytes[i] & 0xff;
      s.append(Character.forDigit(x >> 4, 16)).append(Character.forDigit(x & 0xf, 16));
    }
    return s.toString();
  }

  static String crc(Buf b)
  {
    CRC32 c = new CRC32();
    c.update(b.bytes, 0, b.size);
    return java.lang.Long.toHexString(c.getValue());
  }

  static String comp(SoxComponent c)
  {
    return c.id() + " " + c.name() + " " + c.type + " parent=" + c.parentId() +
      " perm=" + c.permissions() + " kids=" + ids(c.childrenIds()) + " sub=" + c.subscription();
  }

  static void tree(SoxComponent c, String indent)
  {
    p(indent + comp(c));
    SoxComponent[] kids = c.children();
    for (int i=0; i<kids.length; ++i) tree(kids[i], indent + "  ");
  }

  static Buf bytes(int n)
  {
    Buf b = new Buf();
    for (int i=0; i<n; ++i) b.u1('a' + (i % 26));
    return b;
  }

  static class Progress implements ISoxComm.TransferListener
  {
    public void progress(int transfered, int total) { p("  progress " + transfered + " of " + total); }
  }

  public static void main(String[] args)
  {
    // the DASP threads are not daemons: always exit
    try { run(args); }
    catch (Throwable e) { p("FATAL " + e); e.printStackTrace(); System.exit(1); }
    System.exit(0);
  }

  static void run(String[] args)
    throws Exception
  {
    int port = Integer.parseInt(args[0]);
    File scratch = new File(args[1]);
    DaspSocket sock = DaspSocket.open(-1, null, DaspSocket.SESSION_QUEUING);
    SoxClient c = new SoxClient(sock, InetAddress.getByName("127.0.0.1"), port, "admin", "");
    p("closed before connect " + c.isClosed() + " localId=" + c.localId() + " remoteId=" + c.remoteId());
    try { c.readSchema(); } catch (Exception e) { p("readSchema before connect " + err(e)); }

    // bad password on a second client
    SoxClient bad = new SoxClient(sock, InetAddress.getByName("127.0.0.1"), port, "admin", "wrong");
    try { bad.connect(); p("bad connected!"); } catch (Exception e) { p("bad connect " + err(e)); }
    Thread.sleep(200);

    c.connect();
    p("connected closed=" + c.isClosed() + " remoteId=" + c.remoteId());
    try { c.connect(); } catch (Exception e) { p("connect again " + err(e)); }

    // version and schema
    VersionInfo v = c.readVersion();
    v.dump();
    p("same version " + (v == c.readVersion()));
    Schema schema = c.readSchema();
    for (int i=0; i<schema.kits.length; ++i)
      p("kit " + schema.kits[i].id + " " + schema.kits[i].name + " 0x" + Integer.toHexString(schema.kits[i].checksum));

    // tree
    SoxComponent app = c.loadApp();
    tree(app, "");
    SoxComponent play = c.load(10);
    SoxComponent rampA = c.load(7);
    SoxComponent adder = c.load(2);
    SoxComponent admin = c.load(4);
    p("rampA.parent " + comp(rampA.parent()) + " same=" + (rampA.parent() == play) + " app.parent=" + app.parent());
    p("child " + play.child("rampB") + " none=" + play.child("nope"));
    p("cache 7 same=" + (c.cache(7) == rampA) + " cache 999=" + c.cache(999) + " load -1=" + c.load(-1));
    try { c.load(new int[] { 7, 999 }); } catch (Exception e) { p("load checked " + err(e)); }
    SoxComponent[] some = c.load(new int[] { 7, 999, 2 }, false);
    p("load unchecked " + some[0] + " " + some[1] + " " + some[2]);

    // update and dump
    c.update(new SoxComponent[] { app, c.load(1), c.load(3), admin, c.load(5), c.load(6), play, rampA, c.load(8) }, SoxComponent.CONFIG);
    c.update(adder, SoxComponent.CONFIG | SoxComponent.LINKS | SoxComponent.TREE);
    SoxComponent[] dumped = { app, c.load(3), admin, play, rampA, adder };
    for (int i=0; i<dumped.length; ++i) dumped[i].dump();
    p("adder links " + links(adder.links()));

    // readProp
    String[][] reads = { {"0", "appName"}, {"0", "scanPeriod"}, {"0", "hibernationResetsSteadyState"},
                         {"7", "min"}, {"7", "max"}, {"7", "rampType"}, {"4", "cred"}, {"4", "prov"}, {"4", "perm"} };
    for (int i=0; i<reads.length; ++i)
    {
      SoxComponent x = c.load(java.lang.Integer.parseInt(reads[i][0]));
      Value val = c.readProp(x, x.slot(reads[i][1]));
      p("read " + reads[i][0] + "." + reads[i][1] + " = " + val + " (" + val.typeId() + ")");
    }
    try { c.readProp(999, rampA.slot("min")); } catch (Exception e) { p("read 999 " + err(e)); }
    try { c.readProp(7, app.slot("appName")); } catch (Exception e) { p("read 7.appName " + err(e)); }

    // write
    c.write(rampA, rampA.slot("max"), sedona.Float.make(90f));
    c.write(rampA, rampA.slot("rampType"), Bool.make(true));
    c.write(play, play.slot("meta"), Int.make(12345));
    c.write(app, app.slot("appName"), Str.make("script"));
    p("after write max=" + c.readProp(rampA, rampA.slot("max")) + " rampType=" + c.readProp(rampA, rampA.slot("rampType")) +
      " meta=" + c.readProp(play, play.slot("meta")) + " appName=" + c.readProp(app, app.slot("appName")));
    try { c.write(rampA, rampA.slot("min"), Int.make(3)); } catch (Exception e) { p("write wrong type " + err(e)); }
    try { c.write(999, rampA.slot("min"), sedona.Float.make(1f)); } catch (Exception e) { p("write 999 " + err(e)); }

    // subscribe: config events of rampA
    p("version soxVer " + v.props.getProperty("soxVer"));
    c.subscribe(rampA, SoxComponent.CONFIG);
    p("rampA sub=" + rampA.subscription());
    c.write(7, rampA.slot("min"), sedona.Float.make(25f));
    Thread.sleep(1000);
    p("rampA cached min=" + rampA.get("min") + " max=" + rampA.get("max"));
    c.subscribe(new SoxComponent[] { play, adder }, SoxComponent.TREE | SoxComponent.CONFIG | SoxComponent.LINKS);
    p("play sub=" + play.subscription() + " adder sub=" + adder.subscription());

    // add, rename, reorder, links, delete
    Type folder = schema.type("sys::Folder");
    Type add2 = schema.type("math::Add2");
    SoxComponent f1 = c.add(play, folder, "f1", new Value[] { Int.make(1) });
    SoxComponent a3 = c.add(play, add2, "add3", new Value[] { Int.make(1) });
    Thread.sleep(500);
    p("added " + comp(f1) + " " + comp(a3) + " play kids=" + ids(play.childrenIds()));
    try { c.add(play, folder, "bad name", new Value[] { Int.make(0) }); } catch (Exception e) { p("add bad name " + err(e)); }
    try { c.add(play, folder, "f9", new Value[0]); } catch (Exception e) { p("add no config " + err(e)); }
    try { c.add(play, folder, "f9", new Value[] { sedona.Float.make(0f) }); } catch (Exception e) { p("add wrong config " + err(e)); }
    try { c.add(play, folder, "f1", new Value[] { Int.make(0) }); } catch (Exception e) { p("add duplicate " + err(e)); }
    try { c.rename(f1, "f2"); } catch (Exception e) { p("rename f1 " + err(e)); }
    try { c.rename(app.child("service").child("time"), "time2"); p("renamed time"); } catch (Exception e) { p("rename time " + err(e)); }
    p("renamed " + comp(f1) + " read=" + c.readProp(f1, f1.slot("meta")));
    try { c.rename(f1, "toolongname"); } catch (Exception e) { p("rename too long " + err(e)); }
    int[] kids = play.childrenIds();
    int[] rev = new int[kids.length];
    for (int i=0; i<kids.length; ++i) rev[i] = kids[kids.length-1-i];
    c.reorder(play, rev);
    p("reordered " + ids(play.childrenIds()));
    try { c.reorder(play, new int[] { 1, 2 }); } catch (Exception e) { p("reorder length " + err(e)); }
    rev[0] = 999;
    try { c.reorder(play, rev); } catch (Exception e) { p("reorder ids " + err(e)); }
    Link link = new Link(rampA.id(), rampA.slot("out").id, a3.id(), a3.slot("in1").id);
    c.link(link);
    p("links a3 " + links(c.links(a3)) + " rampA " + links(c.links(rampA.id())));
    c.unlink(link);
    p("unlinked a3 " + links(c.links(a3)));
    try { c.link(new Link(999, 1, a3.id(), 1)); } catch (Exception e) { p("link bad " + err(e)); }
    c.delete(f1);
    p("deleted play kids=" + ids(play.childrenIds()) + " cache=" + c.cache(f1.id()));
    try { c.delete(f1); } catch (Exception e) { p("delete again " + err(e)); }
    Thread.sleep(1000);
    p("play after events " + comp(play) + " meta=" + play.get("meta"));
    p("adder after events " + comp(adder) + " links=" + links(adder.links()));

    // services
    String[] services = { "sox::SoxService", "sys::UserService", "web::WebService", "sys::Folder", "pstore::PstoreService" };
    for (int i=0; i<services.length; ++i)
      p("query " + services[i] + " " + ids(c.queryService(schema.type(services[i]))));

    // invoke
    try { c.invoke(app, app.slot("save"), Int.make(3)); } catch (Exception e) { p("invoke bad arg " + err(e)); }
    c.invoke(app, app.slot("save"), null);
    p("invoked save");

    // all tree events
    c.subscribeToAllTreeEvents();
    p("all tree: rampA sub=" + rampA.subscription() + " admin sub=" + admin.subscription());
    c.unsubscribeToAllTreeEvents();
    p("all tree off: rampA sub=" + rampA.subscription() + " admin sub=" + admin.subscription());
    c.unsubscribe(new SoxComponent[] { play, adder }, SoxComponent.TREE | SoxComponent.CONFIG);
    c.unsubscribe(rampA, SoxComponent.CONFIG);
    p("unsubscribed play=" + play.subscription() + " adder=" + adder.subscription() + " rampA=" + rampA.subscription());

    // files
    Properties h = new Properties();
    h.put("chunkSize", "10");
    p("put t1 " + props(c.putFile("t1.txt", SoxFile.make(bytes(95)), h, new Progress())));
    Buf got = new Buf();
    p("get t1 " + props(c.getFile("t1.txt", SoxFile.make(got), null, null)) + " " + got.size + " " + hex(got));
    h = new Properties();
    h.put("offset", "5");
    h.put("fileSize", "20");
    got = new Buf();
    p("get t1 slice " + props(c.getFile("t1.txt", SoxFile.make(got), h, null)) + " " + got.size + " " + hex(got));
    c.renameFile("t1.txt", "t2.txt");
    try { c.getFile("t1.txt", SoxFile.make(new Buf()), null, null); } catch (Exception e) { p("get renamed " + err(e)); }
    got = new Buf();
    p("get t2 " + props(c.getFile("t2.txt", SoxFile.make(got), null, null)) + " " + got.size + " " + crc(got));
    p("put empty " + props(c.putFile("e.txt", SoxFile.make(new Buf()), null, null)));
    got = new Buf();
    p("get empty " + props(c.getFile("e.txt", SoxFile.make(got), null, null)) + " " + got.size);
    File local = new File(scratch, "local.bin");
    Buf big = bytes(3000);
    big.writeTo(local);
    p("put local " + props(c.putFile("big.bin", SoxFile.make(local), null, null)));
    File back = new File(scratch, "back.bin");
    p("get local " + props(c.getFile("big.bin", SoxFile.make(back), null, null)) + " " + back.length() + " " + crc(Buf.readFrom(back)));
    try { c.putFile("x.txt", SoxFile.make(new File(scratch, "missing.bin")), null, null); } catch (Exception e) { p("put missing " + err(e).replace(scratch.getPath(), "<scratch>")); }
    got = new Buf();
    p("get app.sab " + props(c.getFile("app.sab", SoxFile.make(got), null, null)) + " " + got.size + " " + crc(got));
    try { c.renameFile("nope.txt", "nope2.txt"); } catch (Exception e) { p("rename missing " + err(e)); }

    // close
    c.close();
    p("closed " + c.isClosed() + " localId=" + c.localId() + " remoteId=" + c.remoteId() + " cache 7=" + c.cache(7));
    try { c.readSchema(); } catch (Exception e) { p("readSchema after close " + e.getClass().getName()); }
    try { c.readProp(7, rampA.slot("min")); } catch (Exception e) { p("readProp after close " + err(e)); }
    sock.close();
    p("done");
  }
}
