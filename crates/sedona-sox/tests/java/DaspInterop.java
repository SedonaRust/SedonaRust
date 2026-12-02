//
// DASP interop harness for crates/sedona-sox (tests/dasp_interop.rs).
//
// Compiled against reference/sedona/lib/sedona.jar (the original sedona.dasp) and run as
// one end of a session whose other end is the Rust port (or another copy of this harness).
// tests/dasp_interop.rs mirrors both roles in Rust; the transcripts printed by the two
// implementations of a role must be identical.
//
//   java DaspInterop server <session|socket> <dropEvery>
//       Opens a DaspSocket on an ephemeral port with an acceptor for bob/secret and prints
//       "PORT <n>".  Echoes every datagram back to its session; "ka?" is answered with
//       "ka=<keep-alives received>", "close" closes the session.  The server's hooks drop
//       the first transmission of every <dropEvery>th datagram (0: none).  Each closed
//       session prints "CLOSED <cause>".  Exits when stdin is closed.
//
//   java DaspInterop vm <port>
//       A plain client (default options, as SoxClient uses) against a Sedona VM's sox
//       service on 127.0.0.1:<port>: bad password, then admin with the empty password, a
//       readSchema ('v') and a readVersion ('y') request, close.  tests/dasp_vm.rs runs it
//       through a recording UDP proxy and compares the datagrams with the Rust client's.
//
//   java DaspInterop client <port>
//       Runs the client script (see client() below) against the server on 127.0.0.1:<port>
//       and prints one line per step.
//
// Every session uses dasp.receiveTimeout=3000 and dasp.sendRetry=200 (fast retries), so the idle step only survives if the
// keep-alives work.
//
import java.io.*;
import java.net.*;
import java.util.*;
import sedona.dasp.*;
import sedona.util.UserUtil;

public class DaspInterop
{
  public static void main(String[] args) throws Exception
  {
    if (args[0].equals("server")) server(args[1].equals("session") ? DaspSocket.SESSION_QUEUING : DaspSocket.SOCKET_QUEUING, Integer.parseInt(args[2]));
    else if (args[0].equals("vm")) vm(Integer.parseInt(args[1]));
    else client(Integer.parseInt(args[1]));
    System.exit(0);
  }

  static synchronized void out(String s) { System.out.println(s); System.out.flush(); }

////////////////////////////////////////////////////////////////
// Hooks
////////////////////////////////////////////////////////////////

  static class Hooks extends DaspTestHooks
  {
    Hooks(int dropEvery, boolean server) { this.dropEvery = dropEvery; this.server = server; }

    public synchronized boolean receive(int msgType, int seqNum, byte[] msg)
    {
      if (msgType == DaspConst.KEEPALIVE) keepAlives++;
      if (server && !listening && session() != null)
      {
        listening = true;
        session().listener = new DaspSession.Listener()
        {
          public void daspSessionClosed(DaspSession s) { out("CLOSED " + s.closeCause()); }
        };
      }
      return true;
    }

    public synchronized boolean send(int msgType, int seqNum, byte[] msg)
    {
      if (msgType != DaspConst.DATAGRAM) return true;
      if (drops.contains(new Integer(seqNum))) return true;  // retransmission
      if (dropNext > 0) { dropNext--; drops.add(new Integer(seqNum)); return false; }
      if (dropEvery <= 0) return true;
      if (++count % dropEvery == 0) { drops.add(new Integer(seqNum)); return false; }
      return true;
    }

    synchronized int keepAlives() { return keepAlives; }

    int dropEvery, count, keepAlives, dropNext;
    boolean server, listening;
    HashSet drops = new HashSet();
  }

////////////////////////////////////////////////////////////////
// Server
////////////////////////////////////////////////////////////////

  static void server(int qMode, final int dropEvery) throws Exception
  {
    final DaspSocket sock = DaspSocket.open(-1, new DaspAcceptor()
    {
      public byte[] credentials(String u)
      {
        if (!u.equals("bob")) return null;
        return UserUtil.credentials("bob", "secret");
      }
      public Hashtable options()
      {
        Hashtable o = new Hashtable();
        o.put("dasp.receiveTimeout", "3000");
        o.put("dasp.sendRetry", "200");
        o.put("dasp.test", new Hooks(dropEvery, true));
        return o;
      }
    }, qMode);
    out("PORT " + sock.port());

    if (qMode == DaspSocket.SOCKET_QUEUING)
    {
      new Thread("echo") { public void run()
      {
        while (true)
        {
          try
          {
            DaspMessage m = sock.receive(200);
            if (m != null) echo(m.session(), m.payload());
          }
          catch (Exception e) { if (!sock.isClosed()) e.printStackTrace(); else return; }
        }
      }}.start();
    }
    else
    {
      new Thread("sessions") { public void run()
      {
        HashSet seen = new HashSet();
        while (!sock.isClosed())
        {
          DaspSession[] ss = sock.sessions();
          for (int i=0; i<ss.length; ++i)
          {
            final DaspSession s = ss[i];
            if (seen.contains(s)) continue;
            seen.add(s);
            new Thread("echo") { public void run()
            {
              while (!s.isClosed())
              {
                try
                {
                  DaspMessage m = s.receive(200);
                  if (m != null) echo(s, m.payload());
                }
                catch (Exception e) { if (!s.isClosed()) e.printStackTrace(); }
              }
            }}.start();
          }
          try { Thread.sleep(10); } catch (Exception e) {}
        }
      }}.start();
    }

    // run until stdin is closed
    while (System.in.read() >= 0) {}
    sock.close();
  }

  static void echo(DaspSession s, byte[] payload) throws Exception
  {
    String text = new String(payload, "UTF-8");
    if (text.equals("close")) { s.close(); return; }
    if (text.equals("ka?")) { s.send(("ka=" + ((Hooks)s.test).keepAlives()).getBytes("UTF-8")); return; }
    s.send(payload);
  }

////////////////////////////////////////////////////////////////
// Client
////////////////////////////////////////////////////////////////

  static Hashtable options(Hooks hooks)
  {
    Hashtable o = new Hashtable();
    o.put("dasp.idealMax", "400");
    o.put("dasp.absMax", "500");
    o.put("dasp.receiveTimeout", "3000");
    o.put("dasp.sendRetry", "200");
    o.put("dasp.test", hooks);
    return o;
  }

  static void client(int port) throws Exception
  {
    InetAddress local = InetAddress.getByName("127.0.0.1");
    DaspSocket sock = DaspSocket.open(-1, null, DaspSocket.SESSION_QUEUING);

    // bad credentials
    try { sock.connect(local, port, "x", "y", options(new Hooks(0, false))); out("BADUSER connected!"); }
    catch (DaspException e) { out("BADUSER " + e); }
    try { sock.connect(local, port, "bob", "bad", options(new Hooks(0, false))); out("BADPASS connected!"); }
    catch (DaspException e) { out("BADPASS " + e); }

    // connect
    Hooks hooks = new Hooks(0, false);
    DaspSession c = sock.connect(local, port, "bob", "secret", options(hooks));
    out(("CONNECTED " + c + " closed=" + c.isClosed()
      + " idealMax=" + c.idealMax() + " absMax=" + c.absMax()
      + " receiveTimeout=" + c.receiveTimeout() + " remoteReceiveMax=" + c.remoteReceiveMax())
      .replaceAll("\\[[0-9a-f]{4} -> [0-9a-f]{4}\\]", "[id -> id]"));

    // request/response, in order
    boolean ok = true;
    for (int i=0; i<40; ++i)
    {
      String s = "ping " + i;
      c.send(s.getBytes("UTF-8"));
      String r = recv(c, 5000);
      if (!s.equals(r)) { ok = false; out("  INORDER got " + r + " for " + s); }
    }
    out("INORDER 40 " + (ok ? "ok" : "FAILED"));

    // a burst bigger than the send window, all answered
    out("BURST 50 " + exchange(c, "burst ", 50, hooks, 0));

    // a burst with every third first transmission dropped by the client
    out("DROPS 30 " + exchange(c, "drop ", 30, hooks, 3));

    // idle longer than the receive timeout: keep-alives keep the session up
    Thread.sleep(4500);
    c.send("ka?".getBytes("UTF-8"));
    String ka = recv(c, 5000);
    int serverKa = ka == null ? -1 : Integer.parseInt(ka.substring(3));
    out("IDLE closed=" + c.isClosed() + " serverKeepAlives>=3 " + (serverKa >= 3) + " clientKeepAlives>=3 " + (hooks.keepAlives() >= 3));

    // the server closes
    c.send("close".getBytes("UTF-8"));
    for (int i=0; i<100 && !c.isClosed(); ++i) Thread.sleep(20);
    out("REMOTECLOSE closed=" + c.isClosed() + " cause=" + c.closeCause());
    try { c.send("x".getBytes("UTF-8")); out("SENDAFTERCLOSE no error!"); }
    catch (DaspException e) { out("SENDAFTERCLOSE " + e); }

    // the client closes
    DaspSession c2 = sock.connect(local, port, "bob", "secret", options(new Hooks(0, false)));
    c2.send("hello".getBytes("UTF-8"));
    out("RECONNECT " + recv(c2, 5000));
    c2.close();
    out("LOCALCLOSE closed=" + c2.isClosed() + " cause=" + c2.closeCause());
    Thread.sleep(300);

    sock.close();
    out("DONE sessions=" + sock.sessions().length);
  }

////////////////////////////////////////////////////////////////
// VM client
////////////////////////////////////////////////////////////////

  static void vm(int port) throws Exception
  {
    InetAddress local = InetAddress.getByName("127.0.0.1");
    DaspSocket sock = DaspSocket.open(-1, null, DaspSocket.SESSION_QUEUING);
    try { sock.connect(local, port, "admin", "wrong"); out("BADPASS connected!"); }
    catch (DaspException e) { out("BADPASS " + e); }
    Thread.sleep(200);
    DaspSession c = sock.connect(local, port, "admin", "");
    out("CONNECTED closed=" + c.isClosed() + " idealMax=" + c.idealMax() + " absMax=" + c.absMax()
      + " receiveTimeout=" + c.receiveTimeout() + " remoteReceiveMax=" + c.remoteReceiveMax());
    byte[][] reqs = { {(byte)'v', 0}, {(byte)'y', 1} };
    for (int i=0; i<reqs.length; ++i)
    {
      c.send(reqs[i]);
      DaspMessage m = c.receive(5000);
      if (m == null) { out("RESPONSE null"); continue; }
      byte[] p = m.payload();
      out("RESPONSE " + (char)p[0] + " " + p[1] + " " + p.length + " bytes");
    }
    c.close();
    out("CLOSED closed=" + c.isClosed() + " cause=" + c.closeCause());
    Thread.sleep(200);
    sock.close();
  }

  static String exchange(DaspSession c, final String prefix, final int n, Hooks hooks, int dropEvery)
    throws Exception
  {
    synchronized (hooks) { hooks.dropEvery = dropEvery; hooks.count = 0; }
    final DaspSession fc = c;
    final Exception[] err = new Exception[1];
    Thread t = new Thread("sender") { public void run()
    {
      try { for (int i=0; i<n; ++i) fc.send((prefix + i).getBytes("UTF-8")); }
      catch (Exception e) { err[0] = e; }
    }};
    t.start();
    TreeSet expected = new TreeSet();
    for (int i=0; i<n; ++i) expected.add(prefix + i);
    int got = 0;
    while (!expected.isEmpty())
    {
      String r = recv(c, 10000);
      if (r == null) break;
      if (expected.remove(r)) got++;
    }
    t.join();
    synchronized (hooks) { hooks.dropEvery = 0; }
    if (err[0] != null) return "FAILED " + err[0];
    return expected.isEmpty() ? "ok" : "FAILED got " + got;
  }

  static String recv(DaspSession c, long timeout) throws Exception
  {
    DaspMessage m = c.receive(timeout);
    return m == null ? null : new String(m.payload(), "UTF-8");
  }
}
