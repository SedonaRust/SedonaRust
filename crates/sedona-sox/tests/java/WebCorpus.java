//
// Differential corpus driver for package sedona.web (Rust port: crates/sedona-sox/src/web).
//
// Lives in package sedona.web so it can reach the package-private Compressor classes.
// Compiled against reference/sedona/lib/sedona.jar by run-web-oracle.sh; never part of the
// reference tree.
//
// Reads tests/data/web/corpus.txt and prints one block per case:
//   > <the corpus line>
//   <result lines>
// The Rust unit test (src/web/corpus_tests.rs) interprets the same corpus and must print
// the same bytes.  See corpus.txt for the argument syntax.
//

package sedona.web;

import java.io.*;
import java.util.*;

public class WebCorpus
{
  static PrintStream realOut;
  static StringBuilder res;

  public static void main(String[] args) throws Exception
  {
    realOut = System.out;
    BufferedReader r = new BufferedReader(new InputStreamReader(new FileInputStream(args[0]), "UTF-8"));
    String line;
    StringBuilder all = new StringBuilder();
    while ((line = r.readLine()) != null)
    {
      if (line.length() == 0 || line.startsWith("#")) continue;
      res = new StringBuilder();
      res.append("> ").append(line).append("\n");
      String[] parts = line.split("\\|", -1);
      ByteArrayOutputStream cap = new ByteArrayOutputStream();
      System.setOut(new PrintStream(cap, true, "UTF-8"));
      try
      {
        run(parts[0], Arrays.copyOfRange(parts, 1, parts.length));
      }
      catch (Throwable e)
      {
        p("EXC " + esc(e.toString()));
      }
      System.out.flush();
      System.setOut(realOut);
      String o = new String(cap.toByteArray(), "UTF-8");
      if (o.length() > 0) p("stdout " + esc(o));
      all.append(res);
    }
    realOut.print(all);
    realOut.flush();
  }

  static void p(String s) { res.append(s).append("\n"); }

  static String esc(String s)
  {
    if (s == null) return "null";
    StringBuilder sb = new StringBuilder();
    for (int i=0; i<s.length(); ++i)
    {
      char c = s.charAt(i);
      if (c >= 0x20 && c < 0x7f && c != '\\') sb.append(c);
      else sb.append(String.format("\\u%04x", (int)c));
    }
    return sb.toString();
  }

  static String hex(byte[] b)
  {
    StringBuilder sb = new StringBuilder();
    for (int i=0; i<b.length; ++i) sb.append(String.format("%02x", b[i] & 0xff));
    return sb.toString();
  }

  static byte[] bytes(String a)
  {
    if (!a.startsWith("h:")) throw new IllegalArgumentException("bad bytes arg " + a);
    String h = a.substring(2).replace(" ", "");
    byte[] b = new byte[h.length()/2];
    for (int i=0; i<b.length; ++i) b[i] = (byte)Integer.parseInt(h.substring(2*i, 2*i+2), 16);
    return b;
  }

  static String str(String a)
  {
    if (!a.startsWith("s:")) throw new IllegalArgumentException("bad str arg " + a);
    String s = a.substring(2);
    StringBuilder sb = new StringBuilder();
    for (int i=0; i<s.length(); ++i)
    {
      char c = s.charAt(i);
      if (c == '\\' && i+5 < s.length()+0 && s.charAt(i+1) == 'u')
      {
        sb.append((char)Integer.parseInt(s.substring(i+2, i+6), 16));
        i += 5;
      }
      else sb.append(c);
    }
    return sb.toString();
  }

  static int num(String a)
  {
    if (!a.startsWith("i:")) throw new IllegalArgumentException("bad int arg " + a);
    return Integer.parseInt(a.substring(2));
  }

  static ByteArrayInputStream in(String a) { return new ByteArrayInputStream(bytes(a)); }

  static void headers(WebMsg m)
  {
    String[] keys = m.list();
    for (int i=0; i<keys.length; ++i)
      p("hdr " + esc(keys[i]) + "=" + esc(m.get(keys[i])));
  }

  static String compName(WebUtil.Compressor c)
  {
    if (c == null) return "null";
    String n = c.getClass().getName();
    return n.substring(n.indexOf('$')+1);
  }

  static WebUtil.Compressor comp(String name)
  {
    if (name.equals("Base")) return WebUtil.Compressor.INST;
    if (name.equals("Avoid")) return WebUtil.AvoidCompressor.INST;
    if (name.equals("Int")) return WebUtil.IntCompressor.INST;
    if (name.equals("MaxAge")) return WebUtil.MaxAgeCompressor.INST;
    if (name.equals("MimeType")) return WebUtil.MimeTypeCompressor.INST;
    if (name.equals("Unsupported")) return WebUtil.UnsupportedCompressor.INST;
    throw new IllegalArgumentException(name);
  }

  // print the body hex printed by writeText through our stdout capture, then the bytes
  static void writeAll(WebReq req) throws Exception
  {
    ByteArrayOutputStream o = new ByteArrayOutputStream();
    try { req.writeText(o); p("text " + hex(o.toByteArray())); }
    catch (Throwable e) { p("text EXC " + esc(e.toString())); }
    o = new ByteArrayOutputStream();
    try { req.writeBinary(o); p("binary " + hex(o.toByteArray())); }
    catch (Throwable e) { p("binary EXC " + esc(e.toString())); }
  }

  static void writeAll(WebRes res) throws Exception
  {
    ByteArrayOutputStream o = new ByteArrayOutputStream();
    try { res.writeText(o); p("text " + hex(o.toByteArray())); }
    catch (Throwable e) { p("text EXC " + esc(e.toString())); }
    o = new ByteArrayOutputStream();
    try { res.writeBinary(o); p("binary " + hex(o.toByteArray())); }
    catch (Throwable e) { p("binary EXC " + esc(e.toString())); }
  }

  static void dumpReq(WebReq req, InputStream in) throws Exception
  {
    p("method " + esc(req.method) + " uri " + esc(req.uri) + " version " + esc(req.version));
    headers(req);
    p("body " + (req.body == null ? "null" : hex(req.body)));
    p("rest " + in.available());
  }

  static void dumpRes(WebRes res, InputStream in) throws Exception
  {
    p("code " + res.code + " reason " + esc(res.reason) + " version " + esc(res.version));
    headers(res);
    p("body " + (res.body == null ? "null" : hex(res.body)));
    p("rest " + in.available());
  }

  static void run(String op, String[] a) throws Exception
  {
    if (op.equals("readStr"))
    {
      ByteArrayInputStream in = in(a[0]);
      p("= " + esc(WebUtil.readStr(in)) + " rest " + in.available());
    }
    else if (op.equals("readU2"))
    {
      ByteArrayInputStream in = in(a[0]);
      p("= " + WebUtil.readU2(in) + " rest " + in.available());
    }
    else if (op.equals("writeStr"))
    {
      ByteArrayOutputStream o = new ByteArrayOutputStream();
      WebUtil.writeStr(str(a[0]), o);
      p("= " + hex(o.toByteArray()));
    }
    else if (op.equals("writeU2"))
    {
      ByteArrayOutputStream o = new ByteArrayOutputStream();
      WebUtil.writeU2(num(a[0]), o);
      p("= " + hex(o.toByteArray()));
    }
    else if (op.equals("readHeader"))
    {
      ByteArrayInputStream in = in(a[1]);
      p("= " + esc(WebUtil.readHeader(num(a[0]), in)) + " rest " + in.available());
    }
    else if (op.equals("writeHeader"))
    {
      ByteArrayOutputStream o = new ByteArrayOutputStream();
      WebUtil.writeHeader(str(a[0]), str(a[1]), o);
      p("= " + hex(o.toByteArray()));
    }
    else if (op.equals("compressHeaderName")) p("= " + WebUtil.compressHeaderName(str(a[0])));
    else if (op.equals("decompressHeaderName")) p("= " + esc(WebUtil.decompressHeaderName(num(a[0]))));
    else if (op.equals("compressMethod")) p("= " + WebUtil.compressMethod(str(a[0])));
    else if (op.equals("decompressMethod")) p("= " + esc(WebUtil.decompressMethod(num(a[0]))));
    else if (op.equals("compressStatusCode")) p("= " + WebUtil.compressStatusCode(num(a[0])));
    else if (op.equals("decompressStatusCode")) p("= " + WebUtil.decompressStatusCode(num(a[0])));
    else if (op.equals("httpCodeToReason")) p("= " + esc(WebUtil.httpCodeToReason(num(a[0]))));
    else if (op.equals("compressMaxAge")) p("= " + WebUtil.compressMaxAge(str(a[0])));
    else if (op.equals("compressInt")) p("= " + WebUtil.compressInt(str(a[0])));
    else if (op.equals("compByName"))
    {
      // getCompressor(String) is private: reach it through writeHeader's behaviour is
      // indirect, so use reflection.
      java.lang.reflect.Method m = WebUtil.class.getDeclaredMethod("getCompressor", String.class);
      m.setAccessible(true);
      p("= " + compName((WebUtil.Compressor)m.invoke(null, str(a[0]))));
    }
    else if (op.equals("compByCode"))
    {
      java.lang.reflect.Method m = WebUtil.class.getDeclaredMethod("getCompressor", int.class);
      m.setAccessible(true);
      p("= " + compName((WebUtil.Compressor)m.invoke(null, num(a[0]))));
    }
    else if (op.equals("compress")) p("= " + comp(a[0]).compress(str(a[1])));
    else if (op.equals("decompressInt")) p("= " + esc(comp(a[0]).decompress(num(a[1]))));
    else if (op.equals("decompressStr")) p("= " + esc(comp(a[0]).decompress(str(a[1]))));
    else if (op.equals("readLine"))
    {
      ByteArrayInputStream in = in(a[0]);
      p("= " + esc(WebMsg.readLine(in)) + " rest " + in.available());
    }
    else if (op.equals("writeLine"))
    {
      ByteArrayOutputStream o = new ByteArrayOutputStream();
      WebMsg.writeLine(o, str(a[0]));
      p("= " + hex(o.toByteArray()));
    }
    else if (op.equals("msgSet"))
    {
      // msgSet|s:k|s:v|s:k|s:v...  then list, get of every key lower-cased, write both forms
      WebMsg m = new WebMsg();
      for (int i=0; i+1<a.length; i+=2) m.set(str(a[i]), str(a[i+1]));
      headers(m);
      for (int i=0; i+1<a.length; i+=2)
      {
        String k = str(a[i]).toLowerCase();
        p("get " + esc(k) + "=" + esc(m.get(k)) + " def " + esc(m.get(k + "x", "dflt")));
      }
      ByteArrayOutputStream o = new ByteArrayOutputStream();
      m.writeHeadersText(o);
      p("text " + hex(o.toByteArray()));
      o = new ByteArrayOutputStream();
      m.writeHeadersBinary(o);
      p("binary " + hex(o.toByteArray()));
    }
    else if (op.equals("msgText") || op.equals("msgBinary"))
    {
      WebMsg m = new WebMsg();
      m.set("Stale", "x");
      ByteArrayInputStream in = in(a[0]);
      try
      {
        if (op.equals("msgText")) m.readHeadersText(in); else m.readHeadersBinary(in);
      }
      catch (Throwable e) { p("read EXC " + esc(e.toString())); }
      headers(m);
      p("rest " + in.available());
      ByteArrayOutputStream o = new ByteArrayOutputStream();
      m.writeHeadersText(o);
      p("text " + hex(o.toByteArray()));
      o = new ByteArrayOutputStream();
      m.writeHeadersBinary(o);
      p("binary " + hex(o.toByteArray()));
    }
    else if (op.equals("reqText") || op.equals("reqBinary"))
    {
      WebReq req = new WebReq();
      ByteArrayInputStream in = in(a[0]);
      try
      {
        if (op.equals("reqText")) req.readText(in); else req.readBinary(in);
      }
      catch (Throwable e) { p("read EXC " + esc(e.toString())); }
      dumpReq(req, in);
      writeAll(req);
    }
    else if (op.equals("resText") || op.equals("resBinary"))
    {
      WebRes res = new WebRes();
      ByteArrayInputStream in = in(a[0]);
      try
      {
        if (op.equals("resText")) res.readText(in); else res.readBinary(in);
      }
      catch (Throwable e) { p("read EXC " + esc(e.toString())); }
      dumpRes(res, in);
      writeAll(res);
    }
    else if (op.equals("resNew"))
    {
      // resNew|i:code|s:reason|s:version|h:body|s:k|s:v...
      WebRes res = new WebRes();
      res.code = num(a[0]);
      res.reason = str(a[1]);
      res.version = str(a[2]);
      res.body = a[3].equals("null") ? null : bytes(a[3]);
      for (int i=4; i+1<a.length; i+=2) res.set(str(a[i]), str(a[i+1]));
      writeAll(res);
    }
    else if (op.equals("reqNew"))
    {
      // reqNew|s:method|s:uri|s:version|h:body|s:k|s:v...
      WebReq req = new WebReq();
      req.method = str(a[0]);
      req.uri = str(a[1]);
      req.version = str(a[2]);
      req.body = a[3].equals("null") ? null : bytes(a[3]);
      for (int i=4; i+1<a.length; i+=2) req.set(str(a[i]), str(a[i+1]));
      writeAll(req);
    }
    else if (op.equals("hexDump"))
    {
      StringWriter sw = new StringWriter();
      PrintWriter pw = new PrintWriter(sw);
      ByteUtil.hexDump(pw, bytes(a[0]), num(a[1]), num(a[2]));
      pw.flush();
      p("= " + esc(sw.toString()));
    }
    else if (op.equals("hexDumpOut"))
    {
      byte[] b = bytes(a[0]);
      if (a.length > 1) ByteUtil.hexDump(b, num(a[1]), num(a[2]));
      else ByteUtil.hexDump(b);
    }
    else if (op.equals("cacheItem"))
    {
      CacheItem ci = new CacheItem(bytes(a[0]), Long.parseLong(a[1].substring(2)));
      p("= " + esc(ci.toString()) + " stale " + ci.stale());
      ci.stale(Long.parseLong(a[2].substring(2)));
      p("stale " + ci.stale() + " " + ci.staleTicks);
      Cache c = new Cache();
      c.put("/a", ci);
      p("get " + (c.get("/a") == ci) + " " + (c.get("/b") == null));
      c.remove("/a");
      p("removed " + (c.get("/a") == null));
    }
    else throw new IllegalArgumentException("unknown op " + op);
  }
}
